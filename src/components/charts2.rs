//! Charts part two: LineChart, AreaChart, RadarChart, PieChart, RadialChart,
//! ScatterChart, plus the ScatterSeries/Point data carriers read by ScatterChart.
//!
//! Drawing uses GPUI's real canvas path API (gpui-pre 0.3.16): `canvas(prepaint,
//! paint)` elements sized through `Styled` (`w_full`/`h_full`, `w`/`h`), a
//! `PathBuilder::stroke(px)` / `PathBuilder::fill()` built path handed to
//! `Window::paint_path` for lines, area fills, pie wedges, donut/radial ring
//! sectors and radar polygons, and `Window::paint_quad` (`gpui::fill`) for the
//! small square markers/dots at data points. So no chart here degrades to a bar
//! fallback.
//!
//! Simplifications versus a full chart widget: markers are small square quads,
//! not circles; the y axis shows captions/range text rather than drawn tick
//! labels; pie/radial are a fixed 200px canvas and radar a fixed stage;
//! `natural` curves are Catmull-Rom cubics through the neighbours.
//!
//! Series are data carriers read by their parent chart (same shape as
//! charts.rs); ScatterSeries/Point standalone render as labelled text and are
//! never silently dropped. Mid-stream partial data draws what has arrived.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use gpui::{
    AnyElement, Bounds, Div, IntoElement, ParentElement, PathBuilder, Pixels, Point, Styled,
    canvas, div, point, px, size,
};
use openui_lang::{Element, Value};

use crate::components::{PALETTE, TEXT_MUTED};
use crate::props::{Props, fmt_num};
use crate::registry::{Registry, RenderCx};

pub fn register(registry: &mut Registry) {
    registry.register("LineChart", line_chart);
    registry.register("AreaChart", area_chart);
    registry.register("RadarChart", radar_chart);
    registry.register("PieChart", pie_chart);
    registry.register("RadialChart", radial_chart);
    registry.register("ScatterChart", scatter_chart);
    registry.register("ScatterSeries", scatter_series_fallback);
    registry.register("Point", point_fallback);
}

/// The empty state, styled exactly like charts.rs.
fn empty_chart() -> AnyElement {
    div()
        .text_sm()
        .text_color(gpui::rgb(0x9aa3b8))
        .child("No chart data yet")
        .into_any_element()
}

fn palette_color(i: usize) -> gpui::Rgba {
    gpui::rgb(PALETTE[i % PALETTE.len()])
}

/// Series read by a parent chart: `(category, values)` per `Series` element.
/// A missing category falls back to `Series N` so the legend never shows blank.
fn series_data(el: &Element) -> Vec<(String, Vec<f64>)> {
    Props::of(el)
        .elements("series")
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let sp = Props::of(s);
            let cat = sp
                .text("category")
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| format!("Series {}", i + 1));
            (cat, sp.f64s("values"))
        })
        .collect()
}

/// Largest finite series value, floored at 1 (the baseline scale charts.rs uses).
fn series_max(series: &[(String, Vec<f64>)]) -> f64 {
    series
        .iter()
        .flat_map(|(_, v)| v.iter().copied())
        .filter(|v| v.is_finite())
        .fold(0.0f64, f64::max)
        .max(1.0)
}

fn chart_height(props: &Props, default: f64) -> f32 {
    props.f64("height").unwrap_or(default).clamp(60.0, 420.0) as f32
}

fn caption_text(props: &Props, name: &str) -> Option<String> {
    props.text(name).filter(|s| !s.trim().is_empty())
}

/// The shared legend row: 10px colour squares + category text (charts.rs style).
fn legend_row(items: &[(String, usize)]) -> Div {
    let mut row = div().flex().flex_row().flex_wrap().gap_3();
    for (label, idx) in items {
        row = row.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .w(px(10.0))
                        .h(px(10.0))
                        .rounded_sm()
                        .bg(palette_color(*idx)),
                )
                .child(div().text_xs().child(label.clone())),
        );
    }
    row
}

/// One centred label cell per data slot, so labels sit under their points.
fn labels_row(labels: &[String], n: usize) -> Div {
    let mut row = div().flex().flex_row().w_full();
    for i in 0..n {
        let text = labels.get(i).cloned().unwrap_or_default();
        row = row.child(
            div()
                .flex_1()
                .text_xs()
                .text_center()
                .text_color(gpui::rgb(TEXT_MUTED))
                .child(text),
        );
    }
    row
}

