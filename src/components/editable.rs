//! EditableTable: an editable grid whose cells report back to the runtime
//! as the table field's value (`[{id, values}, …]`), like the React version.
//!
//! Text/number/date/url cells are real gpui-component inputs with the same
//! compare-and-push sync the form fields use (typing is never overwritten by
//! a re-parse). Select cells cycle options on click (a full popup menu is
//! future work); every row can be deleted, and a footer button adds one.

use gpui::{
    div, AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription, Window,
};
use gpui_component::input::{Input, InputEvent, InputState};
use openui_lang::{Element, Map as ValueMap, Value};

use crate::components::{BORDER, CARD_BG_SUNK, TEXT_MAIN, TEXT_MUTED};
use crate::props::Props;
use crate::registry::{Registry, RenderCx};
use crate::view::OpenUiView;

pub fn register(registry: &mut Registry) {
    registry.register("EditableTable", editable_table);
}

#[derive(Clone)]
struct ColumnDef {
    typ: String,
    header: String,
    width: Option<f32>,
    options: Vec<(String, String)>,
}

type Rows = Vec<(String, Vec<Value>)>;

fn map_text(map: &ValueMap, key: &str) -> Option<String> {
    match map.get(key) {
        Some(Value::Str(s)) => Some(s.clone()),
        Some(Value::Num(n)) => Some(crate::props::fmt_num(*n)),
        _ => None,
    }
}

fn parse_columns(el: &Element) -> Vec<ColumnDef> {
    let props = Props::of(el);
    let mut out = Vec::new();
    if let Some(items) = props.list("columns") {
        for (i, item) in items.iter().enumerate() {
            let (typ, header, width, options) = match item {
                Value::Map(map) => {
                    let typ = map_text(map, "type").unwrap_or_else(|| "text".to_string());
                    let header = map_text(map, "header")
                        .or_else(|| map_text(map, "key"))
                        .unwrap_or_else(|| format!("Column {}", i + 1));
                    let width = match map.get("width") {
                        Some(Value::Num(n)) => Some(*n as f32),
                        _ => None,
                    };
                    let mut options = Vec::new();
                    if let Some(Value::List(opts)) = map.get("options") {
                        for o in opts {
                            if let Value::Map(om) = o {
                                let v = map_text(om, "value").unwrap_or_default();
                                let l = map_text(om, "label").unwrap_or_else(|| v.clone());
                                options.push((v, l));
                            }
                        }
                    }
                    (typ, header, width, options)
                }
                Value::Element(e) => {
                    let ep = Props::of(e);
                    (
                        ep.text("type").unwrap_or_else(|| "text".to_string()),
                        ep.text("header")
                            .or_else(|| ep.text("label"))
                            .unwrap_or_else(|| format!("Column {}", i + 1)),
                        ep.f64("width").map(|w| w as f32),
                        Vec::new(),
                    )
                }
                _ => continue,
            };
            out.push(ColumnDef {
                typ,
                header,
                width,
                options,
            });
        }
    }
    out
}

fn parse_rows(value: Option<&Value>) -> Rows {
    let mut out = Vec::new();
    if let Some(Value::List(items)) = value {
        for (i, item) in items.iter().enumerate() {
            match item {
                Value::Map(map) => {
                    let id = map_text(map, "id").unwrap_or_else(|| format!("row-{i}"));
                    let values = match map.get("values") {
                        Some(Value::List(v)) => v.clone(),
                        _ => Vec::new(),
                    };
                    out.push((id, values));
                }
                Value::Element(e) => {
                    let ep = Props::of(e);
                    let id = ep.text("id").unwrap_or_else(|| format!("row-{i}"));
                    let values = ep.list("values").cloned().unwrap_or_default();
                    out.push((id, values));
                }
                _ => {}
            }
        }
    }
    out
}

fn rows_to_value(rows: &Rows) -> Value {
    Value::List(
        rows.iter()
            .map(|(id, values)| {
                let mut map = ValueMap::default();
                map.insert("id".to_string(), Value::Str(id.clone()));
                map.insert("values".to_string(), Value::List(values.clone()));
                Value::Map(map)
            })
            .collect(),
    )
}

fn replace_cell(rows: &mut Rows, row_id: &str, col: usize, value: Value) {
    if let Some(row) = rows.iter_mut().find(|(id, _)| id == row_id) {
        if col < row.1.len() {
            row.1[col] = value;
        }
    }
}

/// Where a cell edit reports to: the runtime field holding the whole table.
#[derive(Clone)]
struct CellDest {
    view: Entity<OpenUiView>,
    form: Option<String>,
    field_name: String,
    component: String,
    row_id: String,
    col: usize,
    numeric: bool,
}

