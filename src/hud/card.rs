//! Lay out and rasterize text and the thumbnail once. Both display backends
//! use this same small bitmap for the whole notification lifetime.
use super::{Content, H, W};
use crate::theme;
use iced::{
    Alignment, Element, Fill, Font, Pixels, Rectangle, Size,
    advanced::{
        Layout, layout, mouse,
        renderer::{self, Headless},
        widget::Tree,
    },
    widget::{column, container, image, row, svg, text},
};

pub(super) fn render(data: &Content, width: usize) -> Vec<u8> {
    let picture: Element<'_, ()> = if let Some(frame) = &data.image {
        image(frame.clone())
            .width(112)
            .height(63)
            .border_radius(10)
            .into()
    } else {
        container(
            svg(svg::Handle::from_memory(
                include_bytes!("../../assets/icons/horizon.svg").as_slice(),
            ))
            .width(112),
        )
        .center_x(112)
        .center_y(63)
        .style(theme::hero)
        .into()
    };
    let name = if data.game.chars().count() > 23 {
        format!("{}…", data.game.chars().take(22).collect::<String>())
    } else {
        data.game.clone()
    };
    let logo = svg(svg::Handle::from_memory(
        include_bytes!("../../assets/icons/logo.svg").as_slice(),
    ))
    .width(17)
    .height(17);
    let body = row![
        picture,
        column![
            row![
                logo,
                text("MANGOCLIPS").size(11).color(theme::HOVER),
                iced::widget::Space::new().width(Fill),
                text(&data.duration)
                    .size(14)
                    .font(Font::MONOSPACE)
                    .color(theme::SUCCESS)
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            text(data.title).size(21).font(Font {
                weight: iced::font::Weight::Semibold,
                ..Font::DEFAULT
            }),
            text(name).size(14).color(theme::MUTED).height(18)
        ]
        .spacing(3)
        .width(Fill)
    ]
    .spacing(14)
    .align_y(Alignment::Center);
    let mut view: Element<'_, ()> = container(body)
        .padding([0, 16])
        .center(Fill)
        .style(theme::panel)
        .into();
    let mut renderer = iced::Renderer::new(Font::DEFAULT, Pixels(16.));
    let size = Size::new(W as f32, H as f32);
    let tree = &mut Tree::new(view.as_widget());
    let node = view
        .as_widget_mut()
        .layout(tree, &renderer, &layout::Limits::new(Size::ZERO, size));
    view.as_widget().draw(
        tree,
        &mut renderer,
        &theme::mangoclips(),
        &renderer::Style {
            text_color: theme::TEXT,
        },
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &Rectangle::with_size(size),
    );
    renderer.screenshot(
        Size::new(width as u32, (width / 4) as u32),
        width as f32 / W as f32,
        iced::Color::TRANSPARENT,
    )
}

pub(super) fn native(data: &Content, width: usize) -> Vec<u8> {
    let mut bytes = render(data, width);
    for p in bytes.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        if cfg!(target_endian = "big") {
            p.reverse();
        }
    }
    bytes
}

pub(super) fn progress(bytes: &mut [u8], remaining: f32, w: usize) {
    let width = w - 32;
    let h = w / 4;
    let end = (remaining * width as f32).round() as usize;
    for y in h - 9..h - 6 {
        let start = (y * w + 16) * 4;
        for (i, p) in bytes[start..start + width * 4]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let color = if i < end {
                0xffffc36eu32
            } else {
                0xff48413cu32
            };
            p.copy_from_slice(&color.to_ne_bytes());
        }
    }
}

// Keep the layer surface fixed. This leaves enough room for the spring
// overshoot while clipping every moving pixel to the selected display.
#[cfg(test)]
const CANVAS: usize = W + 64;

pub(super) fn compose(
    dst: &mut [u8],
    src: &[u8],
    w: usize,
    offset: i32,
    left: bool,
    rows: std::ops::Range<usize>,
) {
    let canvas = w + 64;
    let inset = super::MARGIN - offset;
    let x = if left {
        inset
    } else {
        (canvas - w) as i32 - inset
    };
    let from = (-x).clamp(0, w as i32) as usize;
    let to = x.clamp(0, canvas as i32) as usize;
    let len = (w - from).min(canvas - to) * 4;
    for y in rows {
        let line = &mut dst[y * canvas * 4..(y + 1) * canvas * 4];
        line.fill(0);
        let start = (y * w + from) * 4;
        line[to * 4..to * 4 + len].copy_from_slice(&src[start..start + len]);
    }
}

#[test]
fn clips_to_the_screen_in_both_directions() {
    let pixels = vec![255; W * H * 4];
    let mut canvas = vec![0; CANVAS * H * 4];
    for left in [false, true] {
        for t in [0., 0.04, 0.23, 1., 3.1, super::LIFE] {
            let (offset, _) = super::motion(t, super::LIFE, W);
            compose(&mut canvas, &pixels, W, offset, left, 0..H);
            let visible = (super::DISTANCE - offset).clamp(0, W as i32) as usize;
            assert_eq!(canvas.iter().filter(|&&b| b != 0).count(), visible * 4 * H);
        }
    }
}