/// How a line joins its points (`variant`); `natural` is the default.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CurveKind {
    Linear,
    Natural,
    Step,
}

fn curve_kind(variant: Option<&str>) -> CurveKind {
    match variant {
        Some("linear") => CurveKind::Linear,
        Some("step") => CurveKind::Step,
        _ => CurveKind::Natural,
    }
}

/// Continues `path` from `pts[0]` through the rest, joined as `curve` says.
fn trace_curve(path: &mut PathBuilder, pts: &[Point<Pixels>], curve: CurveKind) {
    if pts.len() < 2 {
        return;
    }
    match curve {
        CurveKind::Linear => {
            for p in &pts[1..] {
                path.line_to(*p);
            }
        }
        CurveKind::Step => {
            for pair in pts.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                path.line_to(point(b.x, a.y));
                path.line_to(b);
            }
        }
        CurveKind::Natural => {
            // Catmull-Rom spline through the neighbours, as cubics.
            let n = pts.len();
            for i in 1..n {
                let p1 = pts[i - 1];
                let p2 = pts[i];
                let p0 = pts[i.saturating_sub(2)];
                let p3 = pts[(i + 1).min(n - 1)];
                let c1 = point(p1.x + (p2.x - p0.x) / 6., p1.y + (p2.y - p0.y) / 6.);
                let c2 = point(p2.x - (p3.x - p1.x) / 6., p2.y - (p3.y - p1.y) / 6.);
                path.cubic_bezier_to(p2, c1, c2);
            }
        }
    }
}

