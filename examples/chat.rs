//! Live chat: a model streams OpenUI Lang over SSE and the native GPUI page
//! builds as it arrives. Buttons on the page continue the conversation.
//!
//! ```sh
//! # OpenUI Gateway (set THESYS_API_KEY in your environment first):
//! cargo run --example chat
//! # or any OpenAI-compatible endpoint:
//! OPENAI_BASE_URL=http://localhost:11434/v1 OPENUI_MODEL=qwen3 cargo run --example chat
//! ```
//!
//! `OPENUI_MODEL` overrides the model. The key is read from the environment
//! by this process only and is never printed.

#[path = "common.rs"]
mod common;

use std::io::{BufRead, BufReader};
use std::sync::Arc;
use std::time::Duration;

use futures::channel::mpsc::{unbounded, UnboundedReceiver};
use futures::StreamExt;
use gpui::{
    div, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled, Task, TaskExt,
    Window,
};
use gpui_component::input::{Input, InputState};
use gpui_component::Root;
use gpui_openui::{ActionEvent, OpenUiView, ToolError, Tools, GATEWAY_SYSTEM_PROMPT, SYSTEM_PROMPT};
use openui_lang::Value;
use serde_json::{json, Value as JsonValue};

// ---------- model endpoint (OpenAI-compatible SSE on a worker thread) ----------

const GATEWAY_URL: &str = "https://api.thesys.dev/v1";
const GATEWAY_MODEL: &str = "google/gemini-4-hydrogen-free";
const OPENAI_URL: &str = "https://api.openai.com/v1";
const OPENAI_MODEL: &str = "gpt-5-mini";

const TOOLS_PROMPT: &str = "\
## Available Data Tools

Use `Query(\"tool_name\", {}, {defaults})` when the user asks about any of the data below. \
The defaults render while streaming and the tool fills in live data once the reply finishes. \
Derive KPIs and filtered views with `@Count`, `@Filter`, `@Sort`, `@Sum`, `@Each` and array \
plucking (e.g. `runs.rows.agent`). Use `Query` only for these tools; for any other topic, \
write the data inline.

- `get_orders()` -> `{ open: number, revenue: number, rows: [{ id: string, customer: string, total: number }] }` — today's orders
- `list_runs()` -> `{ rows: [{ id: string, agent: string, status: \"running\" | \"passed\" | \"failed\", tokens: number, minutes: number }] }` — recent coding-agent runs";

#[derive(Clone)]
struct Endpoint {
    base_url: String,
    key: Option<String>,
    model: String,
    gateway: bool,
}

impl Endpoint {
    fn from_env() -> Option<Endpoint> {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        let model = var("OPENUI_MODEL");
        let (base_url, key, default_model) = if let Some(key) = var("THESYS_API_KEY") {
            (GATEWAY_URL.to_string(), Some(key), GATEWAY_MODEL)
        } else if let Some(base) = var("OPENAI_BASE_URL") {
            (base, var("OPENAI_API_KEY"), OPENAI_MODEL)
        } else {
            (
                OPENAI_URL.to_string(),
                Some(var("OPENAI_API_KEY")?),
                OPENAI_MODEL,
            )
        };
        let base_url = base_url.trim_end_matches('/').to_string();
        let gateway = base_url == GATEWAY_URL && var("OPENUI_PROMPT").as_deref() != Some("full");
        Some(Endpoint {
            base_url,
            key,
            model: model.unwrap_or_else(|| default_model.to_string()),
            gateway,
        })
    }

    fn host(&self) -> &str {
        let rest = self
            .base_url
            .split_once("://")
            .map_or(self.base_url.as_str(), |(_, rest)| rest);
        rest.split('/').next().unwrap_or(rest)
    }

    fn system_prompt(&self) -> String {
        let base = if self.gateway {
            GATEWAY_SYSTEM_PROMPT
        } else {
            SYSTEM_PROMPT
        };
        format!("{base}\n\n{TOOLS_PROMPT}")
    }
}

#[derive(Clone, Copy)]
enum Role {
    User,
    Assistant,
}

