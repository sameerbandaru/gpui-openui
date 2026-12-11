//! Layout (stateful set): Tabs, Accordion, Steps, Carousel, Modal.
//!
//! Custom div-based widgets. Interactive state lives in per-component
//! keyed entities (`RenderCx::use_state`, keyed by the element path), so
//! selections survive re-parses while the element keeps rendering; the
//! Modal's open flag instead lives in the runtime as a `$binding`, which
//! the close button writes back through the view.

use gpui::{
    AnyElement, ClickEvent, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div,
};
use openui_lang::{Element, Value};

use crate::components::{BORDER, CARD_BG, CARD_BG_SUNK, TEXT_MAIN, TEXT_MUTED};
use crate::props::Props;
use crate::registry::{Registry, RenderCx};

const ACCENT: u32 = 0x2f6fed;

pub fn register(registry: &mut Registry) {
    registry.register("Tabs", tabs);
    registry.register("TabItem", tab_item);
    registry.register("Accordion", accordion);
    registry.register("AccordionItem", accordion_item);
    registry.register("Steps", steps);
    registry.register("StepsItem", steps_item);
    registry.register("Carousel", carousel);
    registry.register("Modal", modal);
}

fn no_items() -> AnyElement {
    div()
        .text_sm()
        .text_color(gpui::rgb(TEXT_MUTED))
        .child("No items")
        .into_any_element()
}

/// Stable identity of a Tabs/Accordion item: its `value`, else its index.
fn item_value(el: &Element, idx: usize) -> String {
    Props::of(el)
        .text("value")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| idx.to_string())
}

/// Header label of a Tabs/Accordion item: its `trigger`, else its value.
fn item_trigger(el: &Element, value: &str, idx: usize) -> String {
    Props::of(el)
        .text("trigger")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if value.is_empty() {
                format!("Item {}", idx + 1)
            } else {
                value.to_string()
            }
        })
}

/// Render an item's body: the `content` prop (list or single element),
/// falling back to `children`. Caller supplies the key segment.
fn content_children(rcx: &mut RenderCx, item: &Element) -> Vec<AnyElement> {
    let props = Props::of(item);
    if props.list("content").is_some() {
        return rcx.children(item, "content");
    }
    if let Some(single) = props.element("content") {
        return vec![rcx.render(&single, "content")];
    }
    if props.list("children").is_some() {
        return rcx.children(item, "children");
    }
    if let Some(single) = props.element("children") {
        return vec![rcx.render(&single, "children")];
    }
    Vec::new()
}

// --- Tabs -----------------------------------------------------------------

fn tabs(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let items = Props::of(el).elements("items");
    let first_value = items
        .first()
        .map(|it| item_value(it, 0))
        .unwrap_or_default();
    let selection = rcx.use_state::<String>(|_, _| first_value.clone());
    if items.is_empty() {
        return no_items();
    }
    let selected = selection.read_with(rcx.cx, |state, _app| state.clone());
    let selected_idx = items
        .iter()
        .enumerate()
        .find(|(i, it)| item_value(it, *i) == selected)
        .map(|(i, _)| i)
        .unwrap_or(0);

    let mut header = div()
        .flex()
        .flex_row()
        .gap_1()
        .border_b_1()
        .border_color(gpui::rgb(BORDER));
    for (i, item) in items.iter().enumerate() {
        let value = item_value(item, i);
        let label = item_trigger(item, &value, i);
        let is_active = i == selected_idx;
        let entity = selection.clone();
        let click_value = value.clone();
        let mut trigger = div()
            .id(format!("{}.tab.{}", rcx.key(), value))
            .flex()
            .items_center()
            .justify_center()
            .px_3()
            .py_2()
            .cursor_pointer()
            .text_sm()
            .text_color(gpui::rgb(if is_active { TEXT_MAIN } else { TEXT_MUTED }))
            .child(label);
        trigger = if is_active {
            trigger
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .border_b_2()
                .border_color(gpui::rgb(ACCENT))
        } else {
            trigger
                .border_b_2()
                .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0))
        };
        trigger = trigger.on_click(
            move |_event: &ClickEvent, _window: &mut Window, app: &mut gpui::App| {
                entity.update(app, |state, cx| {
                    *state = click_value.clone();
                    cx.notify();
                });
            },
        );
        header = header.child(trigger);
    }

    let selected_el = items[selected_idx].clone();
    let segment = format!("items.{selected_idx}");
    let content = rcx.with_segment(&segment, |rcx| content_children(rcx, &selected_el));
    let mut body = div().flex().flex_col().gap_2().py_2();
    for child in content {
        body = body.child(child);
    }

    div()
        .flex()
        .flex_col()
        .w_full()
        .child(header)
        .child(body)
        .into_any_element()
}

// --- Accordion ------------------------------------------------------------

