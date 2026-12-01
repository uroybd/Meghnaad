#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failure is the point"
)]
//! Spec 0042: the terminal app's row colours, which the engine works out (`tc_core::color`, from the taskrc and
//! `task export`), against the real `task` 3.6.0's own for the same tasks and taskrc, on a data folder and taskrc of
//! the test's own (never `~/.task`).
//! Where `task` 3.6.0 is not installed the test returns without checking anything.

use meghnaad_tui::model;
use meghnaad_tui::task::{Task, VERSION};
use ratatui::style::Style;
use std::collections::BTreeMap;

/// The colour rules under test, each set beside Taskwarrior's defaults (which stay in force).
const RCS: [&str; 3] = [RC, OTHER, THEME];

/// Rules of every kind, merged as Taskwarrior merges them by default.
const RC: &str = "\
color.tag.home=bold red
color.project.Work=blue
color.project.Home.Garden=on green
color.keyword.urgent=underline yellow
color.uda.priority.H=bold magenta
color.uda.progressState.review=cyan
color.uda.progressState=on blue
color.uda.estimate=green
color.tag.none=on rgb001
color.project.none=
color.alternate=
uda.progressState.type=string
uda.progressState.values=in_progress,review
uda.estimate.type=numeric
";

/// Merging off, a precedence of our own, case-insensitive keywords, a project named by its start, `none` rules, and
/// colours of every form (256, grey, rgb, bright, inverse).
const OTHER: &str = "\
rule.color.merge=no
rule.precedence.color=uda.,tag.,project.,keyword.,deleted,completed,active,overdue,due.today,due,blocked,blocking,scheduled,recurring
search.case.sensitive=no
color.keyword.URGENT=inverse color214
color.project.Hom=gray12 on rgb520
color.tag.home=bright red on black
color.uda.priority.none=color33
color.uda.progressState.none=underline
color.uda.progressState.review=bold rgb035
color.completed=green
color.deleted=red
color.until=on color52
uda.progressState.type=string
uda.progressState.values=in_progress,review
uda.estimate.type=numeric
";

/// One of the themes `task` ships, read in with `include`, as many people use them.
const THEME: &str = "\
include dark-256.theme
color.uda.priority.H=bold red
uda.progressState.type=string
uda.progressState.values=in_progress,review
uda.estimate.type=numeric
";

/// Each task's colour as `task` itself colours it: the report run with its columns swapped for `uuid` and colour
/// forced on, so each line is a uuid in that row's colour (what the terminal app asked `task` for before spec 0042).
fn tasks_own(task: &Task, name: &str) -> BTreeMap<String, Style> {
    let args = [
        "rc._forcecolor=on".to_owned(),
        "rc.color=on".to_owned(),
        "rc.detection=off".to_owned(),
        "rc.verbose=nothing".to_owned(),
        "rc.defaultwidth=200".to_owned(),
        "rc.defaultheight=100000".to_owned(),
        "rc.color.alternate=".to_owned(),
        format!("rc.report.{name}.columns=uuid"),
        format!("rc.report.{name}.labels=UUID"),
        name.to_owned(),
    ];
    let out = task.capture(&args).unwrap();
    meghnaad_tui::ansi::lines_as_task(&out.stdout)
        .into_iter()
        .filter_map(|line| {
            let span = line.spans.iter().find(|s| s.content.trim().len() == 36)?;
            Some((span.content.trim().to_owned(), span.style))
        })
        .collect()
}

