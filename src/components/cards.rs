//! Cards: Icon, IconText, ImageText(ImageLarge), and the Snippet/
//! Overview/Context/Composite/Visual item+block pairs.
//!
//! Images render as bordered frames carrying their alt text (and src when
//! there is room), the same MVP stance as `content`: GPUI only loads remote
//! images when the host installs an HTTP client.
//!
//! Icons render through `gpui_component::Icon` as `icons/<name>.svg`. The
//! host app must register an asset source serving the Lucide catalog
//! (`gpui_kit_assets::AllAssets` via `.with_assets(...)`) or every icon is
//! blank in GPUI; when no candidate path loads we draw a monogram box
//! instead of empty space.

use gpui::{AnyElement, InteractiveElement, IntoElement, ParentElement, Styled, div};
use gpui_component::{Icon, Sizable};
use openui_lang::{Element, Value};

use crate::components::{BORDER, CARD_BG, CARD_BG_SUNK, TEXT_MAIN, TEXT_MUTED, gap_px};
use crate::props::Props;
use crate::registry::{Registry, RenderCx, placeholder};

pub fn register(registry: &mut Registry) {
    registry.register("Icon", icon);
    registry.register("IconText", icon_text);
    registry.register("ImageText", image_text);
    registry.register("ImageTextLarge", image_text_large);
    registry.register("SnippetCardItem", snippet_card_item);
    registry.register("SnippetCardBlock", snippet_card_block);
    registry.register("OverviewCardItem", overview_card_item);
    registry.register("OverviewCardBlock", overview_card_block);
    registry.register("ContextCardItem", context_card_item);
    registry.register("ContextCardBlock", context_card_block);
    registry.register("CompositeCardItem", composite_card_item);
    registry.register("CompositeCardBlock", composite_card_block);
    registry.register("VisualCardItem", visual_card_item);
    registry.register("VisualCardBlock", visual_card_block);
    // MetricIndicatorInline is registered in data.rs; not repeated here.
}

// ---------------------------------------------------------------------------
// Icon

fn icon(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let name = props.text("name").unwrap_or_default();
    let category = props.text("category");
    icon_element(&name, category.as_deref(), &*rcx.cx, None, None)
}

/// Build the glyph for a kebab-case Lucide `name`. Candidates are the name
/// itself, then its category's icon, then `circle-dot` (OpenUI's fallback
/// chain); a candidate counts only if the host asset source can load it.
/// When nothing loads, a monogram box keeps the slot visible.
fn icon_element(
    name: &str,
    category: Option<&str>,
    app: &gpui::App,
    size_px: Option<f32>,
    color: Option<u32>,
) -> AnyElement {
    let resolved = normalize_icon_name(name);
    if resolved.is_empty() {
        return monogram_box("?", size_px.unwrap_or(20.0), color);
    }
    let exists = |candidate: &str| {
        matches!(
            app.asset_source().load(&format!("icons/{candidate}.svg")),
            Ok(Some(_))
        )
    };
    let chosen = std::iter::once(Some(resolved.as_str()))
        .chain(std::iter::once(category.and_then(category_icon)))
        .flatten()
        .find(|candidate| exists(candidate))
        .or_else(|| exists("circle-dot").then_some("circle-dot"));
    let Some(chosen) = chosen else {
        let initial = resolved
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().collect::<String>())
            .unwrap_or_else(|| "?".to_string());
        return monogram_box(&initial, size_px.unwrap_or(20.0), color);
    };
    let mut glyph = Icon::empty().path(gpui::SharedString::from(format!("icons/{chosen}.svg")));
    if let Some(color) = color {
        glyph = glyph.text_color(gpui::rgb(color));
    }
    if let Some(size) = size_px {
        glyph = glyph.with_size(gpui::px(size));
    }
    glyph.into_any_element()
}

fn normalize_icon_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let trimmed = trimmed.strip_prefix("icons/").unwrap_or(trimmed);
    let trimmed = trimmed.strip_suffix(".svg").unwrap_or(trimmed);
    trimmed
        .trim()
        .to_lowercase()
        .replace('_', "-")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
}

