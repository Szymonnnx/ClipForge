use iced::{futures::channel::mpsc as events, widget::image};
use std::{
    ffi::{CString, c_char, c_int, c_void},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    ptr,
    sync::mpsc,
    thread,
    time::Duration,
};

const W: u32 = 960;
const H: u32 = 540;

// Iced may keep a handle across several redraws. Recycle the allocation
// only after the last reference disappears, without waiting for the UI.
struct FrameBuffer {
    pixels: Vec<u8>,
    recycle: mpsc::SyncSender<Vec<u8>>,
}
impl AsRef<[u8]> for FrameBuffer {
    fn as_ref(&self) -> &[u8] {
        &self.pixels
    }
}
impl Drop for FrameBuffer {
    fn drop(&mut self) {
        let _ = self.recycle.try_send(std::mem::take(&mut self.pixels));
    }
}

#[repr(C)]
struct Param {
    kind: c_int,
    data: *mut c_void,
}
#[repr(C)]
struct MpvEvent {
    id: c_int,
    error: c_int,
    reply: u64,
    data: *mut c_void,
}

#[repr(C)]
struct EventProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

// Keep libmpv and its multimedia dependencies out of the idle process. The
// library stays loaded only while a playback context exists.
macro_rules! mpv_api {
    ($(fn $name:ident($($arg:ident: $arg_type:ty),*) $(-> $ret:ty)?;)*) => {
        struct Mpv {
            $($name: unsafe extern "C" fn($($arg_type),*) $(-> $ret)?,)*
            _library: libloading::Library,
        }
        impl Mpv {
            fn load() -> Result<Self, String> {
                // The system libmpv ABI major used by the native player.
                let library = unsafe { libloading::Library::new("libmpv.so.2") }
                    .map_err(|error| format!("libmpv is unavailable: {error}"))?;
                unsafe {
                    Ok(Self {
                        $($name: *library.get(concat!(stringify!($name), "\0").as_bytes()).map_err(|error| error.to_string())?,)*
                        _library: library,
                    })
                }
            }
        }
    };
}

mpv_api! {
    fn mpv_create() -> *mut c_void;
    fn mpv_initialize(ctx: *mut c_void) -> c_int;
    fn mpv_set_option_string(ctx: *mut c_void, name: *const c_char, value: *const c_char) -> c_int;
    fn mpv_command_async(ctx: *mut c_void, id: u64, args: *const *const c_char) -> c_int;
    fn mpv_wait_event(ctx: *mut c_void, timeout: f64) -> *const MpvEvent;
    fn mpv_observe_property(ctx: *mut c_void, id: u64, name: *const c_char, format: c_int) -> c_int;
    fn mpv_terminate_destroy(ctx: *mut c_void);
    fn mpv_render_context_create(out: *mut *mut c_void, ctx: *mut c_void, params: *mut Param) -> c_int;
    fn mpv_render_context_update(ctx: *mut c_void) -> u64;
    fn mpv_render_context_render(ctx: *mut c_void, params: *mut Param) -> c_int;
    fn mpv_render_context_free(ctx: *mut c_void);
    fn mpv_set_wakeup_callback(ctx: *mut c_void, callback: Option<unsafe extern "C" fn(*mut c_void)>, data: *mut c_void);
    fn mpv_render_context_set_update_callback(ctx: *mut c_void, callback: Option<unsafe extern "C" fn(*mut c_void)>, data: *mut c_void);
}

#[derive(Debug, Clone, Copy)]
pub enum Control {
    TogglePause,
    Portrait(bool),
    Mix(Option<[u8; 2]>),
    Seek(f64),
    SeekAbsolute(f64),
    Volume(u8),
    Close,
}

#[derive(Debug, Clone)]
pub enum Event {
    Frame(image::Handle),
    Position(f64),
    Duration(f64),
    End,
    Error(String),
}

