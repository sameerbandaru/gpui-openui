//! [`OpenUiView`]: owns the streaming parser + runtime and draws the tree.
//!
//! One `push_chunk` per model chunk: re-parse, hand the program to the
//! runtime, carry out its effects (tool fetches, host events), redraw.
//! `finish` ends the reply (queries run); `stop` cuts it short (the page
//! keeps whatever arrived and no query runs).

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    div, AnyElement, App, Context, EventEmitter, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Task, Window,
};
use openui_lang::runtime::{Effect, ToolError as RuntimeToolError};
use openui_lang::{Library, Plan, Stream, Value};

use crate::registry::Registry;
use crate::registry::RenderCx;

pub type ToolError = RuntimeToolError;

/// Host data tools a page's `Query`/`Mutation` statements can call.
pub trait Tools: Send + Sync {
    fn call(&self, tool: &str, args: &Value, cx: &mut App) -> Task<Result<Value, ToolError>>;
}

/// An action that reached the host (a button with no plan, a `@ToAssistant`,
/// a `@Run` mutation result the host asked about, …).
#[derive(Clone, Debug)]
pub struct ActionEvent {
    pub kind: String,
    pub message: String,
    pub params: Value,
    pub form_state: Value,
}

impl EventEmitter<ActionEvent> for OpenUiView {}

pub struct OpenUiView {
    library: Arc<Library>,
    runtime: openui_lang::runtime::Runtime,
    stream: Stream,
    registry: Arc<Registry>,
    tools: Option<Arc<dyn Tools>>,
}