/// Strokes one polyline run as a real canvas path.
fn stroke_polyline(
    window: &mut gpui::Window,
    pts: &[Point<Pixels>],
    curve: CurveKind,
    width: f32,
    color: gpui::Rgba,
) {
    if pts.len() < 2 {
        return;
    }
    let mut builder = PathBuilder::stroke(px(width));
    builder.move_to(pts[0]);
    trace_curve(&mut builder, pts, curve);
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// Fills the closed region between a polyline run and the baseline `base_y`.
fn fill_under(
    window: &mut gpui::Window,
    pts: &[Point<Pixels>],
    curve: CurveKind,
    base_y: Pixels,
    color: gpui::Rgba,
) {
    if pts.len() < 2 {
        return;
    }
    let mut builder = PathBuilder::fill();
    builder.move_to(pts[0]);
    trace_curve(&mut builder, pts, curve);
    let last = pts[pts.len() - 1];
    builder.line_to(point(last.x, base_y));
    builder.line_to(point(pts[0].x, base_y));
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// A data marker: one small square quad centred on `at`.
fn paint_dot(window: &mut gpui::Window, at: Point<Pixels>, diameter: f32, color: gpui::Rgba) {
    let half = px(diameter / 2.0);
    let bounds = Bounds::new(
        point(at.x - half, at.y - half),
        size(px(diameter), px(diameter)),
    );
    window.paint_quad(gpui::fill(bounds, color));
}

/// Polar point for `angle` measured clockwise from 12 o'clock (screen coords).
fn polar(center: Point<Pixels>, radius: f32, angle: f32) -> Point<Pixels> {
    point(
        center.x + px(radius * angle.sin()),
        center.y - px(radius * angle.cos()),
    )
}

/// One full circle contour (two semicircular arcs) added to `builder`.
fn circle_into(builder: &mut PathBuilder, center: Point<Pixels>, radius: f32) {
    let radii = point(px(radius), px(radius));
    let top = polar(center, radius, 0.0);
    builder.move_to(top);
    builder.arc_to(radii, px(0.0), false, true, polar(center, radius, PI));
    builder.arc_to(radii, px(0.0), false, true, top);
    builder.close();
}

/// A pie wedge (`r_inner <= 0`) or annular sector from `a_start` sweeping
/// `sweep` radians clockwise, as a filled path. A full turn is drawn as
/// circular contours (an even-odd pair for a ring), since one arc from a
/// point back to itself is degenerate.
fn sector_path(
    center: Point<Pixels>,
    r_inner: f32,
    r_outer: f32,
    a_start: f32,
    sweep: f32,
) -> Option<gpui::Path> {
    if !(r_outer > 0.0) || !(sweep > 0.0) || !sweep.is_finite() {
        return None;
    }
    let mut builder = PathBuilder::fill();
    if sweep >= TAU - 1e-3 {
        circle_into(&mut builder, center, r_outer);
        if r_inner > 0.0 {
            circle_into(&mut builder, center, r_inner);
        }
    } else if r_inner <= 0.0 {
        let radii = point(px(r_outer), px(r_outer));
        builder.move_to(center);
        builder.line_to(polar(center, r_outer, a_start));
        builder.arc_to(
            radii,
            px(0.0),
            sweep > PI,
            true,
            polar(center, r_outer, a_start + sweep),
        );
        builder.close();
    } else {
        builder.move_to(polar(center, r_outer, a_start));
        builder.arc_to(
            point(px(r_outer), px(r_outer)),
            px(0.0),
            sweep > PI,
            true,
            polar(center, r_outer, a_start + sweep),
        );
        builder.line_to(polar(center, r_inner, a_start + sweep));
        builder.arc_to(
            point(px(r_inner), px(r_inner)),
            px(0.0),
            sweep > PI,
            false,
            polar(center, r_inner, a_start),
        );
        builder.close();
    }
    builder.build().ok()
}

fn line_chart(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    line_like(el, rcx, false)
}

fn area_chart(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    line_like(el, rcx, true)
}

fn line_like(el: &Element, _rcx: &mut RenderCx, area: bool) -> AnyElement {
    let props = Props::of(el);
    let labels = props.strings("labels");
    let series = series_data(el);
    let n = labels
        .len()
        .max(series.iter().map(|(_, v)| v.len()).max().unwrap_or(0));
    let has_data = series.iter().any(|(_, v)| v.iter().any(|x| x.is_finite()));
    if n == 0 || !has_data {
        return empty_chart();
    }
    let height = chart_height(&props, 180.0);
    let max = series_max(&series);
    let curve = curve_kind(props.text("variant").as_deref());
    let paint_series: Vec<(usize, Vec<f64>)> = series
        .iter()
        .enumerate()
        .map(|(i, (_, v))| (i, v.clone()))
        .collect();

    // Real stroked paths on a canvas sized to the wrapper div; the area fill
    // under each run is a translucent filled path painted before its stroke.
    let drawing = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let w = f32::from(bounds.size.width);
            let hgt = f32::from(bounds.size.height);
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);
            let pad_y = 6.0f32;
            let plot_h = (hgt - pad_y * 2.0).max(1.0);
            let base_y = px(y0 + pad_y + plot_h);
            for (idx, values) in &paint_series {
                let color = palette_color(*idx);
                // Runs of consecutive finite points; a non-finite value breaks the line.
                let mut runs: Vec<Vec<Point<Pixels>>> = vec![Vec::new()];
                for (i, v) in values.iter().enumerate() {
                    let v = *v;
                    if v.is_finite() {
                        let fx = (i as f32 + 0.5) / n as f32;
                        let fy = (v / max).clamp(0.0, 1.0) as f32;
                        let p = point(px(x0 + w * fx), px(y0 + pad_y + plot_h * (1.0 - fy)));
                        if let Some(run) = runs.last_mut() {
                            run.push(p);
                        }
                    } else if let Some(run) = runs.last() {
                        if !run.is_empty() {
                            runs.push(Vec::new());
                        }
                    }
                }
                for run in runs.iter().filter(|r| r.len() >= 2) {
                    if area {
                        fill_under(window, run, curve, base_y, color.opacity(0.25));
                    }
                    stroke_polyline(window, run, curve, 2.0, color);
                }
                for run in &runs {
                    for p in run {
                        paint_dot(window, *p, 5.0, color);
                    }
                }
            }
        },
    )
    .w_full()
    .h_full();

    let mut col = div().flex().flex_col().gap_2().w_full();
    if let Some(y_label) = caption_text(&props, "yLabel") {
        col = col.child(
            div()
                .text_xs()
                .text_color(gpui::rgb(TEXT_MUTED))
                .child(y_label),
        );
    }
    col = col.child(div().w_full().h(px(height)).child(drawing));
    if !labels.is_empty() {
        col = col.child(labels_row(&labels, n));
    }
    if let Some(x_label) = caption_text(&props, "xLabel") {
        col = col.child(
            div()
                .w_full()
                .text_center()
                .text_xs()
                .text_color(gpui::rgb(TEXT_MUTED))
                .child(x_label),
        );
    }
    let legend_items: Vec<(String, usize)> = series
        .iter()
        .enumerate()
        .map(|(i, (cat, _))| (cat.clone(), i))
        .collect();
    col.child(legend_row(&legend_items)).into_any_element()
}

