//! What a screen asks of `tc-core` that needs no engine and no lock: splitting a filter the way the engine reads it, writing
//! a date in the user's `dateformat`, and a duration the way Taskwarrior writes it. Every front end calls these (the phone
//! through JNI, the page through WebAssembly) instead of keeping a copy of its own, so what it shows is what the engine
//! means. They take nothing from the replica, so they never wait for a sync.

use crate::board::layout::{Cell, Rect};
use crate::dates::{format_vague, Clock, DateFormat};
use crate::filter::split_words;

/// The words of a command line, as the engine reads them (quotes and escapes honoured), as a JSON array of strings.
pub fn words_json(line: &str) -> String {
    serde_json::to_string(&split_words(line)).unwrap_or_else(|_| "[]".to_owned())
}

/// `ts` (seconds since 1970) written in a `dateformat` pattern (`Y-M-D`, `m/d/Y H:N`; Taskwarrior's `Y-M-D` when it is
/// empty or not one), in the zone `tz` seconds east of UTC, with weeks starting on Monday or on Sunday.
pub fn format_date(pattern: &str, ts: i64, tz: i32, week_starts_monday: bool) -> String {
    let mut clock = Clock::utc(ts);
    clock.tz_offset = tz;
    clock.week_starts_monday = week_starts_monday;
    DateFormat::new(pattern).format(ts, &clock)
}

/// What a task's time log is read from, as a row or an `export` has it (dates in seconds since 1970): its notes and when
/// it was started.
#[derive(serde::Deserialize, Default)]
#[serde(default)]
pub struct TimeTask {
    annotations: Vec<TimeNote>,
    start: Option<i64>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct TimeNote {
    entry: i64,
    text: String,
}

/// The notes `journal.time` writes when a task is started and stopped.
#[derive(serde::Deserialize)]
pub struct Markers {
    start: String,
    stop: String,
}

/// A task's tracked work: each session, the running one last with no end, and what they add up to (seconds).
#[derive(serde::Serialize, Debug, PartialEq, Eq)]
pub struct TimeLog {
    pub sessions: Vec<crate::model::Session>,
    pub total: i64,
}

/// The time log of a task, from the start and stop notes `journal.time` wrote (the engine's own pairing of them), as of
/// `now`. Without the journal (`journal.time` off) there is none.
pub fn time_log(task: &TimeTask, journal: Option<&Markers>, now: i64) -> TimeLog {
    let Some(j) = journal else {
        return TimeLog {
            sessions: Vec::new(),
            total: 0,
        };
    };
    let facts = crate::model::Facts {
        annotations: task
            .annotations
            .iter()
            .map(|n| crate::model::Note {
                entry: n.entry,
                text: n.text.clone(),
            })
            .collect(),
        start: task.start,
        ..crate::model::Facts::default()
    };
    let sessions = facts.sessions(&j.start, &j.stop, now);
    let total = sessions.iter().map(|s| s.seconds).sum();
    TimeLog { sessions, total }
}

/// A duration the way Taskwarrior writes it, one unit: `3d`, `2w`, `4mo`, `1.5y`; empty for under a second.
/// The command `word` would run if it were typed as one (spec 0032: a task command can't be named so): one the engine runs
/// or a report of `cfg`, by its whole name or a unique abbreviation (`sync` is `synchronize`), or tasksh's `review`, which
/// the consoles take from three letters on (`rev`), as tasksh does. `None` for a word that is free.
pub fn command_named(word: &str, cfg: &crate::taskrc::Config) -> Option<String> {
    if word.len() >= 3 && "review".starts_with(word) {
        return Some("review".into());
    }
    crate::cli::command_named(word, cfg)
}

pub fn vague(secs: i64) -> String {
    format_vague(secs)
}

/// "every 3 days" for `3d`, "every 2 weeks" for `biweekly`, "every 1 year 2 months" for `P1Y2M`; text that is not a period comes
/// back as typed, and no period is empty. (The words a screen offers for a recurrence, not what Taskwarrior accepts: that is
/// `recur::validate_period`.)
pub fn describe_recur(period: &str) -> String {
    let p = period.trim();
    if p.is_empty() {
        return String::new();
    }
    let lower = p.to_lowercase();
    if let Some(named) = named_period(&lower) {
        return named.to_owned();
    }
    // A count and a unit: `3d`, `1w`, `2 weeks`.
    let digits: String = lower.chars().take_while(char::is_ascii_digit).collect();
    if !digits.is_empty() {
        let unit = lower[digits.len()..].trim_start();
        if !unit.is_empty() && unit.chars().all(|c| c.is_ascii_lowercase()) {
            if let (Some(name), Ok(n)) = (unit_name(unit), digits.parse::<u64>()) {
                return if n == 1 {
                    format!("every {name}")
                } else {
                    format!("every {n} {name}s")
                };
            }
        }
    }
    if p.len() > 1 {
        if let Some(parts) = iso_parts(p) {
            if !parts.is_empty() {
                return format!("every {}", parts.join(" "));
            }
        }
    }
    p.to_owned()
}

/// Names Taskwarrior accepts for a period, and what they say.
fn named_period(lower: &str) -> Option<&'static str> {
    Some(match lower {
        "day" | "daily" => "every day",
        "weekdays" => "every weekday",
        "week" | "weekly" => "every week",
        "biweekly" | "fortnight" => "every 2 weeks",
        "month" | "monthly" => "every month",
        "bimonthly" => "every 2 months",
        "quarter" | "quarterly" => "every 3 months",
        "semiannual" => "every 6 months",
        "year" | "yearly" | "annual" => "every year",
        "biannual" | "biyearly" => "every 2 years",
        _ => return None,
    })
}

/// The unit a spelling stands for (`d`, `wks`, `mth`, `qtr`, `yr`, and the words).
fn unit_name(spelling: &str) -> Option<&'static str> {
    Some(match spelling {
        "d" | "day" | "days" => "day",
        "w" | "wk" | "wks" | "week" | "weeks" => "week",
        "mo" | "mth" | "mths" | "month" | "months" => "month",
        "q" | "qtr" | "qtrs" | "quarter" | "quarters" => "quarter",
        "y" | "yr" | "yrs" | "year" | "years" => "year",
        _ => return None,
    })
}

