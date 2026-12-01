//! What the screens draw, built from what the real `task` says: its settings (`_show`, read by `tc_core::taskrc` so
//! the helpers see the same `Config` the engine would), a report's tasks (`<filter> export <report>`, Taskwarrior's own
//! JSON), and the words completion offers (`_projects`, `_tags`). The cells and the completing are `tc-core`'s; turning
//! `export` into the rows those take is this front end's, as the page and the phone each do their own.

use chrono::{Local, NaiveDateTime, TimeZone};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use tc_core::cells::{self, Cell, Col, Ctx, Row};
use tc_core::complete::Vocab;
use tc_core::taskrc::{self, Config, UdaType};
use tc_core::transform::Rule;

use crate::task::Task;

/// The settings as `task` has them now (defaults, the taskrc and its includes), read by the engine's own reader. Sync
/// and credential-like names are dropped by that reader, so nothing here holds them.
///
/// # Errors
///
/// `task` could not be run.
/// What `task` runs with no command when the taskrc doesn't say (`default.command`'s default).
pub const TASKWARRIOR_DEFAULT_COMMAND: &str = "next";

/// The report a page opens when nothing else names one: the first report `default.command` names (`list project:Home`
/// is `list`), as a bare `task` runs it. Where it names none (a command such as `summary`), `next` when there is one,
/// else the first report (reportList.ts `defaultReport`).
pub fn default_report(cfg: &Config) -> String {
    let line = cfg
        .settings
        .get("default.command")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(TASKWARRIOR_DEFAULT_COMMAND);
    if let Some(named) = tc_core::filter::split_words(line)
        .into_iter()
        .find(|w| cfg.reports.contains_key(w))
    {
        return named;
    }
    if cfg.reports.is_empty() || cfg.reports.contains_key(TASKWARRIOR_DEFAULT_COMMAND) {
        return TASKWARRIOR_DEFAULT_COMMAND.to_owned();
    }
    cfg.reports.keys().next().cloned().unwrap_or_default()
}

pub fn load_config(task: &Task) -> Result<Config, String> {
    Ok(taskrc::parse(&task.read(&["_show"])?).config)
}

/// Seconds since 1970 for a date as `export` writes it (`20261112T180000Z`).
pub fn parse_date(s: &str) -> Option<i64> {
    NaiveDateTime::parse_from_str(s, "%Y%m%dT%H%M%SZ")
        .ok()
        .map(|d| d.and_utc().timestamp())
}

/// The local zone's offset east of UTC at a moment.
pub fn local_offset(ts: i64) -> i32 {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map_or(0, |d| d.offset().local_minus_utc())
}

/// The date attributes of a task, as `export` writes them.
const DATES: &[&str] = &["entry", "modified", "start", "end", "due", "wait", "scheduled", "until"];
/// What a task has that is not a UDA.
const CORE: &[&str] = &[
    "id",
    "uuid",
    "status",
    "description",
    "project",
    "priority",
    "tags",
    "annotations",
    "depends",
    "recur",
    "parent",
    "urgency",
    "mask",
    "imask",
    "rtype",
    "template",
    "last",
];

/// A number as it is drawn: without the zeros a decimal ends in (`0.000000` and `0.0` are `0`, `2.500000` is `2.5`), as
/// the web app's `trimNumber`. Anything but a plain decimal is left as it is.
pub fn trim_number(text: &str) -> String {
    let t = text.trim();
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match t.strip_prefix('-').unwrap_or(t).split_once('.') {
        Some((whole, frac)) if plain(whole) && plain(frac) => t.trim_end_matches('0').trim_end_matches('.').to_owned(),
        _ => text.to_owned(),
    }
}