#[test]
fn renders_overlay() {
    let demo = Content::demo();
    let mut bytes = native(&demo, W);
    assert_eq!(bytes.len(), W * H * 4);
    progress(&mut bytes, 0.7, W);
    if let Some(dir) = std::env::var_os("CLIPFORGE_TEST_RENDER_DIR") {
        use std::io::Write;
        let dir = std::path::PathBuf::from(dir);
        if let iced::widget::image::Handle::Rgba { pixels, .. } = crate::app::tests::demo_frame(1) {
            std::fs::write(dir.join("Circuit-256x144.rgba"), pixels).unwrap();
        }
        let mut sample = native(
            &Content {
                image: Some(crate::app::tests::demo_frame(0)),
                title: "Clip saved",
                ..demo
            },
            W,
        );
        let mut stamp = Stamp::new(&sample, W);
        progress(&mut sample, 0.7, W);
        std::fs::write(dir.join("Overlay-384x96.bgra"), &sample).unwrap();
        let mut clip = std::fs::File::create(dir.join("Motion-448x96.bgra")).unwrap();
        let mut canvas = vec![0; CANVAS * H * 4];
        for i in 0..=192 {
            let (offset, remaining) = super::motion(i as f32 / 60., super::LIFE, W);
            stamp.update(&mut sample, i as f32 / 60.);
            progress(&mut sample, remaining, W);
            compose(&mut canvas, &sample, W, offset, false, 0..H);
            clip.write_all(&canvas).unwrap();
        }
    }
}

// Only this small patch changes during the mango's entrance. Store the
// unmodified corner so the spring can shrink as well as grow.
pub(super) struct Stamp {
    pub x: usize,
    pub y: usize,
    pub size: usize,
    pub side: usize,
    width: usize,
    base: Vec<u8>,
    pub pixels: Vec<u8>,
}

impl Stamp {
    pub fn new(bytes: &[u8], width: usize) -> Self {
        let scale = |v: usize| v * width / W;
        let (x, y, size) = (scale(97), scale(46), scale(38));
        let mut base = Vec::with_capacity(size * size * 4);
        for row in y..y + size {
            let start = (row * width + x) * 4;
            base.extend_from_slice(&bytes[start..start + size * 4]);
        }
        Self {
            x,
            y,
            size,
            side: 0,
            width,
            pixels: base.clone(),
            base,
        }
    }
    pub fn update(&mut self, bytes: &mut [u8], t: f32) -> bool {
        const ICON: &[u8; 64 * 64 * 4] = include_bytes!("../../assets/mangoclips-icon.rgba");
        let pop = crate::presentation::spring((t - 0.09) * 0.84);
        let side = ((pop * self.size as f32 * 0.88).round() as usize).min(self.size);
        if side == self.side {
            return false;
        }
        self.side = side;
        self.pixels.copy_from_slice(&self.base);
        let pad = (self.size - side) / 2;
        for row in 0..side {
            for col in 0..side {
                let src = ((row * 64 / side) * 64 + col * 64 / side) * 4;
                let dst = ((pad + row) * self.size + pad + col) * 4;
                let a = u32::from(ICON[src + 3]);
                if a == 0 {
                    continue;
                }
                let pixel = &mut self.pixels[dst..dst + 4];
                let bg = u32::from_ne_bytes([pixel[0], pixel[1], pixel[2], pixel[3]]).to_be_bytes();
                let blend = |i: usize| {
                    ((u32::from(ICON[src + i]) * a + u32::from(bg[i + 1]) * (255 - a)) / 255) as u8
                };
                pixel.copy_from_slice(
                    &u32::from_be_bytes([255, blend(0), blend(1), blend(2)]).to_ne_bytes(),
                );
            }
        }
        for (row, line) in self.pixels.chunks_exact(self.size * 4).enumerate() {
            let start = ((self.y + row) * self.width + self.x) * 4;
            bytes[start..start + line.len()].copy_from_slice(line);
        }
        true
    }
}

#[test]
fn all_card_sizes_settle_without_redrawing_the_stamp() {
    for size in crate::config::OverlaySize::ALL {
        let w = size.width();
        let mut bytes = native(&Content::demo(), w);
        assert_eq!(bytes.len(), w * w);
        let mut stamp = Stamp::new(&bytes, w);
        assert!(!stamp.update(&mut bytes, 0.));
        assert!(stamp.update(&mut bytes, 0.22));
        assert!(stamp.update(&mut bytes, 0.8));
        assert!(!stamp.update(&mut bytes, 1.));
        progress(&mut bytes, 0.5, w);
        let mut screen = vec![0; (w + 64) * w];
        compose(&mut screen, &bytes, w, 0, true, 0..w / 4);
    }
}
