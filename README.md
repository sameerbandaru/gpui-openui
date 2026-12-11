# gpui-openui

Render [OpenUI Lang](https://github.com/thesysdev/openui) natively in
[GPUI](https://www.gpui.rs), live, as the model writes it. No webview, no
JavaScript — and **built and verified on Windows**, macOS and Linux.

OpenUI Lang is the compact language a model writes to describe a user
interface instead of answering in prose: one statement per line, components
called by name, references that can arrive before or after what they point
to.

```text
root = Stack([header, stats, explain])
header = CardHeader("Orders", "Today so far")
stats = Card([TextContent("Open orders", "small"), TextContent("" + orders.open, "large-heavy")])
orders = Query("count_orders", {}, {open: 0})
explain = Button("Explain the trend", Action([@ToAssistant("Explain today's orders")]))
```

## Why this one

- **One `cargo add`.** The pinned GPUI stack (`gpui-pre =0.3.16` +
  `gpui-component 0.13`) is a dependency of this crate and re-exported, so
  your app has exactly one GPUI in the build — nothing else to pin by hand:

  ```toml
  [dependencies]
  gpui-openui = { git = "https://github.com/sameerbandaru/gpui-openui" }
  ```

- **Streaming by construction.** `OpenUiView` re-parses after every chunk
  with the upstream `openui-lang` streaming parser/evaluator (the Rust port
  of `@openuidev/lang-core`) and redraws the page so far: half-written
  strings grow, not-yet-written statements hold layout space, and widget
  state (input values, tab selection, scroll) survives re-parses through
  stable element keys. Queries run when the reply ends (`finish`); a cut
  reply (`stop`) keeps what arrived and runs none.

- **The standard library.** `Registry::standard()` renders OpenUI's standard
  component set (`assets/openui-library.json`, generated from
  `@openuidev/react-ui` 0.20.3 — see `scripts/library-spec/`). Run
  `cargo run --example coverage` for the live count and missing list.

## Requirements

Recent stable Rust (tested with 1.100) and, on Windows, the MSVC build tools
(the `cargo` toolchain itself defaults to the MSVC ABI). On Linux, anything
built with GPUI links against X11/Wayland system libraries:

```sh
sudo apt install libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libfontconfig-dev libwayland-dev
```

## Try it

```sh
git clone https://github.com/sameerbandaru/gpui-openui && cd gpui-openui
cargo run --example minimal   # streams a small dashboard into a window
cargo run --example demo      # replay recorded replies, pick fixtures, click actions
cargo run --example coverage  # prints standard-library coverage
```

## Use it in your app

```rust
use gpui_openui::{application, OpenUiView};

// Startup: platform application + gpui-component theme, via this crate only.
application().run(|cx: &mut gpui_openui::gpui::App| {
    gpui_openui::gpui_component::init(cx);
    // open a window whose root is gpui_component::Root wrapping your view
});

// Then, per streamed chunk:
let view = cx.new(|cx| OpenUiView::new(cx).with_tools(MyTools));
view.update(cx, |view, cx| view.push_chunk(chunk, cx)); // as chunks arrive
view.update(cx, |view, cx| view.finish(cx));            // reply ended: queries run
view.update(cx, |view, cx| view.stop(cx));              // or cut short: no queries run
```

Host `Tools` answer a page's `Query`/`Mutation` statements; page actions
reach the host as [`ActionEvent`]s via `cx.subscribe` (button labels with no
plan, `@ToAssistant` messages with their params and form state, library
actions). Remote images load when the host installs an HTTP client on the
app (`cx.set_http_client`) — GPUI's default refuses every request.

Swap any single component (or start from an empty registry with a library of
your own from a `LibrarySpec` JSON) with `registry.register("Name", f)`.

## Spec coverage

`cargo run --example coverage` prints the live table; current result:

```text
Layout: 10/10
Content: 11/11
Tables: 3/3
Charts (2D): 6/6
Charts (1D): 4/4
Charts (Scatter): 3/3
Forms: 19/19
Buttons: 3/3
Data Display: 6/6
Cards: 17/17

82 of 82 components render.
```

Honest simplifications (rendered natively, but not pixel-identical to the
React versions):

- Remote images render as labelled frames until the host installs an HTTP
  client (`cx.set_http_client`) — the demo does this for its fixtures.
- Chart markers are small squares; charts show captions/ranges rather than
  y-axis tick labels; Pie/Radial are fixed-size, Radar uses a fixed stage.
  Tabular-row series (`[[category, v1, v2], …]` from queries) are not yet
  read — `Series` elements are.
- EditableTable select cells cycle options on click (no popup menu);
  DatePicker has Today/+1-day buttons instead of a calendar popup; Slider
  uses steppers + a fill track (no range mode); `pattern` validation rules
  are skipped rather than faked.
- Card-block carousels show the first item with a counter; Modal is an
  in-flow overlay (no focus trap or Escape dismissal).

## Licence

MIT. `assets/` holds OpenUI's standard library spec and system prompts,
generated from `@openuidev/react-ui` 0.20.3 (MIT, Copyright Thesys Inc.).
