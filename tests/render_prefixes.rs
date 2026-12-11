//! Streaming robustness through the actual renderer: every fixture,
//! streamed in, lays out and paints after each sampled prefix without
//! panicking, then finishes and answers its queries. A model's reply can
//! stop anywhere, so any prefix must draw.

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, Window, div,
};
use gpui_component::Root;
use gpui_openui::{OpenUiView, ToolError, Tools};
use gpui_openui::gpui::App;
use gpui::Task;
use openui_lang::Value;

struct Page {
    view: Entity<OpenUiView>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

struct MockTools;

impl Tools for MockTools {
    fn call(&self, tool: &str, _args: &Value, _cx: &mut App) -> Task<Result<Value, ToolError>> {
        Task::ready(match tool {
            "get_orders" => Ok(Value::from_json(&serde_json::json!({
                "open": 42,
                "revenue": 48210,
                "rows": [
                    {"id": "#1042", "customer": "Ada Lovelace", "total": 1299},
                    {"id": "#1043", "customer": "Grace Hopper", "total": 842}
                ]
            }))),
            _ => Err(ToolError::NotFound {
                tools: vec![tool.to_string()],
            }),
        })
    }
}

const FIXTURES: &[(&str, &str)] = &[
    ("dashboard", include_str!("../fixtures/dashboard.oui")),
    ("settings-form", include_str!("../fixtures/settings-form.oui")),
    ("workspace-tour", include_str!("../fixtures/workspace-tour.oui")),
];

/// Every 16th character, plus both sides of every line break (where a
/// statement ends and the next begins), keeps a debug test run fast. The
/// one-character sweep is available as the ignored test below.
const STRIDE: usize = 16;

#[gpui::test]
fn sampled_prefixes_of_every_fixture_draw(cx: &mut TestAppContext) {
    stream_every_fixture(cx, |source, at| {
        at % STRIDE == 0 || source[at..].starts_with('\n') || source[..at].ends_with('\n')
    });
}

/// Every prefix, one character at a time: `cargo test --release -- --ignored`.
#[gpui::test]
#[ignore]
fn every_prefix_of_every_fixture_draws(cx: &mut TestAppContext) {
    stream_every_fixture(cx, |_, _| true);
}

fn stream_every_fixture(cx: &mut TestAppContext, cut: impl Fn(&str, usize) -> bool) {
    cx.update(gpui_component::init);
    for (name, source) in FIXTURES {
        let mut view = None;
        let window = cx.add_window(|window, cx| {
            let v = cx.new(|cx| OpenUiView::new(cx).with_tools(MockTools));
            view = Some(v.clone());
            let page = cx.new(|_| Page { view: v });
            Root::new(page, window, cx)
        });
        let view = view.unwrap();
        let draw = |cx: &mut TestAppContext| {
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
        };
        let mut sent = 0;
        for (at, ch) in source.char_indices() {
            let end = at + ch.len_utf8();
            if end == source.len() || cut(source, end) {
                let chunk = &source[sent..end];
                cx.update(|cx| view.update(cx, |v, cx| v.push_chunk(chunk, cx)));
                sent = end;
                draw(cx);
            }
        }
        cx.update(|cx| view.update(cx, |v, cx| v.finish(cx)));
        cx.run_until_parked();
        draw(cx);
        let tree = cx.update(|cx| view.read(cx).runtime().tree().0);
        assert!(tree.is_some(), "{name}: nothing to draw once complete");
    }
}