/// Topical fallback icon for a name the catalog lacks (OpenUI semantics).
fn category_icon(category: &str) -> Option<&'static str> {
    Some(match category.trim().to_lowercase().as_str() {
        "accessibility" => "accessibility",
        "account" => "user",
        "animals" => "cat",
        "arrows" => "arrow-right",
        "brands" => "box",
        "buildings" => "building",
        "charts" => "chart-line",
        "communication" => "message-square",
        "connectivity" => "wifi",
        "cursors" => "mouse-pointer",
        "design" => "palette",
        "development" => "code",
        "devices" => "smartphone",
        "emoji" => "smile",
        "entertainment" => "clapperboard",
        "files" => "file",
        "finance" => "dollar-sign",
        "food-beverage" => "utensils",
        "gaming" => "gamepad-2",
        "health" => "heart-pulse",
        "home" => "house",
        "layout" => "layout-grid",
        "mail" => "mail",
        "math" => "calculator",
        "medical" => "heart-pulse",
        "multimedia" => "music",
        "nature" => "tree-pine",
        "navigation" => "map-pin",
        "notifications" => "bell",
        "people" => "users",
        "photography" => "camera",
        "science" => "microscope",
        "seasons" => "sun",
        "security" => "shield",
        "shapes" => "shapes",
        "shopping" => "shopping-cart",
        "social" => "share-2",
        "sports" => "trophy",
        "sustainability" => "leaf",
        "text" => "type",
        "time" => "clock",
        "tools" => "wrench",
        "transportation" => "car",
        "travel" => "plane",
        "weather" => "cloud",
        _ => return None,
    })
}

fn monogram_box(letter: &str, size: f32, color: Option<u32>) -> AnyElement {
    let side = size.max(14.0);
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .w(gpui::px(side))
        .h(gpui::px(side))
        .rounded_md()
        .bg(gpui::rgb(CARD_BG_SUNK))
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .text_sm()
        .text_color(gpui::rgb(color.unwrap_or(TEXT_MUTED)))
        .child(letter.to_string())
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Shared little pieces

fn variant_colors(variant: &str) -> (u32, u32) {
    // (badge bg, glyph fg), hues matching content.rs's callout/tag palette.
    match variant {
        "info" => (0x1d3557, 0x7fb2f0),
        "success" => (0x1e4634, 0x63d68f),
        "warning" => (0x5c4712, 0xf5c542),
        "danger" => (0x5c2230, 0xf27d8d),
        "inverted" => (TEXT_MAIN, CARD_BG_SUNK),
        "filled" => (0x2f6fed, 0xffffff),
        "soft" => (0x2e3348, TEXT_MAIN),
        _ => (CARD_BG_SUNK, TEXT_MAIN),
    }
}

fn icon_px(props: &Props) -> f32 {
    if let Some(n) = props.f64("iconSize") {
        if n > 0.0 {
            return (n as f32).clamp(10.0, 64.0);
        }
    }
    match props.text("iconSize").as_deref() {
        Some("xs") => 14.0,
        Some("s") | Some("sm") => 16.0,
        Some("l") | Some("lg") => 24.0,
        Some("xl") => 32.0,
        _ => 20.0,
    }
}

fn stacked_texts(
    title: Option<String>,
    subtitle: Option<String>,
    bold: bool,
    large: bool,
    centered: bool,
) -> gpui::Div {
    let mut col = div().flex().flex_col().gap_0();
    if centered {
        col = col.items_center();
    }
    if let Some(title) = title.filter(|t| !t.is_empty()) {
        let mut t = div().text_color(gpui::rgb(TEXT_MAIN));
        t = if large { t.text_base() } else { t.text_sm() };
        if bold {
            t = t.font_weight(gpui::FontWeight::SEMIBOLD);
        }
        col = col.child(t.child(title));
    }
    if let Some(subtitle) = subtitle.filter(|s| !s.is_empty()) {
        let mut s = div().text_xs().text_color(gpui::rgb(TEXT_MUTED));
        if large {
            s = s.text_sm();
        }
        col = col.child(s.child(subtitle));
    }
    col
}

fn badge_box(child: AnyElement, side: f32, bg: u32) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .w(gpui::px(side))
        .h(gpui::px(side))
        .rounded_md()
        .bg(gpui::rgb(bg))
        .child(child)
}

/// Square bordered thumbnail frame. Remote loading is a host concern (see
/// module doc); the frame carries the alt text, clipped to the square.
fn thumbnail_frame(alt: &str, src: Option<&str>, side: f32) -> gpui::Div {
    let label = if alt.is_empty() { "Image" } else { alt };
    let mut col = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .gap_1()
        .w(gpui::px(side))
        .h(gpui::px(side))
        .rounded_md()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG_SUNK))
        .overflow_hidden()
        .p_1()
        .child(
            div()
                .text_xs()
                .text_color(gpui::rgb(TEXT_MAIN))
                .child(label.to_string()),
        );
    if side >= 100.0 {
        if let Some(src) = src.filter(|s| !s.is_empty()) {
            col = col.child(
                div()
                    .text_xs()
                    .text_color(gpui::rgb(TEXT_MUTED))
                    .child(src.to_string()),
            );
        }
    }
    col
}

