//! Charts: BarChart, HorizontalBarChart, SingleStackedBarChart.
//!
//! Series/Slice are data carriers read by their parent chart; registered
//! standalone they render as their category + values (never silently dropped).

use gpui::{div, AnyElement, IntoElement, ParentElement, Styled};
use openui_lang::Element;

use crate::components::PALETTE;
use crate::props::Props;
use crate::registry::{Registry, RenderCx};

pub fn register(registry: &mut Registry) {
    registry.register("BarChart", bar_chart);
    registry.register("HorizontalBarChart", horizontal_bar_chart);
    registry.register("SingleStackedBarChart", single_stacked_bar_chart);
    registry.register("Series", series_fallback);
    registry.register("Slice", slice_fallback);
}

fn series_data(el: &Element) -> Vec<(String, Vec<f64>)> {
    let props = Props::of(el);
    props
        .elements("series")
        .iter()
        .map(|s| {
            let sp = Props::of(s);
            (
                sp.text("category").unwrap_or_default(),
                sp.f64s("values"),
            )
        })
        .collect()
}

fn max_value(series: &[(String, Vec<f64>)]) -> f64 {
    series
        .iter()
        .flat_map(|(_, v)| v.iter().copied())
        .fold(0.0f64, f64::max)
        .max(1.0)
}

fn bar_chart(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let labels = props.strings("labels");
    let series = series_data(el);
    if labels.is_empty() || series.is_empty() {
        return div()
            .text_sm()
            .text_color(gpui::rgb(0x9aa3b8))
            .child("No chart data yet")
            .into_any_element();
    }
    let height = props.f64("height").unwrap_or(180.0).clamp(60.0, 420.0);
    let max = max_value(&series);
    let stacked = props.text("variant").as_deref() == Some("stacked");

    let mut plot = div().flex().flex_row().items_end().gap_3();
    for (li, label) in labels.iter().enumerate() {
        let mut col = div().flex().flex_col().items_center().gap_1();
        if stacked {
            // Segments stack upward: first series at the bottom.
            let mut stack = div().flex().flex_col().justify_end().h(gpui::px(height as f32));
            for (si, (_, values)) in series.iter().enumerate().rev() {
                let v = values.get(li).copied().unwrap_or(0.0);
                let h = (v / max * height).max(2.0);
                stack = stack.child(
                    div()
                        .w(gpui::px(30.0))
                        .h(gpui::px(h as f32))
                        .bg(gpui::rgb(PALETTE[si % PALETTE.len()])),
                );
            }
            col = col.child(stack);
        } else {
            let mut bars = div().flex().flex_row().items_end().gap_1().h(gpui::px(height as f32));
            for (si, (_, values)) in series.iter().enumerate() {
                let v = values.get(li).copied().unwrap_or(0.0);
                let h = (v / max * height).max(2.0);
                bars = bars.child(
                    div()
                        .w(gpui::px(18.0))
                        .h(gpui::px(h as f32))
                        .rounded_t_md()
                        .bg(gpui::rgb(PALETTE[si % PALETTE.len()])),
                );
            }
            col = col.child(bars);
        }
        col = col.child(div().text_xs().text_color(gpui::rgb(0x9aa3b8)).child(label.clone()));
        plot = plot.child(col);
    }

    let mut legend = div().flex().flex_row().flex_wrap().gap_3();
    for (si, (cat, _)) in series.iter().enumerate() {
        legend = legend.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .w(gpui::px(10.0))
                        .h(gpui::px(10.0))
                        .rounded_sm()
                        .bg(gpui::rgb(PALETTE[si % PALETTE.len()])),
                )
                .child(div().text_xs().child(cat.clone())),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(plot)
        .child(legend)
        .into_any_element()
}

fn horizontal_bar_chart(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let labels = props.strings("labels");
    let series = series_data(el);
    if labels.is_empty() || series.is_empty() {
        return div()
            .text_sm()
            .text_color(gpui::rgb(0x9aa3b8))
            .child("No chart data yet")
            .into_any_element();
    }
    let max = max_value(&series);
    let mut col = div().flex().flex_col().gap_2();
    for (li, label) in labels.iter().enumerate() {
        let mut row = div().flex().flex_row().items_center().gap_2();
        row = row.child(div().w(gpui::px(90.0)).text_sm().child(label.clone()));
        let mut track = div()
            .flex_1()
            .h(gpui::px(18.0))
            .rounded_sm()
            .bg(gpui::hsla(0.0, 0.0, 1.0, 0.07));
        for (si, (_, values)) in series.iter().enumerate() {
            let v = values.get(li).copied().unwrap_or(0.0);
            let w = (v / max * 280.0).max(2.0);
            track = track.child(
                div()
                    .w(gpui::px(w as f32))
                    .h_full()
                    .rounded_sm()
                    .bg(gpui::rgb(PALETTE[si % PALETTE.len()])),
            );
        }
        row = row.child(track);
        col = col.child(row);
    }
    col.into_any_element()
}

fn single_stacked_bar_chart(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let labels = props.strings("labels");
    let values = props.f64s("values");
    let total: f64 = values.iter().sum();
    if values.is_empty() || total <= 0.0 {
        return div()
            .text_sm()
            .text_color(gpui::rgb(0x9aa3b8))
            .child("No chart data yet")
            .into_any_element();
    }
    let track_w = 320.0f64;
    let mut bar = div().flex().flex_row().w_full().h(gpui::px(22.0)).rounded_md().overflow_hidden();
    for (i, v) in values.iter().enumerate() {
        let w = (v / total * track_w).max(2.0);
        bar = bar.child(
            div()
                .w(gpui::px(w as f32))
                .h_full()
                .bg(gpui::rgb(PALETTE[i % PALETTE.len()])),
        );
    }
    let mut legend = div().flex().flex_row().flex_wrap().gap_3();
    for (i, label) in labels.iter().enumerate() {
        let v = values.get(i).copied().unwrap_or(0.0);
        legend = legend.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .w(gpui::px(10.0))
                        .h(gpui::px(10.0))
                        .rounded_sm()
                        .bg(gpui::rgb(PALETTE[i % PALETTE.len()])),
                )
                .child(div().text_xs().child(format!("{label} ({})", crate::props::fmt_num(v)))),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(bar)
        .child(legend)
        .into_any_element()
}

fn series_fallback(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let cat = props.text("category").unwrap_or_default();
    let vals: Vec<String> = props.f64s("values").iter().map(|v| crate::props::fmt_num(*v)).collect();
    div()
        .text_sm()
        .child(format!("{cat}: {}", vals.join(", ")))
        .into_any_element()
}

fn slice_fallback(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let cat = props.text("category").unwrap_or_default();
    let val = props.f64("value").unwrap_or(0.0);
    div()
        .text_sm()
        .child(format!("{cat}: {}", crate::props::fmt_num(val)))
        .into_any_element()
}
