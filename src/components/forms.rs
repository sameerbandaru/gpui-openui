//! Forms: Form, FormControl, Label, text inputs, and the choice/range
//! controls (Select, DatePicker, Slider, checkbox/radio/switch groups,
//! Chips, OptionCards), plus their standalone item rows.
//!
//! Values live in the runtime, never only in a widget: a control bound to
//! `$name` reads/writes that state variable, any other reads/writes field
//! `name` of its enclosing form (`field` / `set_field` / `write` on the
//! view). Widgets hold only view state (text cursor, an open select list)
//! and follow the runtime; nothing writes to the runtime during render.
//!
//! Validation (`rules` is a Map) is deterministic from the current value:
//! required/email/url/numeric/min/max/minLength/maxLength are checked in
//! `FormControl`, which shows the first error under the field. `pattern`
//! (regex) is intentionally not supported. Limitations: there is no
//! touched/blur tracking — a required error appears once the field carries
//! a value (`""`, a list, a map) but not while it is still null, and other
//! rules only fire on non-empty values. DatePicker has no calendar: it
//! offers Today / +1 day buttons only.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter,
    InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, div,
};
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use openui_lang::{Element, Map, Value};

use crate::components::{BORDER, CARD_BG_SUNK, TEXT_MAIN, TEXT_MUTED};
use crate::props::{Props, fmt_num};
use crate::registry::{Registry, RenderCx};
use crate::view::OpenUiView;

const ACCENT: u32 = 0x2f6fed;
const ERROR_TEXT: u32 = 0xf27d8d;
const BUTTON_BG: u32 = 0x2a2f45;
const BUTTON_BORDER: u32 = 0x4a5170;

pub fn register(registry: &mut Registry) {
    registry.register("Form", form);
    registry.register("FormControl", form_control);
    registry.register("Label", label);
    registry.register("Input", input);
    registry.register("TextArea", text_area);
    registry.register("Select", select);
    registry.register("SelectItem", select_item);
    registry.register("DatePicker", date_picker);
    registry.register("Slider", slider);
    registry.register("CheckBoxGroup", check_box_group);
    registry.register("CheckBoxItem", check_box_item);
    registry.register("RadioGroup", radio_group);
    registry.register("RadioItem", radio_item);
    registry.register("SwitchGroup", switch_group);
    registry.register("SwitchItem", switch_item);
    registry.register("Chips", chips);
    registry.register("ChipItem", chip_item);
    registry.register("OptionCards", option_cards);
    registry.register("OptionCard", option_card);
}

// MARK: shared field plumbing

/// Where a control's value lives: a `$binding`, else a form field.
#[derive(Clone)]
struct Dest {
    view: Entity<OpenUiView>,
    form: Option<String>,
    name: Option<String>,
    binding: Option<String>,
    component: &'static str,
}

impl Dest {
    fn of(el: &Element, component: &'static str, rcx: &RenderCx) -> Option<Dest> {
        let props = Props::of(el);
        let binding = props.bound("value");
        let name = props.text("name");
        if binding.is_none() && name.is_none() {
            return None;
        }
        Some(Dest {
            view: rcx.entity(),
            form: rcx.form.clone(),
            name,
            binding,
            component,
        })
    }

    fn set(&self, value: Value, cx: &mut App) {
        match (&self.binding, &self.name) {
            (Some(var), _) => {
                let view = self.view.clone();
                let var = var.clone();
                view.update(cx, |v, cx| v.write(&var, value, cx));
            }
            (None, Some(name)) => {
                let view = self.view.clone();
                let form = self.form.clone();
                let name = name.clone();
                let component = self.component;
                view.update(cx, |v, cx| {
                    v.set_field(form.as_deref(), component, &name, value, cx)
                });
            }
            (None, None) => {}
        }
    }
}

/// The runtime value of a control: its `$binding`, else its form field.
fn stored_value(el: &Element, rcx: &RenderCx) -> Value {
    let props = Props::of(el);
    if props.bound("value").is_some() {
        return rcx.bound_value(el, "value").unwrap_or(Value::Null);
    }
    match props.text("name") {
        Some(name) => rcx.field(rcx.form.as_deref(), &name),
        None => Value::Null,
    }
}

/// What a control shows: the stored value, else the written `value` /
/// `defaultValue` (display only — never written during render).
fn display_value(el: &Element, rcx: &RenderCx) -> Value {
    let stored = stored_value(el, rcx);
    if !stored.is_null() {
        return stored;
    }
    let props = Props::of(el);
    if let Some(v) = props.get("value").filter(|v| !matches!(v, Value::Bind(_))) {
        return v.clone();
    }
    props.get("defaultValue").cloned().unwrap_or(Value::Null)
}

/// What validation checks: the stored value, else a written fallback.
fn validation_value(el: &Element, rcx: &RenderCx) -> Value {
    let stored = stored_value(el, rcx);
    if !stored.is_null() {
        return stored;
    }
    // Toggle groups build their map from item defaults; while unset there
    // is no value context yet, so required stays quiet (see below).
    if matches!(el.name.as_str(), "CheckBoxGroup" | "SwitchGroup") {
        return Value::Null;
    }
    display_value(el, rcx)
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Num(n)) => *n != 0.0,
        Some(Value::Str(s)) => !s.is_empty() && s != "false",
        Some(_) => true,
        None => false,
    }
}