/// Full-width image area of a fixed height (banner / card background).
fn image_area(alt: &str, src: Option<&str>, height: f32) -> gpui::Div {
    let label = if alt.is_empty() { "Image" } else { alt };
    let mut col = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .w_full()
        .h(gpui::px(height))
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG_SUNK))
        .overflow_hidden()
        .p_3()
        .child(
            div()
                .text_sm()
                .text_color(gpui::rgb(TEXT_MAIN))
                .child(label.to_string()),
        );
    if let Some(src) = src.filter(|s| !s.is_empty()) {
        col = col.child(
            div()
                .text_xs()
                .text_color(gpui::rgb(TEXT_MUTED))
                .child(src.to_string()),
        );
    }
    col
}

fn card_col() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .rounded_lg()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG))
}

fn card_row() -> gpui::Div {
    div()
        .flex()
        .flex_row()
        .rounded_lg()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG))
}

// ---------------------------------------------------------------------------
// IconText / ImageText(ImageLarge)

fn icon_text(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let title = props.text("title");
    let subtitle = props.text("subtitle");
    let bold = props.boolean("bold").unwrap_or(false);
    let vertical = props.text("layout").as_deref() == Some("vertical");
    let (badge_bg, glyph_fg) =
        variant_colors(props.text("iconVariant").as_deref().unwrap_or("neutral"));
    let glyph_px = icon_px(&props);
    // `icon` is an Icon element by signature; a plain string is taken as
    // the icon name. Element takes precedence when both arrived.
    let icon_element = props.element("icon");
    let icon_name = props.text("icon");
    let badge: Option<AnyElement> = match (icon_element, icon_name) {
        (Some(icon_el), _) => {
            let segment = icon_el
                .statement
                .clone()
                .unwrap_or_else(|| "icon".to_string());
            Some(rcx.render(&icon_el, &segment))
        }
        (None, Some(name)) if !name.trim().is_empty() => {
            Some(icon_element_glyph(&name, glyph_px, glyph_fg, &*rcx.cx))
        }
        _ => None,
    };

    let mut root = if vertical {
        div().flex().flex_col().items_center().gap_2()
    } else {
        div().flex().flex_row().items_center().gap_2()
    };
    if let Some(badge) = badge {
        // For a string icon the glyph already carries size+color; for a
        // dispatched Icon element the variant only tints the badge, so the
        // box grows with iconSize and the glyph keeps its default size.
        root = root.child(badge_box(badge, glyph_px + 12.0, badge_bg));
    }
    let texts = stacked_texts(title, subtitle, bold, false, vertical);
    root = if vertical {
        root.child(texts)
    } else {
        root.child(div().flex_1().child(texts))
    };
    root.into_any_element()
}

/// Small adapter so `icon_text` reads `rcx.cx` (a `&mut Context`, which
/// derefs to `App`) without spelling the dereference at the call site.
fn icon_element_glyph(name: &str, size: f32, color: u32, app: &gpui::App) -> AnyElement {
    icon_element(name, None, app, Some(size), Some(color))
}

fn image_frame_px(props: &Props) -> f32 {
    match props.f64("imageSize") {
        Some(n) if n > 0.0 => (n as f32).clamp(20.0, 280.0),
        _ => 56.0,
    }
}

fn image_text(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let alt = props.text("alt").unwrap_or_default();
    let src = props.text("src");
    let title = props.text("title");
    let subtitle = props.text("subtitle");
    let bold = props.boolean("bold").unwrap_or(false);
    let vertical = props.text("layout").as_deref() == Some("vertical");
    let frame = thumbnail_frame(&alt, src.as_deref(), image_frame_px(&props));
    let texts = stacked_texts(title, subtitle, bold, false, false);
    let mut root = if vertical {
        div().flex().flex_col().items_start().gap_2()
    } else {
        div().flex().flex_row().items_center().gap_2()
    };
    root = root.child(frame);
    root = if vertical {
        root.child(texts)
    } else {
        root.child(div().flex_1().child(texts))
    };
    root.into_any_element()
}

