//! Buttons: Button, Buttons, IconButton (native GPUI divs with click
//! handlers routed through the runtime).

use gpui::{div, AnyElement, InteractiveElement, IntoElement, ParentElement, Styled};

use crate::components::TEXT_MAIN;
use crate::props::Props;
use crate::registry::{Registry, RenderCx};
use openui_lang::Element;

pub fn register(registry: &mut Registry) {
    registry.register("Button", button);
    registry.register("Buttons", buttons);
    registry.register("IconButton", icon_button);
}

fn button(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let label = props.text("label").unwrap_or_else(|| "Button".to_string());
    let variant = props.text("variant").unwrap_or_else(|| "primary".to_string());
    let kind = props.text("type").unwrap_or_default();
    let size = props.text("size").unwrap_or_else(|| "medium".to_string());
    let plan = props.plan("action");

    let (bg, fg, border) = if kind == "destructive" {
        (0xb42335u32, 0xffffffu32, 0xb42335u32)
    } else {
        match variant.as_str() {
            "secondary" => (0x2a2f45, 0xe8ecf4, 0x4a5170),
            "tertiary" => (0x000000, 0xe8ecf4, 0x000000),
            _ => (0x2f6fed, 0xffffff, 0x2f6fed),
        }
    };
    let (px, py) = match size.as_str() {
        "extra-small" => (8.0, 2.0),
        "small" => (10.0, 4.0),
        "large" => (18.0, 10.0),
        _ => (14.0, 6.0),
    };
    let text_size = if size == "large" { "text_base" } else { "text_sm" };
    let mut d = div()
        .id(rcx.key())
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .px(gpui::px(px))
        .py(gpui::px(py))
        .cursor_pointer()
        .bg(gpui::rgba(bg))
        .border_1()
        .border_color(gpui::rgba(border))
        .text_color(gpui::rgb(fg))
        .child(label.clone());
    d = if text_size == "text_base" { d.text_base() } else { d.text_sm() };
    rcx.attach_click(d, &label, plan).into_any_element()
}

fn buttons(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let direction = props.text("direction").unwrap_or_else(|| "row".to_string());
    let mut row = div().flex().gap_2();
    row = if direction == "column" {
        row.flex_col()
    } else {
        row.flex_row()
    };
    for child in rcx.children(el, "buttons") {
        row = row.child(child);
    }
    row.into_any_element()
}

fn icon_button(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    // Icon name may arrive as a plain string prop or an Icon element's name prop.
    let mut icon_name = props.text("name").unwrap_or_default();
    if icon_name.is_empty() {
        if let Some(icon_el) = props.element("icon") {
            icon_name = Props::of(&icon_el).text("name").unwrap_or_default();
        }
    }
    let label = if icon_name.is_empty() {
        "•".to_string()
    } else {
        icon_name.clone()
    };
    let shape = props.text("shape").unwrap_or_default();
    let mut d = div()
        .id(rcx.key())
        .flex()
        .items_center()
        .justify_center()
        .w(gpui::px(32.0))
        .h(gpui::px(32.0))
        .cursor_pointer()
        .bg(gpui::rgb(0x2a2f45))
        .border_1()
        .border_color(gpui::rgb(0x4a5170))
        .text_sm()
        .text_color(gpui::rgb(TEXT_MAIN))
        .child(label.clone());
    d = if shape == "circle" { d.rounded_full() } else { d.rounded_md() };
    let plan = props.plan("action");
    rcx.attach_click(d, &icon_name, plan).into_any_element()
}