fn accordion(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let items = Props::of(el).elements("items");
    let initial: Vec<String> = items
        .first()
        .map(|it| vec![item_value(it, 0)])
        .unwrap_or_default();
    let open_state = rcx.use_state::<Vec<String>>(|_, _| initial.clone());
    if items.is_empty() {
        return no_items();
    }
    let open_set = open_state.read_with(rcx.cx, |state, _app| state.clone());

    let mut col = div()
        .flex()
        .flex_col()
        .w_full()
        .rounded_lg()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG))
        .overflow_hidden();
    for (i, item) in items.iter().enumerate() {
        let value = item_value(item, i);
        let label = item_trigger(item, &value, i);
        let is_open = open_set.contains(&value);
        let entity = open_state.clone();
        let click_value = value.clone();
        let header = div()
            .id(format!("{}.acc.{}", rcx.key(), value))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .px_3()
            .py_2()
            .cursor_pointer()
            .child(
                div()
                    .flex_1()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(TEXT_MAIN))
                    .child(label),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(gpui::rgb(TEXT_MUTED))
                    .child(if is_open { "-" } else { "+" }),
            )
            .on_click(
                move |_event: &ClickEvent, _window: &mut Window, app: &mut gpui::App| {
                    entity.update(app, |open, cx| {
                        if let Some(pos) = open.iter().position(|v| v == &click_value) {
                            open.remove(pos);
                        } else {
                            open.push(click_value.clone());
                        }
                        cx.notify();
                    });
                },
            );
        let mut item_col = div()
            .flex()
            .flex_col()
            .w_full()
            .border_b_1()
            .border_color(gpui::rgb(BORDER))
            .child(header);
        if is_open {
            let segment = format!("items.{i}");
            let content = rcx.with_segment(&segment, |rcx| content_children(rcx, item));
            let mut body = div().flex().flex_col().gap_2().px_3().py_2();
            for child in content {
                body = body.child(child);
            }
            item_col = item_col.child(body);
        }
        col = col.child(item_col);
    }
    col.into_any_element()
}

// --- Standalone item fallbacks ---------------------------------------------

/// TabItem/AccordionItem outside their parent: label, then its content
/// (expanded; there is no parent selection state to consult).
fn labelled_content(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let label = props
        .text("trigger")
        .filter(|s| !s.is_empty())
        .or_else(|| props.text("value").filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "Item".to_string());
    let mut col = div().flex().flex_col().gap_2();
    col = col.child(
        div()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(TEXT_MAIN))
            .child(label),
    );
    for child in content_children(rcx, el) {
        col = col.child(child);
    }
    col.into_any_element()
}

fn tab_item(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    labelled_content(el, rcx)
}

fn accordion_item(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    labelled_content(el, rcx)
}

// --- Steps ------------------------------------------------------------------

fn step_row(label: String, title: String, details: Option<String>) -> Div {
    let circle = div()
        .flex_shrink_0()
        .w(gpui::px(24.0))
        .h(gpui::px(24.0))
        .rounded_full()
        .bg(gpui::rgb(ACCENT))
        .flex()
        .items_center()
        .justify_center()
        .text_sm()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(gpui::rgb(0xffffff))
        .child(label);
    let mut texts = div().flex().flex_col().flex_1().gap_1();
    texts = texts.child(
        div()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(TEXT_MAIN))
            .child(title),
    );
    if let Some(details) = details.filter(|s| !s.is_empty()) {
        texts = texts.child(
            div()
                .text_sm()
                .text_color(gpui::rgb(TEXT_MUTED))
                .child(details),
        );
    }
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap_3()
        .w_full()
        .child(circle)
        .child(texts)
}

/// (title, details) of one Steps entry: a StepsItem element, a map, or a
/// bare string. Never panics on a half-arrived item.
fn step_texts(raw: &Value, idx: usize) -> (String, Option<String>) {
    let fallback_title = format!("Step {}", idx + 1);
    match raw {
        Value::Element(el) => {
            let props = Props::of(el);
            let title = props
                .text("title")
                .filter(|s| !s.is_empty())
                .unwrap_or(fallback_title);
            let details = props
                .text("details")
                .or_else(|| props.text("description"))
                .filter(|s| !s.is_empty());
            (title, details)
        }
        Value::Map(map) => {
            let get = |k: &str| map.get(k).and_then(Props::value_text);
            let title = get("title")
                .filter(|s| !s.is_empty())
                .unwrap_or(fallback_title);
            let details = get("details")
                .or_else(|| get("description"))
                .filter(|s| !s.is_empty());
            (title, details)
        }
        Value::Str(s) => (s.clone(), None),
        _ => (fallback_title, None),
    }
}

fn steps(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let raw_items = Props::of(el).list("items").cloned().unwrap_or_default();
    if raw_items.is_empty() {
        return no_items();
    }
    let mut col = div().flex().flex_col().gap_3().w_full();
    for (i, raw) in raw_items.iter().enumerate() {
        let (title, details) = step_texts(raw, i);
        col = col.child(step_row(format!("{}", i + 1), title, details));
    }
    col.into_any_element()
}

fn steps_item(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let label = props
        .text("index")
        .filter(|s| !s.is_empty())
        .or_else(|| props.text("number").filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "•".to_string());
    let title = props
        .text("title")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Step".to_string());
    let details = props
        .text("details")
        .or_else(|| props.text("description"))
        .filter(|s| !s.is_empty());
    step_row(label, title, details).into_any_element()
}

