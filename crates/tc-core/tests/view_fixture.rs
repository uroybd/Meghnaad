#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failure is the point"
)]
//! Spec 0042's shared fixture (`tests/fixtures/view/`): a `task export` made by the real `task` 3.6.0, the taskrc it
//! was made with, a `settings.json` with every kind of transformation, and `view.json` (the report, the clock, and the
//! tasks each condition matched, as a front end asks `task`). This test makes the table from them as the engine makes
//! it and checks it against `expected.json`, which the web's, the phone's and the terminal's own tests read too: each
//! runs the same table through its own code and must get the same cells, every role among them mapped.
//!
//! `UPDATE_VIEW_FIXTURE=1 cargo test -p tc-core --test view_fixture` writes `expected.json` anew, after a change that
//! means to change the cells; review its diff.

use serde_json::{json, Value};
use std::path::PathBuf;
use tc_core::cells::{self, Col, Ctx, Row};
use tc_core::dates::Clock;
use tc_core::export::{self, WorkingSet};
use tc_core::transform::Rule;
use tc_core::{run, settings_version, taskrc};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/view")
}

fn text(name: &str) -> String {
    std::fs::read_to_string(dir().join(name)).unwrap()
}

fn json_of(name: &str) -> Value {
    serde_json::from_str(&text(name)).unwrap()
}

/// The fixture's transformations as a front end hands them on: each with a condition carries the tasks `task` matched.
fn rules(settings: &Value, view: &Value) -> Vec<Rule> {
    let list = settings["appearance"]["transformations"].as_array().unwrap();
    list.iter()
        .map(|r| {
            let mut rule: Rule = serde_json::from_value(r.clone()).unwrap();
            if let Some(c) = rule.condition().map(str::to_owned) {
                rule.tasks = Some(serde_json::from_value(view["matches"][&c].clone()).unwrap());
            }
            rule
        })
        .collect()
}

/// What the engine makes of the fixture: the report's columns, the rows read from the export, the taskrc as parsed,
/// and the table.
fn made() -> Value {
    let cfg = taskrc::parse(&text("taskrc")).config;
    let view = json_of("view.json");
    let settings = json_of("settings.json");
    let now = view["now"].as_i64().unwrap();
    let tz = i32::try_from(view["tz"].as_i64().unwrap()).unwrap();
    let report = view["report"].as_str().unwrap();

    let mut tasks = export::read(&text("export.json"), &cfg).unwrap();
    let working = WorkingSet::of(&tasks);
    for t in &mut tasks {
        working.link(t);
    }
    let mut clock = Clock::utc(now);
    clock.tz_offset = tz;
    clock.week_starts_monday = cfg.week_starts_monday();
    let rows: Vec<Row> = tasks.iter().map(|t| working.row(t, &clock)).collect();

    let def = &cfg.reports[report];
    let columns = run::describe_columns(&def.columns, &def.labels, &cfg);
    let cols: Vec<Col> = serde_json::from_value(json!(columns
        .iter()
        .map(|c| json!({ "name": c.name, "format": c.format, "kind": c.kind }))
        .collect::<Vec<_>>()))
    .unwrap();
    let id_fallback = settings["appearance"]["idFallback"].as_bool().unwrap_or(false);
    let ctx = Ctx::of(
        &cfg,
        Some(report),
        &rules(&settings, &view),
        id_fallback,
        now,
        tz,
        Vec::new(),
    );
    let table = cells::format(&cols, &rows, &ctx);
    json!({ "columns": columns, "rows": rows, "config": cfg, "table": table })
}

#[test]
fn the_fixture_makes_the_cells_checked_in() {
    let made = made();
    let path = dir().join("expected.json");
    if std::env::var_os("UPDATE_VIEW_FIXTURE").is_some() {
        std::fs::write(&path, serde_json::to_string_pretty(&made).unwrap() + "\n").unwrap();
    }
    let expected: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(
        made == expected,
        "the cells differ from expected.json: run with UPDATE_VIEW_FIXTURE=1 if the change means it, and review the diff"
    );
}

#[test]
fn the_fixture_settings_are_at_the_current_version() {
    let keys: Value = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/public/keymaps/default.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(settings_version::migrate(&json_of("settings.json"), &keys).is_none());
}

/// Whether `role` is an instance of the pattern `pattern` from `ROLES` (`uda.<name>.<value>` is `uda.size.L`).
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
fn the_fixture_gives_every_role_and_every_kind_of_transformation() {
    let made = made();
    let cells: Vec<&Value> = made["table"]["cells"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|row| row.as_array().unwrap())
        .collect();
    let roles: Vec<&str> = cells
        .iter()
        .flat_map(|c| c["look"]["roles"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    // Every role the engine can give is in the fixture, so a front end that maps the fixture's maps them all.
    for pattern in cells::ROLES {
        assert!(
            roles.iter().any(|r| instance(r, pattern)),
            "no cell has the role {pattern}"
        );
    }
    for r in &roles {
        assert!(
            cells::ROLES.iter().any(|p| instance(r, p)),
            "{r} is in no pattern of ROLES"
        );
    }
    // Every kind of transformation shows in the cells: trim and truncate in the text (what is stored is the value),
    // a case and an affix under a condition in a choice's label, a regex link and an affix in Markdown.
    let texts: Vec<&str> = cells.iter().filter_map(|c| c["text"].as_str()).collect();
    let labels: Vec<&str> = cells.iter().filter_map(|c| c["label"].as_str()).collect();
    assert!(cells
        .iter()
        .any(|c| c["text"] == "Blocked by the plan" && c["value"] == "  Blocked by the plan  "));
    assert!(texts.contains(&"Wait for the delivery of…"));
    assert!(labels.contains(&"In Progress"));
    assert!(labels.contains(&"★ L"), "the condition's task has the prefix");
    assert!(!labels.contains(&"★ M"), "a task the condition did not match has none");
    let markdown: Vec<String> = cells
        .iter()
        .map(|c| c["blocks"].to_string() + &c["notes"].to_string())
        .collect();
    assert!(markdown.iter().any(|m| m.contains("https://tracker.example/ABC-12")));
    assert!(markdown.iter().any(|m| m.contains("Note: ")));
    // A style from the taskrc: its own `color.uda.priority.H`.
    assert!(cells.iter().any(|c| c["look"]["style"]["fg"] == json!(5)));
}