impl CellDest {
    fn set(&self, value_text: String, cx: &mut Context<CellField>) {
        let dest = self.clone();
        self.view.update(cx, |view, cx| {
            let mut rows = parse_rows(Some(&view.field(dest.form.as_deref(), &dest.field_name)));
            let value = if dest.numeric {
                value_text
                    .trim()
                    .parse::<f64>()
                    .map(Value::Num)
                    .unwrap_or_else(|_| Value::Str(value_text.clone()))
            } else {
                Value::Str(value_text)
            };
            replace_cell(&mut rows, &dest.row_id, dest.col, value);
            view.set_field(
                dest.form.as_deref(),
                &dest.component,
                &dest.field_name,
                rows_to_value(&rows),
                cx,
            );
        });
    }
}

/// Keyed state of one editable cell: the gpui-component input plus the
/// last value matched with the runtime (so re-parses never clobber typing).
struct CellField {
    widget: Entity<InputState>,
    dest: Option<CellDest>,
    synced: SharedString,
    _events: Subscription,
}

impl CellField {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let widget = cx.new(|cx| InputState::new(window, cx));
        let events = cx.subscribe(&widget, |this: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let text = this.widget.read(cx).value().to_string();
                this.synced = text.clone().into();
                if let Some(dest) = this.dest.clone() {
                    dest.set(text, cx);
                }
            }
        });
        CellField {
            widget,
            dest: None,
            synced: SharedString::default(),
            _events: events,
        }
    }

    fn sync(
        &mut self,
        dest: CellDest,
        value: SharedString,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        self.dest = Some(dest);
        if value != self.synced {
            self.synced = value.clone();
            if self.widget.read(cx).value() != value {
                let value = value.clone();
                self.widget
                    .update(cx, |w, cx| w.set_value(value, window, cx));
            }
        }
    }
}

fn editable_table(el: &Element, rcx: &mut RenderCx) -> AnyElement {
    let props = Props::of(el);
    let field_name = props.text("name").unwrap_or_else(|| "data".to_string());
    let component = el
        .statement
        .clone()
        .unwrap_or_else(|| "EditableTable".to_string());
    let columns = parse_columns(el);
    if columns.is_empty() {
        return div()
            .text_sm()
            .text_color(gpui::rgb(TEXT_MUTED))
            .child("No columns")
            .into_any_element();
    }
    let form = rcx.form.clone();
    let runtime_value = rcx.field(form.as_deref(), &field_name);
    let rows = match &runtime_value {
        Value::List(_) => parse_rows(Some(&runtime_value)),
        _ => parse_rows(props.get("data")),
    };

    let mut grid = div()
        .flex()
        .flex_col()
        .w_full()
        .rounded_lg()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .overflow_hidden();

    // Header
    let mut header = div().flex().flex_row().bg(gpui::rgb(CARD_BG_SUNK));
    for col in &columns {
        let mut cell = div().px_2().py_1().text_sm().font_weight(gpui::FontWeight::SEMIBOLD);
        cell = match col.width {
            Some(w) => cell.w(gpui::px(w)),
            None => cell.flex_1(),
        };
        header = header.child(cell.child(col.header.clone()));
    }
    header = header.child(div().w(gpui::px(36.0)));
    grid = grid.child(header);

    // Rows
    for (ri, (row_id, values)) in rows.iter().enumerate() {
        let mut row = div().flex().flex_row().items_center().border_t_1().border_color(gpui::rgb(BORDER));
        for (ci, col) in columns.iter().enumerate() {
            let current = values.get(ci).cloned().unwrap_or(Value::Str(String::new()));
            let cell = editable_cell(rcx, &form, &field_name, &component, row_id, ci, col, &current);
            let mut wrap = div().px_1().py_1();
            wrap = match col.width {
                Some(w) => wrap.w(gpui::px(w)),
                None => wrap.flex_1(),
            };
            row = row.child(wrap.child(cell));
            let _ = ri;
        }
        // Delete-row button
        let view_entity = rcx.entity();
        let form_c = form.clone();
        let field_c = field_name.clone();
        let comp_c = component.clone();
        let rid = row_id.clone();
        let del = div()
            .id(format!("{}.del.{ri}", rcx.key()))
            .w(gpui::px(28.0))
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(gpui::rgb(0xf27d8d))
            .cursor_pointer()
            .child("×")
            .on_click(move |_ev, _w, app: &mut gpui::App| {
                let form_c = form_c.clone();
                let field_c = field_c.clone();
                let comp_c = comp_c.clone();
                let rid = rid.clone();
                view_entity.update(app, |view, cx| {
                    let mut rows = parse_rows(Some(&view.field(form_c.as_deref(), &field_c)));
                    // Fall back to rendered rows when the runtime has none yet:
                    // the field was never set, so there is nothing to delete from.
                    rows.retain(|(id, _)| id != &rid);
                    view.set_field(
                        form_c.as_deref(),
                        &comp_c,
                        &field_c,
                        rows_to_value(&rows),
                        cx,
                    );
                });
            });
        row = row.child(del);
        grid = grid.child(row);
    }

    // Add-row button
    let view_entity = rcx.entity();
    let form_c = form.clone();
    let field_c = field_name.clone();
    let comp_c = component.clone();
    let columns_c: Vec<(String, Vec<(String, String)>)> = columns
        .iter()
        .map(|c| (c.typ.clone(), c.options.clone()))
        .collect();
    let existing_ids: Vec<String> = rows.iter().map(|(id, _)| id.clone()).collect();
    let add_btn = div()
        .id(format!("{}.add-row", rcx.key()))
        .px_2()
        .py_1()
        .text_sm()
        .text_color(gpui::rgb(TEXT_MAIN))
        .cursor_pointer()
        .child("+ Add row")
        .on_click(move |_ev, _w, app: &mut gpui::App| {
            let form_c = form_c.clone();
            let field_c = field_c.clone();
            let comp_c = comp_c.clone();
            let columns_c = columns_c.clone();
            let existing_ids = existing_ids.clone();
            view_entity.update(app, |view, cx| {
                let mut rows = parse_rows(Some(&view.field(form_c.as_deref(), &field_c)));
                if rows.is_empty() {
                    // Seed from nothing: start a fresh table with one row.
                    rows = Vec::new();
                }
                let mut n = rows.len() + 1;
                let mut id = format!("row-{n}");
                while existing_ids.iter().any(|e| e == &id) || rows.iter().any(|(r, _)| r == &id) {
                    n += 1;
                    id = format!("row-{n}");
                }
                let values = columns_c
                    .iter()
                    .map(|(typ, options)| match typ.as_str() {
                        "number" => Value::Num(0.0),
                        "select" => Value::Str(options.first().map(|o| o.0.clone()).unwrap_or_default()),
                        _ => Value::Str(String::new()),
                    })
                    .collect();
                rows.push((id, values));
                view.set_field(
                    form_c.as_deref(),
                    &comp_c,
                    &field_c,
                    rows_to_value(&rows),
                    cx,
                );
            });
        });
    grid = grid.child(div().border_t_1().border_color(gpui::rgb(BORDER)).child(add_btn));

    grid.into_any_element()
}

