//! Data display: Table/Col, EntityList, ListBlock/ListItem, and the
//! Text/metric card primitives.

use gpui::{div, AnyElement, InteractiveElement, IntoElement, ParentElement, Styled};
use openui_lang::{Element, Value};

use crate::components::{BORDER, CARD_BG_SUNK};
use crate::props::Props;
use crate::registry::{Registry, RenderCx};

pub fn register(registry: &mut Registry) {
    registry.register("Table", table);
    registry.register("Col", col_fallback);
    registry.register("EntityList", entity_list);
    registry.register("ListBlock", list_block);
    registry.register("ListItem", list_item);
    registry.register("Text", metric_text);
    registry.register("BoldText", bold_text);
    registry.register("MetricIndicatorInline", metric_inline);
    registry.register("MetricIndicatorWithStrikethrough", metric_strikethrough);
}

fn table(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let columns = props.elements("columns");
    if columns.is_empty() {
        return div()
            .text_sm()
            .text_color(gpui::rgb(0x9aa3b8))
            .child("No columns")
            .into_any_element();
    }
    // Column data: each Col's `data` prop is the column's cell list
    // (already projected by the evaluator, e.g. rows.title).
    let mut col_data: Vec<Vec<Value>> = Vec::new();
    let mut labels: Vec<String> = Vec::new();
    for col in &columns {
        let cp = Props::of(col);
        labels.push(cp.text("label").unwrap_or_default());
        col_data.push(cp.list("data").cloned().unwrap_or_default());
    }
    let row_count = col_data.iter().map(|c| c.len()).max().unwrap_or(0);

    let mut grid = div().flex().flex_col().w_full().rounded_lg().border_1().border_color(gpui::rgb(BORDER)).overflow_hidden();
    // Header row
    let mut header = div().flex().flex_row().bg(gpui::rgb(CARD_BG_SUNK));
    for label in &labels {
        header = header.child(
            div()
                .flex_1()
                .px_2()
                .py_1()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(0xe8ecf4))
                .child(label.clone()),
        );
    }
    grid = grid.child(header);
    // Body rows
    for r in 0..row_count {
        let mut row = div().flex().flex_row().border_t_1().border_color(gpui::rgb(BORDER));
        for (ci, col) in col_data.iter().enumerate() {
            let seg = format!("columns.{ci}.data.{r}");
            let cell: AnyElement = match col.get(r) {
                Some(v @ Value::Element(_)) => rcx
                    .value_to_element(v, &seg)
                    .unwrap_or_else(|| div().into_any_element()),
                Some(v) => div()
                    .text_sm()
                    .child(Props::value_text(v).unwrap_or_default())
                    .into_any_element(),
                None => div().into_any_element(),
            };
            row = row.child(div().flex_1().px_2().py_1().child(cell));
        }
        grid = grid.child(row);
    }
    grid.into_any_element()
}

fn col_fallback(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    // Col is only meaningful inside Table; standalone it shows its label.
    let props = Props::of(el);
    div()
        .text_sm()
        .child(props.text("label").unwrap_or_else(|| "Column".to_string()))
        .into_any_element()
}

fn map_text(map: &openui_lang::Map, key: &str) -> Option<String> {
    match map.get(key) {
        Some(Value::Str(s)) => Some(s.clone()),
        Some(Value::Num(n)) => Some(crate::props::fmt_num(*n)),
        _ => None,
    }
}

fn entity_list(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let mut col = div().flex().flex_col().w_full();
    let render_row = |col: gpui::Div, row: &openui_lang::Map, strong: bool| -> gpui::Div {
        let left = map_text(row, "left").unwrap_or_default();
        let right = map_text(row, "right").unwrap_or_default();
        let mut l = div().flex_1().text_sm().child(left);
        if strong {
            l = l.font_weight(gpui::FontWeight::SEMIBOLD);
        }
        col.child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(gpui::rgb(BORDER))
                .child(l)
                .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).child(right)),
        )
    };
    if let Some(Value::Map(header)) = props.get("header") {
        col = render_row(col, header, true);
    }
    if let Some(rows) = props.list("rows") {
        for row in rows {
            if let Value::Map(map) = row {
                col = render_row(col, map, false);
            }
        }
    }
    if let Some(Value::Map(footer)) = props.get("footer") {
        col = render_row(col, footer, true);
    }
    col.into_any_element()
}

