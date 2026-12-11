//! Tolerant prop readers for evaluated elements.
//!
//! Mid-stream a prop can be missing, null, or a half-arrived value. Every
//! reader here returns `None`/empty instead of panicking, so a render
//! function can draw what it has and skip the rest.

use openui_lang::{Element, Plan, Value};

pub struct Props<'a>(pub &'a Element);

impl<'a> Props<'a> {
    pub fn of(el: &'a Element) -> Self {
        Props(el)
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.props.get(name)
    }

    /// Text form of a string/number/bool prop.
    pub fn text(&self, name: &str) -> Option<String> {
        match self.get(name) {
            Some(Value::Str(s)) => Some(s.clone()),
            Some(Value::Num(n)) => Some(fmt_num(*n)),
            Some(Value::Bool(b)) => Some(b.to_string()),
            _ => None,
        }
    }

    pub fn f64(&self, name: &str) -> Option<f64> {
        match self.get(name) {
            Some(Value::Num(n)) => Some(*n),
            Some(Value::Str(s)) => s.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn boolean(&self, name: &str) -> Option<bool> {
        match self.get(name) {
            Some(Value::Bool(b)) => Some(*b),
            _ => None,
        }
    }

    pub fn list(&self, name: &str) -> Option<&Vec<Value>> {
        match self.get(name) {
            Some(Value::List(items)) => Some(items),
            _ => None,
        }
    }

    /// Items of a list prop that are component instances, in order.
    pub fn elements(&self, name: &str) -> Vec<Element> {
        self.list(name)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| match v {
                        Value::Element(el) => Some((**el).clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn element(&self, name: &str) -> Option<Element> {
        match self.get(name) {
            Some(Value::Element(el)) => Some((**el).clone()),
            _ => None,
        }
    }

    pub fn strings(&self, name: &str) -> Vec<String> {
        self.list(name)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| match v {
                        Value::Str(s) => Some(s.clone()),
                        Value::Num(n) => Some(fmt_num(*n)),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn f64s(&self, name: &str) -> Vec<f64> {
        self.list(name)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| match v {
                        Value::Num(n) => Some(*n),
                        Value::Str(s) => s.trim().parse().ok(),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// An action prop (`actions`), when the model wrote one.
    pub fn plan(&self, name: &str) -> Option<Plan> {
        match self.get(name) {
            Some(Value::Plan(plan)) => Some(plan.clone()),
            _ => None,
        }
    }

    /// The `$variable` a bindable prop is bound to, if any.
    pub fn bound(&self, name: &str) -> Option<String> {
        match self.get(name) {
            Some(Value::Bind(var)) => Some(var.clone()),
            _ => None,
        }
    }

    /// Display text for any scalar value (used for list items, table cells).
    pub fn value_text(value: &Value) -> Option<String> {
        match value {
            Value::Str(s) => Some(s.clone()),
            Value::Num(n) => Some(fmt_num(*n)),
            Value::Bool(b) => Some(b.to_string()),
            _ => None,
        }
    }
}

pub fn fmt_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        let mut s = format!("{n:.2}");
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        s
    }
}
