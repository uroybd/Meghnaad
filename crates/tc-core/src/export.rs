//! `task export`: a task as Taskwarrior writes it as JSON, so the file can go back in with `task import`.
//!
//! This is a port of `Task::composeJSON(decorate = true)` and `CmdExport`. It works from the stored
//! properties (not from the app's own row), which is why the keys come out sorted, dates as
//! `20261009T120000Z`, numeric UDAs bare, and `id`, `annotations`, `tags`, `depends` and `urgency`
//! placed where Taskwarrior puts them.
//!
//! It also reads that JSON back ([`read`]) as the engine's facts, for a front end whose backend is the real `task`
//! (the terminal app): the same rows, colours and cells as the engine's own, from what `task` exported.

use crate::dates::Clock;
use crate::model::{Facts, Note};
use crate::taskrc::{Config, UdaType};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use taskchampion::chrono::{TimeZone, Utc};
use uuid::Uuid;

/// How an attribute's value is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// An epoch, written as an ISO 8601 UTC time (and left out when it is 0 or unreadable).
    Date,
    /// Written as it is stored, without quotes.
    Numeric,
    /// Quoted as it is stored.
    Duration,
    /// Quoted, with JSON escapes.
    Text,
}

/// The attributes Taskwarrior's columns give a type; every other property is text.
fn core_kind(name: &str) -> Kind {
    match name {
        "due" | "end" | "entry" | "modified" | "scheduled" | "start" | "until" | "wait" => Kind::Date,
        "imask" | "iter_count" => Kind::Numeric,
        "recur" => Kind::Duration,
        _ => Kind::Text,
    }
}

/// `json::encode`: the escapes Taskwarrior writes. Notably `/` becomes `\/`; other characters, UTF-8
/// included, are left as they are.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// `20261009T120000Z` for an epoch.
pub fn iso(epoch: i64) -> String {
    Utc.timestamp_opt(epoch, 0)
        .single()
        .map(|d| d.format("%Y%m%dT%H%M%SZ").to_string())
        .unwrap_or_default()
}

/// The epoch of a date as `export` writes it (`20261009T120000Z`); `None` for anything else.
pub fn from_iso(text: &str) -> Option<i64> {
    taskchampion::chrono::NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%SZ")
        .ok()
        .map(|d| d.and_utc().timestamp())
}