fn pie_chart(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let labels = props.strings("labels");
    let values = props.f64s("values");
    let total: f64 = values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .map(|v| v.max(0.0))
        .sum();
    if values.is_empty() || total <= 0.0 {
        return empty_chart();
    }
    let variant = props.text("variant").unwrap_or_default();
    let appearance = props.text("appearance").unwrap_or_default();
    let donut = variant == "donut";
    let semi = appearance == "semiCircular" || variant == "semiCircular";
    let sweep_total = if semi { PI } else { TAU };
    let a0 = if semi { -FRAC_PI_2 } else { 0.0 };

    // Slices as (palette index, start angle, sweep); angles clockwise from 12 o'clock.
    let mut slices: Vec<(usize, f32, f32)> = Vec::new();
    let mut at = a0;
    for (i, v) in values.iter().enumerate() {
        let v = *v;
        if v.is_finite() && v > 0.0 {
            let sweep = sweep_total * (v / total) as f32;
            slices.push((i, at, sweep));
            at += sweep;
        }
    }
    let inner_frac = if donut { 0.58 } else { 0.0 };
    let chart_h = if semi { 104.0 } else { 200.0 };

    // Canvas wedges via filled sector paths; a donut's hole is the sector's
    // inner radius going back along itself, not a background-coloured quad.
    let drawing = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let w = f32::from(bounds.size.width);
            let hgt = f32::from(bounds.size.height);
            let radius = if semi {
                (w / 2.0 - 2.0).max(1.0)
            } else {
                (w.min(hgt) / 2.0 - 2.0).max(1.0)
            };
            let center = if semi {
                point(
                    bounds.origin.x + px(w / 2.0),
                    bounds.origin.y + px(hgt) - px(2.0),
                )
            } else {
                bounds.center()
            };
            for (idx, a_start, sweep) in &slices {
                if let Some(path) =
                    sector_path(center, radius * inner_frac, radius, *a_start, *sweep)
                {
                    window.paint_path(path, palette_color(*idx));
                }
            }
        },
    )
    .w(px(200.0))
    .h(px(chart_h));

    let mut stage = div().relative().w(px(200.0)).h(px(chart_h)).child(drawing);
    if donut && !semi {
        stage = stage.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(200.0))
                .h(px(200.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_xl()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(fmt_num(total)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui::rgb(TEXT_MUTED))
                        .child("Total"),
                ),
        );
    }

    let legend_items: Vec<(String, usize)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let label = labels.get(i).cloned().unwrap_or_default();
            let text = if label.is_empty() {
                fmt_num(*v)
            } else {
                format!("{label} ({})", fmt_num(*v))
            };
            (text, i)
        })
        .collect();

    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .child(stage)
        .child(legend_row(&legend_items))
        .into_any_element()
}

fn radial_chart(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let labels = props.strings("labels");
    let values = props.f64s("values");
    let max = values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(0.0f64, f64::max);
    if values.is_empty() || max <= 0.0 {
        return empty_chart();
    }
    // One ring per slice (outermost first), sweeping its share of the largest value.
    let rings: Vec<(usize, f32)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let frac = if v.is_finite() {
                (v.max(0.0) / max).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            (i, frac)
        })
        .collect();

    // Canvas annular sectors: a faint full-turn track, then the value's sweep.
    let drawing = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let w = f32::from(bounds.size.width);
            let hgt = f32::from(bounds.size.height);
            let radius = (w.min(hgt) / 2.0 - 2.0).max(1.0);
            let center = bounds.center();
            let count = rings.len().max(1) as f32;
            let hole = radius * 0.22;
            let band = (radius - hole) / count;
            for (pos, (idx, frac)) in rings.iter().enumerate() {
                let r1 = radius - band * pos as f32;
                let r0 = r1 - band * 0.7;
                if let Some(track) = sector_path(center, r0, r1, 0.0, TAU) {
                    window.paint_path(track, gpui::hsla(0.0, 0.0, 1.0, 0.08));
                }
                let sweep = frac.clamp(0.0, 1.0) * TAU;
                if sweep > 0.0 {
                    if let Some(path) = sector_path(center, r0, r1, 0.0, sweep) {
                        window.paint_path(path, palette_color(*idx));
                    }
                }
            }
        },
    )
    .w(px(200.0))
    .h(px(200.0));

    let legend_items: Vec<(String, usize)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let label = labels.get(i).cloned().unwrap_or_default();
            let text = if label.is_empty() {
                fmt_num(*v)
            } else {
                format!("{label} ({})", fmt_num(*v))
            };
            (text, i)
        })
        .collect();

    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .child(drawing)
        .child(legend_row(&legend_items))
        .into_any_element()
}