pub struct Player {
    commands: mpsc::Sender<Control>,
    wake: mpsc::SyncSender<()>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Player {
    pub fn open(
        path: PathBuf,
        start: f64,
        volume: u8,
    ) -> Result<(Self, events::Receiver<Event>), String> {
        let (commands, rx) = mpsc::channel();
        let (wake, ready) = mpsc::sync_channel(1);
        let callback_wake = wake.clone();
        let (mut output, stream) = events::channel(2);
        let worker = thread::Builder::new()
            .name("mangoclips-playback".into())
            .spawn(move || {
                if let Err(error) = play(path, start, volume, rx, ready, callback_wake, &mut output)
                {
                    let _ = output.try_send(Event::Error(error));
                }
                // The decoder has released its reference frames and worker arenas.
                crate::release_unused_pages();
            })
            .map_err(|e| e.to_string())?;
        Ok((
            Self {
                commands,
                wake,
                worker: Some(worker),
            },
            stream,
        ))
    }
    pub fn control(&self, control: Control) {
        let _ = self.commands.send(control);
        let _ = self.wake.try_send(());
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.control(Control::Close);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct Context<'a> {
    api: &'a Mpv,
    core: *mut c_void,
    render: *mut c_void,
}
impl Drop for Context<'_> {
    fn drop(&mut self) {
        unsafe {
            if !self.render.is_null() {
                (self.api.mpv_render_context_set_update_callback)(
                    self.render,
                    None,
                    ptr::null_mut(),
                );
                (self.api.mpv_render_context_free)(self.render);
            }
            (self.api.mpv_set_wakeup_callback)(self.core, None, ptr::null_mut());
            (self.api.mpv_terminate_destroy)(self.core);
        }
    }
}
fn command(api: &Mpv, core: *mut c_void, args: &[&std::ffi::CStr]) -> Result<(), String> {
    let pointers: Vec<_> = args
        .iter()
        .map(|arg| arg.as_ptr())
        .chain(std::iter::once(ptr::null()))
        .collect();
    let result = unsafe { (api.mpv_command_async)(core, 0, pointers.as_ptr()) };
    if result < 0 {
        Err(format!("Playback command failed ({result})"))
    } else {
        Ok(())
    }
}

fn play(
    path: PathBuf,
    start: f64,
    volume: u8,
    rx: mpsc::Receiver<Control>,
    ready: mpsc::Receiver<()>,
    wake: mpsc::SyncSender<()>,
    output: &mut events::Sender<Event>,
) -> Result<(), String> {
    let api = Mpv::load()?;
    let wake = Box::new(wake);
    let core = unsafe { (api.mpv_create)() };
    if core.is_null() {
        return Err("Cannot initialize video player.".into());
    }
    let mut context = Context {
        api: &api,
        core,
        render: ptr::null_mut(),
    };
    for (name, value) in [
        (c"config", c"no"),
        (c"vo", c"libmpv"),
        (c"terminal", c"no"),
        (c"osc", c"no"),
        (c"hwdec", c"no"),
        // Local clips need neither a network read-ahead queue nor a decoder
        // per logical CPU. Keep seek support and the native output resolution.
        (c"vd-lavc-threads", c"2"),
        (c"demuxer-readahead-secs", c"0.35"),
        (c"demuxer-max-bytes", c"8MiB"),
        (c"demuxer-max-back-bytes", c"1MiB"),
        (c"cache", c"no"),
        (c"keep-open", c"no"),
    ] {
        if unsafe { (api.mpv_set_option_string)(core, name.as_ptr(), value.as_ptr()) } < 0 {
            return Err("Cannot configure video player.".into());
        }
    }
    #[cfg(test)]
    unsafe {
        (api.mpv_set_option_string)(core, c"ao".as_ptr(), c"null".as_ptr());
    }
    let start = CString::new(start.max(0.0).to_string()).map_err(|e| e.to_string())?;
    let volume = CString::new(volume.to_string()).map_err(|e| e.to_string())?;
    for (name, value) in [(c"start", start.as_c_str()), (c"volume", volume.as_c_str())] {
        if unsafe { (api.mpv_set_option_string)(core, name.as_ptr(), value.as_ptr()) } < 0 {
            return Err("Cannot set playback preferences.".into());
        }
    }
    if unsafe { (api.mpv_initialize)(core) } < 0 {
        return Err("Cannot initialize mpv.".into());
    }
    unsafe {
        (api.mpv_observe_property)(core, 1, c"time-pos".as_ptr(), 5);
        (api.mpv_observe_property)(core, 2, c"duration".as_ptr(), 5);
    }
    let mut params = [
        Param {
            kind: 1,
            data: c"sw".as_ptr().cast_mut().cast(),
        },
        Param {
            kind: 0,
            data: ptr::null_mut(),
        },
    ];
    if unsafe { (api.mpv_render_context_create)(&mut context.render, core, params.as_mut_ptr()) }
        < 0
    {
        return Err("Cannot create embedded video surface.".into());
    }
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|_| "Invalid clip path")?;
    command(&api, core, &[c"loadfile", &path, c"replace"])?;
    unsafe extern "C" fn notify(data: *mut c_void) {
        // mpv can call this on any of its internal threads. A bounded nonblocking
        // channel coalesces notifications and never calls back into mpv.
        let wake = unsafe { &*data.cast::<mpsc::SyncSender<()>>() };
        let _ = wake.try_send(());
    }
    let wake_ptr = (&*wake as *const mpsc::SyncSender<()>).cast_mut().cast();
    unsafe {
        (api.mpv_set_wakeup_callback)(core, Some(notify), wake_ptr);
        (api.mpv_render_context_set_update_callback)(context.render, Some(notify), wake_ptr);
    }
    let _ = wake.try_send(());