/// `P1Y2M3W4D`, each part optional but in that order, as "1 year", "2 months", ...; None when the text is not one.
fn iso_parts(p: &str) -> Option<Vec<String>> {
    let mut rest = p.strip_prefix(['P', 'p'])?;
    let mut parts = Vec::new();
    for (designator, name) in [('y', "year"), ('m', "month"), ('w', "week"), ('d', "day")] {
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let after = &rest[digits.len()..];
        if !digits.is_empty()
            && after
                .chars()
                .next()
                .is_some_and(|c| c.to_ascii_lowercase() == designator)
        {
            parts.push(format!("{digits} {name}{}", if digits == "1" { "" } else { "s" }));
            rest = &after[1..];
        }
    }
    rest.is_empty().then_some(parts)
}

/// The times before `due` and `scheduled` that a task's `remind_in` asks to be reminded, in seconds, latest first: a
/// comma-separated list of bare numbers (minutes) and Taskwarrior durations (`10min`, `1h`, `2d`, `PT10M`; `10m` is ten
/// months, as `task calc` says). `None` means the Reminders setting applies: no value, `default`, or nothing that reads
/// as a time. An empty list means no reminders before those dates: `none`, or only zeros.
pub fn remind_offsets(value: &str) -> Option<Vec<i64>> {
    let v = value.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("default") {
        return None;
    }
    if v.eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }
    let mut any = false;
    let mut out: Vec<i64> = Vec::new();
    for item in v.split(',').map(str::trim).filter(|i| !i.is_empty()) {
        let secs = if item.chars().all(|c| c.is_ascii_digit() || c == '.') {
            item.parse::<f64>().ok().map(|m| (m * 60.0).round() as i64)
        } else {
            crate::dates::parse_duration(item)
        };
        let Some(secs) = secs else { continue };
        any = true;
        if secs > 0 && !out.contains(&secs) {
            out.push(secs);
        }
    }
    out.sort_unstable_by(|a, b| b.cmp(a));
    any.then_some(out)
}

/// One argument of a word in a command line that needs no quoting: letters, digits and `_@%+=:,./()-`.
fn is_plain(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_@%+=:,./()-".contains(c)
}