fn radar_chart(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let labels = props.strings("labels");
    let series = series_data(el);
    let n = labels
        .len()
        .max(series.iter().map(|(_, v)| v.len()).max().unwrap_or(0));
    let has_data = series.iter().any(|(_, v)| v.iter().any(|x| x.is_finite()));
    if n == 0 || !has_data {
        return empty_chart();
    }
    let max = series_max(&series);
    // Each series as radii fractions of the web; a shorter series is a partial run.
    let paint_series: Vec<(usize, Vec<f32>)> = series
        .iter()
        .enumerate()
        .map(|(i, (_, values))| {
            let fracs = values
                .iter()
                .copied()
                .map(|v| {
                    if v.is_finite() {
                        (v.max(0.0) / max).clamp(0.0, 1.0) as f32
                    } else {
                        0.0
                    }
                })
                .collect();
            (i, fracs)
        })
        .collect();

    // Fixed stage: the canvas sits centred in it so its category labels can be
    // placed absolutely at the same angles the spokes are painted at.
    const STAGE_W: f32 = 300.0;
    const STAGE_H: f32 = 264.0;
    const CANVAS: f32 = 232.0;
    const LEFT: f32 = 34.0;
    const TOP: f32 = 16.0;

    let drawing = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let center = bounds.center();
            let radius = (f32::from(bounds.size.width).min(f32::from(bounds.size.height)) / 2.0
                - 4.0)
                .max(1.0);
            let spoke =
                |i: usize, frac: f32| polar(center, radius * frac, TAU * i as f32 / n as f32);
            let grid = gpui::hsla(0.0, 0.0, 1.0, 0.14);
            // The web: a ring per quarter of the scale, then one spoke per category.
            if n >= 3 {
                for level in 1..=4 {
                    let ring: Vec<Point<Pixels>> =
                        (0..n).map(|i| spoke(i, level as f32 / 4.0)).collect();
                    let mut builder = PathBuilder::stroke(px(1.0));
                    builder.add_polygon(&ring, true);
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, grid);
                    }
                }
            }
            for i in 0..n {
                let mut builder = PathBuilder::stroke(px(1.0));
                builder.move_to(center);
                builder.line_to(spoke(i, 1.0));
                if let Ok(path) = builder.build() {
                    window.paint_path(path, grid);
                }
            }
            for (idx, fracs) in &paint_series {
                let pts: Vec<Point<Pixels>> = fracs
                    .iter()
                    .enumerate()
                    .map(|(i, f)| spoke(i, *f))
                    .collect();
                let color = palette_color(*idx);
                let complete = pts.len() == n;
                if complete && n >= 3 {
                    let mut fill_builder = PathBuilder::fill();
                    fill_builder.add_polygon(&pts, true);
                    if let Ok(path) = fill_builder.build() {
                        window.paint_path(path, color.opacity(0.18));
                    }
                }
                if pts.len() > 1 {
                    let mut builder = PathBuilder::stroke(px(2.0));
                    builder.add_polygon(&pts, complete);
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, color);
                    }
                }
                for p in &pts {
                    paint_dot(window, *p, 5.0, color);
                }
            }
        },
    )
    .absolute()
    .left(px(LEFT))
    .top(px(TOP))
    .w(px(CANVAS))
    .h(px(CANVAS));

    let stage_center = point(px(LEFT + CANVAS / 2.0), px(TOP + CANVAS / 2.0));
    let label_radius = CANVAS / 2.0 + 14.0;
    let mut stage = div()
        .relative()
        .w(px(STAGE_W))
        .h(px(STAGE_H))
        .child(drawing);
    for i in 0..n {
        let angle = TAU * i as f32 / n as f32;
        let at = polar(stage_center, label_radius, angle);
        let x = f32::from(at.x);
        let y = f32::from(at.y);
        let label_w = 92.0f32;
        let text = labels.get(i).cloned().unwrap_or_default();
        let mut label = div()
            .absolute()
            .top(px(y - 8.0))
            .w(px(label_w))
            .truncate()
            .text_xs()
            .text_color(gpui::rgb(TEXT_MUTED))
            .child(text);
        label = if angle.sin() > 0.35 {
            label.left(px(x))
        } else if angle.sin() < -0.35 {
            label.left(px(x - label_w)).text_right()
        } else {
            label.left(px(x - label_w / 2.0)).text_center()
        };
        stage = stage.child(label);
    }

    let legend_items: Vec<(String, usize)> = series
        .iter()
        .enumerate()
        .map(|(i, (cat, _))| (cat.clone(), i))
        .collect();

    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .child(stage)
        .child(legend_row(&legend_items))
        .into_any_element()
}