fn rules_num(rules: &Map, name: &str) -> Option<f64> {
    match rules.get(name) {
        Some(Value::Num(n)) => Some(*n),
        Some(Value::Str(s)) => s.trim().parse().ok(),
        _ => None,
    }
}

/// First validation error for `value` under `rules`, if any. `pattern`
/// (regex) rules are skipped rather than faked.
fn validation_error(value: &Value, rules: &Value) -> Option<String> {
    let Value::Map(rules) = rules else {
        return None;
    };
    if truthy(rules.get("required")) {
        let empty = match value {
            Value::Null => true,
            Value::Str(s) => s.trim().is_empty(),
            Value::List(items) => items.is_empty(),
            Value::Map(m) => m.values().all(|v| !matches!(v, Value::Bool(true))),
            _ => false,
        };
        if empty {
            // Quiet while the field is still null (never arrived / never
            // touched); shown once it carries a value context.
            return match value {
                Value::Null => None,
                _ => Some("This field is required".to_string()),
            };
        }
    }
    let text = Props::value_text(value).unwrap_or_default();
    if matches!(value, Value::Null | Value::List(_) | Value::Map(_)) || text.is_empty() {
        return None;
    }
    if truthy(rules.get("email")) && !(text.contains('@') && text.contains('.')) {
        return Some("Enter a valid email address".to_string());
    }
    if truthy(rules.get("url")) && !(text.starts_with("http://") || text.starts_with("https://")) {
        return Some("Enter a valid URL".to_string());
    }
    let parsed = text.trim().parse::<f64>().ok();
    if truthy(rules.get("numeric")) && parsed.is_none() {
        return Some("Enter a number".to_string());
    }
    if let (Some(min), Some(n)) = (rules_num(rules, "min"), parsed) {
        if n < min {
            return Some(format!("Must be at least {}", fmt_num(min)));
        }
    }
    if let (Some(max), Some(n)) = (rules_num(rules, "max"), parsed) {
        if n > max {
            return Some(format!("Must be at most {}", fmt_num(max)));
        }
    }
    let len = text.chars().count() as f64;
    if let Some(min_len) = rules_num(rules, "minLength") {
        if len < min_len {
            return Some(format!("Must be at least {} characters", fmt_num(min_len)));
        }
    }
    if let Some(max_len) = rules_num(rules, "maxLength") {
        if len > max_len {
            return Some(format!("Must be at most {} characters", fmt_num(max_len)));
        }
    }
    // `pattern` intentionally unsupported: no regex engine here.
    None
}

fn rules_required(el: &Element) -> bool {
    match Props::of(el).get("rules") {
        Some(Value::Map(m)) => truthy(m.get("required")),
        _ => false,
    }
}

// MARK: small shared styles

fn label_div(text: String) -> gpui::Div {
    div()
        .text_sm()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(gpui::rgb(TEXT_MAIN))
        .child(text)
}

fn hint_div(text: String) -> gpui::Div {
    div()
        .text_xs()
        .text_color(gpui::rgb(TEXT_MUTED))
        .child(text)
}

fn error_div(text: String) -> gpui::Div {
    div()
        .text_xs()
        .text_color(gpui::rgb(ERROR_TEXT))
        .child(text)
}

/// A read-back box showing a control's current value (Select, DatePicker).
fn value_box(id: String, text: String) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .w_full()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG_SUNK))
        .text_sm()
        .text_color(gpui::rgb(TEXT_MAIN))
        .child(text)
        .child(
            div()
                .text_xs()
                .text_color(gpui::rgb(TEXT_MUTED))
                .child("\u{25be}"),
        )
}

fn small_button(id: String, label: &str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(gpui::rgb(BUTTON_BORDER))
        .bg(gpui::rgb(BUTTON_BG))
        .cursor_pointer()
        .text_xs()
        .text_color(gpui::rgb(TEXT_MAIN))
        .child(label.to_string())
}

fn desc_div(text: &str) -> gpui::Div {
    div()
        .text_xs()
        .text_color(gpui::rgb(TEXT_MUTED))
        .child(text.to_string())
}

// MARK: Form / FormControl / Label

fn form(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let name = Props::of(el).text("name").unwrap_or_default();
    let form_name = if name.is_empty() { None } else { Some(name) };
    let (fields, buttons) = rcx.with_form(form_name, |rcx| {
        let fields = rcx.children(el, "fields");
        let buttons = match rcx.child(el, "buttons") {
            Some(b) => Some(b),
            None => {
                let list = rcx.children(el, "buttons");
                if list.is_empty() {
                    None
                } else {
                    let mut row = div().flex().flex_row().gap_2();
                    for b in list {
                        row = row.child(b);
                    }
                    Some(row.into_any_element())
                }
            }
        };
        (fields, buttons)
    });
    let mut col = div().flex().flex_col().gap_4().w_full();
    for f in fields {
        col = col.child(f);
    }
    if let Some(b) = buttons {
        col = col.child(b);
    }
    col.into_any_element()
}