// --- Carousel ---------------------------------------------------------------

/// Slides of a Carousel: `children` is a list of lists (one inner list per
/// slide). A bare element/scalar child becomes a one-element slide, so a
/// flat children list still paginates instead of vanishing mid-stream.
fn carousel_slides(el: &Element) -> Vec<Vec<Value>> {
    let props = Props::of(el);
    let mut slides = Vec::new();
    if let Some(items) = props.list("children") {
        for item in items {
            match item {
                Value::List(inner) => slides.push(inner.clone()),
                other => slides.push(vec![other.clone()]),
            }
        }
    } else if let Some(single) = props.element("children") {
        slides.push(vec![Value::Element(Box::new(single))]);
    }
    slides
}

fn carousel_button(
    id: String,
    label: &str,
    state: Entity<usize>,
    total: usize,
    is_next: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px_3()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG_SUNK))
        .text_sm()
        .text_color(gpui::rgb(TEXT_MAIN))
        .child(label.to_string())
        .on_click(
            move |_event: &ClickEvent, _window: &mut Window, app: &mut gpui::App| {
                if total == 0 {
                    return;
                }
                state.update(app, |idx, cx| {
                    *idx = if is_next {
                        (*idx + 1) % total
                    } else {
                        (*idx + total - 1) % total
                    };
                    cx.notify();
                });
            },
        )
}

fn carousel(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let variant = props.text("variant").unwrap_or_default();
    let slides = carousel_slides(el);
    let index_state = rcx.use_state::<usize>(|_, _| 0);
    if slides.is_empty() {
        return no_items();
    }
    let total = slides.len();
    let raw_index = index_state.read_with(rcx.cx, |idx, _app| *idx);
    let current = raw_index % total;

    let slide_value = Value::List(slides[current].clone());
    let slide = rcx.value_to_element(&slide_value, &format!("slides.{current}"));
    let mut slide_box = div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .rounded_lg()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .p_3();
    slide_box = match variant.as_str() {
        "sunk" => slide_box.bg(gpui::rgb(CARD_BG_SUNK)),
        "clear" | "none" => slide_box,
        _ => slide_box.bg(gpui::rgb(CARD_BG)),
    };
    if let Some(slide) = slide {
        slide_box = slide_box.child(slide);
    }

    let controls = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .child(carousel_button(
            format!("{}.prev", rcx.key()),
            "Prev",
            index_state.clone(),
            total,
            false,
        ))
        .child(
            div()
                .text_sm()
                .text_color(gpui::rgb(TEXT_MUTED))
                .child(format!("{} / {}", current + 1, total)),
        )
        .child(carousel_button(
            format!("{}.next", rcx.key()),
            "Next",
            index_state.clone(),
            total,
            true,
        ));

    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .child(slide_box)
        .child(controls)
        .into_any_element()
}

// --- Modal ------------------------------------------------------------------

fn modal(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    // Open state: the bound runtime value when `open` is a $binding, else a
    // plain bool prop, else closed.
    let is_open = match rcx.bound_value(el, "open") {
        Some(Value::Bool(b)) => b,
        _ => props.boolean("open").unwrap_or(false),
    };
    if !is_open {
        return div().into_any_element();
    }
    let title = props.text("title").unwrap_or_default();
    let width = match props.text("size").as_deref() {
        Some("sm" | "small") => 320.0,
        Some("lg" | "large") => 640.0,
        Some("xl") => 760.0,
        _ => 480.0,
    };
    let children = rcx.children(el, "children");

    let view_entity = rcx.entity();
    let bound_name = props.bound("open");
    let close = div()
        .id(format!("{}.close", rcx.key()))
        .flex_shrink_0()
        .w(gpui::px(24.0))
        .h(gpui::px(24.0))
        .rounded_md()
        .bg(gpui::rgb(CARD_BG_SUNK))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(gpui::rgb(TEXT_MUTED))
        .on_click(
            move |_event: &ClickEvent, _window: &mut Window, app: &mut gpui::App| {
                if let Some(name) = &bound_name {
                    let name = name.clone();
                    view_entity.update(app, |view, cx| {
                        view.write(&name, Value::Bool(false), cx);
                    });
                }
                // Unbound (plain bool prop): nothing to write back to.
            },
        )
        .child("×");
    let header = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .w_full()
        .child(
            div()
                .flex_1()
                .text_lg()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(TEXT_MAIN))
                .child(title),
        )
        .child(close);

    let mut panel = div()
        .flex()
        .flex_col()
        .gap_3()
        .w(gpui::px(width))
        .rounded_lg()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG))
        .p_4()
        .child(header);
    for child in children {
        panel = panel.child(child);
    }

    div()
        .absolute()
        .inset_0()
        .bg(gpui::hsla(0.0, 0.0, 0.0, 0.6))
        .flex()
        .items_center()
        .justify_center()
        .p_4()
        .child(panel)
        .into_any_element()
}