enum Delta {
    Text(String),
    Done { cut_off: bool },
    Failed(String),
}

fn stream_reply(endpoint: &Endpoint, history: &[(Role, String)]) -> UnboundedReceiver<Delta> {
    let (tx, rx) = unbounded();
    let endpoint = endpoint.clone();
    let history = history.to_vec();
    std::thread::spawn(move || {
        let end = match request(&endpoint, &history, &tx) {
            Ok(Some(cut_off)) => Delta::Done { cut_off },
            Ok(None) => return,
            Err(message) => Delta::Failed(message),
        };
        tx.unbounded_send(end).ok();
    });
    rx
}

fn request(
    endpoint: &Endpoint,
    history: &[(Role, String)],
    tx: &futures::channel::mpsc::UnboundedSender<Delta>,
) -> Result<Option<bool>, String> {
    let mut messages = vec![json!({ "role": "system", "content": endpoint.system_prompt() })];
    messages.extend(history.iter().map(|(role, content)| {
        let role = match role {
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        json!({ "role": role, "content": content })
    }));
    let body = json!({ "model": endpoint.model, "messages": messages, "stream": true });

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(120)))
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .into();
    let mut call = agent
        .post(format!("{}/chat/completions", endpoint.base_url))
        .header("Accept", "text/event-stream")
        .content_type("application/json");
    if let Some(key) = &endpoint.key {
        call = call.header("Authorization", format!("Bearer {key}"));
    }
    let response = call
        .send(body.to_string())
        .map_err(|e| format!("Couldn't reach {}: {e}", endpoint.host()))?;
    let status = response.status();
    let mut body = response.into_body();
    if !status.is_success() {
        let text = body.read_to_string().unwrap_or_default();
        return Err(format!(
            "{} answered {status}: {}",
            endpoint.host(),
            error_message(&text)
        ));
    }

    let mut cut_off = None;
    for line in BufReader::new(body.into_reader()).lines() {
        let line = line.map_err(|e| format!("The reply broke off: {e}"))?;
        let Some(data) = line.strip_prefix("data:").map(str::trim) else {
            continue;
        };
        if data == "[DONE]" {
            cut_off = Some(false);
            break;
        }
        let Ok(event) = serde_json::from_str::<JsonValue>(data) else {
            continue;
        };
        if event.get("error").is_some() {
            return Err(error_message(data));
        }
        let choice = &event["choices"][0];
        if let Some(text) = choice["delta"]["content"].as_str().filter(|t| !t.is_empty())
            && tx.unbounded_send(Delta::Text(text.to_string())).is_err()
        {
            return Ok(None);
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            cut_off = Some(reason == "length");
            break;
        }
    }
    match cut_off {
        Some(cut_off) => Ok(Some(cut_off)),
        None => Err(format!(
            "{} closed the connection before the reply finished.",
            endpoint.host()
        )),
    }
}

fn error_message(body: &str) -> String {
    let parsed: Option<JsonValue> = serde_json::from_str(body).ok();
    let message = parsed.as_ref().and_then(|j| {
        let error = &j["error"];
        error["message"]
            .as_str()
            .or(error.as_str())
            .or(j["message"].as_str())
            .map(str::to_string)
    });
    message.unwrap_or_else(|| {
        let text = body.trim();
        if text.is_empty() {
            "no details".to_string()
        } else {
            text.chars().take(300).collect()
        }
    })
}

// ---------- tools ----------

struct ChatTools;

impl Tools for ChatTools {
    fn call(&self, tool: &str, _args: &Value, _cx: &mut App) -> Task<Result<Value, ToolError>> {
        Task::ready(match tool {
            "get_orders" => Ok(Value::from_json(&json!({
                "open": 42,
                "revenue": 48210,
                "rows": [
                    {"id": "#1042", "customer": "Ada Lovelace", "total": 1299},
                    {"id": "#1043", "customer": "Grace Hopper", "total": 842},
                    {"id": "#1044", "customer": "Alan Turing", "total": 210}
                ]
            }))),
            "list_runs" => Ok(Value::from_json(&json!({
                "rows": [
                    {"id": "run-1", "agent": "claude-code", "status": "passed", "tokens": 42100, "minutes": 6},
                    {"id": "run-2", "agent": "opencode", "status": "running", "tokens": 18400, "minutes": 3},
                    {"id": "run-3", "agent": "droid", "status": "failed", "tokens": 9300, "minutes": 2}
                ]
            }))),
            _ => Err(ToolError::NotFound {
                tools: vec![tool.to_string()],
            }),
        })
    }
}