/// A word as it is typed in a command line: as it is when that is safe, else in single quotes (a quote inside is `'\''`).
pub fn shell_quote(word: &str) -> String {
    if !word.is_empty() && word.chars().all(is_plain) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// What completion is built from, kept between calls: the screen hands it over when it changes, and a keystroke sends only the
/// line and the caret.
static VOCAB: std::sync::Mutex<Option<crate::complete::Vocab>> = std::sync::Mutex::new(None);

fn with_vocab<T>(f: impl FnOnce(&crate::complete::Vocab) -> T) -> T {
    let guard = VOCAB.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    f(&guard.clone().unwrap_or_default())
}

/// The arguments of a call, as the JSON values they came as.
struct Args(Vec<serde_json::Value>);

impl Args {
    /// Argument `i`, which has to be there and be a `T`.
    fn req<T: serde::de::DeserializeOwned>(&self, i: usize) -> Result<T, String> {
        let v = self.0.get(i).ok_or_else(|| format!("argument {} is missing", i + 1))?;
        serde_json::from_value(v.clone()).map_err(|e| format!("argument {} is not what it takes ({e})", i + 1))
    }

    /// Argument `i`, which may be missing or null.
    fn opt<T: serde::de::DeserializeOwned>(&self, i: usize) -> Result<Option<T>, String> {
        match self.0.get(i) {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(v) => serde_json::from_value(v.clone())
                .map(Some)
                .map_err(|e| format!("argument {} is not what it takes ({e})", i + 1)),
        }
    }
}

fn dispatch(name: &str, a: &Args) -> Result<serde_json::Value, String> {
    use crate::sortspec::{self as sort, Key};
    use crate::urgency_settings;
    use serde_json::json;
    Ok(match name {
        "split_words" => json!(split_words(&a.req::<String>(0)?)),
        // A task's sessions from its journal notes: the task, the markers (null: `journal.time` off) and now.
        "time_log" => json!(time_log(
            &a.req::<TimeTask>(0)?,
            a.opt::<Markers>(1)?.as_ref(),
            a.req::<i64>(2)?
        )),
        "shell_quote" => json!(shell_quote(&a.req::<String>(0)?)),
        "is_uuid" => json!(crate::filter::is_uuid_word(&a.req::<String>(0)?)),
        "describe_recur" => json!(describe_recur(&a.req::<String>(0)?)),
        // The Iter picker's Calendar mode (`iter_rule`): a rule read from, and written as, an RRULE.
        "iter_rule_parse" => json!(crate::iter_rule::from_rrule(&a.req::<String>(0)?)),
        "iter_rule_build" => json!(crate::iter_rule::to_rrule(&a.req::<crate::iter_rule::CalendarRule>(0)?)),
        "iter_rule_default" => json!(crate::iter_rule::default_for(&a.req::<String>(0)?)),
        "iter_rule_describe" => json!(crate::iter_rule::describe(&a.req::<crate::iter_rule::CalendarRule>(0)?)),
        "iter_month_choices" => json!(crate::iter_rule::month_choices(&a.req::<String>(0)?)),
        "describe_iter" => json!(crate::iter_rule::describe_iter(&a.req::<String>(0)?)),
        // A board's move on an iterative task (`board_move`); the UDAs' names stand in for the taskrc.
        "board_clears" => json!(crate::board_move::board_clears(
            &a.req::<Vec<String>>(0)?,
            &crate::board_move::config_with_udas(&a.opt::<Vec<String>>(1)?.unwrap_or_default()),
        )),
        "iterative_statement" => json!(crate::board_move::iterative_statement(
            &a.req::<String>(0)?,
            &a.req::<Vec<String>>(1)?,
            &crate::board_move::config_with_udas(&a.opt::<Vec<String>>(2)?.unwrap_or_default()),
        )),
        "remind_offsets" => json!(remind_offsets(&a.req::<String>(0)?)),
        "set_vocab" => {
            *VOCAB.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
                Some(a.req::<crate::complete::Vocab>(0)?);
            json!(null)
        }
        "complete" => {
            let (line, caret) = (a.req::<String>(0)?, a.req::<usize>(1)?);
            json!(with_vocab(|v| crate::complete::complete(&line, caret, v)))
        }
        "date_words" => json!(crate::complete::date_words(&a.req::<String>(0)?)),
        "insert_completion" => json!(crate::complete::insert(
            &a.req::<String>(0)?,
            &a.req::<crate::complete::Completion>(1)?,
            &a.req::<String>(2)?,
            a.opt::<bool>(3)?.unwrap_or(true)
        )),
        "apply_completion" => json!(crate::complete::apply(
            &a.req::<String>(0)?,
            &a.req::<crate::complete::Completion>(1)?
        )),
        "highlight" => json!(crate::highlight::highlight(
            &a.req::<String>(0)?,
            &a.req::<Vec<String>>(1)?.into_iter().collect()
        )),
        "taskrc_highlight" => json!(crate::rc_highlight::highlight(&a.req::<String>(0)?)),
        "taskrc_check" => json!(crate::rcfiles::check(&a.req::<crate::rcfiles::Tree>(0)?)),
        "describe_urgency_key" => json!(urgency_settings::describe(&a.req::<String>(0)?)),
        "urgency_terms" => json!(urgency_settings::TERMS
            .iter()
            .map(|t| json!({ "term": t.term, "label": t.label, "hint": t.hint }))
            .collect::<Vec<_>>()),
        "urgency_addable" => json!(urgency_settings::ADDABLE),
        "build_urgency_key" => json!(urgency_settings::build_key(
            a.req::<urgency_settings::Kind>(0)?,
            &a.req::<String>(1)?
        )),
        "valid_urgency_name" => json!(crate::taskrc::valid_urgency_name(&a.req::<String>(0)?)),
        "valid_urgency_uda" => json!(urgency_settings::valid_uda(&a.req::<String>(0)?)),
        "sort_urgency_keys" => json!(urgency_settings::sort_keys(&a.req::<Vec<String>>(0)?)),
        "urgency_with_value" => json!(urgency_settings::with_value(
            &a.req::<std::collections::BTreeMap<String, f64>>(0)?,
            &a.req::<std::collections::BTreeMap<String, f64>>(1)?,
            &a.req::<String>(2)?,
            a.req::<f64>(3)?
        )),
        "holidata_locales" => json!(crate::holidata::LOCALES
            .iter()
            .map(|(locale, label)| json!({ "locale": locale, "label": label }))
            .collect::<Vec<_>>()),
        "holidata_url" => json!(crate::holidata::url(&a.req::<String>(0)?, a.req::<i32>(1)?)),
        "holidata_rc" => crate::holidata::build(
            &a.req::<String>(0)?,
            &a.req::<Vec<String>>(1)?,
            &a.req::<Vec<String>>(2)?,
        )
        .to_json(),
        "nager_countries_url" => json!(crate::nager::COUNTRIES_URL),
        "nager_countries" => json!(crate::nager::countries(&a.req::<String>(0)?)
            .iter()
            .map(|(code, name)| json!({ "code": code, "name": name }))
            .collect::<Vec<_>>()),
        "nager_url" => json!(crate::nager::url(&a.req::<String>(0)?, a.req::<i32>(1)?)),
        "nager_rc" => crate::nager::build(
            &a.req::<String>(0)?,
            &a.req::<Vec<String>>(1)?,
            &a.req::<Vec<String>>(2)?,
        )
        .to_json(),
        "ics_rc" => crate::ics::build(
            &a.req::<String>(0)?,
            &a.req::<String>(1)?,
            a.req::<i32>(2)?,
            a.req::<i32>(3)?,
            a.opt::<Vec<String>>(4)?.as_deref(),
            a.opt::<String>(5)?.as_deref(),
        )
        .to_json(),
        "holidays_settings" => json!(crate::holidays::settings_of(&a.req::<String>(0)?).map(|s| s.to_json())),
        // A calendar link a front end may fetch, as the Worker is held to for a taskrc: the address to use, or what is wrong.
        "holiday_link" => match crate::rc_url::source_url(&a.req::<String>(0)?) {
            Ok(link) => json!({ "link": link }),
            Err(problem) => json!({ "problem": problem }),
        },
        "holiday_follow" => match crate::rc_url::follow(&a.req::<String>(0)?, &a.req::<String>(1)?) {
            Ok(link) => json!({ "link": link }),
            Err(problem) => json!({ "problem": problem }),
        },
        // The trees of some texts; with the field each is in, the task each is of (its UUID, for a rule with a
        // condition) and the user's transformations, each transformed first (`tc_core::transform`: a description gets a
        // tree only when a rule changed it).
        "markdown" => {
            let texts = a.req::<Vec<String>>(0)?;
            let fields = a.opt::<Vec<Option<String>>>(1)?.unwrap_or_default();
            let rules = crate::transform::Rules::new(&a.opt::<Vec<crate::transform::Rule>>(2)?.unwrap_or_default());
            let tasks = a.opt::<Vec<Option<String>>>(3)?.unwrap_or_default();
            json!(texts
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let task = tasks.get(i).and_then(|u| u.as_deref());
                    rules.tree(fields.get(i).and_then(|f| f.as_deref()), task, t)
                })
                .collect::<Vec<_>>())
        }
        // Some UDA values as their pills show them (`markdown`'s arguments, the fields required): each transformed, and
        // where a rule made Markdown of it, the words that reads as.
        "pill_text" => {
            let texts = a.req::<Vec<String>>(0)?;
            let fields = a.req::<Vec<String>>(1)?;
            let rules = crate::transform::Rules::new(&a.opt::<Vec<crate::transform::Rule>>(2)?.unwrap_or_default());
            let tasks = a.opt::<Vec<Option<String>>>(3)?.unwrap_or_default();
            json!(texts
                .iter()
                .zip(&fields)
                .enumerate()
                .map(|(i, (t, f))| rules.words(f, tasks.get(i).and_then(|u| u.as_deref()), t))
                .collect::<Vec<_>>())
        }
        // What is wrong with the transformations, one line each; the second argument names the string UDAs.
        "transform_check" => json!(crate::transform::check(
            &a.req::<Vec<crate::transform::Rule>>(0)?,
            &a.opt::<Vec<String>>(1)?.unwrap_or_default()
        )),
        "markdown_toggle" => json!(crate::markdown::toggle(&a.req::<String>(0)?, a.req::<usize>(1)?)),
        // The third argument is a view (the taskrc, the report, the appearance, the clock) the engine makes the
        // context from, or a context made already.
        "format_cells" => json!(crate::cells::format(
            &a.req::<Vec<crate::cells::Col>>(0)?,
            &a.req::<Vec<crate::cells::Row>>(1)?,
            &a.req::<crate::cells::Given>(2)?.ctx()
        )),
        // Which columns show nothing in any row (`format_cells`' `empty`), for a table formatted a few rows at a time.
        // Every role a cell's look can carry, as patterns (`uda.<name>.<value>`): each front end's test checks it maps
        // them all.
        "cell_roles" => json!(crate::cells::ROLES),
        "empty_columns" => json!(crate::cells::empty_columns(
            &a.req::<Vec<crate::cells::Col>>(0)?,
            &a.req::<Vec<crate::cells::Row>>(1)?,
            &a.req::<crate::cells::Given>(2)?.ctx()
        )),
        "command_names" => json!(crate::complete::COMMANDS.iter().map(|(c, _)| *c).collect::<Vec<_>>()),
        "command_named" => json!(command_named(
            &a.req::<String>(0)?,
            &a.opt::<crate::taskrc::Config>(1)?.unwrap_or_default()
        )),
        "virtual_tags" => json!(crate::complete::VIRTUAL_TAGS),
        "sortable_columns" => json!(sort::SORTABLE),
        "recur_presets" => json!(crate::complete::RECUR_PRESETS
            .iter()
            .map(|(value, label)| json!({ "value": value, "label": label }))
            .collect::<Vec<_>>()),
        "parse_sort" => json!(sort::parse(a.opt::<String>(0)?.as_deref())),
        "serialize_sort" => json!(sort::serialize(&a.req::<Vec<Key>>(0)?)),
        "click_sort" => json!(sort::click(
            &a.req::<Vec<Key>>(0)?,
            &a.req::<String>(1)?,
            a.opt::<bool>(2)?.unwrap_or(false)
        )),
        "sort_override" => json!(sort::sort_override(&a.req::<String>(0)?, &a.req::<String>(1)?)),
        "with_sort_override" => json!(sort::with_sort_override(
            &a.req::<String>(0)?,
            &a.req::<String>(1)?,
            a.opt::<String>(2)?.as_deref(),
            a.opt::<String>(3)?.as_deref()
        )),
        "sort_state" => json!(sort::state(&a.req::<Vec<Key>>(0)?, &a.req::<String>(1)?)),
        "toggle_group" => json!(sort::toggle_group(
            &a.req::<Vec<Key>>(0)?,
            &a.req::<String>(1)?,
            &a.opt::<Vec<Key>>(2)?.unwrap_or_default()
        )),
        "clear_groups" => json!(sort::clear_groups(&a.req::<Vec<Key>>(0)?)),
        "group_column" => json!(sort::group_column(&a.req::<Vec<Key>>(0)?)),
        "add_preview" => json!(crate::preview::add(
            &a.req::<String>(0)?,
            &a.req::<crate::taskrc::Config>(1)?,
            a.req::<i64>(2)?,
            a.opt::<i32>(3)?.unwrap_or(0)
        )),
        // `task info`'s text: the task (an `info` row), its `_history` (null: none), the open tasks it is blocked by and
        // blocking (each `{id, description}`), the config, now, the zone and the width (0: `defaultwidth`).
        "info_text" => {
            use crate::info_text::{render, Around, HistoryEntry, InfoTask, Linked};
            let value = |i: usize| a.opt::<serde_json::Value>(i).map(Option::unwrap_or_default);
            let (history, blocked_by, blocking) = (value(1)?, Linked::list(&value(2)?), Linked::list(&value(3)?));
            let history = (!history.is_null()).then(|| HistoryEntry::list(&history));
            let around = Around {
                history: history.as_deref(),
                blocked_by: &blocked_by,
                blocking: &blocking,
            };
            json!(render(
                &InfoTask::from_value(&a.req::<serde_json::Value>(0)?),
                &around,
                &a.req::<crate::taskrc::Config>(4)?,
                a.req::<i64>(5)?,
                a.opt::<i32>(6)?.unwrap_or(0),
                a.opt::<usize>(7)?.unwrap_or(0)
            ))
        }
        // The terms of a task's urgency as `task info` writes them: the task (an `info` row), the config, now and the
        // zone. `{terms: [[label, measure, coefficient, value]], total}`, each number as text.
        "urgency_breakdown" => {
            let (terms, total) = crate::info_text::urgency_terms(
                &crate::info_text::InfoTask::from_value(&a.req::<serde_json::Value>(0)?),
                &a.req::<crate::taskrc::Config>(1)?,
                a.req::<i64>(2)?,
                a.opt::<i32>(3)?.unwrap_or(0),
            );
            json!({ "terms": terms, "total": total })
        }
        "holiday_clash" => json!(crate::clash::value(
            &a.req::<String>(0)?,
            &a.req::<String>(1)?,
            &a.req::<crate::taskrc::Config>(2)?,
            a.req::<i64>(3)?,
            a.opt::<i32>(4)?.unwrap_or(0)
        )),
        "holiday_marks" => json!(crate::clash::line(
            &a.req::<String>(0)?,
            &a.req::<Vec<String>>(1)?.into_iter().collect(),
            a.req::<bool>(2)?,
            &a.req::<crate::taskrc::Config>(3)?,
            a.req::<i64>(4)?,
            a.opt::<i32>(5)?.unwrap_or(0)
        )),
        "board_normalize" => json!(crate::board::normalize(&a.req::<serde_json::Value>(0)?)),
        "board_aggregate" => json!(crate::board::aggregate::aggregate(
            &a.req::<String>(0)?,
            &a.req::<crate::board::aggregate::Query>(1)?,
            &a.req::<crate::board::aggregate::Ctx>(2)?
        )?),
        "board_chart" => {
            let ctx = a.req::<crate::board::aggregate::Ctx>(2)?;
            // The board's controls, for a date axis that covers one of its date ranges.
            let ranges =
                crate::board::controls::ranges(&a.opt::<Vec<crate::board::controls::Control>>(3)?.unwrap_or_default());
            let mut by = a.opt::<crate::board::aggregate::By>(1)?;
            if let Some(by) = by.as_mut() {
                crate::board::ranges::attach(by, &ranges, &ctx)?;
            }
            // A section stacked by a field: its one series split into one for each value.
            json!(crate::board::aggregate::chart_by(
                &a.req::<Vec<crate::board::aggregate::SeriesInput>>(0)?,
                by.as_ref(),
                a.opt::<crate::board::aggregate::StackBy>(4)?.as_ref(),
                &ctx
            )?)
        }
        "board_heatmap" => {
            let ctx = a.req::<crate::board::aggregate::Ctx>(4)?;
            let ranges =
                crate::board::controls::ranges(&a.opt::<Vec<crate::board::controls::Control>>(5)?.unwrap_or_default());
            let mut by = a.req::<crate::board::aggregate::By>(1)?;
            crate::board::ranges::attach(&mut by, &ranges, &ctx)?;
            json!(crate::board::heat::heat(
                &a.req::<Vec<crate::board::aggregate::SeriesInput>>(0)?,
                &by,
                a.opt::<crate::board::heat::Rows>(2)?.as_ref(),
                a.opt::<bool>(3)?.unwrap_or(false),
                &ctx
            )?)
        }
        "board_controls" => json!(crate::board::controls::resolve(
            &a.req::<Vec<crate::board::controls::Control>>(0)?,
            &a.req::<crate::board::aggregate::Ctx>(1)?
        )),
        // `{"filter": ..}` or `{"error": ..}` as the answer itself: a filter that cannot be had is not a failed call.
        "board_substitute" => match crate::board::controls::substitute(
            &a.req::<String>(0)?,
            &a.req::<Vec<crate::board::controls::Control>>(1)?,
            &a.req::<crate::board::aggregate::Ctx>(2)?,
        ) {
            Ok(filter) => json!({ "filter": filter }),
            Err(error) => json!({ "message": error }),
        },
        // The groups a chart keeps, worked out now: `{"limit": 7}` (or `null` for all) or `{"message": ..}`.
        "board_limit" => match crate::board::ranges::limit(
            &a.req::<String>(0)?,
            &crate::board::controls::ranges(&a.req::<Vec<crate::board::controls::Control>>(1)?),
            &a.req::<crate::board::aggregate::Ctx>(2)?,
        ) {
            Ok(limit) => json!({ "limit": limit }),
            Err(error) => json!({ "message": error }),
        },
        // The Export button over a table (`table_export`): the line that exports what it shows (null when it is not a
        // report's), the context in front of a filter's `export`, the fields in an export, and the file.
        "export_line" => json!(crate::table_export::export_line(
            &a.req::<Vec<String>>(0)?,
            &a.req::<crate::taskrc::Config>(1)?,
            a.opt::<String>(2)?.as_deref()
        )),
        "export_context" => json!(crate::table_export::context_words(
            &a.req::<Vec<String>>(0)?,
            &a.req::<crate::taskrc::Config>(1)?,
            a.opt::<String>(2)?.as_deref()
        )),
        // Every task gets `time_tracking`, so it is one of the fields whatever the journal says.
        "export_fields" => json!(crate::table_export::fields_of(
            &crate::table_export::with_time_tracking(
                crate::table_export::parse(&a.req::<String>(0)?)?,
                &crate::taskrc::Config::default(),
                0
            )
        )),
        "json_array" => json!(a.req::<crate::taskrc::Config>(0)?.json_array()),
        "table_fields" => json!(crate::table_export::table_fields(&a.req::<Vec<String>>(0)?)),
        "export_file" => json!(crate::table_export::render(
            &a.req::<String>(0)?,
            &a.req::<String>(1)?,
            &a.req::<crate::table_export::Choice>(2)?,
            &a.req::<Vec<String>>(3)?,
            (&a.req::<crate::taskrc::Config>(4)?, a.req::<i64>(5)?)
        )?),
        "board_place" => json!(crate::board::layout::place(
            &a.req::<Vec<Cell>>(0)?,
            &a.req::<String>(1)?,
            a.req::<Rect>(2)?
        )),
        "board_move_by" => json!(crate::board::layout::move_by(
            &a.req::<Vec<Cell>>(0)?,
            &a.req::<String>(1)?,
            a.req::<i32>(2)?,
            a.req::<i32>(3)?
        )),
        "board_resize_by" => json!(crate::board::layout::resize_by(
            &a.req::<Vec<Cell>>(0)?,
            &a.req::<String>(1)?,
            a.req::<i32>(2)?,
            a.req::<i32>(3)?
        )),
        "board_flow" => json!(crate::board::layout::flow(&a.req::<Vec<Cell>>(0)?, a.req::<u32>(1)?)),
        "board_resize_flow" => json!(crate::board::layout::resize_flow(
            &a.req::<Vec<Cell>>(0)?,
            &a.req::<String>(1)?,
            a.req::<u32>(2)?,
            a.req::<i32>(3)?,
            a.req::<i32>(4)?
        )),
        "board_reorder" => json!(crate::board::layout::reorder(
            &a.req::<Vec<Cell>>(0)?,
            &a.req::<String>(1)?,
            a.req::<i32>(2)?
        )),
        "board_compact" => json!(crate::board::layout::compact(&a.req::<Vec<Cell>>(0)?)),
        "board_stack" => json!(crate::board::layout::stack(&a.req::<Vec<Cell>>(0)?)),
        "board_first_free" => json!(crate::board::layout::first_free(
            &a.req::<Vec<Cell>>(0)?,
            a.req::<u32>(1)?,
            a.req::<u32>(2)?
        )),
        // A front end's keys (`tui`, `web` or `mobile`) from the whole of `settings.json` and the keymap asset
        // (`web/public/keymaps/default.json`): `{keys, contexts, problems}`.
        "keymap" => {
            let platform = a.req::<String>(0)?;
            let platform = crate::keymap::Platform::parse(&platform).ok_or(format!("{platform} is not a front end"))?;
            json!(crate::keymap::resolve(
                &a.opt::<serde_json::Value>(2)?.unwrap_or_default(),
                &a.opt::<serde_json::Value>(1)?.unwrap_or_default(),
                platform
            ))
        }
        // A key a front end was given, with the modifiers held, as `settings.json` writes it; `null` for one it has no
        // name for.
        "key_chord" => json!(crate::keymap::from_event(
            &a.req::<String>(0)?,
            &a.opt::<Vec<String>>(1)?
                .unwrap_or_default()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
        )),
        "key_label" => json!(crate::keymap::display(&a.req::<String>(0)?)),
        // A key as typed (`Ctrl-K`), as `settings.json` writes it: `{key}`, or `{problem}` for one that is no key.
        "key_parse" => match crate::keymap::parse(&a.req::<String>(0)?) {
            Ok(key) => json!({ "key": key }),
            Err(problem) => json!({ "problem": problem }),
        },
        // A key pressed in a context, after the keys pending (spec 0020): `{pending, call?}`, from that context's keys
        // (`contexts[<context>]` of what the `keymap` helper gave).
        "key_step" => json!(crate::keymap::step(
            &a.req::<std::collections::BTreeMap<String, String>>(0)?,
            &a.opt::<crate::keymap::Pending>(1)?.unwrap_or_default(),
            &a.req::<String>(2)?
        )),
        // A command line's command (`:tabn Tasks`): `{action, args?, count?}`, or `null` for a line that goes to `task`.
        // With the groups of the context it is typed in (a keymap's `groups[<context>]`), a command that acts in several
        // places runs the one of that context (`:next` on the calendar).
        "key_command_line" => {
            let groups = a.opt::<Vec<String>>(1)?.unwrap_or_default();
            let groups: Vec<&str> = groups.iter().map(String::as_str).collect();
            json!(crate::keymap::command_line_in(&a.req::<String>(0)?, &groups))
        }
        // A command typed for a key (spec 0025), against the keymap asset: `{call, about, places}` (what it runs, what
        // that does, each `{group, action}` it can be bound in), or `{problem}`, why it is no command.
        "key_command_check" => json!(crate::keymap::check_command(
            &a.opt::<serde_json::Value>(1)?.unwrap_or_default(),
            &a.req::<String>(0)?
        )),
        // The command an action runs, as a key bound to it is saved (`done` for `tasks.done`); `null` for none.
        "key_preset" => json!(crate::keymap::preset_of(&a.req::<String>(0)?)),
        // What an expression bound to a key runs (`filter +home`), the same way: `null` for none.
        "key_call" => json!(crate::keymap::call_of(&a.req::<String>(0)?)),
        // What a Keybindings page shows, from the whole of `settings.json` and the keymap asset: `{sections, problems, bad}`.
        "keymap_bindings" => json!(crate::keymap::bindings(
            &a.opt::<serde_json::Value>(1)?.unwrap_or_default(),
            &a.opt::<serde_json::Value>(0)?.unwrap_or_default(),
        )),
        // `settings.json` with the keys of what runs a command (or an action) in a section set (a list, `[]` for none),
        // or taken out (`null`), from the keymap asset (the action's default keys); bound in the group given, else
        // that of what it runs. The command is saved as given.
        "keymap_set" => {
            let section = a.req::<String>(1)?;
            if !crate::keymap::SECTIONS.contains(&section.as_str()) {
                return Err(format!("{section} is not a section of the keys"));
            }
            let keys = a.opt::<Vec<String>>(3)?;
            let group = a.opt::<String>(5)?;
            crate::keymap::with_binding(
                &a.opt::<serde_json::Value>(0)?.unwrap_or_default(),
                &a.opt::<serde_json::Value>(4)?.unwrap_or_default(),
                &section,
                &a.req::<String>(2)?,
                group.as_deref(),
                keys.as_deref(),
            )
        }
        // `settings.json` without one key of a group of a section (a binding that runs no command, taken out).
        "keymap_unset" => {
            let section = a.req::<String>(1)?;
            if !crate::keymap::SECTIONS.contains(&section.as_str()) {
                return Err(format!("{section} is not a section of the keys"));
            }
            crate::keymap::without_key(
                &a.opt::<serde_json::Value>(0)?.unwrap_or_default(),
                &a.opt::<serde_json::Value>(4)?.unwrap_or_default(),
                &section,
                &a.req::<String>(2)?,
                &a.req::<String>(3)?,
            )
        }
        // `settings.json` brought to the latest version (`settings_version`), from the keymap asset; `null` when it is
        // already there, so a front end saves the file only when it changed.
        "settings_migrate" => json!(crate::settings_version::migrate(
            &a.opt::<serde_json::Value>(0)?.unwrap_or_default(),
            &a.opt::<serde_json::Value>(1)?.unwrap_or_default()
        )),
        _ => return Err(format!("{name} is not a helper")),
    })
}