/// A number the way C++'s `ostream << float` prints it (`%g`, six significant digits): `12.5371`,
/// `2.7`, `1e+06`.
pub fn g6(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    if !x.is_finite() {
        return "0".into();
    }
    let sci = format!("{x:.5e}"); // d.ddddde<exp>
    let (mant, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    if !(-4..6).contains(&exp) {
        let mant = mant.trim_end_matches('0').trim_end_matches('.');
        return format!("{mant}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    let decimals = (5 - exp).max(0) as usize;
    let fixed = format!("{x:.decimals$}");
    if fixed.contains('.') {
        fixed.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        fixed
    }
}

/// One task as JSON, from its stored properties. `id` is the working-set id (0 when it has none) and
/// `urgency` its score. `uda` gives the type of a user defined attribute.
pub fn compose(
    data: &BTreeMap<String, String>,
    id: u32,
    urgency: f64,
    uda: &dyn Fn(&str) -> Option<UdaType>,
) -> String {
    let mut out = String::from("{");
    out.push_str(&format!("\"id\":{id}"));

    for (k, v) in data {
        if k.starts_with("annotation_")
            || k == "tags"
            || k.starts_with("tag_")
            || k == "depends"
            || k.starts_with("dep_")
        {
            continue;
        }
        if v.is_empty() {
            continue;
        }
        let kind = match uda(k) {
            Some(UdaType::Date) => Kind::Date,
            Some(UdaType::Numeric) => Kind::Numeric,
            Some(UdaType::Duration) => Kind::Duration,
            Some(_) => Kind::Text,
            None => core_kind(k),
        };
        match kind {
            Kind::Date => {
                let epoch: i64 = v.trim().parse().unwrap_or(0);
                if epoch != 0 {
                    out.push_str(&format!(",\"{k}\":\"{}\"", iso(epoch)));
                }
            }
            Kind::Numeric => out.push_str(&format!(",\"{k}\":{v}")),
            Kind::Duration => out.push_str(&format!(",\"{k}\":\"{v}\"")),
            Kind::Text => out.push_str(&format!(",\"{k}\":\"{}\"", encode(v))),
        }
    }

    let notes: Vec<String> = data
        .iter()
        .filter_map(|(k, v)| {
            let at: i64 = k.strip_prefix("annotation_")?.parse().ok()?;
            Some(format!(
                "{{\"entry\":\"{}\",\"description\":\"{}\"}}",
                iso(at),
                encode(v)
            ))
        })
        .collect();
    if !notes.is_empty() {
        out.push_str(&format!(",\"annotations\":[{}]", notes.join(",")));
    }

    let tags: Vec<String> = data
        .keys()
        .filter_map(|k| k.strip_prefix("tag_"))
        .map(|t| format!("\"{t}\""))
        .collect();
    if !tags.is_empty() {
        out.push_str(&format!(",\"tags\":[{}]", tags.join(",")));
    }

    let deps: Vec<String> = data
        .keys()
        .filter_map(|k| k.strip_prefix("dep_"))
        .map(|u| format!("\"{u}\""))
        .collect();
    if !deps.is_empty() {
        out.push_str(&format!(",\"depends\":[{}]", deps.join(",")));
    }

    out.push_str(&format!(",\"urgency\":{}}}", g6(urgency)));
    out
}

/// What `export` prints: with `json.array` (the default) a JSON array with one task per line, else the
/// tasks alone, one per line. Nothing selected prints `[` and `]`, or nothing.
pub fn render(tasks: &[String], json_array: bool) -> String {
    let mut out = String::new();
    if json_array {
        out.push_str("[\n");
    }
    for (i, t) in tasks.iter().enumerate() {
        if i > 0 {
            if json_array {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str(t);
    }
    if !tasks.is_empty() {
        out.push('\n');
    }
    if json_array {
        out.push_str("]\n");
    }
    out
}

/// A task read back from `task export`: what the engine knows of a task, with what `export` adds to it, its number in
/// the working set and its urgency, as `task` worked them out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Exported {
    pub facts: Facts,
    pub id: Option<u32>,
    pub urgency: f64,
}

/// `task export`'s JSON (an array, or a task a line) as the engine's facts. Dates are read as `export` writes them, a
/// date UDA as the seconds it is stored as, and a waiting task's `waiting` (what older versions wrote) as the `pending`
/// it is stored as. `blocked` and `blocking` need the whole working set: [`WorkingSet::link`].
///
/// # Errors
///
/// The text is not JSON, an item is not a task, or a task has no uuid.
pub fn read(text: &str, cfg: &Config) -> Result<Vec<Exported>, String> {
    crate::import::read(text)?.iter().map(|t| exported(t, cfg)).collect()
}

/// One task of `export` already parsed, as [`read`] reads it.
///
/// # Errors
///
/// It is not a task, or has no uuid.
pub fn task(t: &Value, cfg: &Config) -> Result<Exported, String> {
    exported(
        t.as_object()
            .ok_or_else(|| "An item of the export is not a task.".to_owned())?,
        cfg,
    )
}

fn exported(t: &Map<String, Value>, cfg: &Config) -> Result<Exported, String> {
    let text = |key: &str| {
        t.get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let date = |key: &str| t.get(key).and_then(Value::as_str).and_then(from_iso);
    let uuid = text("uuid")
        .and_then(|u| Uuid::parse_str(&u).ok())
        .ok_or_else(|| "A task in the export has no uuid.".to_owned())?;
    let words = |key: &str| -> Vec<String> {
        match t.get(key) {
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
            // `depends` as Taskwarrior 2 wrote it.
            Some(Value::String(s)) => s.split(',').map(str::to_owned).collect(),
            _ => Vec::new(),
        }
    };
    let mut annotations: Vec<Note> = t
        .get("annotations")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|n| Note {
                    entry: n.get("entry").and_then(Value::as_str).and_then(from_iso).unwrap_or(0),
                    text: n
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                })
                .collect()
        })
        .unwrap_or_default();
    annotations.sort_by_key(|a| a.entry);
    let status = match text("status").as_deref() {
        Some("waiting") => "pending".to_owned(),
        other => other.unwrap_or_default().to_owned(),
    };
    let facts = Facts {
        uuid,
        status,
        description: text("description").unwrap_or_default(),
        project: text("project"),
        priority: text("priority"),
        tags: crate::ordered::set_of(words("tags")),
        annotations,
        entry: date("entry"),
        modified: date("modified"),
        start: date("start"),
        end: date("end"),
        due: date("due"),
        wait: date("wait"),
        scheduled: date("scheduled"),
        until: date("until"),
        depends: words("depends")
            .iter()
            .filter_map(|d| Uuid::parse_str(d).ok())
            .collect(),
        recur: text("recur"),
        parent: text("parent").and_then(|p| Uuid::parse_str(&p).ok()),
        mask: text("mask"),
        imask: t
            .get("imask")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok()),
        rtype: text("rtype"),
        iter: text("iter"),
        iter_type: text("iter_type"),
        iter_count: t.get("iter_count").and_then(|v| stored(v, false)),
        extra: crate::ordered::map_of(t.iter().filter(|(k, _)| !attribute(k)).filter_map(|(k, v)| {
            let is_date = cfg.udas.get(k).is_some_and(|u| u.ty == UdaType::Date);
            Some((k.clone(), stored(v, is_date)?))
        })),
        ..Facts::default()
    };
    Ok(Exported {
        facts,
        id: t
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n > 0),
        urgency: t.get("urgency").and_then(Value::as_f64).unwrap_or(0.0),
    })
}