impl OpenUiView {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self::with_library(crate::standard_library())
    }

    pub fn with_library(library: Arc<Library>) -> Self {
        OpenUiView {
            runtime: openui_lang::runtime::Runtime::new(library.clone()),
            stream: Stream::new(),
            library,
            registry: Arc::new(Registry::standard()),
            tools: None,
        }
    }

    pub fn with_tools(mut self, tools: impl Tools + 'static) -> Self {
        self.tools = Some(Arc::new(tools));
        self
    }

    pub fn with_registry(mut self, registry: Arc<Registry>) -> Self {
        self.registry = registry;
        self
    }

    pub fn library(&self) -> &Arc<Library> {
        &self.library
    }

    pub fn runtime(&self) -> &openui_lang::runtime::Runtime {
        &self.runtime
    }

    /// Problems found in the current program (schema/eval), newest first
    /// as reported by the runtime.
    pub fn problems(&self) -> Vec<openui_lang::Problem> {
        self.runtime.problems()
    }

    pub fn registry(&self) -> &Arc<Registry> {
        &self.registry
    }

    /// Feed one streamed chunk of OpenUI Lang.
    pub fn push_chunk(&mut self, chunk: &str, cx: &mut Context<Self>) {
        let parsed = self.stream.push(chunk, false, self.runtime.library());
        let effects = self.runtime.set_program(parsed, true);
        self.apply(effects, cx);
        cx.notify();
    }

    /// Replace the whole reply text at once (still streaming).
    pub fn set_source(&mut self, text: &str, cx: &mut Context<Self>) {
        let parsed = self.stream.set(text, false, self.runtime.library());
        let effects = self.runtime.set_program(parsed, true);
        self.apply(effects, cx);
        cx.notify();
    }

    /// The reply ended cleanly: re-parse as complete and run queries.
    pub fn finish(&mut self, cx: &mut Context<Self>) {
        let parsed = self.stream.result(true, self.runtime.library());
        let mut effects = self.runtime.set_program(parsed, false);
        effects.extend(self.runtime.stream_ended());
        self.apply(effects, cx);
        cx.notify();
    }

    /// The reply was cut short: keep what arrived, run no queries.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let parsed = self.stream.result(false, self.runtime.library());
        let effects = self.runtime.set_program(parsed, true);
        self.apply(effects, cx);
        cx.notify();
    }

    /// Start over with a fresh program and runtime state.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.stream = Stream::new();
        self.runtime = openui_lang::runtime::Runtime::new(self.library.clone());
        cx.notify();
    }

    /// Run a button/action plan (or send the label) through the runtime.
    pub fn handle_action(
        &mut self,
        label: &str,
        form: Option<&str>,
        plan: Option<&Plan>,
        cx: &mut Context<Self>,
    ) {
        let effects = self.runtime.act(label, form, plan);
        self.apply(effects, cx);
        cx.notify();
    }

    /// Current value of a form field, or a `$binding` by name.
    pub fn field(&self, form: Option<&str>, name: &str) -> Value {
        self.runtime.field(form, name)
    }

    pub fn bound_value(&self, name: &str) -> Value {
        self.runtime
            .store()
            .get(name)
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// Report a typed/changed form field value to the runtime.
    pub fn set_field(
        &mut self,
        form: Option<&str>,
        component: &str,
        name: &str,
        value: Value,
        cx: &mut Context<Self>,
    ) {
        let effects = self.runtime.set_field(form, component, name, value);
        self.apply(effects, cx);
        cx.notify();
    }

    /// Write a `$binding` (or a form field) through the runtime.
    pub fn write(&mut self, name: &str, value: Value, cx: &mut Context<Self>) {
        let effects = self.runtime.write(name, value);
        self.apply(effects, cx);
        cx.notify();
    }

    fn apply(&mut self, effects: Vec<Effect>, cx: &mut Context<Self>) {
        let mut delivered: Vec<(u64, Result<Value, ToolError>)> = Vec::new();
        for effect in effects {
            match effect {
                Effect::Redraw => {}
                // Refresh timers: not driven yet (queries still run once at
                // finish; periodic refresh arrives with the chat example).
                Effect::Wake { .. } => {}
                Effect::Event(event) => {
                    cx.emit(ActionEvent {
                        kind: event.kind,
                        message: event.message,
                        params: Value::Map(event.params),
                        form_state: event.form_state,
                    });
                }
                Effect::Fetch {
                    id,
                    tool,
                    args,
                    mutation,
                    ..
                } => {
                    let _ = mutation;
                    match &self.tools {
                        None => delivered.push((
                            id,
                            Err(ToolError::NotFound {
                                tools: vec![tool.clone()],
                            }),
                        )),
                        Some(tools) => {
                            let tools = tools.clone();
                            let task = tools.call(&tool, &args, cx);
                            cx.spawn(async move |weak, cx| {
                                let result = task.await;
                                weak.update(cx, |view, cx| {
                                    let fx = view.runtime.deliver(id, result, now_ms());
                                    view.apply(fx, cx);
                                    cx.notify();
                                })
                                .ok();
                            })
                            .detach();
                        }
                    }
                }
            }
        }
        // Tool-less fetches resolve immediately, then their effects apply.
        for (id, result) in delivered {
            let fx = self.runtime.deliver(id, result, now_ms());
            // Deliveries can raise events/further fetches without a host tool
            // only via Redraw/Event; recurse through the same path.
            self.apply(fx, cx);
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Render for OpenUiView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (tree, problems) = self.runtime.tree();
        let mut rcx = RenderCx::new(cx, &self.registry, window, &*self);
        let body: AnyElement = match &tree {
            Some(el) => {
                let el = el.clone();
                let segment = el.statement.clone().unwrap_or_else(|| "root".to_string());
                rcx.render(&el, &segment)
            }
            None => div()
                .text_sm()
                .text_color(gpui::hsla(0.0, 0.0, 1.0, 0.55))
                .child("Waiting for the model…")
                .into_any_element(),
        };
        let mut page = div()
            .id("openui-scroll")
            .size_full()
            .bg(gpui::rgb(0x161a26))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p_4()
            .gap_4()
            .child(body);
        if !problems.is_empty() {
            page = page.child(
                div()
                    .text_xs()
                    .text_color(gpui::rgb(0xd9a05b))
                    .child(format!("{} problem(s) while streaming", problems.len())),
            );
        }
        page
    }
}
