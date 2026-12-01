//! What a report cell shows: a column spec like `due.relative` or `description.truncated` applied to a task, following
//! Taskwarrior's column formats where they make sense on a screen. Every front end draws the answer instead of keeping its
//! own copy of these rules. A whole table is formatted in one call (`format`), so a screen crosses into this code once per
//! result, not once per cell.

use crate::helpers::{format_date, vague};
use crate::markdown::{self, Node};
use crate::transform::{self, Rule, Rules};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
pub struct Col {
    pub name: String,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub kind: String,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Note {
    #[serde(default)]
    entry: i64,
    #[serde(default)]
    text: String,
}

/// The parts of a task a cell reads (the engine's row, which has more). It is written as the front ends hold a row, so
/// a row made from `task export` can be handed to them (spec 0042's shared fixture).
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Row {
    uuid: String,
    status: String,
    description: String,
    project: Option<String>,
    priority: Option<String>,
    tags: Vec<String>,
    annotations: Vec<Note>,
    entry: Option<i64>,
    modified: Option<i64>,
    start: Option<i64>,
    end: Option<i64>,
    due: Option<i64>,
    wait: Option<i64>,
    scheduled: Option<i64>,
    until: Option<i64>,
    depends: Vec<String>,
    recur: Option<String>,
    parent: Option<String>,
    iter: Option<String>,
    iter_type: Option<String>,
    iter_count: Option<String>,
    extra: BTreeMap<String, String>,
    urgency: f64,
    id: Option<u32>,
    waiting: bool,
    pending_deps: u32,
}

impl Row {
    /// The row of a task the engine knows (`facts`), with what a table adds: its urgency, its number in the working
    /// set, whether it is waiting, and how many of its dependencies are still in the working set.
    pub fn of(f: &crate::model::Facts, urgency: f64, id: Option<u32>, waiting: bool, pending_deps: u32) -> Row {
        let uuid = |u: &uuid::Uuid| u.to_string();
        Row {
            uuid: uuid(&f.uuid),
            status: f.status.clone(),
            description: f.description.clone(),
            project: f.project.clone(),
            priority: f.priority.clone(),
            tags: f.tags.iter().cloned().collect(),
            annotations: f
                .annotations
                .iter()
                .map(|n| Note {
                    entry: n.entry,
                    text: n.text.clone(),
                })
                .collect(),
            entry: f.entry,
            modified: f.modified,
            start: f.start,
            end: f.end,
            due: f.due,
            wait: f.wait,
            scheduled: f.scheduled,
            until: f.until,
            depends: f.depends.iter().map(uuid).collect(),
            recur: f.recur.clone(),
            parent: f.parent.as_ref().map(uuid),
            iter: f.iter.clone(),
            iter_type: f.iter_type.clone(),
            iter_count: f.iter_count.clone(),
            extra: f.extra.clone(),
            urgency,
            id,
            waiting,
            pending_deps,
        }
    }
}

#[derive(Deserialize, Default)]
pub struct Pattern {
    pattern: String,
    #[serde(default)]
    weekstart: u8,
}

#[derive(Deserialize, Default)]
pub struct Dates {
    #[serde(default)]
    report: Option<Pattern>,
    #[serde(default)]
    annotation: Option<Pattern>,
}

#[derive(Deserialize, Default)]
pub struct Indicators {
    #[serde(default)]
    active: Option<String>,
    #[serde(default)]
    tag: Option<String>,
    #[serde(default)]
    dependency: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct Uda {
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    indicator: Option<String>,
    /// `uda.<name>.values`: the choices it may have, in order. Empty for a UDA free to hold anything.
    #[serde(default)]
    values: Vec<String>,
}

#[derive(Deserialize, Default)]
pub struct Journal {
    #[serde(default)]
    start: String,
    #[serde(default)]
    stop: String,
}

/// What a cell needs to know besides the task.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Ctx {
    /// Epoch seconds "now".
    now: i64,
    /// The viewer's offset east of UTC in seconds, for a moment `offsets` does not cover.
    tz: i32,
    /// `[from, offset]` pairs, in order: the offset in force from a moment (it changes with summer time). Empty: `tz` always.
    offsets: Vec<(i64, i32)>,
    udas: BTreeMap<String, Uda>,
    dates: Dates,
    /// `recurrence.indicator` (default `R`): what the `recur.indicator` column shows.
    recur_indicator: Option<String>,
    indicators: Indicators,
    /// `journal.time` marker texts: those annotations are bookkeeping and are left out of lists.
    journal: Option<Journal>,
    /// The user's field transformations (`appearance.transformations`), run on a description, a note or a string UDA
    /// before it is drawn as Markdown.
    transformations: Vec<Rule>,
    /// `appearance.idFallback`: a task with no ID (done, deleted) shows its short uuid, dimmed, in the `id` column
    /// rather than `task`'s `-`.
    id_fallback: bool,
    /// The taskrc's colours in force, by name without `color.` (`uda.priority.H`), as palette indexes
    /// (`color::palette_for_page`): what a cell's [`Look::style`] is taken from. Empty: no style, the front end's
    /// defaults.
    colors: BTreeMap<String, crate::color::Resolved>,
}

impl Ctx {
    /// The context a table's cells are made in, from the taskrc as parsed, the report shown (its own `dateformat`
    /// comes first), and `settings.json`'s appearance (its transformations, each with the tasks its condition matched,
    /// and `idFallback`). `tz` is the offset at `now`; `offsets` the offsets in force from each moment the rows hold,
    /// empty for `tz` always. Every front end's cells are made in a context made here, so none can leave a part out.
    pub fn of(
        cfg: &crate::taskrc::Config,
        report: Option<&str>,
        transformations: &[Rule],
        id_fallback: bool,
        now: i64,
        tz: i32,
        offsets: Vec<(i64, i32)>,
    ) -> Ctx {
        use crate::taskrc::UdaType;
        // A `dateformat.*` setting (a report's own `dateformat` before `dateformat.report`), falling back to
        // `dateformat` as Taskwarrior does. None set: a date, with its time only when it has one.
        let own = report
            .and_then(|r| cfg.reports.get(r))
            .and_then(|r| r.dateformat.clone())
            .filter(|v| !v.is_empty());
        let pattern = |first: Option<String>, key: &str| {
            let get = |k: &str| cfg.settings.get(k).filter(|v| !v.is_empty()).cloned();
            Some(Pattern {
                pattern: first
                    .or_else(|| get(key))
                    .or_else(|| get("dateformat"))
                    .unwrap_or_else(|| "Y-M-D".into()),
                weekstart: u8::from(cfg.week_starts_monday()),
            })
        };
        Ctx {
            now,
            tz,
            offsets,
            udas: cfg
                .udas
                .iter()
                .map(|(name, u)| {
                    let kind = match u.ty {
                        UdaType::String => "string",
                        UdaType::Numeric => "numeric",
                        UdaType::Date => "date",
                        UdaType::Duration => "duration",
                        UdaType::Uuid => "uuid",
                    };
                    let uda = Uda {
                        kind: kind.into(),
                        indicator: u.indicator.clone(),
                        values: u.values.clone(),
                    };
                    (name.clone(), uda)
                })
                .collect(),
            dates: Dates {
                report: pattern(own, "dateformat.report"),
                annotation: pattern(None, "dateformat.annotation"),
            },
            recur_indicator: cfg
                .settings
                .get("recurrence.indicator")
                .filter(|v| !v.is_empty())
                .cloned(),
            indicators: Indicators {
                active: Some(cfg.indicator("active.indicator")),
                tag: Some(cfg.indicator("tag.indicator")),
                dependency: Some(cfg.indicator("dependency.indicator")),
            },
            journal: cfg.journal().map(|(start, stop)| Journal { start, stop }),
            transformations: transformations.to_vec(),
            id_fallback,
            colors: crate::color::palette_for_page(cfg),
        }
    }

