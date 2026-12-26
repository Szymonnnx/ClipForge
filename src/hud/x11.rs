use super::{Content, Options, Result, card};
use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        shape::{ConnectionExt as _, SK, SO},
        xproto::*,
    },
};

pub(super) fn show(opts: &Options, data: &Content) -> Result<()> {
    let (c, index) = x11rb::connect(None)?;
    let setup = c.setup();
    let screen = &setup.roots[index];
    let order = if cfg!(target_endian = "little") {
        ImageOrder::LSB_FIRST
    } else {
        ImageOrder::MSB_FIRST
    };
    if screen.root_depth != 24
        || setup.image_byte_order != order
        || !setup
            .pixmap_formats
            .iter()
            .any(|f| f.depth == 24 && f.bits_per_pixel == 32)
    {
        return Err("Unsupported X11 pixel format".into());
    }
    let root = screen.root;
    let monitors = c.randr_get_monitors(root, true)?.reply()?.monitors;
    let m = monitors
        .iter()
        .find(|m| {
            c.get_atom_name(m.name)
                .ok()
                .and_then(|r| r.reply().ok())
                .is_some_and(|r| r.name == data.display.as_bytes())
        })
        .or_else(|| monitors.iter().find(|m| m.primary))
        .or_else(|| monitors.first())
        .ok_or("No active monitor")?;
    let width = opts.width;
    let height = width / 4;
    let x = |offset: i32| {
        i32::from(m.x)
            + if opts.position.left() {
                super::MARGIN - offset
            } else {
                i32::from(m.width) - width as i32 - super::MARGIN + offset
            }
    };
    let y = i32::from(m.y)
        + if opts.position.top() {
            22
        } else {
            i32::from(m.height) - height as i32 - 22
        };
    let window = c.generate_id()?;
    let pixmap = c.generate_id()?;
    let gc = c.generate_id()?;
    let (w, h) = (width as u16, height as u16);
    c.create_pixmap(24, pixmap, root, w, h)?.check()?;
    c.create_gc(gc, pixmap, &CreateGCAux::new())?.check()?;
    // The full bitmap crosses the X socket once, even during animation.
    let mut bytes = card::native(data, width);
    let mut stamp = card::Stamp::new(&bytes, width);
    c.put_image(ImageFormat::Z_PIXMAP, pixmap, gc, w, h, 0, 0, 0, 24, &bytes)?
        .check()?;
    c.create_window(
        24,
        window,
        root,
        x(0) as i16,
        y as i16,
        w,
        h,
        0,
        WindowClass::INPUT_OUTPUT,
        screen.root_visual,
        &CreateWindowAux::new()
            .override_redirect(1)
            .background_pixmap(pixmap),
    )?
    .check()?;
    // Require click-through support before mapping. Never request focus.
    c.shape_rectangles(
        SO::SET,
        SK::INPUT,
        ClipOrdering::UNSORTED,
        window,
        0,
        0,
        &[],
    )?
    .check()?;
    let rects: Vec<_> = (0..h)
        .map(|row| {
            let dy = 14f32 - f32::from(row.min(h - row - 1).min(14));
            let inset = (14. - (196. - dy * dy).sqrt()).round() as u16;
            Rectangle {
                x: inset as i16,
                y: row as i16,
                width: w - 2 * inset,
                height: 1,
            }
        })
        .collect();
    let mut previous_offset = None;
    opts.animate(|offset, remaining, t| {
        if stamp.update(&mut bytes, t) {
            let (x, y, n) = (stamp.x as i16, stamp.y as i16, stamp.size as u16);
            c.put_image(
                ImageFormat::Z_PIXMAP,
                pixmap,
                gc,
                n,
                n,
                x,
                y,
                0,
                24,
                &stamp.pixels,
            )?;
            c.clear_area(false, window, x, y, n, n)?;
        }
        if previous_offset != Some(offset) {
            // Clip the moving window to the current monitor, even when
            // another display starts exactly at its edge.
            let start = (i32::from(m.x) - x(offset)).clamp(0, width as i32);
            let end = (i32::from(m.x) + i32::from(m.width) - x(offset)).clamp(0, width as i32);
            let mut clipped = rects.clone();
            for r in &mut clipped {
                let x0 = i32::from(r.x);
                let x1 = x0 + i32::from(r.width);
                r.x = x0.max(start) as i16;
                r.width = (end.min(x1) - i32::from(r.x)).max(0) as u16;
            }
            clipped.retain(|r| r.width > 0);
            let shape = || {
                c.shape_rectangles(
                    SO::SET,
                    SK::BOUNDING,
                    ClipOrdering::UNSORTED,
                    window,
                    0,
                    0,
                    &clipped,
                )
            };
            let leaving = previous_offset.is_some_and(|last| offset > last);
            if leaving {
                shape()?;
            }
            c.configure_window(window, &ConfigureWindowAux::new().x(x(offset)))?;
            if !leaving {
                shape()?;
            }
        }
        for (color, width) in [
            (0x48413c, w - 32),
            (0xffc36e, (remaining * f32::from(w - 32)).round() as u16),
        ] {
            c.change_gc(gc, &ChangeGCAux::new().foreground(color))?;
            c.poly_fill_rectangle(
                pixmap,
                gc,
                &[Rectangle {
                    x: 16,
                    y: h as i16 - 9,
                    width,
                    height: 3,
                }],
            )?;
        }
        if previous_offset.is_none() {
            c.map_window(window)?.check()?;
        }
        previous_offset = Some(offset);
        c.clear_area(false, window, 16, h as i16 - 9, w - 32, 3)?;
        c.flush()?;
        Ok(())
    })?;
    // The connection owns the window and both graphics resources.
    Ok(())
}