/// A scatter value as a number (numeric strings and booleans count, as in charts).
fn value_num(value: &Value) -> Option<f64> {
    match value {
        Value::Num(n) if n.is_finite() => Some(*n),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::Str(s) => s.trim().parse::<f64>().ok().filter(|n| n.is_finite()),
        _ => None,
    }
}

/// A field of a dataset/point written either as an element or as a plain object.
fn field_num(value: &Value, key: &str) -> Option<f64> {
    match value {
        Value::Element(el) => Props::of(el).f64(key),
        Value::Map(map) => map.get(key).and_then(value_num),
        _ => None,
    }
}

fn field_text(value: &Value, key: &str) -> Option<String> {
    match value {
        Value::Element(el) => Props::of(el).text(key),
        Value::Map(map) => map.get(key).and_then(Props::value_text),
        _ => None,
    }
}

fn field_list(value: &Value, key: &str) -> Vec<Value> {
    match value {
        Value::Element(el) => Props::of(el).list(key).cloned().unwrap_or_default(),
        Value::Map(map) => match map.get(key) {
            Some(Value::List(items)) => items.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn point_of(value: &Value) -> Option<(f64, f64, Option<f64>)> {
    let x = field_num(value, "x")?;
    let y = field_num(value, "y")?;
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let z = field_num(value, "z").filter(|z| z.is_finite());
    Some((x, y, z))
}

fn scatter_datasets(el: &Element) -> Vec<(String, Vec<(f64, f64, Option<f64>)>)> {
    let props = Props::of(el);
    props
        .list("datasets")
        .cloned()
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(i, ds)| {
            let name = field_text(ds, "name")
                .or_else(|| field_text(ds, "category"))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Series {}", i + 1));
            let points = field_list(ds, "points")
                .iter()
                .filter_map(point_of)
                .collect();
            (name, points)
        })
        .collect()
}

fn point_text(x: f64, y: f64, z: Option<f64>) -> String {
    match z {
        Some(z) => format!("({}, {}, {})", fmt_num(x), fmt_num(y), fmt_num(z)),
        None => format!("({}, {})", fmt_num(x), fmt_num(y)),
    }
}

fn scatter_chart(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let datasets = scatter_datasets(el);
    if !datasets.iter().any(|(_, pts)| !pts.is_empty()) {
        return empty_chart();
    }
    // Scales include zero, like the bar charts; a flat range still gets a span.
    let mut x_lo = f64::INFINITY;
    let mut x_hi = f64::NEG_INFINITY;
    let mut y_lo = f64::INFINITY;
    let mut y_hi = f64::NEG_INFINITY;
    let mut z_max = 0.0f64;
    for (_, pts) in &datasets {
        for &(x, y, z) in pts {
            x_lo = x_lo.min(x);
            x_hi = x_hi.max(x);
            y_lo = y_lo.min(y);
            y_hi = y_hi.max(y);
            if let Some(z) = z {
                z_max = z_max.max(z);
            }
        }
    }
    x_lo = x_lo.min(0.0);
    y_lo = y_lo.min(0.0);
    if x_hi <= x_lo {
        x_hi = x_lo + 1.0;
    }
    if y_hi <= y_lo {
        y_hi = y_lo + 1.0;
    }
    let height = chart_height(&props, 220.0);

    // Plot positions as fractions of the canvas, dot diameters from `z`
    // (area follows z, so the diameter follows its square root).
    let paint_sets: Vec<(usize, Vec<(f32, f32, f32)>)> = datasets
        .iter()
        .enumerate()
        .map(|(i, (_, pts))| {
            let plotted = pts
                .iter()
                .map(|&(x, y, z)| {
                    let fx = ((x - x_lo) / (x_hi - x_lo)).clamp(0.0, 1.0) as f32;
                    let fy = ((y - y_lo) / (y_hi - y_lo)).clamp(0.0, 1.0) as f32;
                    let d = match z {
                        Some(z) if z_max > 0.0 => {
                            8.0 + 10.0 * ((z.max(0.0) / z_max).clamp(0.0, 1.0).sqrt() as f32)
                        }
                        _ => 8.0,
                    };
                    (fx, fy, d)
                })
                .collect();
            (i, plotted)
        })
        .collect();

    // Dots are painted quads at the scaled (x, y) positions.
    let drawing = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let w = f32::from(bounds.size.width);
            let hgt = f32::from(bounds.size.height);
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);
            let pad = 10.0f32;
            let plot_w = (w - pad * 2.0).max(1.0);
            let plot_h = (hgt - pad * 2.0).max(1.0);
            for (idx, pts) in &paint_sets {
                let color = palette_color(*idx).opacity(0.85);
                for &(fx, fy, d) in pts {
                    let at = point(
                        px(x0 + pad + plot_w * fx),
                        px(y0 + pad + plot_h * (1.0 - fy)),
                    );
                    paint_dot(window, at, d, color);
                }
            }
        },
    )
    .w_full()
    .h_full();

    let y_caption = caption_text(&props, "yLabel").unwrap_or_default();
    let x_caption = caption_text(&props, "xLabel").unwrap_or_default();
    let legend_items: Vec<(String, usize)> = datasets
        .iter()
        .enumerate()
        .map(|(i, (name, _))| (name.clone(), i))
        .collect();

    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .child(
            div()
                .flex()
                .flex_row()
                .justify_between()
                .w_full()
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui::rgb(TEXT_MUTED))
                        .child(y_caption),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui::rgb(TEXT_MUTED))
                        .child(format!("{} / {}", fmt_num(y_hi), fmt_num(y_lo))),
                ),
        )
        .child(div().w_full().h(px(height)).child(drawing))
        .child(
            div()
                .flex()
                .flex_row()
                .w_full()
                .text_xs()
                .text_color(gpui::rgb(TEXT_MUTED))
                .child(div().child(fmt_num(x_lo)))
                .child(div().flex_1().text_center().child(x_caption))
                .child(div().child(fmt_num(x_hi))),
        )
        .child(legend_row(&legend_items))
        .into_any_element()
}

fn scatter_series_fallback(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let name = props
        .text("name")
        .or_else(|| props.text("category"))
        .unwrap_or_default();
    let pts: Vec<String> = props
        .list("points")
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(point_of)
        .map(|(x, y, z)| point_text(x, y, z))
        .collect();
    let text = if pts.is_empty() {
        if name.is_empty() {
            "ScatterSeries".to_string()
        } else {
            name
        }
    } else if name.is_empty() {
        pts.join("; ")
    } else {
        format!("{name}: {}", pts.join("; "))
    };
    div().text_sm().child(text).into_any_element()
}

fn point_fallback(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let mut parts: Vec<String> = Vec::new();
    if let Some(x) = props.f64("x") {
        parts.push(fmt_num(x));
    }
    if let Some(y) = props.f64("y") {
        parts.push(fmt_num(y));
    }
    if let Some(z) = props.f64("z") {
        parts.push(fmt_num(z));
    }
    let text = if parts.is_empty() {
        "Point".to_string()
    } else {
        format!("Point ({})", parts.join(", "))
    };
    div().text_sm().child(text).into_any_element()
}
