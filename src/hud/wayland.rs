use super::{Content, Options, Result, card};
use std::os::{fd::AsFd, unix::fs::FileExt};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer, wl_compositor, wl_output, wl_region, wl_registry, wl_shm, wl_shm_pool,
        wl_surface,
    },
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self as layer, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

#[derive(Default)]
struct State {
    configured: bool,
    closed: bool,
    output: Option<wl_output::WlOutput>,
    busy: [bool; 2],
}
delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: ignore wl_region::WlRegion);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore ZwlrLayerShellV1);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_output::WlOutput, String> for State {
    fn event(
        state: &mut Self,
        output: &wl_output::WlOutput,
        event: wl_output::Event,
        desired: &String,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event
            && name == *desired
        {
            state.output = Some(output.clone());
        }
    }
}
impl Dispatch<wl_buffer::WlBuffer, usize> for State {
    fn event(
        state: &mut Self,
        _: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            state.busy[*index] = false
        }
    }
}
impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        surface: &ZwlrLayerSurfaceV1,
        event: layer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            layer::Event::Configure { serial, .. } => {
                surface.ack_configure(serial);
                state.configured = true;
            }
            layer::Event::Closed => state.closed = true,
            _ => {}
        }
    }
}

pub(super) fn show(opts: &Options, data: &Content) -> Result<()> {
    let conn = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let q = queue.handle();
    let shell: ZwlrLayerShellV1 = globals.bind(&q, 1..=4, ())?;
    let compositor: wl_compositor::WlCompositor = globals.bind(&q, 1..=4, ())?;
    let shm: wl_shm::WlShm = globals.bind(&q, 1..=1, ())?;
    let mut state = State::default();
    // Output names became available in wl_output v4. For portals and older
    // desktops leave the choice to the compositor.
    if !data.display.is_empty() && data.display != "portal" {
        for global in globals.contents().clone_list() {
            if global.interface == "wl_output" && global.version >= 4 {
                globals.registry().bind::<wl_output::WlOutput, _, _>(
                    global.name,
                    4,
                    &q,
                    data.display.clone(),
                );
            }
        }
        queue.roundtrip(&mut state)?;
    }
    let surface = compositor.create_surface(&q, ());
    let empty = compositor.create_region(&q, ());
    surface.set_input_region(Some(&empty));
    empty.destroy();
    let panel = shell.get_layer_surface(
        &surface,
        state.output.as_ref(),
        Layer::Overlay,
        "mangoclips".into(),
        &q,
        (),
    );
    let anchor = if opts.position.top() {
        Anchor::Top
    } else {
        Anchor::Bottom
    };
    panel.set_anchor(
        anchor
            | if opts.position.left() {
                Anchor::Left
            } else {
                Anchor::Right
            },
    );
    panel.set_keyboard_interactivity(KeyboardInteractivity::None);
    panel.set_exclusive_zone(-1);
    let canvas_width = opts.width + 64;
    let height = opts.width / 4;
    panel.set_size(canvas_width as u32, height as u32);
    panel.set_margin(super::MARGIN, 0, super::MARGIN, 0);
    surface.commit();
    // A configure may be delayed until the compositor's next repaint.
    for _ in 0..30 {
        queue.roundtrip(&mut state)?;
        if state.configured || state.closed {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(12));
    }
    if !state.configured || state.closed {
        return Err("Layer surface refused".into());
    }
    let mut bytes = card::native(data, opts.width);
    let mut stamp = card::Stamp::new(&bytes, opts.width);
    let mut canvas = vec![0u8; canvas_width * height * 4];
    let len = canvas.len();
    let file = tempfile::tempfile_in("/dev/shm").or_else(|_| tempfile::tempfile())?;
    file.set_len((2 * len) as u64)?;
    let pool = shm.create_pool(file.as_fd(), (2 * len) as i32, &q, ());
    let buffers = [0, 1].map(|i| {
        pool.create_buffer(
            (i * len) as i32,
            canvas_width as i32,
            height as i32,
            (canvas_width * 4) as i32,
            wl_shm::Format::Argb8888,
            &q,
            i,
        )
    });
    pool.destroy();
    let mut positions = [None; 2];
    let mut last = None;
    opts.animate(|offset, remaining, t| {
        queue.roundtrip(&mut state)?;
        if state.closed {
            return Err("Layer closed".into());
        }
        // Never modify a buffer still in use by the compositor.
        let Some(i) = state.busy.iter().position(|v| !*v) else {
            return Ok(());
        };
        card::progress(&mut bytes, remaining, opts.width);
        stamp.update(&mut bytes, t);
        let frame = (offset, stamp.side);
        // A buffer may still hold an older slide position, even when the
        // visible card has already settled. Refresh it before reusing it.
        let rows = if positions[i] == Some(frame) && last == Some(frame) {
            height - 9..height - 6
        } else {
            0..height
        };
        card::compose(
            &mut canvas,
            &bytes,
            opts.width,
            offset,
            opts.position.left(),
            rows.clone(),
        );
        let stride = canvas_width * 4;
        let start = rows.start * stride;
        file.write_all_at(&canvas[start..rows.end * stride], (i * len + start) as u64)?;
        positions[i] = Some(frame);
        last = Some(frame);
        surface.attach(Some(&buffers[i]), 0, 0);
        state.busy[i] = true;
        surface.damage(0, rows.start as i32, canvas_width as i32, rows.len() as i32);
        surface.commit();
        conn.flush()?;
        Ok(())
    })?;
    panel.destroy();
    surface.destroy();
    conn.flush()?;
    Ok(())
}