fn form_control(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let input_el = props.element("input");
    let (error, required) = match &input_el {
        Some(i) => {
            let err = Props::of(i)
                .get("rules")
                .and_then(|r| validation_error(&validation_value(i, rcx), r));
            (err, rules_required(i))
        }
        None => (None, false),
    };
    let mut col = div().flex().flex_col().gap_2().w_full();
    if let Some(text) = props.text("label") {
        let mut row = div().flex().flex_row().gap_1().child(label_div(text));
        if required {
            row = row.child(div().text_sm().text_color(gpui::rgb(ERROR_TEXT)).child("*"));
        }
        col = col.child(row);
    }
    if let Some(ctrl) = rcx.child(el, "input") {
        col = col.child(ctrl);
    }
    match error {
        Some(e) => col = col.child(error_div(e)),
        None => {
            if let Some(hint) = props.text("hint") {
                col = col.child(hint_div(hint));
            }
        }
    }
    col.into_any_element()
}

fn label(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    match Props::of(el).text("text") {
        Some(t) => label_div(t).into_any_element(),
        None => div().into_any_element(),
    }
}

// MARK: Input / TextArea (gpui-component editing engine)

trait TextWidget: EventEmitter<InputEvent> + Sized + 'static {
    type Shape: Copy + PartialEq + 'static;
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self;
    fn value(&self) -> SharedString;
    fn set_value(&mut self, value: SharedString, window: &mut Window, cx: &mut Context<Self>);
    fn set_placeholder(
        &mut self,
        placeholder: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    fn reshape(&mut self, shape: Self::Shape, window: &mut Window, cx: &mut Context<Self>);
}

impl TextWidget for InputState {
    type Shape = bool;
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        InputState::new(window, cx)
    }
    fn value(&self) -> SharedString {
        self.value()
    }
    fn set_value(&mut self, value: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.set_value(value, window, cx);
    }
    fn set_placeholder(
        &mut self,
        placeholder: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_placeholder(placeholder, window, cx);
    }
    fn reshape(&mut self, password: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.set_masked(password, window, cx);
    }
}

const MAX_ROWS: usize = 12;

impl TextWidget for TextareaState {
    type Shape = usize;
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        TextareaState::new(window, cx)
    }
    fn value(&self) -> SharedString {
        self.value()
    }
    fn set_value(&mut self, value: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.set_value(value, window, cx);
    }
    fn set_placeholder(
        &mut self,
        placeholder: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_placeholder(placeholder, window, cx);
    }
    fn reshape(&mut self, rows: usize, _: &mut Window, cx: &mut Context<Self>) {
        self.set_auto_grow(rows, MAX_ROWS, cx);
    }
}

/// View state of one text control: the widget entity plus where it reports.
/// `synced` is the runtime's value when the widget last matched it, so a
/// re-parse only pushes into the widget when the runtime moved away from
/// what the person typed (never overwriting typing mid-stream).
struct TextField<W: TextWidget> {
    widget: Entity<W>,
    dest: Option<Dest>,
    synced: SharedString,
    placeholder: SharedString,
    shape: Option<W::Shape>,
    _events: Subscription,
}

impl<W: TextWidget> TextField<W> {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let widget = cx.new(|cx| W::new(window, cx));
        let events = cx.subscribe(&widget, |this: &mut Self, _, event: &InputEvent, cx| {
            this.on_event(event, cx)
        });
        TextField {
            widget,
            dest: None,
            synced: SharedString::default(),
            placeholder: SharedString::default(),
            shape: None,
            _events: events,
        }
    }

    fn on_event(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        // Only Change reaches the runtime; Focus/Blur/Enter change nothing
        // here (validation is derived from the value at render time).
        if !matches!(event, InputEvent::Change) {
            return;
        }
        let Some(dest) = self.dest.clone() else {
            return;
        };
        let text = self.widget.read(cx).value();
        self.synced = text.clone();
        dest.set(Value::Str(text.to_string()), cx);
    }

    fn sync(
        &mut self,
        dest: Option<Dest>,
        value: SharedString,
        placeholder: SharedString,
        shape: W::Shape,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.dest = dest;
        if value != self.synced {
            self.synced = value.clone();
            if self.widget.read(cx).value() != value {
                let value = value.clone();
                self.widget
                    .update(cx, |w, cx| w.set_value(value, window, cx));
            }
        }
        if placeholder != self.placeholder {
            self.placeholder = placeholder.clone();
            self.widget.update(cx, |w, cx| {
                w.set_placeholder(placeholder.clone(), window, cx)
            });
        }
        if self.shape.replace(shape) != Some(shape) {
            self.widget.update(cx, |w, cx| w.reshape(shape, window, cx));
        }
    }
}