    fn zone(&self, ts: i64) -> i32 {
        match self.offsets.partition_point(|(from, _)| *from <= ts) {
            0 => self.offsets.first().map_or(self.tz, |(_, o)| *o),
            n => self.offsets[n - 1].1,
        }
    }

    fn written(&self, ts: i64, fmt: Option<&Pattern>) -> String {
        let tz = self.zone(ts);
        match fmt {
            Some(p) => format_date(&p.pattern, ts, tz, p.weekstart == 1),
            // The date, and the time only when there is one.
            None if (ts + i64::from(tz)).rem_euclid(86_400) == 0 => format_date("Y-M-D", ts, tz, false),
            None => format_date("Y-M-D H:N", ts, tz, false),
        }
    }
}

/// A note under a description.
#[derive(Serialize, Debug, PartialEq)]
pub struct NoteCell {
    /// When it was made, in the report's date format.
    pub at: String,
    pub text: String,
    /// The moment it was made, which names it: `annotation_<entry>` is what `modify` takes to change its text.
    pub entry: i64,
    /// The text as Markdown, when it uses any (a plain note is drawn from `text`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Vec<Node>>,
}

/// What a cell shows.
#[derive(Serialize, Default, Debug, PartialEq)]
pub struct Cell {
    pub text: String,
    /// The notes under the text (annotations).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<NoteCell>>,
    /// The text as Markdown: a string UDA that uses any, or a description a transformation changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Vec<Node>>,
    /// How to style it: `dim`, `multiline`, `pri-h`, `urg-crit`, …
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cls: Option<String>,
    /// A project path as its parts, so the dots between them can be muted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segments: Option<Vec<String>>,
    /// Tags, each shown as a pill.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chips: Option<Vec<String>>,
    /// The task's uuid, for copying it from an id cell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uuid: Option<String>,
    /// Other tasks this cell names (their uuids), each drawn as a link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub links: Option<Vec<String>>,
    /// A UDA with choices (`uda.<name>.values`): where its value is among them, which colours its pill the same on every
    /// front end; `-1` for a value not among them (a grey pill). None for any other cell, or an empty value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choice: Option<i64>,
    /// A choice's words as the user's transformations have them (`in_progress` as `In Progress`), when a rule changed
    /// them: what its pill says. The colour still follows `text`, the value stored.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The value stored, where it is not what `text` shows: a date as its seconds, a choice's value under its words, a
    /// task's whole uuid under its short one. What an operation reads (copying, a form's starting value), never what
    /// is drawn. None where `text` is the value, or there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// The cell shows nothing: no text, no pill's words, no notes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub empty: bool,
    /// How it is styled (spec 0042): a front end draws `look.style` where there is one, else its own default for the
    /// last of `look.roles` it has one for. None for a cell with no styling of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
}

/// How a cell is styled: what it is, and the taskrc's own style for it.
#[derive(Serialize, Debug, PartialEq, Clone, Default)]
pub struct Look {
    /// What the cell is, most particular last: the taskrc's colour names where it has one (`uda.priority.H`), ours
    /// where it has none (`choice.2`). Every role is one of [`ROLES`].
    pub roles: Vec<String>,
    /// The taskrc's style for the most particular role it sets a colour for (`color.uda.progressState.review`), as
    /// palette indexes. A front end draws it as its medium draws a taskrc colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<crate::color::Resolved>,
}

/// Every role a cell's [`Look`] can name, `<name>` and `<value>` standing for a UDA's and its value's, `<n>` for a
/// number. Each front end maps each of them to its own default; a test on each keeps that so.
pub const ROLES: &[&str] = &[
    // A UDA's value; with choices it is a pill. `uda.<name>.none` for a pill with no value, as the taskrc names it.
    "uda.<name>",
    "uda.<name>.<value>",
    // A pill's place among the UDA's values (from 0), which picks its default hue; a value not among them is grey.
    "choice.<n>",
    "choice.other",
    // How pressing an urgency is: 15 and over crit, 10 high, 5 mid, below that low.
    "urgency",
    "urgency.low",
    "urgency.mid",
    "urgency.high",
    "urgency.crit",
    // Quiet text (a finished task's short uuid where its id would be), and a value of several lines.
    "dim",
    "multiline",
];

impl Look {
    /// Whether the cell is a pill (`choice.<n>` or `choice.other` among its roles), and if so its place among the
    /// UDA's values: `Some(None)` for a value not among them.
    pub fn choice(&self) -> Option<Option<usize>> {
        self.roles.iter().rev().find_map(|r| match r.strip_prefix("choice.")? {
            "other" => Some(None),
            n => n.parse().ok().map(Some),
        })
    }

    /// Whether `role` is one of its roles.
    pub fn is(&self, role: &str) -> bool {
        self.roles.iter().any(|r| r == role)
    }

    /// The roles, and the taskrc's style for the last of them it sets.
    fn of(roles: Vec<String>, ctx: &Ctx) -> Look {
        let style = roles.iter().rev().find_map(|r| ctx.colors.get(r).copied());
        Look { roles, style }
    }
}

impl Cell {
    fn text(text: impl Into<String>) -> Cell {
        Cell {
            text: text.into(),
            ..Cell::default()
        }
    }

    fn cls(mut self, cls: impl Into<String>) -> Cell {
        self.cls = Some(cls.into());
        self
    }

    fn look(mut self, roles: Vec<String>, ctx: &Ctx) -> Cell {
        self.look = Some(Look::of(roles, ctx));
        self
    }
}

fn short(u: &str) -> String {
    u.chars().take(8).collect()
}

fn non_empty<T>(v: Vec<T>) -> Option<Vec<T>> {
    (!v.is_empty()).then_some(v)
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        s.chars().take(n.saturating_sub(1)).collect::<String>() + "…"
    }
}

fn date_cell(ts: Option<i64>, format: Option<&str>, ctx: &Ctx) -> Cell {
    let Some(ts) = ts else { return Cell::text("") };
    Cell::text(match format {
        Some("relative" | "countdown") => vague(ts - ctx.now),
        Some("remaining") if ts > ctx.now => vague(ts - ctx.now),
        Some("remaining") => String::new(),
        Some("age") => vague(ctx.now - ts),
        Some("epoch") => ts.to_string(),
        // Taskwarrior's `iso` is the compact form, `20261030T040000Z`.
        Some("iso") => format_date("YMDTHNSZ", ts, 0, false),
        Some("julian") => format!("{:.5}", ts as f64 / 86_400.0 + 2_440_587.5),
        _ => ctx.written(ts, ctx.dates.report.as_ref()),
    })
}

