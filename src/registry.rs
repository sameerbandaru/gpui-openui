//! The component registry and the render context passed to every component.
//!
//! A render function turns one evaluated [`Element`] into GPUI elements.
//! Children are rendered through the context so element keys (statement name,
//! or parent key + prop + index) stay stable while a reply streams in —
//! that stability is what keeps widget state alive across re-parses.

use std::collections::HashMap;

use gpui::{
    div, AnyElement, ClickEvent, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window,
};
use openui_lang::{Element, Plan, Value};

use crate::props::Props;
use crate::view::OpenUiView;

pub type RenderFn = fn(&Element, &mut RenderCx) -> AnyElement;

#[derive(Default)]
pub struct Registry {
    map: HashMap<String, RenderFn>,
}

impl Registry {
    pub fn new() -> Self {
        Registry {
            map: HashMap::new(),
        }
    }

    pub fn register(&mut self, name: &str, f: RenderFn) {
        self.map.insert(name.to_string(), f);
    }

    pub fn contains(&self, name: &str) -> bool {
        self.map.contains_key(name)
    }

    pub fn names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.map.keys().map(|s| s.as_str()).collect();
        names.sort();
        names
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// The standard component set.
    pub fn standard() -> Self {
        let mut registry = Registry::new();
        crate::components::register_standard(&mut registry);
        registry
    }

    pub fn render(&self, el: &Element, rcx: &mut RenderCx) -> AnyElement {
        match self.map.get(&el.name) {
            Some(f) => f(el, rcx),
            None => div()
                .border_1()
                .border_color(gpui::rgb(0x8a5a2b))
                .rounded_md()
                .px_2()
                .py_1()
                .text_sm()
                .text_color(gpui::rgb(0xd9a05b))
                .child(format!("<{} />", el.name))
                .into_any_element(),
        }
    }
}

/// Per-render context: the view's GPUI context, the registry, the current
/// element-key path, and the enclosing form scope (if any).
pub struct RenderCx<'a, 'b, 'r, 'w, 'v> {
    pub cx: &'a mut Context<'b, OpenUiView>,
    pub registry: &'r Registry,
    pub window: &'w mut Window,
    pub view: &'v OpenUiView,
    pub path: Vec<String>,
    pub form: Option<String>,
}

impl<'a, 'b, 'r, 'w, 'v> RenderCx<'a, 'b, 'r, 'w, 'v> {
    pub fn new(
        cx: &'a mut Context<'b, OpenUiView>,
        registry: &'r Registry,
        window: &'w mut Window,
        view: &'v OpenUiView,
    ) -> Self {
        RenderCx {
            cx,
            registry,
            window,
            view,
            path: Vec::new(),
            form: None,
        }
    }

    /// Keyed widget state that survives re-parses while this element keeps
    /// rendering (a tab selection, an input's cursor state, ?). The value
    /// the *page* depends on belongs in the runtime ? see `field`/`bound_value`.
    pub fn use_state<S: 'static>(
        &mut self,
        init: impl FnOnce(&mut Window, &mut Context<S>) -> S,
    ) -> Entity<S> {
        let id = gpui::ElementId::Name(self.key().into());
        self.window.use_keyed_state(id, &mut *self.cx, init)
    }

    /// Scope a subtree to a form name (controls report fields under it).
    pub fn with_form<R>(&mut self, form: Option<String>, f: impl FnOnce(&mut Self) -> R) -> R {
        let prev = self.form.take();
        self.form = form;
        let out = f(self);
        self.form = prev;
        out
    }

    /// Current runtime value of a form field (or a `$binding` by name via `bound_value`).
    pub fn field(&self, form: Option<&str>, name: &str) -> Value {
        self.view.field(form, name)
    }

    /// Current value of a bindable prop (`Value::Bind`) on this element, if bound.
    pub fn bound_value(&self, el: &Element, prop: &str) -> Option<Value> {
        crate::props::Props::of(el)
            .bound(prop)
            .map(|name| self.view.bound_value(&name))
    }

    pub fn entity(&self) -> Entity<OpenUiView> {
        self.cx.entity()
    }

    /// Stable element id for stateful widgets, from the current key path.
    pub fn key(&self) -> String {
        if self.path.is_empty() {
            "root".to_string()
        } else {
            self.path.join(".")
        }
    }

    pub fn with_segment<R>(&mut self, segment: &str, f: impl FnOnce(&mut Self) -> R) -> R {
        self.path.push(segment.to_string());
        let out = f(self);
        self.path.pop();
        out
    }

    /// Dispatch one element through the registry under a key segment.
    pub fn render(&mut self, el: &Element, segment: &str) -> AnyElement {
        let registry = self.registry;
        self.with_segment(segment, |rcx| registry.render(el, rcx))
    }

    /// Render a single-element prop, if present and an element.
    pub fn child(&mut self, el: &Element, prop: &str) -> Option<AnyElement> {
        let child = Props::of(el).element(prop)?;
        let segment = child
            .statement
            .clone()
            .unwrap_or_else(|| prop.to_string());
        Some(self.render(&child, &segment))
    }

    /// Render every element in a list prop, in order.
    pub fn children(&mut self, el: &Element, prop: &str) -> Vec<AnyElement> {
        let props = Props::of(el);
        let Some(items) = props.list(prop) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let segment = format!("{prop}.{i}");
            if let Some(any) = self.value_to_element(item, &segment) {
                out.push(any);
            }
        }
        out
    }

    /// Render any evaluated value as content: elements dispatch, scalars
    /// become text, nested lists flatten in order.
    pub fn value_to_element(&mut self, value: &Value, segment: &str) -> Option<AnyElement> {
        match value {
            Value::Element(el) => {
                let el = (**el).clone();
                let seg = el.statement.clone().unwrap_or_else(|| segment.to_string());
                Some(self.render(&el, &seg))
            }
            Value::Str(s) => Some(div().child(s.clone()).into_any_element()),
            Value::Num(n) => Some(div().child(crate::props::fmt_num(*n)).into_any_element()),
            Value::Bool(b) => Some(div().child(b.to_string()).into_any_element()),
            Value::List(items) => {
                let mut col = div().flex().flex_col();
                for (i, item) in items.iter().enumerate() {
                    if let Some(any) = self.value_to_element(item, &format!("{segment}.{i}")) {
                        col = col.child(any);
                    }
                }
                Some(col.into_any_element())
            }
            _ => None,
        }
    }

    /// Attach act-on-click behavior: runs `plan` through the runtime, or
    /// (with no plan) sends `label` to the assistant, in the enclosing form.
    pub fn attach_click<E>(&self, el: E, label: &str, plan: Option<Plan>) -> E
    where
        E: InteractiveElement + StatefulInteractiveElement,
    {
        let entity = self.entity();
        let label = label.to_string();
        let form = self.form.clone();
        el.on_click(move |_event: &ClickEvent, _window: &mut Window, app: &mut gpui::App| {
            let label = label.clone();
            let plan = plan.clone();
            let form = form.clone();
            entity.update(app, |view, cx| {
                view.handle_action(&label, form.as_deref(), plan.as_ref(), cx);
            });
        })
    }
}

/// A sized placeholder bar for a not-yet-arrived piece (layout holds still
/// instead of jumping while the reply streams).
pub fn placeholder(width: f32, height: f32) -> Div {
    div()
        .w(gpui::px(width))
        .h(gpui::px(height))
        .rounded_md()
        .bg(gpui::hsla(0.0, 0.0, 1.0, 0.10))
}