#[test]
fn a_rows_colour_is_tasks_own() {
    let task = Task::from_env();
    if task.version().ok().as_deref() != Some(VERSION) {
        return;
    }
    let mut problems = Vec::new();
    for (i, rc) in RCS.iter().enumerate() {
        problems.extend(compare(&task, i, rc));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Each row whose colour differs, for the taskrc `rc`.
fn compare(task: &Task, n: usize, rc: &str) -> Vec<String> {
    let dir = std::env::temp_dir().join(format!("meghnaad-colour-{}-{n}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok(); // nothing there is the usual case
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(
        dir.join("rc"),
        format!(
            "data.location={}\nnews.version=3.6.0\nconfirmation=off\n{rc}",
            dir.join("data").display()
        ),
    )
    .unwrap();
    // Every `task` this test starts reads this taskrc and data folder, not the person's own.
    std::env::set_var("TASKRC", dir.join("rc"));
    std::env::set_var("TASKDATA", dir.join("data"));
    assert_eq!(
        task.get("data.location").unwrap(),
        dir.join("data").display().to_string()
    );

    let adds: &[&[&str]] = &[
        &["plain"],
        &["due tomorrow", "due:tomorrow"],
        &["due today", "due:today"],
        &["overdue", "due:yesterday"],
        &["due far", "due:today+30d"],
        &["started"],
        &["home chore", "+home"],
        &["next one", "+next"],
        &["work", "project:Work"],
        &["work sub", "project:Work.Ops"],
        &["garden", "project:Home.Garden"],
        &["urgent stuff"],
        &["URGENT shout"],
        &["Home kitchen", "project:Home.Kitchen"],
        &["Homework", "project:Homework"],
        &["high", "priority:H"],
        &["low", "priority:L"],
        &["blocker"],
        &["blocked one"],
        &["weekly", "recur:weekly", "due:today+2d"],
        &["scheduled", "scheduled:yesterday"],
        &["scheduled later", "scheduled:today+5d"],
        &["until", "until:today+10d"],
        &["review state", "progressState:review"],
        &["in progress", "progressState:in_progress"],
        &["estimated", "estimate:3"],
        &["no colour", "+nocolor", "priority:H"],
        &["several", "+home", "project:Work", "priority:H", "due:tomorrow"],
        &["done one"],
        &["deleted one"],
        &["waiting", "wait:today+3d"],
    ];
    for words in adds {
        let mut args = vec!["add"];
        args.extend_from_slice(words);
        task.read(&args).unwrap();
    }
    let uuid_of = |desc: &str| {
        task.read(&[&format!("description:{desc}"), "_uuids"])
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .to_owned()
    };
    let blocker = uuid_of("blocker");
    task.read(&["description:blocked one", "modify", &format!("depends:{blocker}")])
        .unwrap();
    task.read(&["description:started", "start"]).unwrap();
    task.read(&["description:done one", "done"]).unwrap();
    task.read(&["description:deleted one", "delete"]).unwrap();

    // The terminal app's own report, coloured by the engine from the taskrc and `export`.
    let cfg = model::load_config(task).unwrap();
    assert!(
        cfg.color(),
        "taskrc {n}: the taskrc's own `color`, not `task`'s off for a pipe"
    );
    let ours = model::report(
        task,
        &cfg,
        "all",
        &[],
        chrono::Utc::now().timestamp(),
        model::Look::default(),
    )
    .unwrap();
    let theirs = tasks_own(task, "all");
    // Something to compare: `task` printed the rows, many of them coloured.
    let coloured = theirs.values().filter(|s| **s != Style::default()).count();
    assert!(
        theirs.len() > 25 && coloured > 10,
        "taskrc {n}: {} rows, {coloured} coloured",
        theirs.len()
    );
    assert_eq!(ours.uuids.len(), theirs.len(), "taskrc {n}: the same rows");
    let mut differ = BTreeMap::new();
    for (i, id) in ours.uuids.iter().enumerate() {
        let want = theirs.get(id).copied().unwrap_or_default();
        let got = ours.styles[i];
        if got != want {
            let desc = ours.cells[i]
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            differ.insert(desc, format!("engine {got:?}\n      task   {want:?}"));
        }
    }
    std::fs::remove_dir_all(&dir).ok(); // a leftover scratch folder is harmless
    differ
        .iter()
        .map(|(d, w)| format!("taskrc {n}, {d} (of {} rows):\n      {w}", theirs.len()))
        .collect()
}
