//! Demo: replay recorded model replies into the native GPUI page, chunk by
//! chunk, with a fixture picker and an inspector line for host actions.
//!
//! `cargo run --example demo`

use std::time::Duration;

use gpui::{
    div, App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Task, TaskExt, Window,
};
use gpui_component::Root;
use gpui_openui::{ActionEvent, OpenUiView, ToolError, Tools};
use openui_lang::Value;

#[path = "common.rs"]
mod common;

const FIXTURES: &[(&str, &str)] = &[
    (
        "dashboard.oui",
        include_str!("../fixtures/dashboard.oui"),
    ),
    (
        "settings-form.oui",
        include_str!("../fixtures/settings-form.oui"),
    ),
    (
        "workspace-tour.oui",
        include_str!("../fixtures/workspace-tour.oui"),
    ),
];

struct DemoTools;

impl Tools for DemoTools {
    fn call(&self, tool: &str, _args: &Value, _cx: &mut App) -> Task<Result<Value, ToolError>> {
        Task::ready(match tool {
            "get_orders" => Ok(Value::from_json(&serde_json::json!({
                "open": 42,
                "revenue": 48210,
                "rows": [
                    {"id": "#1042", "customer": "Ada Lovelace", "total": 1299},
                    {"id": "#1043", "customer": "Grace Hopper", "total": 842},
                    {"id": "#1044", "customer": "Alan Turing", "total": 210}
                ]
            }))),
            _ => Err(ToolError::NotFound {
                tools: vec![tool.to_string()],
            }),
        })
    }
}

struct DemoView {
    openui: Entity<OpenUiView>,
    current: String,
    status: String,
    last_action: String,
}

impl DemoView {
    fn play(&mut self, idx: usize, cx: &mut Context<Self>) {
        let (name, source) = FIXTURES[idx];
        self.current = name.to_string();
        self.status = format!("Streaming {name} …");
        self.last_action.clear();
        let openui = self.openui.clone();
        cx.spawn(async move |weak, cx| {
            openui
                .update(cx, |view, cx| view.reset(cx))
                ;
            // Feed in small slices at a readable speed, on char boundaries.
            let mut chunks: Vec<String> = Vec::new();
            let mut cur = String::new();
            for ch in source.chars() {
                cur.push(ch);
                if cur.chars().count() >= 14 {
                    chunks.push(std::mem::take(&mut cur));
                }
            }
            if !cur.is_empty() {
                chunks.push(cur);
            }
            for chunk in &chunks {
                cx.background_executor().timer(Duration::from_millis(35)).await;
                let chunk = chunk.clone();
                let done = weak
                    .update(cx, |this, cx| {
                        this.openui
                            .update(cx, |view, cx| view.push_chunk(&chunk, cx))
                            ;
                    })
                    .is_ok();
                if !done {
                    return;
                }
            }
            let _ = weak.update(cx, |this, cx| {
                this.openui.update(cx, |view, cx| view.finish(cx));
                this.status = format!("Finished {name}");
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for DemoView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut sidebar = div()
            .flex()
            .flex_col()
            .gap_2()
            .w(gpui::px(220.0))
            .h_full()
            .p_3()
            .border_r_1()
            .border_color(gpui::rgb(0x3a405c))
            .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).child("Recorded replies"))
            .child(div().text_xs().text_color(gpui::rgb(0x9aa3b8)).child("Pick one — it streams in chunk by chunk."));
        for (i, (name, _)) in FIXTURES.iter().enumerate() {
            let active = self.current == *name;
            let mut btn = div()
                .id(format!("fixture-{i}"))
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .text_sm()
                .border_1()
                .border_color(gpui::rgb(0x3a405c))
                .child(name.to_string());
            btn = if active {
                btn.bg(gpui::rgb(0x2f6fed)).text_color(gpui::rgb(0xffffff))
            } else {
                btn.text_color(gpui::rgb(0xe8ecf4))
            };
            let idx = i;
            sidebar = sidebar.child(
                btn.on_click(cx.listener(move |this, _ev, _w, cx| this.play(idx, cx))),
            );
        }

        let mut status = div()
            .flex()
            .flex_row()
            .gap_4()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(gpui::rgb(0x3a405c))
            .text_xs()
            .text_color(gpui::rgb(0x9aa3b8))
            .child(self.status.clone());
        if !self.last_action.is_empty() {
            status = status.child(div().child(format!("Action: {}", self.last_action)));
        }

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(gpui::rgb(0x11141f))
            .text_color(gpui::rgb(0xe8ecf4))
            .child(div().flex().flex_row().flex_1().child(sidebar).child(div().flex_1().child(self.openui.clone())))
            .child(status)
    }
}

fn main() {
    gpui_openui::application()
        .with_assets(gpui_kit_assets::AllAssets)
        .run(|cx: &mut App| {
            cx.set_http_client(std::sync::Arc::new(common::UreqClient));
            gpui_component::init(cx);
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::point(gpui::px(60.0), gpui::px(60.0)),
                    size: gpui::size(gpui::px(1180.0), gpui::px(820.0)),
                })),
                ..Default::default()
            },
            |window: &mut Window, cx: &mut App| {
                let openui = cx.new(|cx| OpenUiView::new(cx).with_tools(DemoTools));
                let demo = cx.new(|_| DemoView {
                    openui: openui.clone(),
                    current: String::new(),
                    status: "Pick a recorded reply on the left.".to_string(),
                    last_action: String::new(),
                });
                let demo_weak = demo.downgrade();
                cx.subscribe(&openui, move |_src, event: &ActionEvent, app: &mut App| {
                    let msg = format!("{}: {}", event.kind, event.message);
                    demo_weak
                        .update(app, |demo, cx| {
                            demo.last_action = msg;
                            cx.notify();
                        })
                        .ok();
                })
                .detach();
                // Start with the dashboard.
                demo.update(cx, |this, cx| this.play(0, cx));
                cx.new(|cx| Root::new(demo, window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
