//! Prints spec coverage: which standard-library components
//! `Registry::standard()` renders, and which it doesn't yet.
//!
//! `cargo run --example coverage`

use gpui_openui::Registry;
use std::collections::BTreeSet;

fn main() {
    let spec: serde_json::Value =
        serde_json::from_str(gpui_openui::STANDARD_LIBRARY_JSON).expect("bundled spec parses");
    let components = spec["components"]
        .as_object()
        .expect("spec has components object");
    let registry = Registry::standard();
    let registered: BTreeSet<&str> = registry.names().into_iter().collect();

    let mut missing: Vec<&str> = Vec::new();
    let mut present = 0usize;
    for name in components.keys() {
        if registered.contains(name.as_str()) {
            present += 1;
        } else {
            missing.push(name.as_str());
        }
    }

    // Group by the spec's own componentGroups when present.
    let mut printed_groups = BTreeSet::new();
    if let Some(groups) = spec["componentGroups"].as_array() {
        for group in groups {
            let gname = group["name"].as_str().unwrap_or("?");
            let members: Vec<&str> = group["components"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
                .unwrap_or_default();
            if members.is_empty() {
                continue;
            }
            let got = members.iter().filter(|m| registered.contains(**m)).count();
            println!("{gname}: {got}/{}", members.len());
            for m in &members {
                printed_groups.insert(*m);
            }
        }
    }
    let ungrouped: Vec<String> = components
        .keys()
        .filter(|k| !printed_groups.contains(k.as_str()))
        .cloned()
        .collect();
    if !ungrouped.is_empty() {
        let got = ungrouped.iter().filter(|m| registered.contains(m.as_str())).count();
        println!("(ungrouped): {got}/{}", ungrouped.len());
    }

    println!("\n{present} of {} components render.", components.len());
    if !missing.is_empty() {
        println!("Missing: {}", missing.join(", "));
    }
}