fn text_field<W: TextWidget>(
    el: &Element,
    component: &'static str,
    shape: W::Shape,
    rcx: &mut RenderCx,
) -> Entity<W> {
    let dest = Dest::of(el, component, rcx);
    let value: SharedString = Props::value_text(&display_value(el, rcx))
        .unwrap_or_default()
        .into();
    let placeholder: SharedString = Props::of(el).text("placeholder").unwrap_or_default().into();
    let state = rcx.use_state(TextField::<W>::new);
    let window = &mut *rcx.window;
    state.update(rcx.cx, |s, cx| {
        s.sync(dest, value, placeholder, shape, window, cx);
        s.widget.clone()
    })
}

fn input(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let password = Props::of(el).text("type").as_deref() == Some("password");
    let widget = text_field::<InputState>(el, "Input", password, rcx);
    if password {
        Input::new(&widget).mask_toggle().into_any_element()
    } else {
        Input::new(&widget).into_any_element()
    }
}

fn text_area(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let rows = Props::of(el)
        .f64("rows")
        .filter(|r| *r >= 1.0)
        .map(|r| (r as usize).min(MAX_ROWS))
        .unwrap_or(3);
    let area = text_field::<TextareaState>(el, "TextArea", rows, rcx);
    Textarea::new(&area).w_full().into_any_element()
}

// MARK: item-list helpers (parents read item props directly)

struct ItemData {
    value: String,
    label: String,
    element: Option<Element>,
}

impl ItemData {
    fn prop_text(&self, name: &str) -> Option<String> {
        self.element.as_ref().and_then(|e| Props::of(e).text(name))
    }
    fn prop_bool(&self, name: &str) -> Option<bool> {
        self.element
            .as_ref()
            .and_then(|e| Props::of(e).boolean(name))
    }
    fn icon_text(&self) -> Option<String> {
        if let Some(s) = self.prop_text("icon") {
            if !s.is_empty() {
                return Some(s);
            }
        }
        let icon = self
            .element
            .as_ref()
            .and_then(|e| Props::of(e).element("icon"))?;
        let name = Props::of(&icon)
            .text("name")
            .or_else(|| Props::of(&icon).text("icon"));
        name.filter(|s| !s.is_empty())
    }
}

/// `items` entries as (value, label) pairs, from elements or bare scalars.
fn collect_items(el: &Element) -> Vec<ItemData> {
    let mut out = Vec::new();
    let props = Props::of(el);
    let Some(items) = props.list("items") else {
        return out;
    };
    for item in items {
        match item {
            Value::Element(e) => {
                let e = (**e).clone();
                let p = Props::of(&e);
                let Some(value) = p.text("value").filter(|v| !v.is_empty()) else {
                    continue;
                };
                let label = p
                    .text("label")
                    .or_else(|| p.text("title"))
                    .filter(|l| !l.is_empty())
                    .unwrap_or_else(|| value.clone());
                out.push(ItemData {
                    value,
                    label,
                    element: Some(e),
                });
            }
            v => {
                if let Some(s) = Props::value_text(v).filter(|s| !s.is_empty()) {
                    out.push(ItemData {
                        value: s.clone(),
                        label: s,
                        element: None,
                    });
                }
            }
        }
    }
    out
}

struct ToggleData {
    name: String,
    label: String,
    desc: Option<String>,
    on: bool,
}

/// Toggle items (checkbox/switch) named, with on/off from the stored map
/// else each item's `defaultChecked` (display only until clicked).
fn collect_toggles(el: &Element, rcx: &RenderCx) -> Vec<ToggleData> {
    let stored = stored_value(el, rcx);
    let stored_map = match &stored {
        Value::Map(m) => Some(m.clone()),
        _ => None,
    };
    let mut out = Vec::new();
    for item in Props::of(el).elements("items") {
        let p = Props::of(&item);
        let Some(name) = p.text("name") else {
            continue;
        };
        let on = match stored_map.as_ref().and_then(|m| m.get(&name)) {
            Some(Value::Bool(b)) => *b,
            _ => p.boolean("defaultChecked").unwrap_or(false),
        };
        out.push(ToggleData {
            label: p.text("label").unwrap_or_else(|| name.clone()),
            name,
            desc: p.text("description").filter(|d| !d.is_empty()),
            on,
        });
    }
    out
}

fn toggles_map(items: &[ToggleData]) -> Value {
    let mut m = Map::new();
    for it in items {
        m.insert(it.name.clone(), Value::Bool(it.on));
    }
    Value::Map(m)
}

