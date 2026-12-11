//! Content: Card, CardHeader, text, callouts, code, tags, images.
//!
//! Images render as labelled frames in this milestone: GPUI only loads
//! remote images when the host installs an HTTP client, so a frame with the
//! alt text (and src below the fold of the demo) is the honest MVP. The
//! chat/demo example installs the client next milestone.

use gpui::{div, AnyElement, IntoElement, ParentElement, Styled, StyledImage};

use crate::components::{flex_container, BORDER, CARD_BG, CARD_BG_SUNK, TEXT_MAIN, TEXT_MUTED};
use crate::props::Props;
use crate::registry::{placeholder, Registry, RenderCx};
use openui_lang::Element;

pub fn register(registry: &mut Registry) {
    registry.register("Card", card);
    registry.register("CardHeader", card_header);
    registry.register("TextContent", text_content);
    registry.register("MarkDownRenderer", markdown);
    registry.register("Callout", callout);
    registry.register("TextCallout", text_callout);
    registry.register("InlineHeader", inline_header);
    registry.register("CodeBlock", code_block);
    registry.register("Image", image);
    registry.register("ImageBlock", image_block);
    registry.register("ImageGallery", image_gallery);
    registry.register("Tag", tag);
    registry.register("TagBlock", tag_block);
}

fn card(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let variant = props.text("variant").unwrap_or_default();
    let mut base = flex_container(&props).rounded_lg().p_3();
    // Default direction for Card children is column unless the model said row;
    // flex_container already honors the direction prop.
    base = match variant.as_str() {
        "clear" => base,
        "sunk" => base.bg(gpui::rgb(CARD_BG_SUNK)).border_1().border_color(gpui::rgb(BORDER)),
        _ => base.bg(gpui::rgb(CARD_BG)).border_1().border_color(gpui::rgb(BORDER)),
    };
    for child in rcx.children(el, "children") {
        base = base.child(div().flex_1().child(child));
    }
    base.into_any_element()
}

fn card_header(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let mut col = div().flex().flex_col().gap_1();
    if let Some(title) = props.text("title") {
        col = col.child(
            div()
                .text_lg()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(TEXT_MAIN))
                .child(title),
        );
    }
    if let Some(subtitle) = props.text("subtitle") {
        col = col.child(
            div()
                .text_sm()
                .text_color(gpui::rgb(TEXT_MUTED))
                .child(subtitle),
        );
    }
    col.into_any_element()
}

fn text_content(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let Some(text) = props.text("text") else {
        return placeholder(160.0, 18.0).into_any_element();
    };
    let mut d = div().text_color(gpui::rgb(TEXT_MAIN));
    d = match props.text("size").as_deref() {
        Some("small") => d.text_sm(),
        Some("small-heavy") => d.text_sm().font_weight(gpui::FontWeight::SEMIBOLD),
        Some("large") => d.text_xl(),
        Some("large-heavy") => d.text_xl().font_weight(gpui::FontWeight::BOLD),
        _ => d.text_base(),
    };
    d.child(text).into_any_element()
}

fn markdown(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let Some(text) = props.text("textMarkdown") else {
        return placeholder(200.0, 18.0).into_any_element();
    };
    // Minimal markdown: headings grow, **bold** markers drop, the rest is
    // wrapped prose. Full rich highlighting arrives with the TextView pass.
    let mut col = div().flex().flex_col().gap_2();
    for line in text.lines() {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            continue;
        }
        let (is_heading, body) = if let Some(rest) = trimmed.strip_prefix("### ") {
            (true, rest)
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            (true, rest)
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            (true, rest)
        } else {
            (false, trimmed)
        };
        let clean = body.replace("**", "");
        let mut d = div().text_color(gpui::rgb(TEXT_MAIN));
        d = if is_heading { d.text_lg().font_weight(gpui::FontWeight::SEMIBOLD) } else { d.text_base() };
        col = col.child(d.child(clean));
    }
    col.into_any_element()
}

fn callout_colors(variant: &str) -> (u32, u32) {
    match variant {
        "info" => (0x2b4c7e, 0x7fb2f0),
        "warning" => (0x6e5518, 0xf5c542),
        "error" => (0x6e2430, 0xf27d8d),
        "success" => (0x1e5c3a, 0x63d68f),
        _ => (CARD_BG_SUNK, TEXT_MUTED),
    }
}

fn callout(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let (bg, fg) = callout_colors(props.text("variant").as_deref().unwrap_or("neutral"));
    let mut col = div()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(gpui::rgb(fg))
        .bg(gpui::rgba(bg));
    if let Some(title) = props.text("title") {
        col = col.child(div().font_weight(gpui::FontWeight::SEMIBOLD).text_color(gpui::rgb(fg)).child(title));
    }
    if let Some(desc) = props.text("description") {
        col = col.child(div().text_sm().text_color(gpui::rgb(TEXT_MAIN)).child(desc));
    }
    col.into_any_element()
}

fn text_callout(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    // TextCallout takes plain title/description strings (no children).
    let _ = rcx;
    callout(el, rcx)
}