fn description_cell(row: &Row, format: Option<&str>, ctx: &Ctx, rules: &Rules) -> Cell {
    let shown: Vec<&Note> = row
        .annotations
        .iter()
        .filter(|n| {
            ctx.journal
                .as_ref()
                .is_none_or(|j| n.text != j.start && n.text != j.stop)
        })
        .collect();
    let at = |n: &Note| ctx.written(n.entry, ctx.dates.annotation.as_ref());
    // One line each, for the formats that put them beside the description.
    let line = |n: &&Note| format!("{} {}", at(n), n.text);
    let count = if shown.is_empty() {
        String::new()
    } else {
        format!(" [{}]", shown.len())
    };
    match format {
        Some("desc") => shown_as(rules, transform::DESCRIPTION, row, &row.description),
        // Like Taskwarrior: each annotation follows the description with its date.
        Some("oneline") => Cell::text(
            std::iter::once(row.description.clone())
                .chain(shown.iter().map(line))
                .collect::<Vec<_>>()
                .join(" "),
        ),
        Some("truncated") => Cell::text(truncate(&row.description, 40)),
        Some("truncated_count") => Cell::text(truncate(&row.description, 40) + &count),
        Some("count") => Cell::text(row.description.clone() + &count),
        // Taskwarrior's default shows annotations beneath the description.
        _ => Cell {
            notes: non_empty(
                shown
                    .iter()
                    .map(|n| {
                        let Cell { text, blocks, .. } = shown_as(rules, transform::ANNOTATIONS, row, &n.text);
                        NoteCell {
                            at: at(n),
                            text,
                            entry: n.entry,
                            blocks,
                        }
                    })
                    .collect(),
            ),
            ..shown_as(rules, transform::DESCRIPTION, row, &row.description)
        },
    }
}

/// `text`, `field` of the row's task, as the user's transformations show it: Markdown (the stored text, and its tree
/// in `blocks`, which is what is drawn), or plain text, the rules' result itself (a trimmed description, a value in
/// title case), which before spec 0042's fixture was left as stored.
fn shown_as(rules: &Rules, field: &str, row: &Row, text: &str) -> Cell {
    let task = Some(row.uuid.as_str());
    match rules.tree(Some(field), task, text) {
        Some(blocks) => Cell {
            blocks: Some(blocks),
            ..Cell::text(text)
        },
        None if rules.applies(field, task) => Cell::text(rules.apply(field, task, text)),
        None => Cell::text(text),
    }
}

fn project_cell(project: Option<&str>, format: Option<&str>) -> Cell {
    let Some(p) = project.filter(|p| !p.is_empty()) else {
        return Cell::text("");
    };
    let parts: Vec<&str> = p.split('.').collect();
    if format == Some("indented") {
        return Cell::text("  ".repeat(parts.len() - 1) + parts[parts.len() - 1]);
    }
    let text = if format == Some("parent") && parts.len() > 1 {
        parts[..parts.len() - 1].join(".")
    } else {
        p.to_owned()
    };
    Cell {
        segments: Some(text.split('.').map(str::to_owned).collect()),
        ..Cell::text(text)
    }
}

/// UDA values for date-typed UDAs are stored as epoch seconds.
fn uda_cell(row: &Row, col: &Col, ctx: &Ctx, rules: &Rules) -> Cell {
    let def = ctx.udas.get(&col.name);
    let Some(raw) = row.extra.get(&col.name).filter(|v| !v.is_empty()) else {
        return filled_cell(row, col, def, ctx, rules);
    };
    if is_date(def, col) {
        return match raw.trim().parse::<f64>() {
            Ok(ts) if ts.is_finite() => date_cell(Some(ts as i64), col.format.as_deref(), ctx),
            _ => Cell::text(raw),
        };
    }
    if let (Some(ind), Some("indicator")) = (def.and_then(|d| d.indicator.as_deref()), col.format.as_deref()) {
        return Cell::text(ind);
    }
    // One of its choices: a pill, coloured by the value stored and where it is among them, its words as the user's
    // transformations have them.
    if let Some(d) = def.filter(|d| !d.values.is_empty()) {
        let at = d.values.iter().position(|v| v == raw);
        let shown = rules.words(&col.name, Some(&row.uuid), raw);
        return Cell {
            choice: Some(choice_index(at)),
            label: (shown != *raw).then_some(shown),
            ..Cell::text(raw)
        }
        .look(pill(&col.name, raw, at), ctx);
    }
    // A string may hold Markdown; a multi-line value keeps its lines instead of running them together.
    let cell = if def.is_some_and(|d| d.kind == "string") {
        shown_as(rules, &col.name, row, raw)
    } else {
        Cell::text(raw)
    };
    if raw.contains('\n') {
        cell.cls("multiline").look(vec!["multiline".into()], ctx)
    } else {
        cell
    }
}

/// Whether the UDA holds a date: by its type, or the report's column.
fn is_date(def: Option<&Uda>, col: &Col) -> bool {
    def.is_some_and(|d| d.kind == "date") || col.kind == "date"
}

/// A pill's roles: its UDA, its value as the taskrc names it (`none` for no value), and its place among the values.
fn pill(name: &str, value: &str, at: Option<usize>) -> Vec<String> {
    let value = if value.is_empty() { "none" } else { value };
    vec![
        format!("uda.{name}"),
        format!("uda.{name}.{value}"),
        at.map_or_else(|| "choice.other".to_owned(), |i| format!("choice.{i}")),
    ]
}

/// A pill's `choice`: where its value is among the UDA's values, -1 (grey) when it is none of them.
fn choice_index(at: Option<usize>) -> i64 {
    at.and_then(|i| i64::try_from(i).ok()).unwrap_or(-1)
}

/// A UDA with no value, as the user's transformations fill it in (a rule matching `^$`, under a condition), or empty.
/// Filled, one with choices is a pill coloured as the choice that reads the same once transformed (grey for none), and
/// a string is read as Markdown.
fn filled_cell(row: &Row, col: &Col, def: Option<&Uda>, ctx: &Ctx, rules: &Rules) -> Cell {
    let task = Some(row.uuid.as_str());
    if !rules.applies(&col.name, task) || is_date(def, col) {
        return Cell::text("");
    }
    let shown = rules.apply(&col.name, task, "");
    if shown.is_empty() {
        return Cell::text("");
    }
    if let Some(d) = def.filter(|d| !d.values.is_empty()) {
        let words = markdown::words(&markdown::parse(&shown));
        let at = d
            .values
            .iter()
            .position(|v| !v.is_empty() && rules.words(&col.name, task, v) == words);
        let value = at.and_then(|i| d.values.get(i)).map_or("", String::as_str);
        return Cell {
            choice: Some(choice_index(at)),
            label: Some(words),
            ..Cell::text(value)
        }
        .look(pill(&col.name, value, at), ctx);
    }
    Cell {
        blocks: def
            .filter(|d| d.kind == "string")
            .and_then(|_| rules.tree(None, task, &shown)),
        ..Cell::text(shown.into_owned())
    }
}

/// How pressing a score is. Taskwarrior's `next` tag alone is worth 15 and a high priority 6, so 15 and over means
/// something is really on fire, and under 5 is background.
fn urgency_level(u: f64) -> &'static str {
    match u {
        u if u >= 15.0 => "crit",
        u if u >= 10.0 => "high",
        u if u >= 5.0 => "mid",
        _ => "low",
    }
}