/// Selection strings from a stored/default value (Str or List of scalars).
fn selection_strings(v: &Value) -> Vec<String> {
    match v {
        Value::Str(s) if !s.is_empty() => vec![s.clone()],
        Value::List(items) => items
            .iter()
            .filter_map(Props::value_text)
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn selection_of(el: &Element, rcx: &RenderCx) -> Vec<String> {
    selection_strings(&display_value(el, rcx))
}

fn multiple_of(el: &Element, default_multiple: bool) -> bool {
    match Props::of(el).text("type").as_deref() {
        Some("multiple") => true,
        Some("single") => false,
        _ => default_multiple,
    }
}

/// Next stored value for a Chips/OptionCards click on `value`.
fn next_selection(el: &Element, rcx: &RenderCx, value: &str) -> Value {
    let multiple = multiple_of(el, el.name == "Chips");
    let mut selected = selection_of(el, rcx);
    if selected.iter().any(|s| s == value) {
        selected.retain(|s| s != value);
    } else if multiple {
        selected.push(value.to_string());
    } else {
        selected = vec![value.to_string()];
    }
    if multiple {
        Value::List(selected.into_iter().map(Value::Str).collect())
    } else {
        selected.into_iter().next().map_or(Value::Null, Value::Str)
    }
}

// MARK: Select (custom inline dropdown)

struct OpenState {
    open: bool,
}

fn select(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let dest = Dest::of(el, "Select", rcx);
    let items = collect_items(el);
    let cur = Props::value_text(&display_value(el, rcx)).filter(|s| !s.is_empty());
    let shown = items
        .iter()
        .find(|it| cur.as_deref() == Some(it.value.as_str()))
        .map(|it| it.label.clone())
        .or_else(|| cur.clone())
        .unwrap_or_else(|| {
            props
                .text("placeholder")
                .unwrap_or_else(|| "Select...".to_string())
        });
    let state = rcx.use_state(|_, _| OpenState { open: false });
    let open = state.read(rcx.cx).open;
    let key = rcx.key();
    let mut col = div().flex().flex_col().gap_1().w_full();
    let toggle_state = state.clone();
    let box_el = value_box(format!("{key}.box"), shown).on_click(
        move |_: &ClickEvent, _: &mut Window, app: &mut App| {
            toggle_state.update(app, |s, cx| {
                s.open = !s.open;
                cx.notify();
            });
        },
    );
    col = col.child(box_el);
    if open {
        let mut list = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .bg(gpui::rgb(CARD_BG_SUNK));
        for (i, item) in items.iter().enumerate() {
            let selected = cur.as_deref() == Some(item.value.as_str());
            let dest_i = dest.clone();
            let close_state = state.clone();
            let value = Value::Str(item.value.clone());
            let label_text = if selected {
                format!("{}\u{2713}", item.label)
            } else {
                item.label.clone()
            };
            let row = div()
                .id(format!("{key}.item.{i}"))
                .flex()
                .flex_row()
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .text_sm()
                .text_color(gpui::rgb(TEXT_MAIN))
                .child(label_text)
                .on_click(move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                    close_state.update(app, |s, cx| {
                        s.open = false;
                        cx.notify();
                    });
                    if let Some(d) = &dest_i {
                        d.set(value.clone(), app);
                    }
                });
            list = list.child(row);
        }
        col = col.child(list);
    }
    col.into_any_element()
}

fn select_item(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let p = Props::of(el);
    let value = p.text("value").unwrap_or_default();
    let label = p.text("label").unwrap_or_else(|| value.clone());
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG_SUNK))
        .text_sm()
        .text_color(gpui::rgb(TEXT_MAIN))
        .child(label);
    if !value.is_empty() {
        row = row.child(hint_div(value));
    }
    row.into_any_element()
}

// MARK: DatePicker (no calendar — Today / +1 day only)

fn days_from_civil(y0: i64, m: u32, d: u32) -> i64 {
    let mut y = y0;
    if m <= 2 {
        y -= 1;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 {
        (m - 3) as i64
    } else {
        (m + 9) as i64
    };
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z0: i64) -> (i64, u32, u32) {
    let z = z0 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn iso_of_days(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn parse_iso_days(s: &str) -> Option<i64> {
    let mut parts = s.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

fn today_days() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|dur| (dur.as_secs() / 86400) as i64)
        .unwrap_or(0)
}

fn date_picker(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let dest = Dest::of(el, "DatePicker", rcx);
    let cur = Props::value_text(&display_value(el, rcx)).filter(|s| !s.is_empty());
    let shown = cur.clone().unwrap_or_else(|| {
        Props::of(el)
            .text("placeholder")
            .unwrap_or_else(|| "Pick a date".to_string())
    });
    let key = rcx.key();
    // NOTE: no calendar popup (out of scope) — Today / +1 day jump buttons.
    let today = iso_of_days(today_days());
    let plus_one = iso_of_days(
        cur.as_deref()
            .and_then(parse_iso_days)
            .unwrap_or_else(today_days)
            + 1,
    );
    let dest_today = dest.clone();
    let today_value = Value::Str(today);
    let dest_plus = dest.clone();
    let plus_value = Value::Str(plus_one);
    let mut col = div().flex().flex_col().gap_2().w_full();
    col = col.child(value_box(format!("{key}.box"), shown));
    let buttons = div()
        .flex()
        .flex_row()
        .gap_2()
        .child(small_button(format!("{key}.today"), "Today").on_click(
            move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                if let Some(d) = &dest_today {
                    d.set(today_value.clone(), app);
                }
            },
        ))
        .child(small_button(format!("{key}.plus1"), "+1 day").on_click(
            move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                if let Some(d) = &dest_plus {
                    d.set(plus_value.clone(), app);
                }
            },
        ));
    col.child(buttons).into_any_element()
}

// MARK: Slider (custom stepper + track)