/// What `export` writes that is not a UDA: the attributes the engine keeps apart, and what `export` adds.
fn attribute(key: &str) -> bool {
    crate::model::is_core_key(key) || matches!(key, "id" | "uuid" | "urgency" | "annotations")
}

/// A value as it is stored: a date as its seconds, a number without the zeros a decimal ends in (`0.000000` is `0`),
/// anything else as written.
fn stored(v: &Value, is_date: bool) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) if is_date => Some(from_iso(s).map_or_else(|| s.clone(), |ts| ts.to_string())),
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => {
            let t = n.to_string();
            Some(match t.split_once('.') {
                Some((_, frac)) if frac.bytes().all(|b| b.is_ascii_digit()) => {
                    t.trim_end_matches('0').trim_end_matches('.').to_owned()
                }
                _ => t,
            })
        }
        other => Some(other.to_string()),
    }
}

/// The tasks `task` numbers, pending, waiting and recurring (`( status:pending or status:waiting or status:recurring )
/// export`): which of them are still to be done decides what is blocked and blocking, as TaskChampion's dependency map
/// does, and how many of a task's dependencies a row counts.
#[derive(Debug, Default)]
pub struct WorkingSet {
    all: BTreeSet<Uuid>,
    open: BTreeSet<Uuid>,
    depended: BTreeSet<Uuid>,
}

impl WorkingSet {
    pub fn of(tasks: &[Exported]) -> WorkingSet {
        let open: BTreeSet<Uuid> = tasks
            .iter()
            .filter(|t| t.facts.is_open())
            .map(|t| t.facts.uuid)
            .collect();
        let depended = tasks
            .iter()
            .flat_map(|t| &t.facts.depends)
            .filter(|d| open.contains(d))
            .copied()
            .collect();
        WorkingSet {
            all: tasks.iter().map(|t| t.facts.uuid).collect(),
            open,
            depended,
        }
    }