fn image_text_large(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let alt = props.text("alt").unwrap_or_default();
    let src = props.text("src");
    let title = props.text("title");
    let subtitle = props.text("subtitle");
    let bold = props.boolean("bold").unwrap_or(false);
    let mut root = div().flex().flex_col().gap_2();
    root = root.child(image_area(&alt, src.as_deref(), 140.0).rounded_lg());
    root = root.child(stacked_texts(title, subtitle, bold, true, false));
    root.into_any_element()
}

// ---------------------------------------------------------------------------
// Items

fn snippet_card_item(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let lhs = rcx.child(el, "lhs");
    let rhs = rcx.child(el, "rhs");
    let mut row = card_row().items_center().gap_3().p_3();
    if let Some(lhs) = lhs {
        row = row.child(div().flex_1().child(lhs));
    }
    if let Some(rhs) = rhs {
        row = row.child(rhs);
    }
    row.into_any_element()
}

fn overview_card_item(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let top = rcx.child(el, "top");
    let bottom = rcx.child(el, "bottom");
    let mut col = card_col().gap_2().p_3();
    if let Some(top) = top {
        col = col.child(top);
    }
    if let Some(bottom) = bottom {
        col = col.child(bottom);
    }
    col.into_any_element()
}

fn parse_hex_color(raw: &str) -> Option<u32> {
    let hex = raw.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

fn context_card_item(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let title_text = props.text("title");
    let body_text = props.text("body");
    let bg_image_src = props.text("bgImageSrc");
    let bg_image_alt = props.text("bgImageAlt").unwrap_or_default();
    let bg_raw = props.text("bgColor").unwrap_or_default();
    let bg = if bg_raw == "gray" || bg_raw == "grey" {
        CARD_BG_SUNK
    } else {
        parse_hex_color(&bg_raw).unwrap_or(CARD_BG)
    };

    let mut col = card_col().gap_2().p_3().bg(gpui::rgb(bg));
    if bg_image_src.is_some() {
        col = col.child(image_area(&bg_image_alt, bg_image_src.as_deref(), 96.0).rounded_md());
    }
    // Title may be a plain string or a Tag element (dispatched as such).
    if let Some(title) = title_text.filter(|t| !t.is_empty()) {
        col = col.child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(TEXT_MAIN))
                .child(title),
        );
    } else if let Some(title) = rcx.child(el, "title") {
        col = col.child(title);
    }
    if let Some(body) = body_text.filter(|b| !b.is_empty()) {
        col = col.child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(TEXT_MAIN))
                .child(body),
        );
    } else if let Some(body) = rcx.child(el, "body") {
        col = col.child(body);
    }
    col.into_any_element()
}

fn composite_card_item(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let header = rcx.child(el, "header");
    let body = rcx.children(el, "body");
    // Footer arrives as a map: {price?: element, button?: element}.
    let footer_map = match props.get("footer") {
        Some(Value::Map(map)) => Some(map.clone()),
        _ => None,
    };
    let footer_element = if footer_map.is_none() {
        rcx.child(el, "footer")
    } else {
        None
    };

    let mut col = card_col().gap_3().p_3();
    if let Some(header) = header {
        col = col.child(header);
    }
    for part in body {
        col = col.child(part);
    }
    if let Some(footer) = footer_map {
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3();
        let mut any = false;
        if let Some(price) = footer.get("price") {
            if let Some(price) = rcx.value_to_element(price, "footer.price") {
                row = row.child(price);
                any = true;
            }
        }
        if let Some(button) = footer.get("button") {
            if let Some(button) = rcx.value_to_element(button, "footer.button") {
                row = row.child(button);
                any = true;
            }
        }
        if any {
            col = col.child(row);
        }
    } else if let Some(footer) = footer_element {
        col = col.child(footer);
    }
    col.into_any_element()
}

fn visual_card_item(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let bg_src = props.text("bgImageSrc");
    let bg_alt = props.text("bgImageAlt").unwrap_or_default();
    let tag = rcx.child(el, "tag");
    let body = rcx.child(el, "body");

    let mut card = div()
        .flex()
        .flex_col()
        .relative()
        .overflow_hidden()
        .rounded_lg()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG_SUNK));
    if bg_src.is_some() || !bg_alt.is_empty() {
        card = card.child(image_area(&bg_alt, bg_src.as_deref(), 120.0));
    }
    if let Some(tag) = tag {
        card = card.child(
            div()
                .absolute()
                .top(gpui::px(8.0))
                .left(gpui::px(8.0))
                .child(tag),
        );
    }
    if let Some(body) = body {
        card = card.child(div().p_3().bg(gpui::rgb(CARD_BG)).child(body));
    }
    card.into_any_element()
}