fn cell(col: &Col, row: &Row, ctx: &Ctx, rules: &Rules) -> Cell {
    let f = col.format.as_deref();
    let flag = |on: bool, mark: &Option<String>, default: &str| {
        Cell::text(if on {
            mark.clone().unwrap_or_else(|| default.to_owned())
        } else {
            String::new()
        })
    };
    match (col.name.as_str(), f) {
        // `start.active`: the indicator while the task is started and not ended.
        ("start", Some("active")) => flag(row.start.is_some() && row.end.is_none(), &ctx.indicators.active, "*"),
        ("entry", _) => date_cell(row.entry, f, ctx),
        ("start", _) => date_cell(row.start, f, ctx),
        ("end", _) => date_cell(row.end, f, ctx),
        ("due", _) => date_cell(row.due, f, ctx),
        ("wait", _) => date_cell(row.wait, f, ctx),
        ("scheduled", _) => date_cell(row.scheduled, f, ctx),
        ("until", _) => date_cell(row.until, f, ctx),
        ("modified", _) => date_cell(row.modified, f, ctx),
        // Ids are only meaningful on this replica; the uuid is what to copy.
        ("id", _) => {
            let cell = match row.id {
                Some(id) => Cell::text(id.to_string()),
                None if ctx.id_fallback => Cell::text(short(&row.uuid)).cls("dim").look(vec!["dim".into()], ctx),
                None => Cell::text("-"),
            };
            Cell {
                uuid: Some(row.uuid.clone()),
                ..cell
            }
        }
        ("uuid", Some("short")) => Cell::text(short(&row.uuid)),
        ("uuid", _) => Cell::text(&row.uuid),
        // Only a pending task reads as waiting (`Task::getStatus`): an iterative one with a wait date is still iterative.
        ("status", Some("short")) => Cell::text(if row.waiting && row.status == "pending" {
            "W".to_owned()
        } else {
            row.status.chars().take(1).collect::<String>().to_uppercase()
        }),
        ("status", _) => Cell::text(if row.waiting && row.status == "pending" {
            "waiting"
        } else {
            &row.status
        }),
        ("description", _) => description_cell(row, f, ctx, rules),
        ("project", _) => project_cell(row.project.as_deref(), f),
        ("priority", _) => {
            let p = row.priority.clone().unwrap_or_default();
            let cell = Cell::text(&p);
            if p.is_empty() {
                cell
            } else {
                cell.cls(format!("pri-{}", p.to_lowercase()))
                    .look(vec!["uda.priority".into(), format!("uda.priority.{p}")], ctx)
            }
        }
        ("tags", Some("count")) => Cell::text(if row.tags.is_empty() {
            String::new()
        } else {
            format!("[{}]", row.tags.len())
        }),
        ("tags", Some("indicator")) => flag(!row.tags.is_empty(), &ctx.indicators.tag, "+"),
        ("tags", Some("list")) => Cell::text(row.tags.join(",")),
        ("tags", _) => Cell {
            chips: non_empty(row.tags.clone()),
            ..Cell::text(row.tags.join(" "))
        },
        // Only the tasks still open count: a finished one no longer holds this one up.
        ("depends", Some("indicator")) => flag(row.pending_deps > 0, &ctx.indicators.dependency, "D"),
        ("depends", Some("count")) => Cell::text(if row.pending_deps > 0 {
            format!("[{}]", row.pending_deps)
        } else {
            String::new()
        }),
        ("depends", _) => Cell {
            links: non_empty(row.depends.clone()),
            ..Cell::text(row.depends.iter().map(|d| short(d)).collect::<Vec<_>>().join(" "))
        },
        ("urgency", _) => Cell::text(if f == Some("integer") {
            ((row.urgency + 0.5).floor() as i64).to_string()
        } else {
            format!("{:.2}", row.urgency)
        })
        .cls(format!("urg-{}", urgency_level(row.urgency)))
        .look(
            vec!["urgency".into(), format!("urgency.{}", urgency_level(row.urgency))],
            ctx,
        ),
        ("recur", Some("indicator")) => flag(row.recur.is_some(), &ctx.recur_indicator, "R"),
        ("recur", _) => Cell::text(row.recur.clone().unwrap_or_default()),
        ("iter", _) => Cell::text(row.iter.clone().unwrap_or_default()),
        ("iter_type", _) => Cell::text(row.iter_type.clone().unwrap_or_default()),
        ("iter_count", _) => Cell::text(row.iter_count.clone().unwrap_or_default()),
        ("parent", _) => Cell {
            links: row.parent.clone().map(|p| vec![p]),
            ..Cell::text(row.parent.as_deref().map(short).unwrap_or_default())
        },
        ("annotations", Some("count")) => Cell::text(if row.annotations.is_empty() {
            String::new()
        } else {
            row.annotations.len().to_string()
        }),
        ("annotations", _) => Cell::text(
            row.annotations
                .iter()
                .map(|a| a.text.as_str())
                .collect::<Vec<_>>()
                .join("; "),
        ),
        // A UDA, an orphan, or something Taskwarrior has that is not drawn specially.
        _ => uda_cell(row, col, ctx, rules),
    }
}

/// A table's cells, and which of its columns have nothing in them.
#[derive(Serialize, Debug, PartialEq)]
pub struct Table {
    /// One list per row, one cell per column.
    pub cells: Vec<Vec<Cell>>,
    /// Per column: nothing in it for any row (no text and no notes). With `print.empty.columns` off, which is Taskwarrior's
    /// default, such a column is not shown; the screen does that, as it draws the table.
    pub empty: Vec<bool>,
}

/// What a front end sends for a table's cells instead of a context of its own making: the taskrc as parsed, the report
/// shown, `settings.json`'s appearance, and the clock as the device has it. The engine makes the context
/// ([`Ctx::of`]).
#[derive(Deserialize)]
pub struct View {
    config: crate::taskrc::Config,
    #[serde(default)]
    report: Option<String>,
    #[serde(default)]
    transformations: Vec<Rule>,
    #[serde(default)]
    id_fallback: bool,
    now: i64,
    tz: i32,
    #[serde(default)]
    offsets: Vec<(i64, i32)>,
}

/// A table's context as a front end gives it: a [`View`] the engine makes it from, or one made already (a test's, or
/// a screen not moved yet).
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Given {
    View(Box<View>),
    Ctx(Box<Ctx>),
}

impl Given {
    pub fn ctx(self) -> Ctx {
        match self {
            Given::View(v) => Ctx::of(
                &v.config,
                v.report.as_deref(),
                &v.transformations,
                v.id_fallback,
                v.now,
                v.tz,
                v.offsets,
            ),
            Given::Ctx(c) => *c,
        }
    }
}

/// The cells of a table.
pub fn format(cols: &[Col], rows: &[Row], ctx: &Ctx) -> Table {
    // Compiled once for the whole table.
    let rules = Rules::new(&ctx.transformations);
    let cells: Vec<Vec<Cell>> = rows
        .iter()
        .map(|r| cols.iter().map(|c| finished(c, r, ctx, &rules)).collect())
        .collect();
    let empty = (0..cols.len()).map(|j| cells.iter().all(|r| r[j].empty)).collect();
    Table { cells, empty }
}

/// Which columns show nothing in any row, for `print.empty.columns` (off, Taskwarrior's default, leaves them out):
/// what [`format`]'s `empty` says, for a table whose rows a front end formats a few at a time. A column's cells are
/// made until one shows something, which is usually the first: only a column empty all the way down is made whole,
/// and its cells are the cheap ones.
pub fn empty_columns(cols: &[Col], rows: &[Row], ctx: &Ctx) -> Vec<bool> {
    let rules = Rules::new(&ctx.transformations);
    cols.iter()
        .map(|c| rows.iter().all(|r| finished(c, r, ctx, &rules).empty))
        .collect()
}

