use iced::theme::Palette;
use iced::widget::{button, container, pick_list, text_input};
use iced::{Border, Color, Theme};

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

pub const BACKGROUND: Color = rgb(19, 19, 20);
pub const SIDEBAR: Color = rgb(25, 25, 26);
pub const CARD: Color = rgb(33, 33, 35);
pub const BORDER: Color = rgb(54, 53, 55);
pub const ACCENT: Color = rgb(244, 166, 76);
pub const HOVER: Color = rgb(255, 195, 110);
pub const TEXT: Color = rgb(249, 246, 239);
pub const MUTED: Color = rgb(170, 168, 166);
pub const SUCCESS: Color = rgb(143, 212, 162);
pub const WARNING: Color = rgb(251, 191, 119);
pub const DANGER: Color = rgb(251, 113, 133);
const SELECTED: Color = rgb(62, 46, 31);

pub fn mangoclips() -> Theme {
    Theme::custom(
        "MangoClips",
        Palette {
            background: BACKGROUND,
            text: TEXT,
            primary: ACCENT,
            success: SUCCESS,
            warning: WARNING,
            danger: DANGER,
        },
    )
}

fn border(color: Color, radius: f32, width: f32) -> Border {
    Border {
        color,
        radius: radius.into(),
        width,
    }
}

pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(CARD.into()),
        border: border(BORDER, 15.0, 1.0),
        ..container::Style::default()
    }
}

pub fn sidebar(_: &Theme) -> container::Style {
    container::Style {
        background: Some(SIDEBAR.into()),
        ..container::Style::default()
    }
}

pub fn hero(_: &Theme) -> container::Style {
    container::Style {
        background: Some(SELECTED.into()),
        border: border(rgb(99, 70, 42), 12.0, 1.0),
        ..container::Style::default()
    }
}

pub fn primary(_: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Active | button::Status::Pressed => (ACCENT, BACKGROUND),
        button::Status::Hovered => (HOVER, BACKGROUND),
        button::Status::Disabled => (BORDER, MUTED),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: border(Color::TRANSPARENT, 8.0, 0.0),
        ..button::Style::default()
    }
}

pub fn secondary(_: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Hovered => (BORDER, TEXT),
        button::Status::Disabled => (BACKGROUND, MUTED),
        _ => (CARD, TEXT),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: border(BORDER, 8.0, 1.0),
        ..button::Style::default()
    }
}

pub fn navigation(selected: bool, status: button::Status) -> button::Style {
    let background = if selected {
        SELECTED
    } else if status == button::Status::Hovered {
        CARD
    } else {
        SIDEBAR
    };
    button::Style {
        background: Some(background.into()),
        text_color: if selected || status == button::Status::Hovered {
            TEXT
        } else {
            MUTED
        },
        border: border(Color::TRANSPARENT, 8.0, 0.0),
        ..button::Style::default()
    }
}

pub fn input(_: &Theme, status: text_input::Status) -> text_input::Style {
    let outline = match status {
        text_input::Status::Focused { .. } => ACCENT,
        text_input::Status::Hovered => MUTED,
        _ => BORDER,
    };
    text_input::Style {
        background: if status == text_input::Status::Disabled {
            SIDEBAR.into()
        } else {
            BACKGROUND.into()
        },
        border: border(outline, 8.0, 1.0),
        icon: MUTED,
        placeholder: MUTED,
        value: TEXT,
        selection: SELECTED,
    }
}

pub fn select(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let mut style = pick_list::default(theme, status);
    style.background = BACKGROUND.into();
    style.text_color = TEXT;
    style.handle_color = MUTED;
    style.border.radius = 8.0.into();
    style
}

pub fn session(_: &Theme) -> container::Style {
    container::Style {
        background: Some(rgb(43, 36, 31).into()),
        border: border(rgb(82, 63, 45), 16.0, 1.0),
        ..Default::default()
    }
}

pub fn keycap(_: &Theme) -> container::Style {
    container::Style {
        background: Some(SIDEBAR.into()),
        border: border(rgb(76, 72, 68), 6.0, 1.0),
        ..Default::default()
    }
}

pub fn stop(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = primary(theme, status);
    if status != button::Status::Disabled {
        style.background = Some(
            if status == button::Status::Hovered {
                rgb(253, 164, 175)
            } else {
                DANGER
            }
            .into(),
        );
        style.text_color = BACKGROUND;
    }
    style
}

pub fn overlay(_: &Theme) -> container::Style {
    container::Style {
        background: Some(
            Color {
                a: 0.84,
                ..BACKGROUND
            }
            .into(),
        ),
        border: border(Color::TRANSPARENT, 7.0, 0.0),
        ..Default::default()
    }
}

pub fn thumbnail(_: &Theme, status: button::Status) -> button::Style {
    button::Style {
        background: Some(BACKGROUND.into()),
        border: border(
            if status == button::Status::Hovered {
                HOVER
            } else {
                BORDER
            },
            11.0,
            1.0,
        ),
        text_color: TEXT,
        ..Default::default()
    }
}

pub fn accent_mix(base: Color, amount: f32) -> Color {
    let blend = |start: f32, end: f32| start + (end - start) * amount;
    Color::from_rgb(
        blend(base.r, HOVER.r),
        blend(base.g, HOVER.g),
        blend(base.b, HOVER.b),
    )
}