/// A task of `export` as the row `tc_core::cells` reads.
pub fn row(task: &Value, cfg: &Config, pending: &BTreeSet<String>, now: i64) -> Option<Row> {
    let t = task.as_object()?;
    let mut r = Map::new();
    for key in [
        "uuid",
        "status",
        "description",
        "project",
        "priority",
        "recur",
        "parent",
        "urgency",
    ] {
        if let Some(v) = t.get(key) {
            r.insert(key.into(), v.clone());
        }
    }
    for key in DATES {
        if let Some(ts) = t.get(*key).and_then(Value::as_str).and_then(parse_date) {
            r.insert((*key).into(), json!(ts));
        }
    }
    if let Some(id) = t.get("id").and_then(Value::as_u64).filter(|&id| id > 0) {
        r.insert("id".into(), json!(id));
    }
    r.insert("tags".into(), t.get("tags").cloned().unwrap_or_else(|| json!([])));
    let depends: Vec<String> = match t.get("depends") {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        Some(Value::String(s)) => s.split(',').map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    r.insert(
        "pending_deps".into(),
        json!(depends.iter().filter(|d| pending.contains(*d)).count()),
    );
    r.insert("depends".into(), json!(depends));
    let notes: Vec<Value> = t
        .get("annotations")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|n| {
                    json!({
                        "entry": n.get("entry").and_then(Value::as_str).and_then(parse_date).unwrap_or(0),
                        "text": n.get("description").and_then(Value::as_str).unwrap_or(""),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    r.insert("annotations".into(), json!(notes));
    let wait = t.get("wait").and_then(Value::as_str).and_then(parse_date);
    let waiting = t.get("status").and_then(Value::as_str) == Some("waiting") || wait.is_some_and(|w| w > now);
    r.insert("waiting".into(), json!(waiting));
    // Everything else is a UDA (or an orphan): text, and a date as seconds, which is what a cell of type date reads.
    let mut extra = BTreeMap::new();
    for (key, v) in t {
        if CORE.contains(&key.as_str()) || DATES.contains(&key.as_str()) {
            continue;
        }
        let text = match v {
            Value::String(s) => match cfg.udas.get(key).map(|u| u.ty) {
                Some(UdaType::Date) => parse_date(s).map_or_else(|| s.clone(), |ts| ts.to_string()),
                _ => s.clone(),
            },
            Value::Null => continue,
            // A number as it is drawn: `task export` writes what `import` stored (`0.000000`), read here as `0.0`.
            Value::Number(n) => trim_number(&n.to_string()),
            other => other.to_string(),
        };
        extra.insert(key.clone(), text);
    }
    r.insert("extra".into(), json!(extra));
    serde_json::from_value(Value::Object(r)).ok()
}

/// A `dateformat*` setting, falling back to `dateformat` as Taskwarrior does.
fn pattern(cfg: &Config, key: &str) -> Value {
    let get = |k: &str| cfg.settings.get(k).filter(|v| !v.is_empty()).cloned();
    let p = get(key).or_else(|| get("dateformat")).unwrap_or_else(|| "Y-M-D".into());
    json!({ "pattern": p, "weekstart": u8::from(cfg.week_starts_monday()) })
}

/// What a cell needs besides the task, with the local zone's offset at each moment the rows hold (it changes with
/// summer time).
/// How `settings.json`'s `appearance` says cells are drawn: the field transformations, and whether a task with no ID
/// shows its short uuid (`idFallback`) rather than `-`.
#[derive(Debug, Default, Clone, Copy)]
pub struct Look<'a> {
    pub rules: &'a [Rule],
    pub id_fallback: bool,
}

pub fn ctx(cfg: &Config, moments: impl Iterator<Item = i64>, now: i64, look: Look<'_>) -> Option<Ctx> {
    let mut at: BTreeSet<i64> = moments.collect();
    at.insert(now);
    let offsets: Vec<(i64, i32)> = at.into_iter().map(|t| (t, local_offset(t))).collect();
    let udas: BTreeMap<&String, Value> = cfg
        .udas
        .iter()
        .map(|(name, u)| {
            (
                name,
                json!({ "type": u.ty, "indicator": u.indicator, "values": u.values }),
            )
        })
        .collect();
    let journal = cfg
        .journal()
        .map(|(start, stop)| json!({ "start": start, "stop": stop }));
    serde_json::from_value(json!({
        "now": now,
        "tz": local_offset(now),
        "offsets": offsets,
        "udas": udas,
        "dates": { "report": pattern(cfg, "dateformat.report"), "annotation": pattern(cfg, "dateformat.annotation") },
        "recur_indicator": cfg.settings.get("recurrence.indicator"),
        "indicators": {
            "active": cfg.indicator("active.indicator"),
            "tag": cfg.indicator("tag.indicator"),
            "dependency": cfg.indicator("dependency.indicator"),
        },
        "journal": journal,
        // Each rule whole, as settings.json keeps it (its kind and what that kind takes), with the tasks its condition matched.
        "transformations": look.rules.iter().map(|r| {
            let mut rule = r.to_json();
            if let Some(o) = rule.as_object_mut() {
                o.insert("tasks".into(), json!(r.tasks));
            }
            rule
        }).collect::<Vec<_>>(),
        "id_fallback": look.id_fallback,
    }))
    .ok()
}

/// Each rule with a condition given the tasks it matches (spec 0030): `task ( <condition> ) _uuids`, once per rule,
/// which counts every status and no context, as a condition should. What `task` refused, one line each; such a rule
/// matches nothing.
pub fn resolve_conditions(task: &Task, rules: &mut [Rule]) -> Vec<String> {
    let mut errors = Vec::new();
    for (i, r) in rules.iter_mut().enumerate() {
        let Some(condition) = r.condition().map(str::to_owned) else {
            r.tasks = None;
            continue;
        };
        let mut args = vec!["("];
        let words = tc_core::filter::split_words(&condition);
        args.extend(words.iter().map(String::as_str));
        args.extend([")", "_uuids"]);
        r.tasks = Some(match task.lines(&args) {
            Ok(uuids) => uuids,
            Err(e) => {
                errors.push(format!("transformation {}: condition {condition}: {e}", i + 1));
                Vec::new()
            }
        });
    }
    errors
}

/// The moments a task of `export` holds, for [`ctx`].
pub fn moments(task: &Value) -> Vec<i64> {
    let Some(t) = task.as_object() else {
        return Vec::new();
    };
    let mut out: Vec<i64> = t.values().filter_map(Value::as_str).filter_map(parse_date).collect();
    if let Some(notes) = t.get("annotations").and_then(Value::as_array) {
        out.extend(
            notes
                .iter()
                .filter_map(|n| n.get("entry").and_then(Value::as_str).and_then(parse_date)),
        );
    }
    out
}

/// How a task repeats, for the mark after its title in a report and on a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeats {
    /// A recurring task: its template, or one of its instances (`recur`).
    Recurring,
    /// An iterative one (Taskwarrior 3.6.0's `iter`): done, it makes the next.
    Iterative,
}

impl Repeats {
    /// How `task` exports it: a `recur` is recurring, an open task with an `iter` iterative; else none.
    pub fn of(t: &Value) -> Option<Repeats> {
        let has = |k: &str| t.get(k).and_then(Value::as_str).is_some_and(|v| !v.is_empty());
        if has("recur") {
            Some(Repeats::Recurring)
        } else if has("iter") && t.get("status").and_then(Value::as_str) == Some("iterative") {
            Some(Repeats::Iterative)
        } else {
            None
        }
    }

    /// The mark: `↻` round and round for a recurring task, `↪` on to the next for an iterative one (the web's and the
    /// phone's Lucide `repeat` and `iteration-cw`).
    pub fn mark(self) -> &'static str {
        match self {
            Repeats::Recurring => "↻",
            Repeats::Iterative => "↪",
        }
    }
}

/// A report as the screen draws it: its labels and, per task, its uuid and cells.
#[derive(Debug, Default)]
pub struct Report {
    pub name: String,
    pub labels: Vec<String>,
    /// Each column's attribute (`due`, a UDA's name), as `labels` are its words.
    pub names: Vec<String>,
    /// Where each column is in the sort, and whether it sorts descending (its label is drawn in `color.label.sort`).
    pub sorted: Vec<Option<(usize, bool)>>,
    /// Each row's colour, as `task`'s colour rules make it (`row_styles`), without the alternate shading.
    pub styles: Vec<ratatui::style::Style>,
    pub uuids: Vec<String>,
    pub ids: Vec<Option<u64>>,
    /// Each task's priority (`H`), shown or not: a card's ribbon.
    pub priorities: Vec<Option<String>>,
    /// Each task's way of repeating, if it does: the mark after its description.
    pub repeats: Vec<Option<Repeats>>,
    pub cells: Vec<Vec<Cell>>,
    /// For a report whose sort has a `/`: the separator above each row that starts a group (`Project: Home`), `None`
    /// inside one. Empty when nothing groups the report.
    pub heads: Vec<Option<String>>,
}

/// The column specs of a report (`due.relative` is `due` written `relative`).
pub fn columns(cfg: &Config, report: &str) -> (Vec<Col>, Vec<String>) {
    let Some(def) = cfg.reports.get(report) else {
        return (Vec::new(), Vec::new());
    };
    let cols = def
        .columns
        .iter()
        .filter_map(|spec| {
            let (name, format) = spec
                .split_once('.')
                .map_or((spec.as_str(), None), |(n, f)| (n, Some(f)));
            serde_json::from_value(json!({ "name": name, "format": format })).ok()
        })
        .collect();
    (cols, def.labels.clone())
}

/// A report's tasks, from `task <filter> export <report>`: the report's own filter and sort applied by Taskwarrior.
/// `export` leaves out the context, which the report itself applies (`report.<name>.context`), so its read filter is
/// put in front, in parentheses, as `task` puts it.
///
/// # Errors
///
/// `task` could not be run, or what it wrote was not JSON.
pub fn report(
    task: &Task,
    cfg: &Config,
    name: &str,
    filter: &[String],
    now: i64,
    look: Look<'_>,
) -> Result<Report, String> {
    let mut args: Vec<String> = context_filter(cfg, name);
    args.extend(filter.iter().cloned());
    args.extend(["export".to_owned(), name.to_owned()]);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let tasks: Vec<Value> =
        serde_json::from_str(&task.read(&args)?).map_err(|e| format!("export was not JSON: {e}"))?;
    let pending: BTreeSet<String> = task.lines(&["+PENDING", "_uuids"])?.into_iter().collect();
    let (cols, mut labels) = columns(cfg, name);
    let rows: Vec<Row> = tasks.iter().filter_map(|t| row(t, cfg, &pending, now)).collect();
    let ctx = ctx(cfg, tasks.iter().flat_map(moments), now, look).unwrap_or_default();
    let table = cells::format(&cols, &rows, &ctx);
    // Taskwarrior leaves out a column with nothing in it unless `print.empty.columns` is on.
    let keep: Vec<bool> = table.empty.iter().map(|e| !e || cfg.print_empty_columns()).collect();
    labels.resize(cols.len(), String::new());
    // The sort in force: an override in the filter (`rc.report.<name>.sort:…`), else the report's own.
    let sort = tc_core::sortspec::sort_override(&filter.join(" "), name)
        .or_else(|| cfg.reports.get(name).and_then(|r| r.sort.clone()));
    let keys = tc_core::sortspec::parse(sort.as_deref());
    let sorted: Vec<Option<(usize, bool)>> = cols
        .iter()
        .map(|c| keys.iter().position(|k| k.column == c.name).map(|i| (i, keys[i].desc)))
        .collect();
    let names: Vec<String> = cols.iter().map(|c| c.name.clone()).collect();
    let heads = group_heads(cfg, &tasks, &rows, &cols, &labels, &keys, &ctx);
    let colours = row_styles(task, name, filter);
    Ok(Report {
        name: name.to_owned(),
        labels: pick(labels, &keep),
        names: pick(names, &keep),
        sorted: pick(sorted, &keep),
        styles: tasks
            .iter()
            .map(|t| {
                let uuid = t.get("uuid").and_then(Value::as_str).unwrap_or("");
                colours.get(uuid).copied().unwrap_or_default()
            })
            .collect(),
        uuids: tasks
            .iter()
            .map(|t| t.get("uuid").and_then(Value::as_str).unwrap_or("").to_owned())
            .collect(),
        ids: tasks
            .iter()
            .map(|t| t.get("id").and_then(Value::as_u64).filter(|&i| i > 0))
            .collect(),
        priorities: tasks
            .iter()
            .map(|t| t.get("priority").and_then(Value::as_str).map(str::to_owned))
            .collect(),
        repeats: tasks.iter().map(Repeats::of).collect(),
        cells: table.cells.into_iter().map(|row| pick(row, &keep)).collect(),
        heads,
    })
}

/// The separators of a report grouped by its sort (`project+/`): each grouped column's cell as the report draws it, or
/// as a plain column when the report doesn't show it, named by the report's label (else a UDA's label, else the
/// attribute), above the first row of each group ([`crate::groups`]).
fn group_heads(
    cfg: &Config,
    tasks: &[Value],
    rows: &[Row],
    cols: &[Col],
    labels: &[String],
    keys: &[tc_core::sortspec::Key],
    ctx: &Ctx,
) -> Vec<Option<String>> {
    let grouped: Vec<&str> = keys.iter().filter(|k| k.brk).map(|k| k.column.as_str()).collect();
    if grouped.is_empty() {
        return Vec::new();
    }
    let (head_cols, head_labels): (Vec<Col>, Vec<String>) = grouped
        .iter()
        .filter_map(|&key| match cols.iter().position(|c| c.name == key) {
            Some(i) => {
                let c = &cols[i];
                let col: Col =
                    serde_json::from_value(json!({ "name": c.name, "format": c.format, "kind": c.kind })).ok()?;
                Some((col, labels.get(i).cloned().unwrap_or_default()))
            }
            None => {
                let label = crate::groups::label_for(key, cfg.udas.get(key).and_then(|u| u.label.as_deref()));
                let col: Col = serde_json::from_value(json!({ "name": key })).ok()?;
                Some((col, label))
            }
        })
        .unzip();
    let values: Vec<Vec<String>> = cells::format(&head_cols, rows, ctx)
        .cells
        .into_iter()
        .map(|r| r.into_iter().map(|c| c.text).collect())
        .collect();
    let keys: Vec<String> = grouped.iter().map(|&k| k.to_owned()).collect();
    crate::groups::heads(&head_labels, &values, &crate::groups::breaks(tasks, &keys))
}

/// The active context's read filter, in parentheses, for a report that applies the context; nothing otherwise.
pub fn context_filter(cfg: &Config, report: &str) -> Vec<String> {
    let applies = cfg.reports.get(report).is_none_or(|r| r.context);
    let read = cfg
        .active_context
        .as_ref()
        .filter(|_| applies)
        .and_then(|c| cfg.contexts.get(c))
        .and_then(|c| c.read.as_deref())
        .map(tc_core::filter::split_words)
        .unwrap_or_default();
    if read.is_empty() {
        return Vec::new();
    }
    let mut out = vec!["(".to_owned()];
    out.extend(read);
    out.push(")".to_owned());
    out
}

/// Each task's colour in the report, as `task` itself colours it: the report run with its columns swapped for `uuid`
/// and colour forced on, so each line is a uuid in that row's colour, worked out by Taskwarrior's own rules
/// (`rule.precedence.color`, `color.due`, `color.tag.X`, an included theme, `nocolor`, …). The alternate shading is
/// left out, for the page to draw as it is set to. None where `task` could not say.
pub fn row_styles(task: &Task, name: &str, filter: &[String]) -> BTreeMap<String, ratatui::style::Style> {
    let mut args: Vec<String> = vec![
        "rc._forcecolor=on".into(),
        "rc.color=on".into(),
        "rc.detection=off".into(),
        "rc.verbose=nothing".into(),
        "rc.defaultwidth=200".into(),
        // `limit:page` counts lines of the screen: none are left out here.
        "rc.defaultheight=100000".into(),
        "rc.color.alternate=".into(),
        format!("rc.report.{name}.columns=uuid"),
        format!("rc.report.{name}.labels=UUID"),
    ];
    args.extend(filter.iter().cloned());
    args.push(name.to_owned());
    let Ok(out) = task.capture(&args) else {
        return BTreeMap::new();
    };
    crate::ansi::lines_as_task(&out.stdout)
        .into_iter()
        .filter_map(|line| {
            let span = line.spans.iter().find(|s| s.content.trim().len() == 36)?;
            Some((span.content.trim().to_owned(), span.style))
        })
        .collect()
}

/// The items of `v` whose column is kept.
fn pick<T>(v: Vec<T>, keep: &[bool]) -> Vec<T> {
    v.into_iter().zip(keep).filter(|(_, k)| **k).map(|(x, _)| x).collect()
}

/// The pending tasks, as `export` writes them (for completion, the lists, reminders and the timer).
///
/// # Errors
///
/// `task` could not be run, or what it wrote was not JSON.
pub fn pending(task: &Task) -> Result<Vec<Value>, String> {
    serde_json::from_str(&task.read(&["+PENDING", "export"])?).map_err(|e| format!("export was not JSON: {e}"))
}

/// What completion offers: the reports, UDAs and contexts from the settings, the projects and tags `task` lists, and
/// the pending tasks.
///
/// # Errors
///
/// `task` could not be run.
pub fn vocab(task: &Task, cfg: &Config, tasks: &[Value]) -> Result<Vocab, String> {
    let refs: Vec<Value> = tasks
        .iter()
        .map(|t| json!({ "id": t.get("id").and_then(Value::as_i64).filter(|&i| i > 0), "uuid": t.get("uuid"), "description": t.get("description") }))
        .collect();
    serde_json::from_value(json!({
        "reports": cfg.reports.values().map(|r| json!({ "name": r.name, "description": r.description })).collect::<Vec<_>>(),
        "projects": task.lines(&["_projects"])?,
        "tags": task.lines(&["_tags"])?,
        "udas": cfg.udas.values().collect::<Vec<_>>(),
        "tasks": refs,
        "contexts": cfg.contexts.keys().collect::<Vec<_>>(),
    }))
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_task_repeats_as_its_export_says() {
        use super::Repeats;
        assert_eq!(
            Repeats::of(&json!({ "status": "recurring", "recur": "weekly" })),
            Some(Repeats::Recurring)
        );
        assert_eq!(
            Repeats::of(&json!({ "status": "pending", "recur": "weekly", "parent": "p" })),
            Some(Repeats::Recurring)
        );
        assert_eq!(
            Repeats::of(&json!({ "status": "iterative", "iter": "monthly" })),
            Some(Repeats::Iterative)
        );
        // Done, a task of a series keeps only its number: it repeats no more.
        assert_eq!(Repeats::of(&json!({ "status": "completed", "iter_count": "2" })), None);
        assert_eq!(Repeats::of(&json!({ "status": "pending" })), None);
    }

    use super::*;

    #[test]
    fn the_default_report_is_the_one_default_command_names() {
        // As `task _show` gives them: the built-in reports with the taskrc's own.
        let reports = "report.next.columns=id\nreport.list.columns=id\nreport.ls.columns=id\n";
        let of = |rc: &str| default_report(&tc_core::taskrc::parse(&format!("{reports}{rc}")).config);
        assert_eq!(of("default.command=list project:Home\n"), "list");
        assert_eq!(of("default.command=project:Home ls\n"), "ls");
        assert_eq!(of(""), "next");
        assert_eq!(of("default.command=summary\n"), "next");
        let without_next = tc_core::taskrc::parse("report.ls.columns=id\ndefault.command=summary\n").config;
        assert_eq!(default_report(&without_next), "ls");
    }

    const NOW: i64 = 1_791_376_200; // 2026-10-07 12:30:00 UTC

    fn cfg(text: &str) -> Config {
        taskrc::parse(text).config
    }

    #[test]
    fn dates_are_read_as_export_writes_them() {
        assert_eq!(parse_date("20261007T123000Z"), Some(NOW));
        assert_eq!(parse_date("2026-10-07"), None);
    }

    #[test]
    fn a_task_of_export_becomes_the_row_cells_read() {
        let c = cfg("uda.estimate.type=numeric\nuda.when.type=date\n");
        let t = json!({
            "id": 2, "uuid": "u2", "status": "pending", "description": "two", "project": "Home",
            "due": "20261008T123000Z", "tags": ["x"], "depends": ["u1", "u9"], "estimate": 3, "when": "20261007T123000Z",
            "annotations": [{ "entry": "20261007T123000Z", "description": "note" }], "urgency": 4.5,
        });
        let pending: BTreeSet<String> = ["u1".to_owned()].into();
        let r = row(&t, &c, &pending, NOW).unwrap();
        let (cols, _) = columns(
            &cfg("report.x.columns=id,project,due.relative,depends.indicator,estimate,when\n"),
            "x",
        );
        let ctx = ctx(&c, [NOW + 86_400].into_iter(), NOW, Look::default()).unwrap();
        let table = cells::format(&cols, &[r], &ctx);
        let texts: Vec<&str> = table.cells[0].iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts[0], "2");
        assert_eq!(texts[1], "Home");
        assert_eq!(texts[2], "1d");
        assert_eq!(texts[3], "D");
        assert_eq!(texts[4], "3");
        assert_eq!(texts[5], "2026-10-07");
    }

    #[test]
    fn a_number_is_drawn_without_the_zeros_it_ends_in() {
        assert_eq!(trim_number("0.000000"), "0");
        assert_eq!(trim_number("0.0"), "0");
        assert_eq!(trim_number("2.500000"), "2.5");
        assert_eq!(trim_number(" -0.125000 "), "-0.125");
        assert_eq!(trim_number("0.333333"), "0.333333");
        for t in ["3", "100", "", "1e5", "PT2H", "v1.0", "-.5"] {
            assert_eq!(trim_number(t), t);
        }
    }

    #[test]
    fn the_transformations_reach_the_cells() {
        let t = json!({ "id": 1, "uuid": "u", "status": "pending", "description": "fix BOR-7" });
        let r = row(&t, &Config::default(), &BTreeSet::new(), NOW).unwrap();
        let (cols, _) = columns(&cfg("report.x.columns=id,description\n"), "x");
        let rules = [Rule {
            pattern: r"\b(BOR-\d+)\b".into(),
            replace: "[$1](https://j.example/$1)".into(),
            fields: vec!["description".into()],
            ..Rule::default()
        }];
        let table = cells::format(
            &cols,
            &[r],
            &ctx(
                &Config::default(),
                std::iter::empty(),
                NOW,
                Look {
                    rules: &rules,
                    id_fallback: false,
                },
            )
            .unwrap(),
        );
        assert_eq!(table.cells[0][1].text, "fix BOR-7");
        assert!(table.cells[0][1].blocks.is_some());
    }

    #[test]
    fn every_kind_of_transformation_reaches_the_cells() {
        // A UDA with values, as `progressState` is: its pill says the value as a case rule writes it.
        let config =
            cfg("uda.stage.type=string\nuda.stage.values=in_progress,product_review\nreport.x.columns=id,stage\n");
        let t = json!({ "id": 1, "uuid": "u", "status": "pending", "description": "d", "stage": "product_review" });
        let r = row(&t, &config, &BTreeSet::new(), NOW).unwrap();
        let (cols, _) = columns(&config, "x");
        let rules = [
            Rule {
                kind: "case".into(),
                from: "snake".into(),
                to: "title".into(),
                fields: vec!["stage".into()],
                ..Rule::default()
            },
            Rule {
                kind: "affix".into(),
                prefix: "Now: ".into(),
                fields: vec!["stage".into()],
                ..Rule::default()
            },
        ];
        let look = Look {
            rules: &rules,
            id_fallback: false,
        };
        let table = cells::format(&cols, &[r], &ctx(&config, std::iter::empty(), NOW, look).unwrap());
        assert_eq!(table.cells[0][1].text, "product_review");
        assert_eq!(table.cells[0][1].label.as_deref(), Some("Now: Product Review"));
    }

    #[test]
    fn a_finished_task_has_no_id() {
        let t = json!({ "id": 0, "uuid": "u", "status": "pending", "description": "d", "wait": "20261008T000000Z" });
        let r = row(&t, &Config::default(), &BTreeSet::new(), NOW).unwrap();
        let (cols, _) = columns(&cfg("report.x.columns=id,description\n"), "x");
        let table = |id_fallback| {
            let look = Look {
                rules: &[],
                id_fallback,
            };
            cells::format(
                &cols,
                std::slice::from_ref(&r),
                &ctx(&Config::default(), std::iter::empty(), NOW, look).unwrap(),
            )
        };
        // No id: `task`'s `-`, or with `appearance.idFallback` the short uuid; the uuid to copy either way.
        assert_eq!(table(false).cells[0][0].text, "-");
        assert_eq!(table(true).cells[0][0].text, "u");
        assert_eq!(table(false).cells[0][0].uuid.as_deref(), Some("u"));
    }

    #[test]
    fn a_report_column_is_split_into_its_name_and_format() {
        let (cols, labels) = columns(&cfg("report.x.columns=id,due.relative\nreport.x.labels=ID,Due\n"), "x");
        assert_eq!(cols.len(), 2);
        assert_eq!(labels, ["ID", "Due"]);
        assert!(columns(&Config::default(), "nope").0.is_empty());
    }
}