/// A helper by name, with its arguments as a JSON array, for the front ends that call them all one way (JNI and
/// WebAssembly each have one entry for this instead of one for every helper). The answer is the helper's value as JSON; a
/// name that is not a helper, or arguments that are not its, answer `{"error": "..."}`.
pub fn call(name: &str, args: &str) -> String {
    let result = match serde_json::from_str::<Vec<serde_json::Value>>(args) {
        Ok(a) => dispatch(name, &Args(a)),
        Err(e) => Err(format!("the arguments are not a JSON array ({e})")),
    };
    match result {
        Ok(v) => v.to_string(),
        Err(message) => serde_json::json!({ "error": format!("{name}: {message}") }).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_log_pairs_the_journal_notes_and_adds_them_up() {
        let task = r#"{ "start": 900, "annotations": [
            { "entry": 100, "text": "Started task" }, { "entry": 160, "text": "mine" },
            { "entry": 400, "text": "Stopped task" }, { "entry": 500, "text": "Stopped task" },
            { "entry": 800, "text": "Started task" } ] }"#;
        let markers = r#"{ "start": "Started task", "stop": "Stopped task" }"#;
        let log: serde_json::Value =
            serde_json::from_str(&call("time_log", &format!("[{task}, {markers}, 1000]"))).unwrap();
        // 100 to 400, with the note written during it; the second stop closes nothing; the running one from its start note at 800.
        assert_eq!(
            log,
            serde_json::json!({ "sessions": [
                { "start": 100, "end": 400, "seconds": 300, "description": "mine" },
                { "start": 800, "end": null, "seconds": 200, "description": "" } ], "total": 500 })
        );
        // journal.time off: no log.
        let off: serde_json::Value = serde_json::from_str(&call("time_log", &format!("[{task}, null, 1000]"))).unwrap();
        assert_eq!(off, serde_json::json!({ "sessions": [], "total": 0 }));
    }

    // 2026-10-07 12:30:00 UTC, a Wednesday (reference values from strftime).
    const WED: i64 = 1_791_376_200;
    const JAN1_2026: i64 = 1_767_225_600; // Thursday
    const JAN1_2027: i64 = 1_798_761_600; // Friday, ISO week 53 of 2026

    fn fmt(pattern: &str, ts: i64) -> String {
        format_date(pattern, ts, 0, true)
    }

    #[test]
    fn words_are_split_as_the_engine_reads_them() {
        assert_eq!(
            words_json(r#"project:"Home Stuff" 'a b' c"#),
            r#"["project:Home Stuff","a b","c"]"#
        );
        assert_eq!(words_json("   "), "[]");
        assert_eq!(words_json("a\\ b c"), r#"["a b","c"]"#);
    }

    #[test]
    fn dates_follow_the_pattern_and_the_zone() {
        assert_eq!(fmt("Y-M-D H:N:S", WED), "2026-10-07 12:30:00");
        assert_eq!(fmt("d/m/y", WED), "7/10/26");
        assert_eq!(fmt("a A b B w", WED), "Wed Wednesday Oct October 3");
        // 23:30 UTC on the 7th is already the 8th at UTC+2.
        assert_eq!(
            format_date("Y-M-D H:N", WED + 11 * 3600, 2 * 3600, true),
            "2026-10-08 01:30"
        );
        // No pattern is Taskwarrior's own.
        assert_eq!(fmt("", WED), "2026-10-07");
    }

    // The cases of the page's own formatter (web/src/lib/dateformat.test.ts), which this replaced: the same answers.
    #[test]
    fn tokens_are_padded_or_not() {
        assert_eq!(fmt("Y-M-D", WED), "2026-10-07");
        assert_eq!(fmt("h:n:s", WED), "12:30:0");
        assert_eq!(fmt("Y-M-D H:N:S", WED), "2026-10-07 12:30:00");
    }

    #[test]
    fn everything_that_is_not_a_token_is_copied_and_tokens_are_case_sensitive() {
        assert_eq!(fmt("[Y] @ H.N", WED), "[2026] @ 12.30");
        assert_eq!(fmt("Z-q", WED), "Z-q");
    }

    #[test]
    fn days_and_weeks_count_like_strftime() {
        assert_eq!(fmt("j J", WED), "280 280");
        assert_eq!(fmt("j J", JAN1_2026), "1 001");
        assert_eq!(format_date("V v", WED, 0, true), "41 41"); // %V
        assert_eq!(format_date("V", WED, 0, false), "40"); // %U
        assert_eq!(format_date("V", JAN1_2026, 0, false), "00"); // before the first Sunday
        assert_eq!(format_date("V", JAN1_2026, 0, true), "01");
        assert_eq!(format_date("V", JAN1_2027, 0, true), "53"); // ISO week of the old year
    }

    // The cases of the page's own describer (web/src/lib/recurrence.test.ts), which this replaced.
    #[test]
    fn the_common_periods_are_named() {
        assert_eq!(describe_recur("daily"), "every day");
        assert_eq!(describe_recur("weekdays"), "every weekday");
        assert_eq!(describe_recur("biweekly"), "every 2 weeks");
        assert_eq!(describe_recur("quarterly"), "every 3 months");
        assert_eq!(describe_recur("Annual"), "every year");
    }

    #[test]
    fn counts_and_units_are_read() {
        assert_eq!(describe_recur("3d"), "every 3 days");
        assert_eq!(describe_recur("1w"), "every week");
        assert_eq!(describe_recur("2 weeks"), "every 2 weeks");
        assert_eq!(describe_recur("6mo"), "every 6 months");
        assert_eq!(describe_recur("2q"), "every 2 quarters");
    }

    #[test]
    fn iso_durations_are_read() {
        assert_eq!(describe_recur("P1M"), "every 1 month");
        assert_eq!(describe_recur("P2W"), "every 2 weeks");
        assert_eq!(describe_recur("P1Y2M"), "every 1 year 2 months");
        assert_eq!(describe_recur("p3d"), "every 3 days");
    }

    #[test]
    fn unknown_text_is_left_alone_and_empty_is_handled() {
        assert_eq!(describe_recur("fortnightish"), "fortnightish");
        assert_eq!(describe_recur("P"), "P");
        assert_eq!(describe_recur("P1D2M"), "P1D2M"); // out of order: not a period
        assert_eq!(describe_recur("3xyz"), "3xyz");
        assert_eq!(describe_recur(""), "");
        assert_eq!(describe_recur("  weekly "), "every week");
    }

    #[test]
    fn a_helper_is_called_by_name_with_its_arguments_as_json() {
        assert_eq!(call("describe_recur", r#"["3d"]"#), r#""every 3 days""#);
        assert_eq!(
            call("iter_rule_build", r#"[{"freq":"weekly","interval":2,"days":["FR"]}]"#),
            r#""FREQ=WEEKLY;INTERVAL=2;BYDAY=FR""#
        );
        assert!(call("iter_rule_parse", r#"["FREQ=MONTHLY;BYDAY=3FR"]"#).contains(r#""nth":3"#));
        assert_eq!(call("iter_rule_parse", r#"["monthly"]"#), "null");
        // What a front end leaves out is the default: every 1, no days, never ending.
        assert_eq!(call("iter_rule_build", r#"[{"freq":"yearly"}]"#), r#""FREQ=YEARLY""#);
        assert_eq!(call("describe_iter", r#"["FREQ=YEARLY"]"#), r#""Every year""#);
        assert!(call("describe_recur", "[]").contains("argument 1 is missing"));
        assert!(call("describe_recur", "[3]").contains("is not what it takes"));
        assert!(call("describe_recur", "not json").contains("not a JSON array"));
        assert!(call("nothing_like_it", "[]").contains("is not a helper"));
        // Keys travel as JSON objects and answers come back the same way.
        assert_eq!(
            call(
                "click_sort",
                r#"[[{"column":"due","desc":false,"brk":false}],"project",false]"#
            ),
            r#"{"keys":[{"brk":false,"column":"project","desc":false},{"brk":false,"column":"due","desc":false}],"reset":false}"#
        );
        assert_eq!(call("parse_sort", "[null]"), "[]");
    }

    #[test]
    fn a_word_is_quoted_only_when_it_has_to_be() {
        assert_eq!(shell_quote("project:Home"), "project:Home");
        assert_eq!(shell_quote("two words"), "'two words'");
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("+tag"), "+tag");
        assert_eq!(call("split_words", r#"["a 'b c' d"]"#), r#"["a","b c","d"]"#);
        assert_eq!(
            call("key_command_line", r#"[":tabn Tasks"]"#),
            r#"{"action":"page.go","args":["Tasks"]}"#
        );
        assert_eq!(call("key_command_line", r#"[": tabn"]"#), "null");
        assert_eq!(
            call("key_step", r#"[{"j":"move.down"},{"count":3},"j"]"#),
            r#"{"call":{"action":"move.down","count":3},"pending":{}}"#
        );
    }

    #[test]
    fn remind_offsets_read_minutes_and_durations() {
        assert_eq!(remind_offsets("10"), Some(vec![600]));
        assert_eq!(
            remind_offsets("10, 1h,10min"),
            Some(vec![3600, 600]),
            "latest first, once each"
        );
        assert_eq!(remind_offsets("PT10M,1d"), Some(vec![86_400, 600]));
        assert_eq!(
            remind_offsets("10m"),
            Some(vec![10 * 30 * 86_400]),
            "m is months, as task calc says"
        );
        assert_eq!(remind_offsets("1.5"), Some(vec![90]));
        assert_eq!(
            remind_offsets("soon,15"),
            Some(vec![900]),
            "an item that doesn't read is skipped"
        );
        for setting in ["", "  ", "default", "Default", "soon", ",,"] {
            assert_eq!(remind_offsets(setting), None, "{setting:?} uses the setting");
        }
        for off in ["none", "NONE", "0", "0,0min"] {
            assert_eq!(remind_offsets(off), Some(vec![]), "{off:?} turns them off");
        }
        assert_eq!(call("remind_offsets", r#"["5,default"]"#), "[300]");
        assert_eq!(call("remind_offsets", r#"["default"]"#), "null");
    }

    #[test]
    fn durations_are_one_unit() {
        assert_eq!(vague(0), "");
        assert_eq!(vague(-3 * 86_400), "-3d");
        assert_eq!(vague(14 * 86_400), "2w");
        assert_eq!(vague(90 * 86_400), "3mo");
    }

    #[test]
    fn the_board_helpers_answer_by_name() {
        let ctx = r#"{"tz":0,"week_starts_monday":true,"now":1791376200}"#;
        let tasks = r#"[{"project":"A"},{"project":"A"},{"project":"B"}]"#;
        let args = format!(
            r#"[{},{{"by":{{"field":"project"}}}},{ctx}]"#,
            serde_json::to_string(tasks).unwrap()
        );
        let out: serde_json::Value = serde_json::from_str(&call("board_aggregate", &args)).unwrap();
        assert_eq!(out["total"], 3.0);
        assert_eq!(out["groups"][0]["label"], "A");
        // A problem comes back as the helper's error, not a panic.
        let bad = format!(
            r#"[{},{{"measure":{{"fn":"sum"}}}},{ctx}]"#,
            serde_json::to_string(tasks).unwrap()
        );
        assert!(call("board_aggregate", &bad).contains("need a field"));

        let ranges = r#"[{"name":"week","type":"daterange","start":"sow","end":"eow"}]"#;
        let ranges_w = ranges;
        let got = call(
            "board_substitute",
            &format!(r#"["due.after:$week.start",{ranges},{ctx}]"#),
        );
        assert_eq!(got, r#"{"filter":"due.after:20261005T000000Z"}"#);
        let got = call(
            "board_substitute",
            &format!(r#"["due.after:$nope.start",{ranges},{ctx}]"#),
        );
        assert!(got.contains(r#""message""#) && got.contains("nope"), "{got}");
        let got: serde_json::Value =
            serde_json::from_str(&call("board_controls", &format!("[{ranges},{ctx}]"))).unwrap();
        assert_eq!(
            (got[0]["start"].as_i64(), got[0]["end"].as_i64()),
            (Some(1_791_158_400), Some(1_791_763_199))
        );

        let got = call("board_limit", &format!(r#"["$week.day_count",{ranges_w},{ctx}]"#));
        assert_eq!(got, r#"{"limit":7}"#);
        let got = call("board_limit", &format!(r#"["",{ranges_w},{ctx}]"#));
        assert_eq!(got, r#"{"limit":null}"#);
        let got = call("board_limit", &format!(r#"["many",{ranges_w},{ctx}]"#));
        assert!(got.contains(r#""message""#), "{got}");

        // A chart over one of the board's ranges has the range's periods for an axis.
        let series = r#"[{"label":"Done","tasks":"[]"}]"#;
        let by = r#"{"time":{"field":"end","step":"day","range":"week"}}"#;
        let got: serde_json::Value =
            serde_json::from_str(&call("board_chart", &format!("[{series},{by},{ctx},{ranges}]"))).unwrap();
        assert_eq!(got["labels"].as_array().map(Vec::len), Some(7));
        let got = call("board_chart", &format!("[{series},{by},{ctx}]"));
        assert!(got.contains("no date range called 'week'"), "{got}");
        // Stacked by a field: a series for each value.
        let one = r#"[{"label":"Done","tasks":"[{\"project\":\"a\"},{\"project\":\"b\"}]"}]"#;
        let got: serde_json::Value = serde_json::from_str(&call(
            "board_chart",
            &format!(r#"[{one},{{"field":"project"}},{ctx},null,{{"field":"project"}}]"#),
        ))
        .unwrap();
        assert_eq!(got["datasets"].as_array().map(Vec::len), Some(2));

        // A heatmap is grids of rows by columns.
        let by = r#"{"time":{"field":"end","step":"day","range":"week"}}"#;
        let rows = r#"{"time":{"field":"end","part":"weekday"}}"#;
        let got: serde_json::Value = serde_json::from_str(&call(
            "board_heatmap",
            &format!("[{series},{by},{rows},false,{ctx},{ranges}]"),
        ))
        .unwrap();
        assert_eq!(got[0]["datasets"].as_array().map(Vec::len), Some(7));
        assert_eq!(got[0]["labels"].as_array().map(Vec::len), Some(7));

        let cells = r#"[{"id":"a","x":0,"y":0,"w":6,"h":2},{"id":"b","x":6,"y":0,"w":6,"h":2}]"#;
        let placed: serde_json::Value = serde_json::from_str(&call(
            "board_place",
            &format!(r#"[{cells},"b",{{"x":0,"y":0,"w":6,"h":2}}]"#),
        ))
        .unwrap();
        assert_eq!(placed[0]["y"], 2);
        assert_eq!(call("board_stack", &format!("[{cells}]")), r#"["a","b"]"#);
        let flowed: serde_json::Value = serde_json::from_str(&call("board_flow", &format!("[{cells},4]"))).unwrap();
        assert_eq!((flowed[1]["x"].as_u64(), flowed[1]["w"].as_u64()), (Some(2), Some(2)));
        let wider: serde_json::Value =
            serde_json::from_str(&call("board_resize_flow", &format!(r#"[{cells},"a",4,-1,0]"#))).unwrap();
        assert_eq!(wider[0]["w"], 3);
        let moved: serde_json::Value =
            serde_json::from_str(&call("board_reorder", &format!(r#"[{cells},"b",-1]"#))).unwrap();
        assert_eq!((moved[0]["x"].as_u64(), moved[0]["y"].as_u64()), (Some(6), Some(0)));
        assert_eq!(
            call("board_normalize", "[[1]]"),
            r#"{"boards":[],"errors":["board 1: not an object"]}"#
        );
    }

    #[test]
    fn a_word_is_a_command_when_task_would_run_it_as_one() {
        let named = |w: &str| call("command_named", &format!("[{}]", serde_json::json!(w)));
        assert_eq!(named("review"), r#""review""#);
        assert_eq!(named("rev"), r#""review""#, "tasksh's review from three letters");
        assert_eq!(named("sync"), r#""synchronize""#, "an abbreviation");
        assert_eq!(named("modify"), r#""modify""#);
        assert_eq!(named("_get"), r#""_get""#);
        assert_eq!(named("next"), r#""next""#, "a report");
        for free in ["inreview", "inprogress", "pending", "fail", "re", "project"] {
            assert_eq!(named(free), "null", "{free}");
        }
        // The taskrc's own reports, when its settings are given.
        let cfg = serde_json::json!({ "reports": { "standup": { "name": "standup", "columns": ["id"] } } });
        assert_eq!(call("command_named", &format!(r#"["standup", {cfg}]"#)), r#""standup""#);
    }
}