fn numeric_of(v: &Value) -> Option<f64> {
    match v {
        Value::Num(n) => Some(*n),
        Value::Str(s) => s.trim().parse().ok(),
        Value::List(items) => items.first().and_then(numeric_of),
        _ => None,
    }
}

fn slider(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let dest = Dest::of(el, "Slider", rcx);
    let min = props.f64("min").unwrap_or(0.0);
    let max = props.f64("max").unwrap_or(100.0).max(min);
    let continuous = props.text("variant").as_deref() == Some("continuous");
    let step = if continuous {
        ((max - min) / 20.0).max(f64::MIN_POSITIVE)
    } else {
        props.f64("step").filter(|s| *s > 0.0).unwrap_or(1.0)
    };
    let stored = stored_value(el, rcx);
    let (current, was_list) = match numeric_of(&stored) {
        Some(n) => (n.clamp(min, max), matches!(stored, Value::List(_))),
        None => {
            let disp = display_value(el, rcx);
            (
                numeric_of(&disp).unwrap_or(min).clamp(min, max),
                matches!(disp, Value::List(_)),
            )
        }
    };
    let frac = if max > min {
        (((current - min) / (max - min)).clamp(0.0, 1.0)) as f32
    } else {
        0.0
    };
    let key = rcx.key();
    let label = props.text("label").unwrap_or_default();
    let make_value = |n: f64| -> Value {
        if was_list {
            Value::List(vec![Value::Num(n)])
        } else {
            Value::Num(n)
        }
    };
    let minus_value = make_value((current - step).clamp(min, max));
    let plus_value = make_value((current + step).clamp(min, max));
    let dest_minus = dest.clone();
    let dest_plus = dest.clone();

    let mut col = div().flex().flex_col().gap_2().w_full();
    // Header: label + current value pill.
    let mut header = div()
        .flex()
        .flex_row()
        .justify_between()
        .items_center()
        .gap_2();
    header = header.child(label_div(label));
    header = header.child(
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .bg(gpui::rgb(CARD_BG_SUNK))
            .font_family("Consolas")
            .text_sm()
            .text_color(gpui::rgb(TEXT_MAIN))
            .child(fmt_num(current)),
    );
    col = col.child(header);
    // Stepper row: minus, track fill, plus.
    let track = div()
        .flex_1()
        .h(gpui::px(8.0))
        .rounded_full()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG_SUNK))
        .child(
            div()
                .w(gpui::relative(frac))
                .h_full()
                .rounded_full()
                .bg(gpui::rgb(ACCENT)),
        );
    let stepper = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .w_full()
        .child(small_button(format!("{key}.minus"), "-").on_click(
            move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                if let Some(d) = &dest_minus {
                    d.set(minus_value.clone(), app);
                }
            },
        ))
        .child(track)
        .child(small_button(format!("{key}.plus"), "+").on_click(
            move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                if let Some(d) = &dest_plus {
                    d.set(plus_value.clone(), app);
                }
            },
        ));
    col = col.child(stepper);
    // Bounds.
    let bounds = div()
        .flex()
        .flex_row()
        .justify_between()
        .font_family("Consolas")
        .text_xs()
        .text_color(gpui::rgb(TEXT_MUTED))
        .child(fmt_num(min))
        .child(fmt_num(max));
    col.child(bounds).into_any_element()
}

// MARK: CheckBoxGroup / SwitchGroup (record-of-bools)

fn check_box_indicator(on: bool) -> gpui::Div {
    let mut d = div()
        .w(gpui::px(18.0))
        .h(gpui::px(18.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .border_1()
        .border_color(gpui::rgb(if on { ACCENT } else { BORDER }))
        .bg(gpui::rgb(if on { ACCENT } else { CARD_BG_SUNK }))
        .text_xs()
        .text_color(gpui::rgb(0xffffff));
    if on {
        d = d.child("\u{2713}");
    }
    d
}

fn switch_indicator(on: bool) -> gpui::Div {
    let mut pill = div()
        .w(gpui::px(36.0))
        .h(gpui::px(20.0))
        .flex()
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(gpui::rgb(if on { ACCENT } else { BORDER }))
        .bg(gpui::rgb(if on { ACCENT } else { CARD_BG_SUNK }));
    pill = if on {
        pill.justify_end()
    } else {
        pill.justify_start()
    };
    pill.child(
        div()
            .w(gpui::px(14.0))
            .h(gpui::px(14.0))
            .ml(gpui::px(2.0))
            .mr(gpui::px(2.0))
            .rounded_full()
            .bg(gpui::rgb(TEXT_MAIN)),
    )
}

fn toggle_rows(
    el: &Element,
    rcx: &mut RenderCx,
    component: &'static str,
    switch: bool,
) -> Vec<AnyElement> {
    let dest = Dest::of(el, component, rcx);
    let items = collect_toggles(el, rcx);
    let key = rcx.key();
    let mut rows = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let mut next_items: Vec<ToggleData> = items
            .iter()
            .map(|it| ToggleData {
                name: it.name.clone(),
                label: it.label.clone(),
                desc: it.desc.clone(),
                on: it.on,
            })
            .collect();
        next_items[i].on = !item.on;
        let next = toggles_map(&next_items);
        let dest_i = dest.clone();
        let mut texts = div().flex().flex_col().gap_1().flex_1();
        texts = texts.child(
            div()
                .text_sm()
                .text_color(gpui::rgb(TEXT_MAIN))
                .child(item.label.clone()),
        );
        if let Some(desc) = &item.desc {
            texts = texts.child(desc_div(desc));
        }
        let row = div()
            .id(format!("{key}.item.{i}"))
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .w_full()
            .py_1()
            .cursor_pointer()
            .child(if switch {
                switch_indicator(item.on)
            } else {
                check_box_indicator(item.on)
            })
            .child(texts)
            .on_click(move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                if let Some(d) = &dest_i {
                    d.set(next.clone(), app);
                }
            });
        rows.push(row.into_any_element());
    }
    rows
}