// ---------- chat view ----------

enum Turn {
    User(String),
    Assistant { view: Entity<OpenUiView> },
}

struct ChatView {
    turns: Vec<Turn>,
    input: Entity<InputState>,
    focus: FocusHandle,
    focused: bool,
    clear_input: bool,
    endpoint: Option<Endpoint>,
    history: Vec<(Role, String)>,
    busy: bool,
    pending: Option<String>,
    status: String,
}

impl ChatView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx);
            state.set_placeholder(
                gpui::SharedString::from("Ask for a dashboard, form, or chart…"),
                window,
                cx,
            );
            state
        });
        let endpoint = Endpoint::from_env();
        let status = match &endpoint {
            Some(e) => format!("{} via {}", e.model, e.host()),
            None => {
                "No endpoint configured — set THESYS_API_KEY or OPENAI_API_KEY (see README).".to_string()
            }
        };
        ChatView {
            turns: Vec::new(),
            input,
            focus: cx.focus_handle(),
            focused: false,
            clear_input: false,
            endpoint,
            history: Vec::new(),
            busy: false,
            pending: None,
            status,
        }
    }

    fn send_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        self.clear_input = true;
        let _ = window;
        self.send_text(text, cx);
    }

    fn send_text(&mut self, text: String, cx: &mut Context<Self>) {
        if text.trim().is_empty() {
            return;
        }
        if self.busy {
            self.pending = Some(text);
            self.status = "Queued — will send when the reply finishes.".to_string();
            cx.notify();
            return;
        }
        let Some(endpoint) = self.endpoint.clone() else {
            self.status =
                "No endpoint configured. Set THESYS_API_KEY or OPENAI_API_KEY and restart."
                    .to_string();
            cx.notify();
            return;
        };
        self.busy = true;
        self.status = format!("Streaming from {}…", endpoint.host());
        self.history.push((Role::User, text.clone()));
        self.turns.push(Turn::User(text));

        let view = cx.new(|cx| OpenUiView::new(cx).with_tools(ChatTools));
        // Page actions: continue_conversation starts the next turn.
        cx.subscribe(&view, move |this: &mut ChatView, _src, event: &ActionEvent, cx| {
            let kind = event.kind.clone();
            let msg = event.message.clone();
            this.status = format!("Action {kind}: {msg}");
            if kind == "continue_conversation" && !msg.is_empty() {
                this.send_text(msg, cx);
            } else {
                cx.notify();
            }
        })
        .detach();
        self.turns.push(Turn::Assistant { view: view.clone() });

        let history = self.history.clone();
        let mut rx = stream_reply(&endpoint, &history);
        let view_weak = view.downgrade();
        cx.spawn(async move |weak_chat, cx| {
            let mut acc = String::new();
            while let Some(delta) = rx.next().await {
                match delta {
                    Delta::Text(t) => {
                        acc.push_str(&t);
                        view_weak
                            .update(cx, |v, cx| v.push_chunk(&t, cx))
                            .ok();
                    }
                    Delta::Done { cut_off } => {
                        view_weak
                            .update(cx, |v, cx| {
                                if cut_off {
                                    v.stop(cx)
                                } else {
                                    v.finish(cx)
                                }
                            })
                            .ok();
                        let acc_done = acc.clone();
                        weak_chat
                            .update(cx, |this, cx| {
                                this.busy = false;
                                this.history.push((Role::Assistant, acc_done));
                                this.status = if cut_off {
                                    "Reply cut off (length limit).".to_string()
                                } else {
                                    "Done.".to_string()
                                };
                                if let Some(next) = this.pending.take() {
                                    this.send_text(next, cx);
                                } else {
                                    cx.notify();
                                }
                            })
                            .ok();
                        break;
                    }
                    Delta::Failed(msg) => {
                        view_weak.update(cx, |v, cx| v.stop(cx)).ok();
                        weak_chat
                            .update(cx, |this, cx| {
                                this.busy = false;
                                this.status = format!("Failed: {msg}");
                                cx.notify();
                            })
                            .ok();
                        break;
                    }
                }
            }
        })
        .detach();
        cx.notify();
    }
}