    let (recycle, available) = mpsc::sync_channel(2);
    let mut last_frame = std::time::Instant::now() - Duration::from_secs(1);
    let mut force_frame = true;
    let mut portrait = false;
    while ready.recv().is_ok() {
        loop {
            match rx.try_recv() {
                Ok(Control::Close) | Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                Ok(Control::TogglePause) => {
                    command(&api, core, &[c"cycle", c"pause"])?;
                }
                Ok(Control::Seek(seconds)) => {
                    force_frame = true;
                    let value = CString::new(seconds.to_string()).map_err(|e| e.to_string())?;
                    command(&api, core, &[c"seek", &value, c"relative"])?;
                }
                Ok(Control::SeekAbsolute(seconds)) => {
                    force_frame = true;
                    let value =
                        CString::new(seconds.max(0.0).to_string()).map_err(|e| e.to_string())?;
                    command(&api, core, &[c"seek", &value, c"absolute+exact"])?;
                }
                Ok(Control::Portrait(enabled)) => {
                    portrait = enabled;
                    force_frame = true;
                    command(
                        &api,
                        core,
                        &[c"set", c"panscan", if enabled { c"1" } else { c"0" }],
                    )?;
                }
                Ok(Control::Mix(levels)) => {
                    let graph=levels.map(|[a,b]| format!("[aid1]volume={:.2}[game];[aid2]volume={:.2}[mic];[game][mic]amix=inputs=2:duration=longest:normalize=0,alimiter=limit=0.97:level=0:latency=1[ao]",f64::from(a)/100.,f64::from(b)/100.)).unwrap_or_default();
                    let value = CString::new(graph).map_err(|e| e.to_string())?;
                    command(&api, core, &[c"set", c"lavfi-complex", &value])?;
                    if levels.is_none() {
                        command(&api, core, &[c"set", c"aid", c"auto"])?;
                    }
                }
                Ok(Control::Volume(volume)) => {
                    let value = CString::new(volume.to_string()).map_err(|e| e.to_string())?;
                    command(&api, core, &[c"set", c"volume", &value])?;
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        loop {
            let event = unsafe { &*(api.mpv_wait_event)(core, 0.0) };
            if event.id == 0 {
                break;
            }
            if event.id == 7 {
                return Ok(());
            }
            if event.id == 22 && !event.data.is_null() {
                let property = unsafe { &*event.data.cast::<EventProperty>() };
                if property.format == 5 && !property.data.is_null() {
                    let value = unsafe { *property.data.cast::<f64>() };
                    if value.is_finite() {
                        let update = match event.reply {
                            1 => Some(Event::Position(value)),
                            2 => Some(Event::Duration(value)),
                            _ => None,
                        };
                        if let Some(update) = update {
                            let _ = output.try_send(update);
                        }
                    }
                }
            }
            if event.error < 0 {
                return Err(format!("Video player error ({})", event.error));
            }
        }
        if unsafe { (api.mpv_render_context_update)(context.render) } & 1 != 0 {
            if !force_frame && last_frame.elapsed() < Duration::from_millis(30) {
                let mut skip = 1 as c_int;
                let mut wait = 0 as c_int;
                let mut params = [
                    Param {
                        kind: 13,
                        data: (&mut skip as *mut c_int).cast(),
                    },
                    Param {
                        kind: 12,
                        data: (&mut wait as *mut c_int).cast(),
                    },
                    Param {
                        kind: 0,
                        data: ptr::null_mut(),
                    },
                ];
                if unsafe { (api.mpv_render_context_render)(context.render, params.as_mut_ptr()) }
                    < 0
                {
                    return Err("Cannot skip video frame.".into());
                }
                continue;
            }
            force_frame = false;
            last_frame = std::time::Instant::now();
            // Pass the same aligned allocation to libmpv and Iced. The range
            // excludes alignment slack; each row stride is a multiple of 64.
            let (width, height) = if portrait { (288, 512) } else { (W, H) };
            let length = (width * height * 4) as usize;
            let mut bytes = available
                .try_recv()
                .unwrap_or_else(|_| vec![0u8; length + 63]);
            if bytes.len() < length + 63 {
                bytes.resize(length + 63, 0);
            }
            let offset = bytes.as_ptr().align_offset(64);
            let buffer = &mut bytes[offset..offset + length];
            let mut size = [width as c_int, height as c_int];
            let mut stride = (width * 4) as usize;
            let mut wait = 0 as c_int;
            let mut params = [
                Param {
                    kind: 17,
                    data: size.as_mut_ptr().cast(),
                },
                Param {
                    kind: 18,
                    data: c"rgb0".as_ptr().cast_mut().cast(),
                },
                Param {
                    kind: 19,
                    data: (&mut stride as *mut usize).cast(),
                },
                Param {
                    kind: 20,
                    data: buffer.as_mut_ptr().cast(),
                },
                Param {
                    kind: 12,
                    data: (&mut wait as *mut c_int).cast(),
                },
                Param {
                    kind: 0,
                    data: ptr::null_mut(),
                },
            ];
            if unsafe { (api.mpv_render_context_render)(context.render, params.as_mut_ptr()) } < 0 {
                return Err("Cannot render video frame.".into());
            }
            for pixel in buffer.as_chunks_mut::<4>().0 {
                pixel[3] = 255;
            }
            let bytes = bytes::Bytes::from_owner(FrameBuffer {
                pixels: bytes,
                recycle: recycle.clone(),
            })
            .slice(offset..offset + length);
            let _ = output.try_send(Event::Frame(image::Handle::from_rgba(width, height, bytes)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::{StreamExt, executor::block_on};
    #[test]
    fn embedded_player_renders_a_real_video_frame() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("sample.mp4");
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x180:rate=60",
                "-f",
                "lavfi",
                "-i",
                "anullsrc",
                "-f",
                "lavfi",
                "-i",
                "anullsrc",
                "-map",
                "0:v",
                "-map",
                "1:a",
                "-map",
                "2:a",
                "-t",
                "3",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&path)
            .status()
            .expect("ffmpeg");
        assert!(status.success());
        let (player, mut events) = Player::open(path, 0.0, 100).expect("player");
        let event = block_on(async {
            while let Some(event) = events.next().await {
                if matches!(event, Event::Frame(_) | Event::Error(_) | Event::End) {
                    return event;
                }
            }
            Event::Error("Player closed".into())
        });
        assert!(matches!(event, Event::Frame(_)), "{event:?}");
        player.control(Control::Mix(Some([100, 50])));
        player.control(Control::Portrait(true));
        let vertical = block_on(async {
            while let Some(event) = events.next().await {
                if let Event::Frame(image::Handle::Rgba {
                    width: 288,
                    height: 512,
                    pixels,
                    ..
                }) = event
                    && pixels[..288 * 60 * 4]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[0] > 80 || p[1] > 80 || p[2] > 80)
                {
                    return true;
                }
            }
            false
        });
        assert!(
            vertical,
            "Portrait must fill the preview without letterboxing."
        );
        player.control(Control::Mix(None));
        player.control(Control::Portrait(false));
        player.control(Control::SeekAbsolute(1.5));
        let reached = block_on(async {
            while let Some(event) = events.next().await {
                match event {
                    Event::Position(position) if (1.3..=2.2).contains(&position) => return true,
                    Event::Error(_) | Event::End => return false,
                    _ => {}
                }
            }
            false
        });
        assert!(reached, "player did not report the new timeline position");
    }
}

#[test]
#[ignore = "manual benchmark, set CLIPFORGE_BENCH_VIDEO to a local test fixture"]
fn playback_resources() {
    use iced::futures::{StreamExt, executor::block_on};
    fn memory(key: &str) -> u64 {
        std::fs::read_to_string("/proc/self/status")
            .unwrap()
            .lines()
            .find(|line| line.starts_with(key))
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap()
    }
    let file = std::env::var_os("CLIPFORGE_BENCH_VIDEO").unwrap();
    let (player, mut events) = Player::open(file.into(), 0., 0).unwrap();
    let mut frames = 0;
    let mut current = None;
    while let Some(event) = block_on(events.next()) {
        match event {
            Event::Frame(frame) => {
                frames += 1;
                current = Some(frame);
            }
            Event::End => break,
            Event::Error(e) => panic!("{e}"),
            _ => {}
        }
    }
    drop((current, events, player));
    assert!(frames > 0);
    println!(
        "frames={frames} peak_kib={} after_kib={}",
        memory("VmHWM:"),
        memory("VmRSS:")
    );
}