fn check_box_group(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let mut col = div().flex().flex_col().gap_2().w_full();
    for row in toggle_rows(el, rcx, "CheckBoxGroup", false) {
        col = col.child(row);
    }
    col.into_any_element()
}

fn switch_group(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let variant = Props::of(el).text("variant").unwrap_or_default();
    let mut col = div().flex().flex_col().gap_2().w_full();
    col = match variant.as_str() {
        "card" => col
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgb(BORDER)),
        "sunk" => col
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .bg(gpui::rgb(CARD_BG_SUNK)),
        _ => col,
    };
    for row in toggle_rows(el, rcx, "SwitchGroup", true) {
        col = col.child(row);
    }
    col.into_any_element()
}

fn check_box_item(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let p = Props::of(el);
    let on = p.boolean("defaultChecked").unwrap_or(false);
    let mut texts = div().flex().flex_col().gap_1().flex_1();
    let label = p.text("label").unwrap_or_default();
    if !label.is_empty() {
        texts = texts.child(
            div()
                .text_sm()
                .text_color(gpui::rgb(TEXT_MAIN))
                .child(label),
        );
    }
    if let Some(desc) = p.text("description").filter(|d| !d.is_empty()) {
        texts = texts.child(desc_div(&desc));
    }
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .w_full()
        .child(check_box_indicator(on))
        .child(texts)
        .into_any_element()
}

fn switch_item(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let p = Props::of(el);
    let on = p.boolean("defaultChecked").unwrap_or(false);
    let mut texts = div().flex().flex_col().gap_1().flex_1();
    if let Some(label) = p.text("label").filter(|l| !l.is_empty()) {
        texts = texts.child(
            div()
                .text_sm()
                .text_color(gpui::rgb(TEXT_MAIN))
                .child(label),
        );
    }
    if let Some(desc) = p.text("description").filter(|d| !d.is_empty()) {
        texts = texts.child(desc_div(&desc));
    }
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .w_full()
        .child(switch_indicator(on))
        .child(texts)
        .into_any_element()
}

// MARK: RadioGroup