// ---------------------------------------------------------------------------
// Blocks

fn block_gap(el: &Element) -> f32 {
    let props = Props::of(el);
    if let Some(n) = props.f64("gap") {
        if n >= 0.0 {
            return n as f32;
        }
    }
    match props.text("gap") {
        Some(name) => gap_px(Some(&name)),
        None => 12.0,
    }
}

/// Best-effort human label for a block action: the first item's title,
/// found shallowly through title/text props and the usual slot props.
fn first_item_label(item: &Element) -> String {
    fn probe(el: &Element, depth: usize) -> Option<String> {
        if depth == 0 {
            return None;
        }
        let props = Props::of(el);
        if let Some(title) = props.text("title").filter(|t| !t.is_empty()) {
            return Some(title);
        }
        if let Some(text) = props.text("text").filter(|t| !t.is_empty()) {
            return Some(text);
        }
        for slot in ["lhs", "top", "header", "title"] {
            if let Some(child) = props.element(slot) {
                if let Some(found) = probe(&child, depth - 1) {
                    return Some(found);
                }
            }
        }
        if let Some(first) = props.elements("body").into_iter().next() {
            if let Some(found) = probe(&first, depth - 1) {
                return Some(found);
            }
        }
        None
    }
    probe(item, 3).unwrap_or_else(|| "Open".to_string())
}

/// Shared `*CardBlock` layout. `layout: "grid"` (default) wraps items at a
/// 220px minimum width; `"carousel"` shows only the first item with a
/// `1 / N` caption (no prev/next controls in this renderer). `responsive`
/// is accepted for signature compatibility — wrapping is the responsive
/// behavior here. A block `action` plan attaches to the single item's
/// container when the block holds exactly one item; with several items a
/// shared handler would mis-attribute clicks (and fight nested buttons),
/// so it is skipped rather than attached to the whole block.
fn render_block(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let layout = props.text("layout").unwrap_or_else(|| "grid".to_string());
    let plan = props.plan("action");
    let items = props.elements("items");
    if items.is_empty() {
        return placeholder(260.0, 64.0).into_any_element();
    }
    let gap = block_gap(el);
    let block_key = rcx.key();
    let single_action = plan.is_some() && items.len() == 1;
    let label = if plan.is_some() {
        first_item_label(&items[0])
    } else {
        String::new()
    };
    let render_item = |rcx: &mut RenderCx, item: &Element, index: usize| -> AnyElement {
        rcx.render(item, &format!("items.{index}"))
    };

    if layout == "carousel" {
        let first = render_item(rcx, &items[0], 0);
        let wrap: AnyElement = if single_action {
            let clickable = div()
                .w_full()
                .id(format!("{block_key}.items.0.action"))
                .cursor_pointer()
                .child(first);
            rcx.attach_click(clickable, &label, plan.clone())
                .into_any_element()
        } else {
            div().w_full().child(first).into_any_element()
        };
        let mut col = div().flex().flex_col().gap_2();
        col = col.child(wrap);
        col = col.child(
            div()
                .text_xs()
                .text_color(gpui::rgb(TEXT_MUTED))
                .child(format!("1 / {}", items.len())),
        );
        return col.into_any_element();
    }

    let mut grid = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(gpui::px(gap));
    for (i, item) in items.iter().enumerate() {
        let rendered = render_item(rcx, item, i);
        let cell: AnyElement = if single_action && i == 0 {
            let clickable = div()
                .flex_1()
                .min_w(gpui::px(220.0))
                .id(format!("{block_key}.items.0.action"))
                .cursor_pointer()
                .child(rendered);
            rcx.attach_click(clickable, &label, plan.clone())
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_w(gpui::px(220.0))
                .child(rendered)
                .into_any_element()
        };
        grid = grid.child(cell);
    }
    grid.into_any_element()
}

fn snippet_card_block(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    render_block(el, rcx)
}

fn overview_card_block(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    render_block(el, rcx)
}

fn context_card_block(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    render_block(el, rcx)
}

fn composite_card_block(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    render_block(el, rcx)
}

fn visual_card_block(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    render_block(el, rcx)
}