fn list_block(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let numbered = props.text("variant").as_deref() == Some("number");
    let mut col = div().flex().flex_col().gap_1();
    for (i, child) in rcx.children(el, "items").into_iter().enumerate() {
        if numbered {
            col = col.child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).child(format!("{}.", i + 1)))
                    .child(child),
            );
        } else {
            col = col.child(child);
        }
    }
    col.into_any_element()
}

fn list_item(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let mut row = div().flex().flex_row().items_center().gap_2().w_full();
    if let Some(Value::Map(img)) = props.get("image") {
        let alt = map_text(img, "alt").unwrap_or_default();
        row = row.child(
            div()
                .w(gpui::px(40.0))
                .h(gpui::px(40.0))
                .rounded_md()
                .bg(gpui::rgb(CARD_BG_SUNK))
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .child(if alt.is_empty() { "img".to_string() } else { alt }),
        );
    }
    let mut texts = div().flex().flex_col().flex_1();
    if let Some(title) = props.text("title") {
        texts = texts.child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).child(title));
    }
    if let Some(sub) = props.text("subtitle") {
        texts = texts.child(div().text_xs().text_color(gpui::rgb(0x9aa3b8)).child(sub));
    }
    row = row.child(texts);
    if let Some(label) = props.text("actionLabel") {
        let plan = props.plan("action");
        let btn = div()
            .id(rcx.key())
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .text_xs()
            .child(label.clone());
        row = row.child(rcx.attach_click(btn, &label, plan));
    }
    row.into_any_element()
}

fn metric_text_impl(el: &Element, bold: bool) -> AnyElement {
    let props = Props::of(el);
    let value = props.text("value").unwrap_or_default();
    let size = props.text("size").unwrap_or_else(|| "md".to_string());
    let mut col = div().flex().flex_col().gap_0();
    let mut v = div().text_color(gpui::rgb(0xe8ecf4));
    v = match size.as_str() {
        "xs" => v.text_xs(),
        "sm" => v.text_sm(),
        "lg" => v.text_xl(),
        _ => v.text_lg(),
    };
    if bold {
        v = v.font_weight(gpui::FontWeight::BOLD);
    }
    col = col.child(v.child(value));
    if let Some(sub) = props.text("subtext") {
        col = col.child(div().text_xs().text_color(gpui::rgb(0x9aa3b8)).child(sub));
    }
    col.into_any_element()
}

fn metric_text(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    metric_text_impl(el, false)
}

fn bold_text(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    metric_text_impl(el, true)
}

fn trend_text(el: &Element) -> Option<(String, bool)> {
    // trend: {direction: "up"|"down", value: number}
    let props = Props::of(el);
    if let Some(Value::Map(trend)) = props.get("trend") {
        let dir = map_text(trend, "direction").unwrap_or_default();
        let val = match trend.get("value") {
            Some(Value::Num(n)) => crate::props::fmt_num(*n),
            _ => String::new(),
        };
        let arrow = if dir == "down" { "▼" } else { "▲" };
        return Some((format!("{arrow} {val}"), dir != "down"));
    }
    None
}

fn metric_inline(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let value = props.text("value").unwrap_or_default();
    let mut row = div().flex().flex_row().items_baseline().gap_2();
    row = row.child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child(value));
    if let Some((t, up)) = trend_text(el) {
        row = row.child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(if up { 0x63d68f } else { 0xf27d8d }))
                .child(t),
        );
    }
    if let Some(sub) = props.text("subtext") {
        row = row.child(div().text_xs().text_color(gpui::rgb(0x9aa3b8)).child(sub));
    }
    row.into_any_element()
}

fn metric_strikethrough(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let value = props.text("value").unwrap_or_default();
    let mut col = div().flex().flex_col().gap_0();
    let mut row = div().flex().flex_row().items_baseline().gap_2();
    row = row.child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child(value));
    if let Some(prev) = props.text("previousValue") {
        row = row.child(
            div()
                .text_sm()
                .line_through()
                .text_color(gpui::rgb(0x9aa3b8))
                .child(prev),
        );
    }
    if let Some((t, up)) = trend_text(el) {
        row = row.child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(if up { 0x63d68f } else { 0xf27d8d }))
                .child(t),
        );
    }
    col = col.child(row);
    if let Some(sub) = props.text("subtext") {
        col = col.child(div().text_xs().text_color(gpui::rgb(0x9aa3b8)).child(sub));
    }
    col.into_any_element()
}
