#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failure is the point"
)]
//! Spec 0042's shared fixture (`crates/tc-core/tests/fixtures/view/`, described there) through the terminal app's own
//! table code: its columns, its context and the export read as it reads `task export`. It must make the cells the
//! engine's test checked in, and draw every role among them. The table's drawing reads nothing of the taskrc itself.

use meghnaad_tui::{model, theme};
use serde_json::{json, Value};
use std::path::PathBuf;
use tc_core::cells::{self, Row};
use tc_core::dates::Clock;
use tc_core::export::{self, WorkingSet};
use tc_core::transform::Rule;

fn fixture(name: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tc-core/tests/fixtures/view");
    std::fs::read_to_string(dir.join(name)).unwrap()
}

fn json_of(name: &str) -> Value {
    serde_json::from_str(&fixture(name)).unwrap()
}

/// Whether `role` is an instance of the pattern `pattern` (`uda.<name>.<value>` is `uda.size.L`).
fn instance(role: &str, pattern: &str) -> bool {
    let (r, p): (Vec<&str>, Vec<&str>) = (role.split('.').collect(), pattern.split('.').collect());
    let fits = |r: &str, p: &str| match p {
        "<n>" => r.parse::<usize>().is_ok(),
        _ if p.starts_with('<') => !r.is_empty(),
        _ => r == p,
    };
    r.len() == p.len() && r.iter().zip(&p).all(|(r, p)| fits(r, p))
}

#[test]
fn the_terminal_makes_the_fixtures_cells() {
    let cfg = tc_core::taskrc::parse(&fixture("taskrc")).config;
    let view = json_of("view.json");
    let settings = json_of("settings.json");
    let expected = json_of("expected.json");
    let now = view["now"].as_i64().unwrap();
    let tz = i32::try_from(view["tz"].as_i64().unwrap()).unwrap();
    let report = view["report"].as_str().unwrap();

    // The transformations as the app hands them on: a condition's tasks are what `task` matched.
    let rules: Vec<Rule> = settings["appearance"]["transformations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let mut rule: Rule = serde_json::from_value(r.clone()).unwrap();
            if let Some(c) = rule.condition().map(str::to_owned) {
                rule.tasks = Some(serde_json::from_value(view["matches"][&c].clone()).unwrap());
            }
            rule
        })
        .collect();
    let tasks: Vec<Value> = serde_json::from_str(&fixture("export.json")).unwrap();
    let mut read: Vec<_> = tasks.iter().map(|t| export::task(t, &cfg).unwrap()).collect();
    let working = WorkingSet::of(&read);
    for t in &mut read {
        working.link(t);
    }
    let mut clock = Clock::utc(now);
    clock.tz_offset = tz;
    clock.week_starts_monday = cfg.week_starts_monday();
    let rows: Vec<Row> = read.iter().map(|t| working.row(t, &clock)).collect();
    let (cols, labels) = model::columns(&cfg, report);
    let look = model::Look {
        rules: &rules,
        id_fallback: settings["appearance"]["idFallback"].as_bool().unwrap_or(false),
    };
    let ctx = model::ctx_in(&cfg, report, tasks.iter().flat_map(model::moments), now, look, |_| tz);
    let table = cells::format(&cols, &rows, &ctx);

    assert_eq!(json!(rows), expected["rows"], "the rows, read from the export");
    let want: Vec<&str> = expected["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels, want, "the columns' labels");
    assert!(json!(table) == expected["table"], "the cells differ from the engine's");

    // Every role among the cells is one the terminal draws, and so is every role the engine can give.
    for pattern in cells::ROLES {
        assert!(
            theme::CELL_ROLES.iter().any(|(p, _)| p == pattern),
            "the terminal does not say how it draws {pattern}"
        );
    }
    assert_eq!(
        theme::CELL_ROLES.len(),
        cells::ROLES.len(),
        "a role the engine no longer gives"
    );
    for cell in table.cells.iter().flatten() {
        for role in cell.look.iter().flat_map(|l| &l.roles) {
            assert!(theme::CELL_ROLES.iter().any(|(p, _)| instance(role, p)), "{role}");
        }
        // A pill is in its own colour, or grey for a value not among the choices.
        if let Some(place) = cell.look.as_ref().and_then(tc_core::cells::Look::choice) {
            let grey = theme::pill_style(None);
            assert_eq!(
                theme::pill_style(cell.look.as_ref()) == grey,
                place.is_none(),
                "{}",
                cell.text
            );
        }
    }
}

#[test]
fn the_terminals_table_works_out_no_colour_of_its_own() {
    // The table's drawing, from `is_pill` to the end of `report_table`: it draws the engine's look and reads nothing
    // of the taskrc for a colour, a pill's hue or a transformation.
    let ui = include_str!("../src/ui.rs");
    let start = ui.find("fn is_pill(").unwrap();
    let table = ui[start..].find("pub fn report_table(").unwrap() + start;
    let end = ui[table..].find("\n}\n").unwrap() + table;
    let drawing = &ui[start..end];
    for word in [
        "theme::choice",
        "cfg.settings",
        "color::",
        "palette",
        "Rules::",
        "transform::",
    ] {
        assert!(!drawing.contains(word), "the table's drawing uses {word}");
    }
}