fn radio_group(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let dest = Dest::of(el, "RadioGroup", rcx);
    let items = collect_items(el);
    let cur = Props::value_text(&display_value(el, rcx));
    let key = rcx.key();
    let mut col = div().flex().flex_col().gap_2().w_full();
    for (i, item) in items.iter().enumerate() {
        let selected = cur.as_deref() == Some(item.value.as_str());
        let dest_i = dest.clone();
        let value = Value::Str(item.value.clone());
        let mut circle = div()
            .w(gpui::px(18.0))
            .h(gpui::px(18.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(gpui::rgb(if selected { ACCENT } else { BORDER }))
            .bg(gpui::rgb(CARD_BG_SUNK))
            .text_xs()
            .text_color(gpui::rgb(ACCENT));
        if selected {
            circle = circle.child("\u{25cf}");
        }
        let mut texts = div().flex().flex_col().gap_1().flex_1();
        texts = texts.child(
            div()
                .text_sm()
                .text_color(gpui::rgb(TEXT_MAIN))
                .child(item.label.clone()),
        );
        if let Some(desc) = item.prop_text("description").filter(|d| !d.is_empty()) {
            texts = texts.child(desc_div(&desc));
        }
        let row = div()
            .id(format!("{key}.item.{i}"))
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .w_full()
            .py_1()
            .cursor_pointer()
            .child(circle)
            .child(texts)
            .on_click(move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                if let Some(d) = &dest_i {
                    d.set(value.clone(), app);
                }
            });
        col = col.child(row);
    }
    col.into_any_element()
}

fn radio_item(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let p = Props::of(el);
    let value = p.text("value").unwrap_or_default();
    let label = p.text("label").unwrap_or_else(|| value.clone());
    let mut texts = div().flex().flex_col().gap_1().flex_1();
    texts = texts.child(
        div()
            .text_sm()
            .text_color(gpui::rgb(TEXT_MAIN))
            .child(label),
    );
    if let Some(desc) = p.text("description").filter(|d| !d.is_empty()) {
        texts = texts.child(desc_div(&desc));
    }
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .w_full()
        .child(
            div()
                .w(gpui::px(18.0))
                .h(gpui::px(18.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(gpui::rgb(BORDER))
                .bg(gpui::rgb(CARD_BG_SUNK))
                .text_xs()
                .text_color(gpui::rgb(ACCENT))
                .child("\u{25cb}"),
        )
        .child(texts)
        .into_any_element()
}

// MARK: Chips / OptionCards

fn chips(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let dest = Dest::of(el, "Chips", rcx);
    let items = collect_items(el);
    let selected = selection_of(el, rcx);
    let key = rcx.key();
    let mut row_wrap = div().flex().flex_row().flex_wrap().gap_2().w_full();
    for (i, item) in items.iter().enumerate() {
        let is_selected = selected.iter().any(|s| *s == item.value);
        let disabled = item.prop_bool("disabled").unwrap_or(false);
        let mut chip = div()
            .id(format!("{key}.chip.{i}"))
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .rounded_full()
            .border_1()
            .border_color(gpui::rgb(if is_selected { ACCENT } else { BORDER }))
            .bg(gpui::rgb(if is_selected { 0x1d3557 } else { CARD_BG_SUNK }))
            .text_sm()
            .text_color(gpui::rgb(if disabled { TEXT_MUTED } else { TEXT_MAIN }));
        if let Some(icon) = item.icon_text() {
            chip = chip.child(
                div()
                    .text_xs()
                    .text_color(gpui::rgb(TEXT_MUTED))
                    .child(icon),
            );
        }
        chip = chip.child(item.label.clone());
        if !disabled {
            let dest_i = dest.clone();
            let next = next_selection(el, rcx, &item.value);
            chip = chip.cursor_pointer().on_click(
                move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                    if let Some(d) = &dest_i {
                        d.set(next.clone(), app);
                    }
                },
            );
        }
        row_wrap = row_wrap.child(chip);
    }
    row_wrap.into_any_element()
}

fn chip_item(el: &Element, _rcx: &mut RenderCx) -> AnyElement {
    let p = Props::of(el);
    let value = p.text("value").unwrap_or_default();
    let label = p.text("label").unwrap_or_else(|| value.clone());
    let disabled = p.boolean("disabled").unwrap_or(false);
    let mut pill = div()
        .flex()
        .flex_row()
        .items_center()
        .px_2()
        .py_1()
        .rounded_full()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG_SUNK))
        .text_sm()
        .text_color(gpui::rgb(if disabled { TEXT_MUTED } else { TEXT_MAIN }));
    if let Some(icon_el) = p.element("icon") {
        let name = Props::of(&icon_el).text("name").unwrap_or_default();
        if !name.is_empty() {
            pill = pill.child(
                div()
                    .text_xs()
                    .text_color(gpui::rgb(TEXT_MUTED))
                    .child(name),
            );
        }
    }
    pill.child(label).into_any_element()
}

fn option_cards(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let dest = Dest::of(el, "OptionCards", rcx);
    let items = collect_items(el);
    let selected = selection_of(el, rcx);
    let key = rcx.key();
    let mut wrap = div().flex().flex_row().flex_wrap().gap_2().w_full();
    for (i, item) in items.iter().enumerate() {
        let is_selected = selected.iter().any(|s| *s == item.value);
        let disabled = item.prop_bool("disabled").unwrap_or(false);
        let title = item
            .prop_text("title")
            .unwrap_or_else(|| item.label.clone());
        let subtitle = item.prop_text("subtitle").filter(|s| !s.is_empty());
        let mut card = div()
            .id(format!("{key}.card.{i}"))
            .flex_1()
            .min_w(gpui::px(120.0))
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgb(if is_selected { ACCENT } else { BORDER }))
            .bg(gpui::rgb(CARD_BG_SUNK))
            .text_sm();
        if let Some(top_el) = item
            .element
            .as_ref()
            .and_then(|e| Props::of(e).element("topContent"))
        {
            let top_any = rcx.render(&top_el, &format!("topContent.{i}"));
            card = card.child(top_any);
        }
        card = card.child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(if disabled { TEXT_MUTED } else { TEXT_MAIN }))
                .child(title),
        );
        if let Some(sub) = subtitle {
            card = card.child(desc_div(&sub));
        }
        if !disabled {
            let dest_i = dest.clone();
            let next = next_selection(el, rcx, &item.value);
            card = card.cursor_pointer().on_click(
                move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                    if let Some(d) = &dest_i {
                        d.set(next.clone(), app);
                    }
                },
            );
        }
        wrap = wrap.child(card);
    }
    wrap.into_any_element()
}

fn option_card(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let p = Props::of(el);
    let title = p.text("title").unwrap_or_default();
    let mut card = div()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded_lg()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(CARD_BG_SUNK))
        .text_sm();
    if let Some(top_el) = p.element("topContent") {
        let top_any = rcx.render(&top_el, "topContent");
        card = card.child(top_any);
    }
    card = card.child(
        div()
            .text_sm()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(TEXT_MAIN))
            .child(title),
    );
    if let Some(sub) = p.text("subtitle").filter(|s| !s.is_empty()) {
        card = card.child(desc_div(&sub));
    }
    card.into_any_element()
}