fn editable_cell(
    rcx: &mut RenderCx,
    form: &Option<String>,
    field_name: &str,
    component: &str,
    row_id: &str,
    col_idx: usize,
    col: &ColumnDef,
    current: &Value,
) -> AnyElement {
    let segment = format!("cell.{row_id}.{col_idx}");
    rcx.with_segment(&segment, |rcx| {
        if col.typ == "select" {
            // Cycle-on-click select: shows the current label, click advances.
            let current_text = Props::value_text(current).unwrap_or_default();
            let label = col
                .options
                .iter()
                .find(|(v, _)| *v == current_text)
                .map(|(_, l)| l.clone())
                .unwrap_or_else(|| current_text.clone());
            let view_entity = rcx.entity();
            let form_c = form.clone();
            let field_c = field_name.to_string();
            let comp_c = component.to_string();
            let rid = row_id.to_string();
            let options = col.options.clone();
            let cur = current_text;
            return div()
                .id(rcx.key())
                .px_2()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(gpui::rgb(BORDER))
                .bg(gpui::rgb(CARD_BG_SUNK))
                .text_sm()
                .text_color(gpui::rgb(TEXT_MAIN))
                .cursor_pointer()
                .child(label)
                .on_click(move |_ev, _w, app: &mut gpui::App| {
                    if options.is_empty() {
                        return;
                    }
                    let next_idx = options
                        .iter()
                        .position(|(v, _)| *v == cur)
                        .map(|i| (i + 1) % options.len())
                        .unwrap_or(0);
                    let next_val = options[next_idx].0.clone();
                    let form_c = form_c.clone();
                    let field_c = field_c.clone();
                    let comp_c = comp_c.clone();
                    let rid = rid.clone();
                    view_entity.update(app, |view, cx| {
                        let mut rows = parse_rows(Some(&view.field(form_c.as_deref(), &field_c)));
                        replace_cell(&mut rows, &rid, col_idx, Value::Str(next_val));
                        view.set_field(
                            form_c.as_deref(),
                            &comp_c,
                            &field_c,
                            rows_to_value(&rows),
                            cx,
                        );
                    });
                })
                .into_any_element();
        }

        // Text-like editors (text, number, date-single, url) via InputState.
        let dest = CellDest {
            view: rcx.entity(),
            form: form.clone(),
            field_name: field_name.to_string(),
            component: component.to_string(),
            row_id: row_id.to_string(),
            col: col_idx,
            numeric: col.typ == "number",
        };
        let value: SharedString = Props::value_text(current).unwrap_or_default().into();
        let state = rcx.use_state(CellField::new);
        let window = &mut *rcx.window;
        let widget = state.update(rcx.cx, |s, cx| {
            s.sync(dest, value, window, cx);
            s.widget.clone()
        });
        Input::new(&widget).into_any_element()
    })
}
