//! Layout: Stack, Separator.

use gpui::{div, AnyElement, IntoElement, ParentElement, Styled};

use crate::components::{flex_container, BORDER};
use crate::props::Props;
use crate::registry::{Registry, RenderCx};
use openui_lang::Element;

pub fn register(registry: &mut Registry) {
    registry.register("Stack", stack);
    registry.register("Separator", separator);
}

fn stack(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let mut container = flex_container(&props);
    for child in rcx.children(el, "children") {
        container = container.child(child);
    }
    container.into_any_element()
}

fn separator(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    if props.text("orientation").as_deref() == Some("vertical") {
        div()
            .w(gpui::px(1.0))
            .h_full()
            .min_h(gpui::px(16.0))
            .bg(gpui::rgb(BORDER))
            .into_any_element()
    } else {
        div()
            .h(gpui::px(1.0))
            .w_full()
            .bg(gpui::rgb(BORDER))
            .into_any_element()
    }
}
