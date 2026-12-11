//! Component groups, one module per group, registered into the standard
//! [`Registry`](crate::registry::Registry).

pub mod buttons;
pub mod cards;
pub mod charts;
pub mod charts2;
pub mod content;
pub mod data;
pub mod editable;
pub mod forms;
pub mod layout;
pub mod layout2;

use gpui::{div, Div, ParentElement, Styled};

use crate::props::Props;
use crate::registry::Registry;

pub fn register_standard(registry: &mut Registry) {
    layout::register(registry);
    content::register(registry);
    buttons::register(registry);
    data::register(registry);
    charts::register(registry);
    forms::register(registry);
    charts2::register(registry);
    layout2::register(registry);
    cards::register(registry);
    editable::register(registry);
}

/// The spacing scale every container uses ("none" 0 through "2xl" 24px).
pub fn gap_px(name: Option<&str>) -> f32 {
    match name {
        Some("xs") => 4.0,
        Some("s") => 8.0,
        Some("m") => 12.0,
        Some("l") => 16.0,
        Some("xl") => 20.0,
        Some("2xl") => 24.0,
        _ => 0.0,
    }
}

/// A flex container configured from the shared Stack/Card props
/// (direction, gap, align, justify, wrap).
pub fn flex_container(props: &Props) -> Div {
    let mut el = div().flex();
    match props.text("direction").as_deref() {
        Some("row") => el = el.flex_row(),
        _ => el = el.flex_col(),
    }
    el = el.gap(gpui::px(gap_px(props.text("gap").as_deref())));
    el = match props.text("align").as_deref() {
        Some("center") => el.items_center(),
        Some("end") => el.items_end(),
        Some("stretch") => el.items_stretch(),
        Some("baseline") => el.items_baseline(),
        _ => el.items_start(),
    };
    el = match props.text("justify").as_deref() {
        Some("center") => el.justify_center(),
        Some("end") => el.justify_end(),
        Some("between") => el.justify_between(),
        Some("around") => el.justify_around(),
        Some("evenly") => el.justify_evenly(),
        _ => el.justify_start(),
    };
    if props.boolean("wrap").unwrap_or(false) {
        el = el.flex_wrap();
    }
    el
}

pub const PALETTE: [u32; 6] = [0x4f8ff7, 0x3fb96f, 0xf5a623, 0xe05c8a, 0x9b7ff2, 0x33c2c2];
pub const TEXT_MAIN: u32 = 0xe8ecf4;
pub const TEXT_MUTED: u32 = 0x9aa3b8;
pub const CARD_BG: u32 = 0x232738;
pub const CARD_BG_SUNK: u32 = 0x191d2b;
pub const BORDER: u32 = 0x3a405c;

pub fn text_div(text: String) -> Div {
    div().text_color(gpui::rgb(TEXT_MAIN)).child(text)
}