impl Render for ChatView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focused {
            window.focus(&self.focus, &mut *cx);
            self.focused = true;
        }
        if self.clear_input {
            self.clear_input = false;
            let input = self.input.clone();
            input.update(cx, |state, cx| {
                state.set_value(gpui::SharedString::default(), window, cx)
            });
        }

        let mut turns_col = div().flex().flex_col().flex_1().gap_3().p_3().overflow_hidden();
        if self.turns.is_empty() {
            turns_col = turns_col.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(gpui::rgb(0x9aa3b8))
                    .child("Ask for a dashboard, chart, form, or table — the answer renders as a native page."),
            );
        }
        for turn in &self.turns {
            match turn {
                Turn::User(text) => {
                    turns_col = turns_col.child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .child(
                                div()
                                    .max_w(gpui::px(560.0))
                                    .px_3()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(gpui::rgb(0x2f6fed))
                                    .text_color(gpui::rgb(0xffffff))
                                    .child(text.clone()),
                            ),
                    );
                }
                Turn::Assistant { view } => {
                    turns_col = turns_col.child(
                        div()
                            .flex_1()
                            .min_h(gpui::px(170.0))
                            .rounded_lg()
                            .border_1()
                            .border_color(gpui::rgb(0x3a405c))
                            .child(view.clone()),
                    );
                }
            }
        }

        let weak = cx.weak_entity();
        let send_weak = weak.clone();
        let input_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .p_3()
            .border_t_1()
            .border_color(gpui::rgb(0x3a405c))
            .child(div().flex_1().child(Input::new(&self.input)))
            .child(
                div()
                    .id("chat-send")
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(gpui::rgb(0x2f6fed))
                    .text_color(gpui::rgb(0xffffff))
                    .cursor_pointer()
                    .child("Send")
                    .on_click(cx.listener(move |this, _ev, window, cx| {
                        this.send_current(window, cx);
                    })),
            );

        let _ = send_weak;
        div()
            .id("chat-root")
            .track_focus(&self.focus)
            .on_key_down(move |event: &KeyDownEvent, _window, app| {
                if event.keystroke.key == "enter" {
                    weak.update(app, |this, cx| {
                        // send_current clears via the render-time flag.
                        let text = this.input.read(cx).value().to_string();
                        if !text.trim().is_empty() {
                            this.clear_input = true;
                            this.send_text(text, cx);
                        }
                    })
                    .ok();
                }
            })
            .flex()
            .flex_col()
            .size_full()
            .bg(gpui::rgb(0x11141f))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(gpui::rgb(0x3a405c))
                    .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("OpenUI Chat — native GPUI"))
                    .child(div().text_xs().text_color(gpui::rgb(0x9aa3b8)).child(self.status.clone())),
            )
            .child(turns_col)
            .child(input_row)
    }
}

fn main() {
    gpui_openui::application()
        .with_assets(gpui_kit_assets::AllAssets)
        .run(|cx: &mut App| {
            cx.set_http_client(Arc::new(common::UreqClient));
            gpui_component::init(cx);
            cx.open_window(
                gpui::WindowOptions {
                    window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                        origin: gpui::point(gpui::px(60.0), gpui::px(60.0)),
                        size: gpui::size(gpui::px(1100.0), gpui::px(840.0)),
                    })),
                    ..Default::default()
                },
                |window: &mut Window, cx: &mut App| {
                    let chat = cx.new(|cx| ChatView::new(window, cx));
                    cx.new(|cx| Root::new(chat, window, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