/// A cell, with what every cell carries: whether it is empty, and the value it stands for.
fn finished(col: &Col, row: &Row, ctx: &Ctx, rules: &Rules) -> Cell {
    let mut c = cell(col, row, ctx, rules);
    c.empty = c.text.is_empty() && c.label.is_none() && c.notes.is_none();
    c.value = value_of(col, row).filter(|v| !v.is_empty() && *v != c.text);
    c
}

/// The value a column stands for, as stored: what [`Cell::value`] holds where it differs from what is shown.
fn value_of(col: &Col, row: &Row) -> Option<String> {
    let seconds = |t: Option<i64>| t.map(|t| t.to_string());
    match col.name.as_str() {
        "entry" => seconds(row.entry),
        "modified" => seconds(row.modified),
        "start" => seconds(row.start),
        "end" => seconds(row.end),
        "due" => seconds(row.due),
        "wait" => seconds(row.wait),
        "scheduled" => seconds(row.scheduled),
        "until" => seconds(row.until),
        "id" => row.id.map(|i| i.to_string()),
        "uuid" => Some(row.uuid.clone()),
        "status" => Some(row.status.clone()),
        "description" => Some(row.description.clone()),
        "project" => row.project.clone(),
        "priority" => row.priority.clone(),
        "tags" => Some(row.tags.join(" ")),
        "depends" => Some(row.depends.join(",")),
        "urgency" => Some(row.urgency.to_string()),
        "recur" => row.recur.clone(),
        "parent" => row.parent.clone(),
        "iter" => row.iter.clone(),
        "iter_type" => row.iter_type.clone(),
        "iter_count" => row.iter_count.clone(),
        name => row.extra.get(name).cloned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_view_is_made_into_the_context_every_front_end_shares() {
        // The taskrc as a front end holds it (no report name inside, a UDA's defaults), the report shown, the clock.
        let view = json!({
            "config": {
                "settings": { "dateformat": "D.M.Y", "recurrence.indicator": "" },
                "reports": { "next": { "dateformat": "M/D/Y" } },
                "udas": { "size": { "name": "size", "type": "string", "values": ["S", "M"] } },
            },
            "report": "next",
            "transformations": [],
            "id_fallback": true,
            "now": 0,
            "tz": 0,
        });
        let Ok(given) = serde_json::from_value::<Given>(view) else {
            panic!("a view is read")
        };
        let ctx = given.ctx();
        // The report's own `dateformat` first, then `dateformat` for the annotations.
        assert_eq!(ctx.dates.report.as_ref().map(|p| p.pattern.as_str()), Some("M/D/Y"));
        assert_eq!(ctx.dates.annotation.as_ref().map(|p| p.pattern.as_str()), Some("D.M.Y"));
        // An empty indicator is none; the taskrc's colours include Taskwarrior's own defaults.
        assert_eq!(ctx.recur_indicator, None);
        assert!(ctx.colors.contains_key("uda.priority.H"));
        assert!(ctx.id_fallback);
        assert!(ctx.udas.contains_key("size"));
    }

    // 2026-10-07 12:30:00 UTC.
    const NOW: i64 = 1_791_376_200;
    const DAY: i64 = 86_400;

    fn one(col: &str, row: serde_json::Value, ctx: serde_json::Value) -> Cell {
        let (name, how) = col.split_once('.').map_or((col, None), |(n, f)| (n, Some(f)));
        let cols = [Col {
            name: name.to_owned(),
            format: how.map(str::to_owned),
            kind: String::new(),
        }];
        let mut ctx = ctx;
        ctx["now"] = json!(NOW);
        let rows = [serde_json::from_value::<Row>(row).unwrap()];
        let ctx = serde_json::from_value::<Ctx>(ctx).unwrap();
        format(&cols, &rows, &ctx).cells.remove(0).remove(0)
    }

    fn text(col: &str, row: serde_json::Value) -> String {
        one(col, row, json!({})).text
    }

    #[test]
    fn dates() {
        let due = json!({ "due": NOW + 3 * DAY });
        assert_eq!(text("due.relative", due.clone()), "3d");
        assert_eq!(text("due.countdown", due.clone()), "3d");
        assert_eq!(text("due.remaining", due.clone()), "3d");
        assert_eq!(text("due.remaining", json!({ "due": NOW - DAY })), "");
        assert_eq!(text("entry.age", json!({ "entry": NOW - 2 * DAY })), "2d");
        assert_eq!(text("due.epoch", due.clone()), (NOW + 3 * DAY).to_string());
        assert_eq!(text("entry.iso", json!({ "entry": NOW })), "20261007T123000Z");
        assert_eq!(text("entry.julian", json!({ "entry": 0 })), "2440587.50000");
        assert_eq!(text("due", json!({ "due": null })), "");
        // The date, and the time only when there is one.
        assert_eq!(text("due", json!({ "due": NOW - 12 * 3600 - 1800 })), "2026-10-07");
        assert_eq!(text("due", json!({ "due": NOW })), "2026-10-07 12:30");
    }

    #[test]
    fn dates_in_a_pattern_and_a_zone() {
        let ctx = json!({ "dates": { "report": { "pattern": "m/d/Y", "weekstart": 0 } }, "tz": 3600 });
        assert_eq!(one("due", json!({ "due": NOW }), ctx).text, "10/7/2026");
        // The offset in force at the moment wins over the default one.
        let ctx = json!({ "tz": 0, "offsets": [[0, 3600], [NOW, 7200]] });
        assert_eq!(
            one("due", json!({ "due": NOW - 1 }), ctx.clone()).text,
            "2026-10-07 13:29"
        );
        assert_eq!(one("due", json!({ "due": NOW }), ctx.clone()).text, "2026-10-07 14:30");
        assert_eq!(one("due", json!({ "due": 0 }), ctx).text, "1970-01-01 01:00");
    }

    #[test]
    fn description_variants() {
        let row = json!({ "description": "x".repeat(50), "annotations": [{ "entry": NOW, "text": "note" }] });
        let long = "x".repeat(50);
        assert_eq!(text("description.desc", row.clone()), long);
        assert_eq!(
            text("description.truncated", row.clone()),
            format!("{}…", "x".repeat(39))
        );
        assert_eq!(
            text("description.truncated_count", row.clone()),
            format!("{}… [1]", "x".repeat(39))
        );
        assert_eq!(text("description.count", row.clone()), format!("{long} [1]"));
        assert_eq!(
            text("description.oneline", row.clone()),
            format!("{long} 2026-10-07 12:30 note")
        );
        let c = one("description", row, json!({}));
        assert_eq!(c.text, long);
        let notes = c.notes.unwrap();
        assert_eq!(
            (notes[0].at.as_str(), notes[0].text.as_str(), notes[0].entry),
            ("2026-10-07 12:30", "note", NOW)
        );
        assert_eq!(notes[0].blocks, None);
        assert_eq!(one("description", json!({ "description": "a" }), json!({})).notes, None);
    }

    #[test]
    fn transformations_run_on_the_fields_they_name() {
        let ctx = json!({
            "udas": { "jira": { "type": "string" }, "other": { "type": "string" } },
            "transformations": [{ "match": "\\b(BOR-\\d+)\\b", "replace": "[$1](https://j.example/$1)",
                                  "fields": ["description", "annotations", "jira"] }]
        });
        let row = json!({ "description": "fix BOR-7", "annotations": [{ "entry": NOW, "text": "see BOR-8" }],
                          "extra": { "jira": "BOR-9", "other": "BOR-10" } });
        let link = |blocks: &Option<Vec<Node>>| {
            blocks
                .as_ref()
                .and_then(|b| b[0].c.iter().find(|n| n.t == "a"))
                .and_then(|a| a.href.clone())
        };
        let d = one("description", row.clone(), ctx.clone());
        // The text stays what was typed: editing and copying see it.
        assert_eq!(d.text, "fix BOR-7");
        assert_eq!(link(&d.blocks).as_deref(), Some("https://j.example/BOR-7"));
        assert_eq!(
            link(&d.notes.unwrap()[0].blocks).as_deref(),
            Some("https://j.example/BOR-8")
        );
        assert_eq!(
            link(&one("description.desc", row.clone(), ctx.clone()).blocks).as_deref(),
            Some("https://j.example/BOR-7")
        );
        let j = one("jira", row.clone(), ctx.clone());
        assert_eq!(
            (j.text.as_str(), link(&j.blocks).as_deref()),
            ("BOR-9", Some("https://j.example/BOR-9"))
        );
        // A field the rule does not name is left alone, and so is a description with no rules.
        assert_eq!(one("other", row.clone(), ctx.clone()).blocks, None);
        assert_eq!(one("description.truncated", row.clone(), ctx).blocks, None);
        assert_eq!(one("description", row, json!({})).blocks, None);
    }

    #[test]
    fn a_rule_whose_result_is_plain_text_is_what_the_cell_shows() {
        // Trim, title case, an affix: no Markdown comes of them, and the cell shows the result, not what is stored.
        let ctx = json!({
            "udas": { "team": { "type": "string" } },
            "transformations": [
                { "kind": "trim", "fields": ["description"] },
                { "kind": "case", "from": "snake", "to": "title", "fields": ["annotations", "team"] },
                { "kind": "affix", "prefix": "@", "fields": ["team"] },
            ]
        });
        let row = json!({ "description": "  tidy up  ", "annotations": [{ "entry": NOW, "text": "asked_the_vendor" }],
                          "extra": { "team": "data_platform" } });
        let d = one("description", row.clone(), ctx.clone());
        assert_eq!((d.text.as_str(), d.blocks.is_none()), ("tidy up", true));
        assert_eq!(d.notes.unwrap()[0].text, "Asked The Vendor");
        assert_eq!(one("description.desc", row.clone(), ctx.clone()).text, "tidy up");
        let team = one("team", row.clone(), ctx.clone());
        assert_eq!(team.text, "@Data Platform");
        // What is stored stays the cell's value.
        assert_eq!(team.value.as_deref(), Some("data_platform"));
        assert_eq!(one("description", row, json!({})).text, "  tidy up  ");
    }

    #[test]
    fn a_rule_with_a_condition_runs_only_on_the_rows_it_matched() {
        let ctx = |tasks: serde_json::Value| {
            json!({
                "udas": { "jira": { "type": "string" } },
                "transformations": [{ "match": "\\b(BOR-\\d+)\\b", "replace": "[$1](https://j.example/$1)",
                                      "fields": ["description", "annotations", "jira"], "condition": "project:BOR",
                                      "tasks": tasks }]
            })
        };
        let row = |uuid: &str| {
            json!({ "uuid": uuid, "description": "fix BOR-7", "annotations": [{ "entry": NOW, "text": "see BOR-8" }],
                    "extra": { "jira": "BOR-9" } })
        };
        let matched = ctx(json!(["u1"]));
        let d = one("description", row("u1"), matched.clone());
        assert!(d.blocks.is_some());
        assert!(d.notes.unwrap()[0].blocks.is_some());
        assert!(one("jira", row("u1"), matched.clone()).blocks.is_some());
        // Another task, or a condition not asked yet: nothing changes.
        assert_eq!(one("description", row("u2"), matched.clone()).blocks, None);
        assert_eq!(one("jira", row("u2"), matched).blocks, None);
        assert_eq!(one("description", row("u1"), ctx(serde_json::Value::Null)).blocks, None);
    }

    #[test]
    fn journal_markers_are_not_notes() {
        let row = json!({ "description": "t", "annotations": [
            { "entry": NOW, "text": "Started" }, { "entry": NOW, "text": "mine" }, { "entry": NOW, "text": "Stopped" } ] });
        let ctx = json!({ "journal": { "start": "Started", "stop": "Stopped" } });
        assert_eq!(one("description", row.clone(), ctx.clone()).notes.unwrap().len(), 1);
        assert_eq!(one("description.count", row.clone(), ctx).text, "t [1]");
        assert_eq!(one("description", row, json!({})).notes.unwrap().len(), 3);
    }

    #[test]
    fn project_variants() {
        let row = json!({ "project": "Home.Kitchen.Sink" });
        let c = one("project", row.clone(), json!({}));
        assert_eq!(
            (c.text.as_str(), c.segments),
            (
                "Home.Kitchen.Sink",
                Some(vec!["Home".into(), "Kitchen".into(), "Sink".into()])
            )
        );
        assert_eq!(text("project.indented", row.clone()), "    Sink");
        assert_eq!(text("project.parent", row), "Home.Kitchen");
        assert_eq!(text("project.parent", json!({ "project": "Home" })), "Home");
        assert_eq!(
            one("project", json!({ "project": null }), json!({})),
            Cell {
                empty: true,
                ..Cell::text("")
            }
        );
    }

    #[test]
    fn a_cell_says_its_value_where_it_shows_another() {
        let row = json!({ "uuid": "0000000a-0000-4000-8000-000000000000", "due": NOW + DAY, "urgency": 4.567,
            "extra": { "size": "M", "note": "hi" } });
        let ctx = json!({ "now": NOW, "udas": { "size": { "type": "string", "values": ["S", "M"] } } });
        assert_eq!(
            one("due.relative", row.clone(), ctx.clone()).value,
            Some((NOW + DAY).to_string())
        );
        assert_eq!(
            one("uuid.short", row.clone(), ctx.clone()).value.as_deref(),
            Some("0000000a-0000-4000-8000-000000000000")
        );
        assert_eq!(one("urgency", row.clone(), ctx.clone()).value.as_deref(), Some("4.567"));
        // Shown as stored: no value of its own.
        assert_eq!(one("note", row.clone(), ctx.clone()).value, None);
        assert_eq!(one("size", row, ctx).value, None);
    }

    #[test]
    fn a_cell_names_its_roles_and_takes_the_taskrcs_style() {
        let ctx = json!({ "now": NOW, "udas": { "size": { "type": "string", "values": ["S", "M"] } },
            "colors": { "uda.size.M": { "fg": 3 }, "uda.priority.H": { "bold": true, "fg": 1 } } });
        let look = |col: &str, row: serde_json::Value| one(col, row, ctx.clone()).look.unwrap();
        let m = look("size", json!({ "extra": { "size": "M" } }));
        assert_eq!(m.roles, ["uda.size", "uda.size.M", "choice.1"]);
        assert_eq!(m.style.and_then(|s| s.fg), Some(3));
        let other = look("size", json!({ "extra": { "size": "XL" } }));
        assert_eq!(other.roles, ["uda.size", "uda.size.XL", "choice.other"]);
        assert_eq!(other.style, None);
        let h = look("priority", json!({ "priority": "H" }));
        assert_eq!(h.roles, ["uda.priority", "uda.priority.H"]);
        assert!(h.style.is_some_and(|s| s.bold));
        assert_eq!(
            look("urgency", json!({ "urgency": 16.0 })).roles,
            ["urgency", "urgency.crit"]
        );
        assert_eq!(
            one("description", json!({ "description": "d" }), ctx.clone()).look,
            None
        );
        // Every role named is one of ROLES.
        let known = |r: &str| {
            ROLES.iter().any(|p| {
                let (head, tail) = p.split_once('<').map_or((*p, ""), |(h, t)| (h, t));
                if tail.is_empty() {
                    r == head
                } else {
                    r.starts_with(head)
                }
            })
        };
        for r in m.roles.iter().chain(&other.roles).chain(&h.roles) {
            assert!(known(r), "{r}");
        }
    }

    #[test]
    fn the_empty_columns_are_the_tables() {
        let cols: Vec<Col> = ["description", "project", "size"]
            .iter()
            .map(|n| Col {
                name: (*n).into(),
                format: None,
                kind: String::new(),
            })
            .collect();
        let rows: Vec<Row> = [
            json!({ "description": "a" }),
            json!({ "description": "b", "extra": { "size": "" } }),
        ]
        .into_iter()
        .map(|r| serde_json::from_value(r).unwrap())
        .collect();
        let plain: Ctx = serde_json::from_value(json!({ "now": NOW })).unwrap();
        assert_eq!(empty_columns(&cols, &rows, &plain), [false, true, true]);
        assert_eq!(empty_columns(&cols, &rows, &plain), format(&cols, &rows, &plain).empty);
        // A rule that fills an empty value makes the column show something.
        let filling: Ctx = serde_json::from_value(json!({ "now": NOW,
            "transformations": [{ "match": "^$", "replace": "Todo", "fields": ["size"] }] }))
        .unwrap();
        assert_eq!(empty_columns(&cols, &rows, &filling), [false, true, false]);
    }

    #[test]
    fn identity_and_state() {
        let u = "0123456789abcdef";
        let c = one("id", json!({ "uuid": u, "id": 7 }), json!({}));
        assert_eq!((c.text.as_str(), c.uuid.as_deref(), c.cls), ("7", Some(u), None));
        // No ID (done, deleted): `task`'s `-`, or with `appearance.idFallback` the short uuid, dimmed; the uuid to copy
        // either way.
        let c = one("id", json!({ "uuid": u }), json!({}));
        assert_eq!((c.text.as_str(), c.uuid.as_deref(), c.cls), ("-", Some(u), None));
        let c = one("id", json!({ "uuid": u }), json!({ "id_fallback": true }));
        assert_eq!(
            (c.text.as_str(), c.uuid.as_deref(), c.cls.as_deref()),
            ("01234567", Some(u), Some("dim"))
        );
        assert_eq!(text("uuid", json!({ "uuid": u })), u);
        assert_eq!(text("uuid.short", json!({ "uuid": u })), "01234567");
        assert_eq!(text("status", json!({ "status": "pending" })), "pending");
        assert_eq!(text("status.short", json!({ "status": "pending" })), "P");
        assert_eq!(
            text("status", json!({ "status": "pending", "waiting": true })),
            "waiting"
        );
        assert_eq!(
            text("status.short", json!({ "status": "pending", "waiting": true })),
            "W"
        );
        let c = one("priority", json!({ "priority": "H" }), json!({}));
        assert_eq!((c.text.as_str(), c.cls.as_deref()), ("H", Some("pri-h")));
        assert_eq!(one("priority", json!({}), json!({})).cls, None);
    }

    #[test]
    fn tags_depends_recur_parent_annotations() {
        let row = json!({ "tags": ["a", "b"], "depends": ["0123456789", "abcdefghij"], "pending_deps": 1, "recur": "weekly",
            "parent": "ffffffffffff", "annotations": [{ "entry": 1, "text": "x" }, { "entry": 2, "text": "y" }] });
        let c = one("tags", row.clone(), json!({}));
        assert_eq!((c.text.as_str(), c.chips), ("a b", Some(vec!["a".into(), "b".into()])));
        assert_eq!(text("tags.count", row.clone()), "[2]");
        assert_eq!(text("tags.list", row.clone()), "a,b");
        assert_eq!(text("tags.indicator", row.clone()), "+");
        assert_eq!(
            one("tags.indicator", row.clone(), json!({ "indicators": { "tag": "#" } })).text,
            "#"
        );
        assert_eq!(text("tags", json!({})), "");
        let c = one("depends", row.clone(), json!({}));
        assert_eq!(
            (c.text.as_str(), c.links.map(|l| l.len())),
            ("01234567 abcdefgh", Some(2))
        );
        assert_eq!(text("depends.count", row.clone()), "[1]");
        assert_eq!(text("depends.indicator", row.clone()), "D");
        assert_eq!(text("depends.count", json!({ "depends": ["x"] })), "");
        assert_eq!(text("recur", row.clone()), "weekly");
        assert_eq!(text("recur.indicator", row.clone()), "R");
        assert_eq!(
            one("recur.indicator", row.clone(), json!({ "recur_indicator": "↻" })).text,
            "↻"
        );
        let c = one("parent", row.clone(), json!({}));
        assert_eq!(
            (c.text.as_str(), c.links),
            ("ffffffff", Some(vec!["ffffffffffff".into()]))
        );
        assert_eq!(text("annotations", row.clone()), "x; y");
        assert_eq!(text("annotations.count", row), "2");
        assert_eq!(text("annotations.count", json!({})), "");
    }

    #[test]
    fn start_active_and_urgency() {
        assert_eq!(text("start.active", json!({ "start": 5 })), "*");
        assert_eq!(text("start.active", json!({ "start": 5, "end": 6 })), "");
        assert_eq!(
            one(
                "start.active",
                json!({ "start": 5 }),
                json!({ "indicators": { "active": ">>" } })
            )
            .text,
            ">>"
        );
        let c = one("urgency", json!({ "urgency": 15.0 }), json!({}));
        assert_eq!((c.text.as_str(), c.cls.as_deref()), ("15.00", Some("urg-crit")));
        assert_eq!(text("urgency.integer", json!({ "urgency": 4.5 })), "5");
        for (u, level) in [(15.0, "crit"), (10.0, "high"), (5.0, "mid"), (4.99, "low")] {
            assert_eq!(
                one("urgency", json!({ "urgency": u }), json!({})).cls.unwrap(),
                format!("urg-{level}")
            );
        }
    }

    #[test]
    fn udas() {
        let ctx = json!({ "udas": { "when": { "type": "date" }, "mood": { "type": "string", "indicator": "☺" } } });
        let row = json!({ "extra": { "when": NOW.to_string(), "mood": "good", "notes": "a\nb", "bad": "x" } });
        assert_eq!(one("when", row.clone(), ctx.clone()).text, "2026-10-07 12:30");
        assert_eq!(one("when.relative", row.clone(), ctx.clone()).text, "");
        assert_eq!(one("mood", row.clone(), ctx.clone()).text, "good");
        assert_eq!(one("mood.indicator", row.clone(), ctx.clone()).text, "☺");
        let c = one("notes", row.clone(), ctx.clone());
        assert_eq!((c.text.as_str(), c.cls.as_deref()), ("a\nb", Some("multiline")));
        assert_eq!(one("absent", row.clone(), ctx.clone()).text, "");
        // A date UDA that is not a number is shown as it is.
        assert_eq!(one("when", json!({ "extra": { "when": "soon" } }), ctx).text, "soon");
    }

    #[test]
    fn a_uda_with_choices_says_where_its_value_is_among_them() {
        let ctx = json!({ "udas": { "size": { "type": "string", "values": ["S", "M", "L", ""] }, "mood": { "type": "string" } } });
        let at = |v: &str| one("size", json!({ "extra": { "size": v, "mood": v } }), ctx.clone()).choice;
        assert_eq!(at("S"), Some(0));
        assert_eq!(at("L"), Some(2));
        assert_eq!(at("XL"), Some(-1), "not among them: a grey pill");
        assert_eq!(at(""), None, "empty: nothing to draw");
        let free = one("mood", json!({ "extra": { "mood": "good" } }), ctx);
        assert_eq!(free.choice, None, "a UDA free to hold anything is text");
        // A transformation changes what the pill says, not which choice it is.
        let ctx = json!({
            "udas": { "state": { "type": "string", "values": ["in_progress", "done"] } },
            "transformations": [{ "kind": "case", "from": "snake", "to": "title", "fields": ["state"] }]
        });
        let cell = one("state", json!({ "extra": { "state": "in_progress" } }), ctx);
        assert_eq!(
            (cell.text.as_str(), cell.label.as_deref(), cell.choice),
            ("in_progress", Some("In Progress"), Some(0))
        );
        let ctx = json!({
            "udas": { "state": { "type": "string", "values": ["in_progress", "done"] } },
            "transformations": [{ "match": "^(.*)$", "replace": "**$1** [↗](https://x.example/$1)", "fields": ["state"] }]
        });
        assert_eq!(
            one("state", json!({ "extra": { "state": "done" } }), ctx)
                .label
                .as_deref(),
            Some("done ↗")
        );
    }

    #[test]
    fn a_transformation_can_fill_in_an_empty_uda() {
        let ctx = |rules: serde_json::Value| {
            json!({
                "udas": { "state": { "type": "string", "values": ["todo", "in_progress"] }, "note": { "type": "string" } },
                "transformations": rules
            })
        };
        let cell = |row: serde_json::Value, rules: serde_json::Value| {
            let c = one("state", row, ctx(rules));
            (c.text, c.label, c.choice)
        };
        let empty = json!({ "uuid": "u1", "extra": {} });
        // Only `^$` (or one that matches nothing) reaches an empty value; `.+` needs something to match.
        let fill = json!([{ "match": "^$", "replace": "in_progress", "fields": ["state"] },
            { "kind": "case", "from": "snake", "to": "title", "fields": ["state"] }]);
        assert_eq!(
            cell(empty.clone(), fill),
            ("in_progress".into(), Some("In Progress".into()), Some(1)),
            "reads as a choice: its colour"
        );
        let other = json!([{ "match": "^$", "replace": "Later", "fields": ["state"] }]);
        assert_eq!(
            cell(empty.clone(), other),
            (String::new(), Some("Later".into()), Some(-1)),
            "no choice reads so: grey"
        );
        let plus = json!([{ "match": ".+", "replace": "Todo", "fields": ["state"] }]);
        assert_eq!(cell(empty.clone(), plus), (String::new(), None, None));
        // `^.*$` replaces a value and an empty one alike, once.
        let any = json!([{ "match": "^.*$", "replace": "Done", "fields": ["state"] }]);
        assert_eq!(cell(empty.clone(), any.clone()).1, Some("Done".into()));
        assert_eq!(
            cell(json!({ "uuid": "u1", "extra": { "state": "todo" } }), any).1,
            Some("Done".into())
        );
        // Under a condition, only the tasks it matched.
        let only = |uuid: &str| {
            let mut r = json!([{ "match": "^$", "replace": "x", "fields": ["state"], "condition": "status:pending" }]);
            r[0]["tasks"] = json!([uuid]);
            r
        };
        assert_eq!(cell(empty.clone(), only("u1")).1, Some("x".into()));
        assert_eq!(cell(empty.clone(), only("u2")).1, None);
        // A string UDA filled in is read as Markdown, like a value.
        let note = one(
            "note",
            empty,
            ctx(json!([{ "match": "^$", "replace": "**none**", "fields": ["note"] }])),
        );
        assert_eq!((note.text.as_str(), note.blocks.unwrap()[0].c[0].t), ("**none**", "b"));
    }

    #[test]
    fn notes_and_string_udas_carry_their_markdown() {
        let row = json!({ "description": "t", "annotations": [
            { "entry": 5, "text": "- [ ] milk\n- [x] eggs" }, { "entry": 6, "text": "just words" } ],
            "extra": { "plan": "**now**", "words": "a b", "count": "**1**", "legacy": "**x**" } });
        let ctx = json!({ "udas": { "plan": { "type": "string" }, "words": { "type": "string" }, "count": { "type": "numeric" } } });
        let notes = one("description", row.clone(), ctx.clone()).notes.unwrap();
        assert_eq!(notes[0].blocks.as_ref().unwrap()[0].t, "ul");
        assert_eq!(notes[0].text, "- [ ] milk\n- [x] eggs");
        // A note that is only words is drawn from its text.
        assert_eq!(notes[1].blocks, None);
        assert_eq!(one("plan", row.clone(), ctx.clone()).blocks.unwrap()[0].c[0].t, "b");
        assert_eq!(one("plan", row.clone(), ctx.clone()).text, "**now**");
        // Only a string UDA is read as Markdown: not a plain one, another type, or a property the taskrc does not define.
        assert_eq!(one("words", row.clone(), ctx.clone()).blocks, None);
        assert_eq!(one("count", row.clone(), ctx.clone()).blocks, None);
        assert_eq!(one("legacy", row, ctx).blocks, None);
    }

    #[test]
    fn a_column_with_nothing_in_it_is_said_to_be_empty() {
        let cols: Vec<Col> = ["description", "project", "due", "priority"]
            .iter()
            .map(|n| Col {
                name: (*n).into(),
                format: None,
                kind: String::new(),
            })
            .collect();
        let rows: Vec<Row> = serde_json::from_value(json!([
            { "description": "a", "project": "P" },
            { "description": "b", "annotations": [{ "entry": 1, "text": "n" }] },
        ]))
        .unwrap();
        // A description with only notes is not empty; a project in one row is not either; nothing else has anything.
        assert_eq!(format(&cols, &rows, &Ctx::default()).empty, [false, false, true, true]);
        // No rows: every column is empty.
        assert_eq!(format(&cols, &[], &Ctx::default()).empty, [true, true, true, true]);
    }

    #[test]
    fn a_table_is_rows_by_columns() {
        let cols = [
            Col {
                name: "id".into(),
                format: None,
                kind: String::new(),
            },
            Col {
                name: "description".into(),
                format: None,
                kind: String::new(),
            },
        ];
        let rows: Vec<Row> =
            serde_json::from_value(json!([{ "id": 1, "description": "a" }, { "id": 2, "description": "b" }])).unwrap();
        let out = format(&cols, &rows, &Ctx::default());
        assert_eq!(out.cells.len(), 2);
        assert_eq!(out.cells[1][0].text, "2");
        assert_eq!(out.cells[1][1].text, "b");
        assert_eq!(out.empty, [false, false]);
    }
}
