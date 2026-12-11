//! Headless streaming tests (no window): every fixture streams through the
//! parser + runtime in small chunks, tool fetches are delivered canned
//! answers, and the finished tree must exist with no problems. A second
//! test pushes a reply one character at a time and asserts nothing panics
//! at any prefix — the streaming contract a renderer depends on.

use gpui_openui::standard_library;
use openui_lang::runtime::{Effect, Runtime, ToolError};
use openui_lang::{Stream, Value};
use std::time::{SystemTime, UNIX_EPOCH};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn canned(tool: &str) -> Result<Value, ToolError> {
    match tool {
        "get_orders" => Ok(Value::from_json(&serde_json::json!({
            "open": 42,
            "revenue": 48210,
            "rows": [
                {"id": "#1042", "customer": "Ada Lovelace", "total": 1299},
                {"id": "#1043", "customer": "Grace Hopper", "total": 842}
            ]
        }))),
        other => Err(ToolError::NotFound {
            tools: vec![other.to_string()],
        }),
    }
}

fn drain(runtime: &mut Runtime, mut effects: Vec<Effect>) {
    for _ in 0..32 {
        let mut next = Vec::new();
        for effect in effects {
            if let Effect::Fetch { id, tool, .. } = effect {
                next.extend(runtime.deliver(id, canned(&tool), now_ms()));
            }
        }
        if next.is_empty() {
            return;
        }
        effects = next;
    }
}

fn drive(source: &str) -> (Option<String>, usize) {
    let mut runtime = Runtime::new(standard_library());
    let mut stream = Stream::new();
    let chars: Vec<char> = source.chars().collect();
    for chunk in chars.chunks(16) {
        let text: String = chunk.iter().collect();
        let parsed = stream.push(&text, false, runtime.library());
        let effects = runtime.set_program(parsed, true);
        drain(&mut runtime, effects);
    }
    let parsed = stream.result(true, runtime.library());
    let mut effects = runtime.set_program(parsed, false);
    effects.extend(runtime.stream_ended());
    drain(&mut runtime, effects);
    let (tree, problems) = runtime.tree();
    (tree.map(|el| el.name), problems.len())
}

#[test]
fn dashboard_fixture_streams_to_a_tree() {
    let (root, problems) = drive(include_str!("../fixtures/dashboard.oui"));
    assert_eq!(root.as_deref(), Some("Stack"));
    assert_eq!(problems, 0, "dashboard fixture should evaluate cleanly");
}

#[test]
fn form_fixture_streams_to_a_tree() {
    let (root, problems) = drive(include_str!("../fixtures/settings-form.oui"));
    assert_eq!(root.as_deref(), Some("Stack"));
    assert_eq!(problems, 0, "form fixture should evaluate cleanly");
}

#[test]
fn every_prefix_is_safe() {
    let source = include_str!("../fixtures/workspace-tour.oui");
    let library = standard_library();
    let mut boundary = 0usize;
    let mut runtime = Runtime::new(library.clone());
    let mut stream = Stream::new();
    for (i, _) in source.char_indices() {
        let chunk = &source[boundary..=i];
        let parsed = stream.push(chunk, false, runtime.library());
        let _ = runtime.set_program(parsed, true);
        boundary = i + chunk.chars().last().unwrap().len_utf8();
    }
    let tail = &source[boundary..];
    if !tail.is_empty() {
        let parsed = stream.push(tail, false, runtime.library());
        let _ = runtime.set_program(parsed, true);
    }
    // Surviving to here without a panic is the assertion.
}