    /// `blocked` and `blocking` as TaskChampion has them: a task of the working set that depends on one still to be
    /// done is blocked; a task still to be done that one of the working set depends on is blocking.
    pub fn link(&self, t: &mut Exported) {
        let f = &mut t.facts;
        f.blocked = self.all.contains(&f.uuid) && f.depends.iter().any(|d| self.open.contains(d));
        f.blocking = self.open.contains(&f.uuid) && self.depended.contains(&f.uuid);
    }

    /// The row a table's cells are made from, as the engine's own `_rows` makes it.
    pub fn row(&self, t: &Exported, clock: &Clock) -> crate::cells::Row {
        let pending_deps = t.facts.depends.iter().filter(|d| self.all.contains(d)).count();
        crate::cells::Row::of(
            &t.facts,
            t.urgency,
            t.id,
            t.facts.is_waiting(clock),
            u32::try_from(pending_deps).unwrap_or(u32::MAX),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "0000000a-0000-4000-8000-000000000000";
    const B: &str = "0000000b-0000-4000-8000-000000000000";
    const C: &str = "0000000c-0000-4000-8000-000000000000";
    const D: &str = "0000000d-0000-4000-8000-000000000000";

    fn uuid(s: &str) -> Uuid {
        Uuid::parse_str(s).unwrap()
    }

    #[test]
    fn export_is_read_back_as_the_engines_facts() {
        // As `task` 3.6.0 writes them (a numeric UDA bare, a date UDA as a date), and as 2.x wrote `depends`.
        let cfg = crate::taskrc::parse("uda.est.type=numeric\nuda.when.type=date\nuda.dur.type=duration\n").config;
        let text = format!(
            r#"[{{"id":1,"uuid":"{A}","status":"pending","description":"a","entry":"20261201T165648Z","wait":"20261202T180000Z",
            "est":3.5,"when":"20261201T180000Z","dur":"P2D","priority":"H","project":"Home","tags":["y","x"],
            "annotations":[{{"entry":"20261201T170000Z","description":"later"}},{{"entry":"20261201T165700Z","description":"first"}}],
            "urgency":3.8}},
            {{"uuid":"{B}","status":"waiting","description":"b","est":0.0,"depends":"{A},{C}","imask":2,"urgency":0}}]"#
        );
        let tasks = read(&text, &cfg).unwrap();
        let a = &tasks[0];
        assert_eq!((a.id, a.urgency), (Some(1), 3.8));
        assert_eq!(a.facts.uuid, uuid(A));
        assert_eq!(a.facts.entry, from_iso("20261201T165648Z"));
        assert_eq!(a.facts.wait, from_iso("20261202T180000Z"));
        assert_eq!(a.facts.priority.as_deref(), Some("H"));
        assert_eq!(a.facts.tags.iter().collect::<Vec<_>>(), ["x", "y"]);
        assert_eq!(
            a.facts.annotations.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(),
            ["first", "later"]
        );
        let when = from_iso("20261201T180000Z").unwrap().to_string();
        let extra: Vec<(&str, &str)> = a.facts.extra.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(extra, [("dur", "P2D"), ("est", "3.5"), ("when", when.as_str())]);
        let b = &tasks[1];
        assert_eq!(b.id, None);
        assert_eq!(b.facts.status, "pending");
        assert_eq!(b.facts.extra.get("est").map(String::as_str), Some("0"));
        assert_eq!(b.facts.depends, [uuid(A), uuid(C)]);
        assert_eq!(b.facts.imask, Some(2));
        assert!(read("[{\"description\":\"no uuid\"}]", &cfg).is_err());
    }

    #[test]
    fn blocked_and_blocking_are_taskchampions() {
        // A pending, B waiting (so out of `+PENDING`, still in the working set) depends on A, C recurring depends on
        // B, D done depends on A.
        let cfg = Config::default();
        let text = format!(
            r#"[{{"id":1,"uuid":"{A}","status":"pending","description":"a"}},
            {{"id":2,"uuid":"{B}","status":"pending","wait":"20991231T000000Z","description":"b","depends":["{A}"]}},
            {{"id":3,"uuid":"{C}","status":"recurring","description":"c","depends":["{B}"]}}]"#
        );
        let set = WorkingSet::of(&read(&text, &cfg).unwrap());
        let done = format!(r#"[{{"uuid":"{D}","status":"completed","description":"d","depends":["{A}"]}}]"#);
        let mut all = read(&text, &cfg).unwrap();
        all.extend(read(&done, &cfg).unwrap());
        for t in &mut all {
            set.link(t);
        }
        let flags: Vec<(bool, bool)> = all.iter().map(|t| (t.facts.blocked, t.facts.blocking)).collect();
        assert_eq!(flags, [(false, true), (true, true), (true, false), (false, false)]);
        let clock = Clock::utc(from_iso("20261201T000000Z").unwrap());
        // What the rows say, through the cells: B waiting, and B and D each with one dependency in the working set.
        let col = |name: &str, format: &str| crate::cells::Col {
            name: name.into(),
            format: Some(format.into()),
            kind: String::new(),
        };
        let rows = [set.row(&all[1], &clock), set.row(&all[3], &clock)];
        let ctx = crate::cells::Ctx::of(&cfg, None, &[], false, clock.now, 0, Vec::new());
        let table = crate::cells::format(&[col("status", "short"), col("depends", "count")], &rows, &ctx);
        let texts: Vec<Vec<&str>> = table
            .cells
            .iter()
            .map(|r| r.iter().map(|c| c.text.as_str()).collect())
            .collect();
        assert_eq!(texts, [["W", "[1]"], ["C", "[1]"]]);
    }

    #[test]
    fn urgency_prints_like_a_c_plus_plus_float() {
        for (x, want) in [
            (0.0, "0"),
            (2.7, "2.7"),
            (12.5371, "12.5371"),
            (12.53712345, "12.5371"),
            (13.06031, "13.0603"),
            (2.512331, "2.51233"),
            (10.989, "10.989"),
            (1.0, "1"),
            (0.0438356, "0.0438356"),
            (0.378082, "0.378082"),
            (100.0, "100"),
            (123456.0, "123456"),
            (1234567.0, "1.23457e+06"),
            (0.00001234, "1.234e-05"),
            (-3.25, "-3.25"),
        ] {
            assert_eq!(g6(x), want, "{x}");
        }
    }

    #[test]
    fn text_is_escaped_the_way_taskwarrior_does() {
        assert_eq!(encode("a/b \"q\" \\ \n\t é"), "a\\/b \\\"q\\\" \\\\ \\n\\t é");
    }

    #[test]
    fn real_taskwarrior_exports_come_out_byte_for_byte() {
        #[derive(serde::Deserialize)]
        struct Case {
            id: u32,
            urgency_text: String,
            data: BTreeMap<String, String>,
        }
        let cases: Vec<Case> = serde_json::from_str(include_str!("../tests/data/export_raw.json")).unwrap();
        let want: Vec<&str> = include_str!("../tests/data/export_real.jsonl").lines().collect();
        assert_eq!(cases.len(), want.len());
        let uda = |k: &str| match k {
            "est" => Some(UdaType::Numeric),
            "when" => Some(UdaType::Date),
            "dur" => Some(UdaType::Duration),
            "size" => Some(UdaType::String),
            _ => None,
        };
        for (c, w) in cases.iter().zip(want) {
            let urgency: f64 = c.urgency_text.parse().unwrap();
            assert_eq!(compose(&c.data, c.id, urgency, &uda), w);
        }
    }

    #[test]
    fn render_follows_json_array() {
        let t = vec!["{\"a\":1}".to_string(), "{\"b\":2}".to_string()];
        assert_eq!(render(&t, true), "[\n{\"a\":1},\n{\"b\":2}\n]\n");
        assert_eq!(render(&t, false), "{\"a\":1}\n{\"b\":2}\n");
        assert_eq!(render(&[], true), "[\n]\n");
        assert_eq!(render(&[], false), "");
    }
}
