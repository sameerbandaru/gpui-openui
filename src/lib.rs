//! gpui-openui: render streaming [OpenUI Lang](https://github.com/thesysdev/openui)
//! natively in [GPUI](https://www.gpui.rs) — no webview, no JavaScript.
//!
//! The model writes OpenUI Lang; [`OpenUiView`] re-parses it after every chunk
//! (via the upstream `openui-lang` streaming parser/evaluator) and draws the
//! page so far with native GPUI widgets, including a standard-library
//! `Registry` covering OpenUI's component set.
//!
//! Install in your app with a single dependency — the pinned GPUI types are
//! re-exported, so there is exactly one GPUI in the build:
//!
//! ```toml
//! [dependencies]
//! gpui-openui = { git = "https://github.com/sameerbandaru/gpui-openui" }
//! ```
//!
//! ```rust,ignore
//! let view = cx.new(|cx| OpenUiView::new(cx).with_tools(MyTools));
//! view.update(cx, |view, cx| view.push_chunk(chunk, cx)); // per stream chunk
//! view.update(cx, |view, cx| view.finish(cx));            // reply ended: queries run
//! ```

pub use gpui;
pub use gpui_component;
pub use gpui_platform;
pub use openui_lang;

/// The current platform's GPUI application builder (Windows/macOS/Linux).
/// End-user apps need only this crate: GPUI, gpui-component and the platform
/// backend are pinned once, here, so there is exactly one GPUI in the build.
pub fn application() -> gpui::Application {
    gpui_platform::application()
}

pub mod components;
pub mod props;
pub mod registry;
pub mod view;

pub use registry::Registry;
pub use view::{ActionEvent, OpenUiView, ToolError, Tools};

use std::sync::{Arc, OnceLock};

/// The standard OpenUI library spec (82 components), generated from
/// `@openuidev/react-ui` 0.20.3 — see `scripts/library-spec/`.
pub const STANDARD_LIBRARY_JSON: &str = include_str!("../assets/openui-library.json");
/// Full system prompt for the standard library (non-Gateway endpoints).
pub const SYSTEM_PROMPT: &str = include_str!("../assets/system-prompt.md");
/// Gateway-managed system prompt block (`cloud: true`).
pub const GATEWAY_SYSTEM_PROMPT: &str = include_str!("../assets/gateway-system-prompt.txt");

static STANDARD_LIBRARY: OnceLock<Arc<openui_lang::Library>> = OnceLock::new();

/// The parsed standard library, shared by every view.
pub fn standard_library() -> Arc<openui_lang::Library> {
    STANDARD_LIBRARY
        .get_or_init(|| {
            Arc::new(
                openui_lang::Library::from_text(STANDARD_LIBRARY_JSON)
                    .expect("bundled standard library spec parses"),
            )
        })
        .clone()
}