fn inline_header(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let mut col = div().flex().flex_col().gap_1();
    if let Some(heading) = props.text("heading") {
        col = col.child(
            div()
                .text_xl()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(TEXT_MAIN))
                .child(heading),
        );
    }
    if let Some(desc) = props.text("description") {
        col = col.child(div().text_sm().text_color(gpui::rgb(TEXT_MUTED)).child(desc));
    }
    col.into_any_element()
}

fn code_block(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let mut col = div()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded_lg()
        .bg(gpui::rgb(0x141824))
        .border_1()
        .border_color(gpui::rgb(BORDER));
    if let Some(lang) = props.text("language") {
        if !lang.is_empty() {
            col = col.child(
                div()
                    .text_xs()
                    .text_color(gpui::rgb(TEXT_MUTED))
                    .child(lang),
            );
        }
    }
    match props.text("codeString") {
        Some(code) => col
            .child(
                div()
                    .font_family("Consolas")
                    .text_sm()
                    .text_color(gpui::rgb(TEXT_MAIN))
                    .child(code),
            )
            .into_any_element(),
        None => placeholder(220.0, 40.0).into_any_element(),
    }
}

fn image_frame(alt: &str, src: Option<&str>) -> gpui::Div {
    // Remote images load through the host's HTTP client (installed by the
    // demo/chat examples); anything else shows the labelled frame.
    if let Some(src) = src.filter(|s| s.starts_with("http://") || s.starts_with("https://")) {
        return div()
            .relative()
            .h(gpui::px(180.0))
            .w_full()
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .bg(gpui::rgb(CARD_BG_SUNK))
            .overflow_hidden()
            .child(
                gpui::img(src.to_string())
                    .absolute()
                    .inset_0()
                    .w_full()
                    .h_full()
                    .object_fit(gpui::ObjectFit::Cover),
            )
            .child(
                div()
                    .absolute()
                    .bottom_2()
                    .left_2()
                    .px_2()
                    .py_0()
                    .rounded_md()
                    .bg(gpui::hsla(0.0, 0.0, 0.0, 0.55))
                    .text_xs()
                    .text_color(gpui::rgb(TEXT_MAIN))
                    .child(if alt.is_empty() { "Image".to_string() } else { alt.to_string() }),
            );
    }
    let mut col = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .h(gpui::px(140.0))
        .w_full()
        .rounded_lg()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG_SUNK))
        .p_3();
    col = col.child(
        div()
            .text_sm()
            .text_color(gpui::rgb(TEXT_MAIN))
            .child(if alt.is_empty() { "Image".to_string() } else { alt.to_string() }),
    );
    if let Some(src) = src {
        col = col.child(div().text_xs().text_color(gpui::rgb(TEXT_MUTED)).child(src.to_string()));
    }
    col
}

fn image(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let alt = props.text("alt").unwrap_or_default();
    image_frame(&alt, props.text("src").as_deref()).into_any_element()
}

fn image_block(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let alt = props.text("alt").unwrap_or_default();
    image_frame(&alt, props.text("src").as_deref()).into_any_element()
}

fn image_gallery(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let images = props.list("images").cloned().unwrap_or_default();
    if images.is_empty() {
        return placeholder(260.0, 120.0).into_any_element();
    }
    let mut row = div().flex().flex_row().gap_2();
    for img in &images {
        if let openui_lang::Value::Map(map) = img {
            let get = |k: &str| match map.get(k) {
                Some(openui_lang::Value::Str(s)) => Some(s.clone()),
                _ => None,
            };
            let alt = get("alt").unwrap_or_default();
            let src = get("src");
            row = row.child(
                div()
                    .flex_1()
                    .child(image_frame(&alt, src.as_deref())),
            );
        }
    }
    row.into_any_element()
}

fn tag_pill(text: &str, variant: &str, size: &str) -> gpui::Div {
    let (bg, fg) = match variant {
        "info" => (0x1d3557, 0x7fb2f0),
        "success" => (0x1e4634, 0x63d68f),
        "warning" => (0x5c4712, 0xf5c542),
        "danger" => (0x5c2230, 0xf27d8d),
        _ => (0x2e3348, 0xc3cadb),
    };
    let mut d = div()
        .rounded_full()
        .px_2()
        .py_0()
        .bg(gpui::rgb(bg))
        .text_xs()
        .text_color(gpui::rgb(fg))
        .child(text.to_string());
    if size == "lg" {
        d = d.text_base().px_3().py_1();
    } else if size == "md" {
        d = d.py_1();
    }
    d
}

fn tag(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let text = props.text("text").unwrap_or_default();
    let variant = props.text("variant").unwrap_or_else(|| "neutral".to_string());
    let size = props.text("size").unwrap_or_else(|| "sm".to_string());
    tag_pill(&text, &variant, &size).into_any_element()
}

fn tag_block(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let size = props.text("size").unwrap_or_else(|| "sm".to_string());
    let mut row = div().flex().flex_row().flex_wrap().gap_1();
    for t in props.strings("tags") {
        row = row.child(tag_pill(&t, "neutral", &size));
    }
    row.into_any_element()
}
