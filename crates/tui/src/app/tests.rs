use super::*;

fn key(c: KeyCode) -> KeyEvent {
    KeyEvent::new(c, KeyModifiers::NONE)
}

fn typing(app: &mut App, text: &str) {
    for c in text.chars() {
        app.key(key(KeyCode::Char(c)));
    }
}

fn app() -> App {
    let mut a = App::new(Task::new("/nonexistent/task"));
    a.commands = ["delete", "done", "edit", "next", "synchronize", "undo", "modify"]
        .map(str::to_owned)
        .to_vec();
    a
}

/// The app over a stand-in for `task`: a script that asks as `delete` does (twice for a bulk `modify`), says what it
/// was answered, and fails at anything else (the reads after a change).
#[cfg(unix)]
fn asking_app(name: &str) -> (App, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::temp_dir().join(format!("meghnaad-tui-asks-{}-{name}", std::process::id()));
    let script = r#"#!/bin/sh
case "$*" in
  *delete*) printf "Delete task 1 'x'? (yes/no) "; read a; echo "said $a" | tee -a "$0.heard" ;;
  *modify*) for n in 1 2; do printf "Modify task $n? (yes/no/all/quit) "; read a; echo "said $a"; done ;;
  *) exit 1 ;;
esac
"#;
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut a = app();
    a.task = Task::new(&path);
    (a, path)
}

#[cfg(unix)]
#[test]
fn a_question_task_asks_is_answered_in_a_box() {
    let (mut app, _) = asking_app("delete");
    app.report.uuids = vec!["1499a653-f3c1-4764-b952-39d3a165870f".into()];
    app.key(key(KeyCode::Char('/')));
    typing(&mut app, "1 delete");
    assert_eq!(
        app.key(key(KeyCode::Enter)),
        Action::None,
        "no longer handed to the terminal"
    );
    let Mode::Question(asking) = &app.mode else {
        panic!("expected the question");
    };
    assert_eq!(asking.question.text, "Delete task 1 'x'?");
    assert_eq!(asking.question.choices, ["yes", "no"]);
    app.key(key(KeyCode::Char('x')));
    assert!(
        matches!(app.mode, Mode::Question(_)),
        "a key that answers nothing keeps asking"
    );
    app.key(key(KeyCode::Char('y')));
    assert!(matches!(app.mode, Mode::Normal));
    let log: Vec<String> = app.log.iter().map(ToString::to_string).collect();
    assert!(log.contains(&"Delete task 1 'x'? (yes/no) yes".to_owned()), "{log:?}");
    assert!(log.contains(&"said yes".to_owned()), "{log:?}");
}

#[cfg(unix)]
#[test]
fn a_bulk_change_asks_for_each_task_and_esc_quits() {
    let (mut app, _) = asking_app("bulk");
    app.key(key(KeyCode::Char('/')));
    typing(&mut app, "1-2 modify +x");
    app.key(key(KeyCode::Enter));
    app.key(key(KeyCode::Char('a')));
    let Mode::Question(asking) = &app.mode else {
        panic!("expected the second question");
    };
    assert_eq!(asking.question.text, "said all\nModify task 2?");
    app.key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Normal));
    assert!(app.log.iter().any(|l| l.to_string() == "said quit"));
}

#[cfg(unix)]
#[test]
fn the_delete_key_asks_in_a_box() {
    let (mut app, script) = asking_app("key");
    app.report.uuids = vec!["1499a653-f3c1-4764-b952-39d3a165870f".into()];
    app.key(key(KeyCode::Char('D')));
    assert!(matches!(app.mode, Mode::Question(_)), "{:?}", app.mode);
    app.key(key(KeyCode::Char('n')));
    assert!(matches!(app.mode, Mode::Normal));
    let heard = format!("{}.heard", script.display());
    assert_eq!(std::fs::read_to_string(&heard).unwrap(), "said no\n");
    std::fs::remove_file(heard).ok();
}

#[test]
fn sort_words_change_the_sort_in_place_and_replace_sets_it_whole() {
    let mut app = app();
    app.report_name = "next".into();
    app.cfg.reports.insert(
        "next".into(),
        serde_json::from_value(serde_json::json!({
            "name": "next", "columns": ["id", "due.relative", "description"], "sort": "urgency-,project+"
        }))
        .unwrap(),
    );
    app.open(Page::Tasks);
    app.console(":sort due+ project--");
    assert_eq!(app.sort_in_force().as_deref(), Some("urgency-,due+"));
    app.console(":sort urgency=");
    assert_eq!(app.sort_in_force().as_deref(), Some("urgency+,due+"));
    app.console(":sort replace entry-");
    assert_eq!(app.filter, "rc.report.next.sort:entry-");
}

#[test]
fn the_sort_box_adds_reverses_and_reorders_keys_and_writes_the_override() {
    let mut app = app();
    app.report_name = "next".into();
    app.cfg.reports.insert(
        "next".into(),
        serde_json::from_value(serde_json::json!({
            "name": "next", "columns": ["id", "due.relative", "description"], "sort": "urgency-"
        }))
        .unwrap(),
    );
    app.open(Page::Tasks);
    app.key(key(KeyCode::Char('s')));
    let Mode::Sort(edit) = &app.mode else {
        panic!("s opens the sort box");
    };
    assert_eq!(sortspec::serialize(&edit.keys), "urgency-");
    // The report's columns come first when adding.
    app.key(key(KeyCode::Char('a')));
    let Mode::Sort(SortEdit {
        adding: Some((columns, _)),
        ..
    }) = &app.mode
    else {
        panic!("a lists the columns");
    };
    assert_eq!(&columns[..3], ["id", "due", "description"]);
    assert!(!columns.contains(&"urgency".to_owned()), "a key the sort has already");
    app.key(key(KeyCode::Char('j')));
    app.key(key(KeyCode::Enter));
    app.key(key(KeyCode::Char(' ')));
    app.key(KeyEvent::new(KeyCode::Char('K'), KeyModifiers::SHIFT));
    let Mode::Sort(edit) = &app.mode else {
        panic!("still sorting");
    };
    assert_eq!(
        (sortspec::serialize(&edit.keys).as_str(), edit.sel),
        ("due-,urgency-", 0)
    );
    app.key(key(KeyCode::Enter));
    assert!(matches!(app.mode, Mode::Normal));
    assert_eq!(app.filter, "rc.report.next.sort:due-,urgency-");
    assert_eq!(app.sort_in_force().as_deref(), Some("due-,urgency-"));

    // Back to the report's own: no override is left.
    app.key(key(KeyCode::Char('s')));
    app.key(KeyEvent::new(KeyCode::Char('R'), KeyModifiers::SHIFT));
    app.key(key(KeyCode::Enter));
    assert_eq!(app.filter, "");

    // Esc leaves it as it was; another report drops this one's override.
    app.filter = "+home rc.report.next.sort:due+".into();
    app.key(key(KeyCode::Char('s')));
    app.key(key(KeyCode::Char('d')));
    app.key(key(KeyCode::Esc));
    assert_eq!(app.filter, "+home rc.report.next.sort:due+");
    app.switch_report("list".into());
    assert_eq!(app.filter, "+home");
}

#[test]
fn e_on_the_settings_page_opens_settings_json_in_the_editor() {
    let mut app = app();
    app.open(Page::Settings);
    assert_eq!(app.key(key(KeyCode::Char('E'))), Action::EditSettings);
    app.settings_page = SettingsPage::Commands;
    assert_eq!(app.key(key(KeyCode::Char('E'))), Action::EditSettings);
}

#[test]
fn a_line_with_a_command_that_needs_the_terminal_runs_there() {
    let mut app = app();
    app.settings = AppSettings::parse(r#"{ "taskCommands": [ { "name": "fix", "command": "edit" } ] }"#).unwrap();
    app.key(key(KeyCode::Char('/')));
    typing(&mut app, "3 fix ; next");
    let Action::Run(steps) = app.key(key(KeyCode::Enter)) else {
        panic!("expected a run");
    };
    let lines: Vec<&str> = steps.iter().map(|s| s.line.as_str()).collect();
    assert_eq!(lines, ["3 edit", "next"]);
    for line in ["+x edit", "!next", "!1 delete"] {
        app.key(key(KeyCode::Char('/')));
        typing(&mut app, line);
        assert!(matches!(app.key(key(KeyCode::Enter)), Action::Run(_)), "{line}");
    }
}

#[test]
fn sync_runs_in_the_background_and_never_takes_the_terminal() {
    let mut app = app();
    app.key(key(KeyCode::Char('/')));
    typing(&mut app, "sync");
    assert_eq!(app.key(key(KeyCode::Enter)), Action::None);
    assert!(app.syncer.running());
    assert_eq!(app.key(key(KeyCode::Char('S'))), Action::None);
    assert!(app.syncer.wait(0).is_some());
}

#[test]
fn which_lines_change_tasks() {
    let app = app();
    for line in ["3 done", "1 mod +x", "undo", "1 delete"] {
        assert!(app.changes_tasks(line), "{line}");
    }
    for line in ["next", "3", "+x list", "sync"] {
        assert!(!app.changes_tasks(line), "{line}");
    }
    assert_eq!(app.sync_mode, SyncMode::Manual);
}

#[test]
fn the_one_line_add_opens_into_the_form_with_its_fields_filled() {
    let mut app = app();
    app.key(key(KeyCode::Char('a')));
    typing(&mut app, "Fix bike project:Home +errand");
    app.key(key(KeyCode::Down));
    let Mode::Form(f) = &app.mode else {
        panic!("expected the form");
    };
    assert_eq!(f.field("description").map(crate::form::Field::value), Some("Fix bike"));
    assert_eq!(f.field("project").map(crate::form::Field::value), Some("Home"));
    assert_eq!(f.field("tags").map(crate::form::Field::value), Some("errand"));
    // Down goes from field to field, Space ticks Start, Esc closes it.
    // (Counting the fields on the form: the repeat fields of a mode not chosen are not.)
    let start = f.fields.iter().position(|x| x.kind == Kind::Start).unwrap_or(0);
    for _ in 0..(0..start).filter(|&i| f.shown(i)).count() {
        app.key(key(KeyCode::Down));
    }
    app.key(key(KeyCode::Char(' ')));
    let Mode::Form(f) = &app.mode else {
        panic!("expected the form");
    };
    assert!(f.start_now());
    app.key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Normal));
}

/// The task form checks each field as typed, as Settings' forms do (task 18): a value `task` would refuse says so in
/// its own row, the chosen field says what it takes, and moving between fields never moves the rows (task 17).
#[test]
fn each_field_of_the_task_form_says_its_problem_in_its_row_and_the_rows_stay_put() {
    use ratatui::{backend::TestBackend, Terminal};
    let mut app = app();
    app.cfg = tc_core::taskrc::parse("uda.est.type=numeric\nuda.size.type=string\nuda.size.values=S,M,L\n").config;
    app.key(key(KeyCode::Char('a')));
    typing(&mut app, "Paint the hall");
    app.key(key(KeyCode::Down));
    if let Mode::Form(f) = &mut app.mode {
        for (k, v) in [("priority", "Q"), ("est", "3+2"), ("size", "XL")] {
            if let Some(x) = f.fields.iter_mut().find(|x| x.key == k) {
                x.input = Input::new(v);
            }
        }
    }
    let Mode::Form(f) = &app.mode else {
        panic!("expected the form");
    };
    let problems = app.task_form_problems(f);
    let of = |k: &str| {
        let i = f.fields.iter().position(|x| x.key == k).unwrap();
        problems[i].clone()
    };
    assert_eq!(
        of("priority").as_deref(),
        Some("The 'priority' attribute does not allow a value of 'Q'.")
    );
    assert_eq!(
        of("size").as_deref(),
        Some("The 'size' attribute does not allow a value of 'XL'.")
    );
    assert_eq!(of("est"), None, "task works 3+2 out to 5");
    assert_eq!(of("description"), None);
    let screen = |app: &App| {
        let mut t = Terminal::new(TestBackend::new(110, 40)).unwrap();
        t.draw(|fr| crate::ui::draw(fr, app)).unwrap();
        let b = t.backend().buffer().clone();
        (0..40)
            .map(|y| (0..110).map(|x| b[(x, y)].symbol().to_owned()).collect::<String>())
            .collect::<Vec<_>>()
    };
    let rows = screen(&app);
    let row = |rows: &[String], label: &str| rows.iter().position(|r| r.contains(label)).unwrap();
    let priority = row(&rows, "Priority ");
    assert!(
        rows[priority].contains("Q  The 'priority' attribute does not allow"),
        "{}",
        rows[priority]
    );
    assert!(
        rows[row(&rows, "Description ")].contains("what the task is"),
        "the chosen field says what it takes"
    );
    let at = |rows: &[String]| ["Description ", "Priority ", "Tags ", "Note "].map(|l| row(rows, l));
    let before = at(&rows);
    app.key(key(KeyCode::Down));
    app.key(key(KeyCode::Down));
    let after = screen(&app);
    assert_eq!(at(&after), before, "the rows stay where they were");
    assert!(!after[row(&after, "Description ")].contains("what the task is"));
}

#[test]
fn alt_enter_starts_a_new_line_in_a_free_text_uda_and_nowhere_else() {
    let mut app = app();
    app.cfg = tc_core::taskrc::parse("uda.notes.type=string\nuda.size.type=string\nuda.size.values=S,M\n").config;
    app.key(key(KeyCode::Char('a')));
    app.key(key(KeyCode::Down));
    let alt_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT);
    let goto = |app: &mut App, name: &str| {
        let Mode::Form(f) = &mut app.mode else {
            panic!("expected the form");
        };
        f.sel = f.fields.iter().position(|x| x.key == name).unwrap();
    };
    goto(&mut app, "notes");
    typing(&mut app, "one");
    app.key(alt_enter);
    typing(&mut app, "- [ ] two");
    goto(&mut app, "size");
    typing(&mut app, "S");
    app.key(alt_enter);
    let Mode::Form(f) = &app.mode else {
        panic!("expected the form, still open");
    };
    assert_eq!(f.field("notes").map(|x| x.input.line.as_str()), Some("one\n- [ ] two"));
    assert_eq!(f.field("size").map(crate::form::Field::value), Some("S"));
}

#[test]
fn arrows_move_inside_a_field_of_several_lines_and_ctrl_n_p_between_fields() {
    let mut app = app();
    app.cfg = tc_core::taskrc::parse("uda.notes.type=string\n").config;
    app.key(key(KeyCode::Char('a')));
    app.key(key(KeyCode::Down));
    let sel = |app: &App| match &app.mode {
        Mode::Form(f) => (f.fields.get(f.sel).map(|x| x.key.clone()).unwrap_or_default(), f.sel),
        _ => panic!("expected the form"),
    };
    let Mode::Form(f) = &mut app.mode else {
        panic!("expected the form");
    };
    let notes = f.fields.iter().position(|x| x.key == "notes").unwrap();
    f.sel = notes;
    typing(&mut app, "one");
    app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
    typing(&mut app, "two");
    // ↑ goes to the first line of the field, and only then to the field above.
    app.key(key(KeyCode::Up));
    assert_eq!(sel(&app), ("notes".to_owned(), notes));
    app.key(key(KeyCode::Up));
    assert_eq!(sel(&app).1, notes - 1);
    // Ctrl+N and Ctrl+P go between fields whatever the field holds.
    let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    app.key(ctrl('n'));
    assert_eq!(sel(&app).1, notes);
    app.key(ctrl('n'));
    assert_eq!(sel(&app).1, notes + 1);
    app.key(ctrl('p'));
    app.key(ctrl('p'));
    assert_eq!(sel(&app).1, notes - 1);
    let Mode::Form(f) = &app.mode else {
        panic!("expected the form");
    };
    assert_eq!(f.field("notes").map(|x| x.input.line.as_str()), Some("one\ntwo"));
}

#[test]
fn a_form_that_cannot_be_saved_stays_open_and_says_why() {
    let mut app = app();
    app.key(key(KeyCode::Char('a')));
    app.key(key(KeyCode::Down));
    assert_eq!(app.key(key(KeyCode::Enter)), Action::None);
    assert!(matches!(app.mode, Mode::Form(_)));
    assert_eq!(app.status, "A task needs a description.");
    typing(&mut app, "Fix bike");
    // `task` is not there: the add is refused and the form stays, to be put right.
    app.key(key(KeyCode::Enter));
    assert!(matches!(app.mode, Mode::Form(_)));
    assert!(app.status.contains("could not run"), "{}", app.status);
}

#[test]
fn a_line_that_asks_nothing_is_run_here_into_the_console() {
    let mut app = app();
    app.key(key(KeyCode::Char('/')));
    typing(&mut app, "1 done && next");
    assert_eq!(app.key(key(KeyCode::Enter)), Action::None);
    // `task` is not there: the first step says so and the `&&` stops the second.
    assert_eq!(
        app.log.iter().filter(|l| l.to_string().starts_with("$ task")).count(),
        1
    );
    assert!(app.status.starts_with("could not run"));
}

#[test]
fn a_broken_chain_is_said_and_not_run() {
    let mut app = app();
    app.key(key(KeyCode::Char('/')));
    typing(&mut app, "1 done &&");
    assert_eq!(app.key(key(KeyCode::Enter)), Action::None);
    assert_eq!(app.status, "Nothing after ‘&&’.");
}

#[test]
fn an_add_the_engine_would_refuse_stays_open_with_why() {
    let mut app = app();
    app.key(key(KeyCode::Char('a')));
    typing(&mut app, "x due:notadate");
    app.key(key(KeyCode::Enter));
    assert!(matches!(app.mode, Mode::Prompt(_)));
    assert!(!app.status.is_empty());
}

#[test]
fn keys_are_the_keymaps_and_the_hints_and_the_list_say_so() {
    let mut app = app();
    app.keymap = keys::resolve(&serde_json::json!({
        "version": 2,
        "keys": { "app": { "ctrl+k": "app.prompt", "/": null } },
        "tui": { "keys": { "page": { "F8": "page.console" } } }
    }));
    app.key(KeyEvent::new(KeyCode::F(8), KeyModifiers::NONE));
    assert_eq!(app.page, Page::Console);
    app.key(key(KeyCode::Char('/')));
    assert!(matches!(app.mode, Mode::Normal), "/ was given up for Ctrl+K");
    app.key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
    assert!(matches!(&app.mode, Mode::Prompt(p) if p.kind == PromptKind::Console));
    app.key(key(KeyCode::Esc));
    assert!(app.global_keys().contains("Ctrl+K command"), "{}", app.global_keys());
    assert!(app.help().contains("Ctrl+K"));
    assert!(app.help().contains("F8"));
    typing(&mut app, "g1");
    // The table's own keys are in its border, not on the bottom line, and adding a task is on the bottom line.
    assert!(
        app.view_keys("tasks").contains("f filter"),
        "{}",
        app.view_keys("tasks")
    );
    assert!(app.view_keys("tasks").contains("↵ info"), "{}", app.view_keys("tasks"));
    assert!(!app.view_keys("tasks").contains("add"), "{}", app.view_keys("tasks"));
    assert!(!app.global_keys().contains("f filter"), "{}", app.global_keys());
    assert!(app.global_keys().contains("a add"), "{}", app.global_keys());
    assert!(app.global_keys().contains("C context"), "{}", app.global_keys());
}

#[test]
fn g_and_a_number_open_pages_tab_moves_to_the_side_and_q_quits() {
    let mut app = app();
    typing(&mut app, "g9");
    assert_eq!(app.page, Page::Console);
    app.key(key(KeyCode::Tab));
    assert_eq!(app.focus, Focus::Sidebar);
    app.key(key(KeyCode::Esc));
    assert_eq!(app.focus, Focus::Main);
    app.key(key(KeyCode::Char('f')));
    assert!(matches!(app.mode, Mode::Normal), "f filters only on Tasks");
    app.key(key(KeyCode::Char('/')));
    assert!(
        matches!(&app.mode, Mode::Prompt(p) if p.kind == PromptKind::Console),
        "/ is the command line"
    );
    app.key(key(KeyCode::Esc));
    typing(&mut app, "g1");
    app.key(key(KeyCode::Char('f')));
    assert!(matches!(&app.mode, Mode::Prompt(p) if p.kind == PromptKind::Filter));
    typing(&mut app, "q");
    app.key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Normal));
    assert_eq!(app.key(key(KeyCode::Char('q'))), Action::Quit);
}

/// Settings, on `page`: `]` until it is there.
fn on_page(app: &mut App, page: SettingsPage) {
    typing(app, "g0");
    for _ in 0..SettingsPage::ALL.len() {
        if app.settings_page == page {
            return;
        }
        app.key(key(KeyCode::Char(']')));
    }
    assert_eq!(app.settings_page, page);
}

#[test]
fn a_task_command_is_made_in_a_form_each_field_checked_as_typed() {
    let mut app = app();
    on_page(&mut app, SettingsPage::Commands);
    app.key(key(KeyCode::Char('a')));
    let Mode::SettingsForm(f) = &app.mode else {
        panic!("a opens the form: {:?}", app.mode);
    };
    assert_eq!(
        f.fields.iter().map(|x| x.label).collect::<Vec<_>>(),
        ["Name", "Label", "Command", "Icon"]
    );
    typing(&mut app, "two words");
    let Mode::SettingsForm(f) = &app.mode else {
        panic!("still the form");
    };
    assert_eq!(
        app.form_problems(f)[0].as_deref(),
        Some("a name is one word (no spaces)"),
        "checked as typed"
    );
    // Enter keeps the form open on the field that is wrong, and says why.
    app.key(key(KeyCode::Down));
    app.key(key(KeyCode::Enter));
    assert!(matches!(&app.mode, Mode::SettingsForm(f) if f.at == 0));
    assert_eq!(app.status, "a name is one word (no spaces)");
    // A command's name is refused (spec 0032); its label can still say it.
    let Mode::SettingsForm(mut f) = std::mem::replace(&mut app.mode, Mode::Normal) else {
        panic!("still the form");
    };
    f.fields[0].input = Input::new("review");
    f.fields[1].input = Input::new("Review");
    assert!(app.form_problems(&f)[0]
        .as_deref()
        .is_some_and(|p| p.contains("is a command already")));
    assert_eq!(app.form_problems(&f)[1], None);
    app.mode = Mode::SettingsForm(f);
    // Esc drops it.
    app.key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Normal));
}

#[test]
fn a_column_and_a_transformation_are_made_in_their_forms() {
    let mut app = app();
    app.column_form(None, None, 0);
    let Mode::SettingsForm(f) = &app.mode else {
        panic!("the column's form");
    };
    assert_eq!(
        f.fields.iter().map(|x| x.label).collect::<Vec<_>>(),
        ["Name", "Filter", "On move"]
    );
    let problems = app.form_problems(f);
    assert_eq!(problems[0].as_deref(), Some("a column needs a name"));
    assert_eq!(problems[1].as_deref(), Some("a column needs a filter"));
    app.key(key(KeyCode::Esc));
    app.rule_form(None);
    let Mode::SettingsForm(mut f) = std::mem::replace(&mut app.mode, Mode::Normal) else {
        panic!("the transformation's form");
    };
    assert_eq!(
        f.fields.iter().map(|x| x.label).collect::<Vec<_>>(),
        ["Kind", "Match", "Replace", "Fields", "Condition"]
    );
    assert_eq!(f.fields[0].text(), "regex");
    assert_eq!(f.fields[3].text(), "description", "it starts on the description");
    f.fields[1].input = Input::new("(unclosed");
    assert!(app.form_problems(&f)[1].is_some(), "the pattern is checked");
    f.fields[1].input = Input::new(r"\b(BOR-\d+)\b");
    assert_eq!(app.form_problems(&f), vec![None, None, None, None, None]);
}

#[test]
fn a_transformations_form_follows_the_kind_typed() {
    let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    let mut app = app();
    app.rule_form(None);
    let labels = |app: &App| match &app.mode {
        Mode::SettingsForm(f) => f.fields.iter().map(|x| x.label).collect::<Vec<_>>(),
        _ => vec![],
    };
    // Typing a kind in full brings its boxes; the fields and the condition stay.
    app.key(ctrl('u'));
    typing(&mut app, "case");
    assert_eq!(labels(&app), ["Kind", "From", "To", "Fields", "Condition"]);
    let Mode::SettingsForm(f) = &app.mode else {
        panic!("the form");
    };
    assert_eq!((f.fields[1].text(), f.fields[3].text()), ("any", "description"));
    assert_eq!(
        app.form_problems(f)[1].as_deref(),
        Some("to must be one of lower, upper, title, sentence, camel, pascal, snake, kebab, constant")
    );
    app.key(ctrl('u'));
    typing(&mut app, "trim");
    assert_eq!(labels(&app), ["Kind", "Fields", "Condition"]);
    app.key(ctrl('u'));
    typing(&mut app, "truncate");
    assert_eq!(labels(&app), ["Kind", "Length", "Fields", "Condition"]);
    app.key(ctrl('u'));
    typing(&mut app, "affix");
    assert_eq!(labels(&app), ["Kind", "Prefix", "Suffix", "Fields", "Condition"]);
}

#[test]
fn settings_lists_its_pages_down_the_side_and_moves_between_them() {
    let mut app = app();
    typing(&mut app, "g0");
    assert_eq!(app.settings_page, SettingsPage::General);
    // `j` moves through the page's rows and stays on it.
    app.key(key(KeyCode::Char('j')));
    assert_eq!(app.settings_page, SettingsPage::General);
    assert_eq!(app.settings_act(), Some(crate::settingsui::Act::EditFile));
    // `]` and `[` go to the next page and the one before, round.
    app.key(key(KeyCode::Char('[')));
    assert_eq!(app.settings_page, SettingsPage::Sync);
    app.key(key(KeyCode::Char(']')));
    assert_eq!(app.settings_page, SettingsPage::General);
    // In the side list, `j` `k` choose the page, shown at once; Enter goes into it.
    app.key(key(KeyCode::Tab));
    assert_eq!(app.focus, Focus::Sidebar);
    app.key(key(KeyCode::Char('j')));
    app.key(key(KeyCode::Char('j')));
    assert_eq!(app.settings_page, SettingsPage::Appearance);
    app.key(key(KeyCode::Enter));
    assert_eq!(app.focus, Focus::Main);
    assert_eq!(app.context(), "settings.appearance");
    // A page's own keys act on it only: `a` on Sync adds a task; on Commands, a command.
    on_page(&mut app, SettingsPage::Sync);
    app.key(key(KeyCode::Char('a')));
    assert!(matches!(&app.mode, Mode::Prompt(p) if p.kind == PromptKind::Add));
    app.key(key(KeyCode::Esc));
    on_page(&mut app, SettingsPage::Commands);
    let before = app.sync_mode;
    app.key(key(KeyCode::Char('y')));
    assert_eq!(app.sync_mode, before, "y chooses when to sync only on Sync");
    app.key(key(KeyCode::Char('a')));
    assert!(matches!(app.mode, Mode::SettingsForm(_)));
}

#[test]
fn the_page_is_drawn_full_height_and_keeps_the_row_chosen_in_view() {
    use ratatui::{backend::TestBackend, Terminal};
    let mut app = app();
    let many: Vec<String> = (0..40)
        .map(|i| format!(r#"{{ "name": "c{i}", "command": "modify +t{i}" }}"#))
        .collect();
    app.settings = AppSettings::parse(&format!(r#"{{ "taskCommands": [{}] }}"#, many.join(","))).unwrap();
    on_page(&mut app, SettingsPage::Commands);
    let draw = |app: &App| {
        let mut t = Terminal::new(TestBackend::new(100, 30)).unwrap();
        t.draw(|f| crate::ui::draw(f, app)).unwrap();
        let b = t.backend().buffer().clone();
        (0..30)
            .map(|y| (0..100).map(|x| b[(x, y)].symbol().to_owned()).collect::<String>())
            .collect::<Vec<_>>()
    };
    let screen = draw(&app);
    assert!(screen.iter().any(|l| l.contains("Settings")), "the side list");
    assert!(screen.iter().any(|l| l.contains("Keybindings")), "lists the pages");
    assert!(!screen.iter().any(|l| l.contains("Reports")), "not the reports");
    assert!(screen.iter().any(|l| l.contains("c0 ")));
    for _ in 0..35 {
        app.key(key(KeyCode::Char('j')));
    }
    let screen = draw(&app);
    assert!(screen.iter().any(|l| l.contains("c35 ")), "scrolled to the row chosen");
    assert!(!screen.iter().any(|l| l.contains("c0 ")), "the top scrolled away");
}

#[test]
fn brackets_go_to_the_next_section_and_the_one_before_wherever_there_are_sections() {
    // A text's sections: its first line, and a line not indented after an empty one.
    let text = "Tasks\n  a  add\n\nBoards\n  b  back\n\n  indented after a gap\nMoves";
    assert_eq!(text_sections(text), [0, 3]);
    assert_eq!(section_scroll(&[0, 3, 9], 0, 1), 3);
    assert_eq!(section_scroll(&[0, 3, 9], 4, 1), 9);
    assert_eq!(section_scroll(&[0, 3, 9], 9, 1), 9, "none after the last: it stays");
    assert_eq!(section_scroll(&[0, 3, 9], 4, -1), 3);
    assert_eq!(section_scroll(&[0, 3, 9], 0, -1), 0);

    // The help: ] goes to its second section and keeps it open; [ comes back.
    let mut app = app();
    app.key(key(KeyCode::Char('?')));
    let Mode::Info { text, .. } = &app.mode else {
        panic!("the help is open");
    };
    let second = text_sections(text)[1];
    app.key(key(KeyCode::Char(']')));
    assert!(matches!(app.mode, Mode::Info { scroll, .. } if scroll == second));
    app.key(key(KeyCode::Char('[')));
    assert!(matches!(app.mode, Mode::Info { scroll: 0, .. }));

    // A board: from the top to the next section's first line, as last drawn.
    app.key(key(KeyCode::Esc));
    app.page = Page::Boards;
    app.board_open = true;
    app.board_tops.replace(vec![0, 12, 24]);
    app.key(key(KeyCode::Char(']')));
    assert_eq!(app.scroll, 12);
    app.key(key(KeyCode::Char(']')));
    assert_eq!(app.scroll, 24);
    app.key(key(KeyCode::Char('[')));
    assert_eq!(app.scroll, 12);
}

#[test]
fn ctrl_d_and_ctrl_u_move_half_a_page_and_ctrl_f_and_ctrl_b_a_page_as_in_vim() {
    let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    let mut app = app();
    app.page = Page::Console;
    app.key(key(KeyCode::Char('?')));
    app.key(ctrl('d'));
    assert!(matches!(app.mode, Mode::Info { scroll: 5, .. }));
    app.key(ctrl('f'));
    assert!(matches!(app.mode, Mode::Info { scroll: 15, .. }));
    app.key(ctrl('u'));
    app.key(ctrl('b'));
    assert!(matches!(app.mode, Mode::Info { scroll: 0, .. }));
}

/// Settings, on the Keybindings section.
fn on_keys(settings: &str) -> App {
    let mut app = app();
    app.settings = AppSettings::parse(settings).unwrap();
    on_page(&mut app, SettingsPage::Keys);
    app
}

fn actions(app: &App) -> Vec<String> {
    app.key_lines()
        .into_iter()
        .map(|l| match l {
            KeyLine::Head(s) => format!("# {s}"),
            KeyLine::Row(_, b) => b.action,
            KeyLine::CommandsHead => "# commands".to_owned(),
            KeyLine::Command(name, _) => name,
        })
        // The commands come last; the tests of the keys look at what is before them.
        .take_while(|l| l != "# commands")
        .collect()
}

#[test]
fn the_keybindings_list_the_commands_after_the_keys() {
    let mut app = on_keys("{}");
    let lines = app.key_lines();
    let at = lines.iter().position(|l| *l == KeyLine::CommandsHead).unwrap();
    assert!(lines[at..]
        .iter()
        .any(|l| matches!(l, KeyLine::Command(n, w) if n == ":tabn[ext]" && w.contains("takes"))));
    app.keys_query = "denot".into();
    let names: Vec<_> = app
        .key_lines()
        .into_iter()
        .filter_map(|l| match l {
            KeyLine::Command(n, _) => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(names, [":den[otate]"]);
}

#[test]
fn the_keybindings_show_yours_then_the_defaults_and_search() {
    let mut app = on_keys(
        r#"{ "version": 2, "keys": { "app": { "U": "app.undo" } }, "tui": { "keys": { "tasks": { "x": "tasks.done" } } } }"#,
    );
    assert_eq!(
        actions(&app),
        ["# general", "app.undo", "# web", "# mobile", "# tui", "tasks.done"]
    );
    app.key(key(KeyCode::Char('t')));
    assert!(app.keys_defaults);
    assert!(actions(&app).contains(&"app.add".to_owned()));
    app.key(key(KeyCode::Char('t')));
    app.key(key(KeyCode::Char('f')));
    assert!(matches!(&app.mode, Mode::Prompt(p) if p.kind == PromptKind::KeysSearch));
    typing(&mut app, "done");
    app.key(key(KeyCode::Enter));
    assert_eq!(actions(&app), ["# general", "# web", "# mobile", "# tui", "tasks.done"]);
}

#[test]
fn a_key_is_added_by_choosing_the_action_and_pressing_it() {
    let mut app = on_keys("{}");
    // On the Terminal heading (after the search and the defaults' switch), a adds there.
    for _ in 0..5 {
        app.key(key(KeyCode::Char('j')));
    }
    assert_eq!(app.key_lines()[app.keys_sel], KeyLine::Head("tui"));
    app.key(key(KeyCode::Char('a')));
    typing(&mut app, "tasks.done");
    let Mode::KeyAdd(add) = &app.mode else {
        panic!("a opens the box");
    };
    assert_eq!(add.section, "tui");
    assert_eq!(app.key_add_found(add)[0].action, "tasks.done");
    app.key(key(KeyCode::Enter));
    // Any key, even one the app uses, is the one to add.
    app.key(key(KeyCode::Char('q')));
    let Mode::KeyAdd(add) = &app.mode else {
        panic!("still open until saved");
    };
    assert_eq!(add.key.as_deref(), Some("q"));
    app.key(key(KeyCode::Backspace));
    app.key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL));
    let Mode::KeyAdd(add) = &app.mode else {
        panic!("pressed again");
    };
    assert_eq!(add.key.as_deref(), Some("ctrl+d"));
    app.key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Normal));
}

#[test]
fn the_home_page_is_chosen_from_a_list_in_general() {
    let mut app = app();
    app.settings = AppSettings::parse(r#"{ "homepage": { "report": "gone" } }"#).unwrap();
    assert!(app.homepage_label().contains("not there"));
    typing(&mut app, "g0");
    app.key(key(KeyCode::Enter));
    let Mode::Home { options, sel } = &app.mode else {
        panic!("expected the list of home pages");
    };
    assert_eq!(options[0], ("next (the default)".to_owned(), None));
    assert_eq!(*sel, 0, "a home page that is not there is no choice");
    // Leaving the list chooses nothing (and writes nothing).
    app.key(key(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Normal));
}

#[test]
fn boards_open_on_their_list_and_esc_comes_back_to_it() {
    let mut app = app();
    (app.boards, _) = boards::read(&serde_json::json!([
        { "id": "a", "name": "A", "sections": [] },
        { "id": "b", "name": "B", "sections": [] }
    ]));
    typing(&mut app, "g7");
    assert_eq!(app.page, Page::Boards);
    assert!(!app.board_open, "the list first");
    app.key(key(KeyCode::Char('j')));
    app.key(key(KeyCode::Enter));
    assert!(app.board_open);
    assert_eq!(app.board, 1);
    app.key(key(KeyCode::Esc));
    assert!(!app.board_open);
    app.key(key(KeyCode::Enter));
    typing(&mut app, "g1");
    typing(&mut app, "g7");
    assert!(!app.board_open, "coming back to the page shows the list");
}

#[test]
fn hidden_reports_are_left_off_the_side_until_asked_for() {
    let mut app = app();
    app.cfg = tc_core::taskrc::parse("report._reviewed.columns=uuid\nreport.mine.columns=id\n").config;
    assert!(!app.report_names().contains(&"_reviewed"));
    app.key(key(KeyCode::Tab));
    app.key(key(KeyCode::Char('.')));
    assert!(app.report_names().contains(&"_reviewed"));
}

#[test]
fn c_lists_the_task_commands_and_runs_the_one_chosen_on_the_task() {
    let mut app = app();
    app.key(key(KeyCode::Char('c')));
    assert!(app.status.starts_with("No task commands yet"));
    app.settings = AppSettings::parse(
        r#"{ "taskCommands": [ { "name": "fail", "command": "done outcome:fail" }, { "name": "gone", "command": "delete" } ] }"#,
    )
    .unwrap();
    app.report.uuids = vec!["1499a653-f3c1-4764-b952-39d3a165870f".into()];
    app.key(key(KeyCode::Char('c')));
    assert!(matches!(app.mode, Mode::Commands { .. }));
    typing(&mut app, "del");
    assert_eq!(app.matching_commands("del").len(), 1);
    // It runs here: what it would ask comes up in a box (this stand-in `task` cannot be started).
    assert_eq!(app.key(key(KeyCode::Enter)), Action::None);
    assert!(app
        .log
        .iter()
        .any(|l| l.to_string() == "$ task 1499a653-f3c1-4764-b952-39d3a165870f delete"));
    assert!(matches!(app.mode, Mode::Normal));
}

#[test]
fn a_colon_line_runs_a_command_and_counts_repeat_a_move() {
    let mut app = app();
    app.key(key(KeyCode::Char(':')));
    assert!(matches!(&app.mode, Mode::Prompt(p) if p.input.line == ":"));
    typing(&mut app, "tabn 3");
    app.key(key(KeyCode::Enter));
    assert_eq!(app.page, Page::Tags);
    app.key(key(KeyCode::Char(':')));
    typing(&mut app, "tabn tasks");
    app.key(key(KeyCode::Enter));
    assert_eq!(app.page, Page::Tasks);
    typing(&mut app, "gt");
    assert_eq!(app.page, Page::Projects, "gt is the next page, as in vim");
    typing(&mut app, "gT");
    assert_eq!(app.page, Page::Tasks);

    app.report.uuids = (0..20).map(|i| format!("u{i}")).collect();
    app.report.ids = (0..20).map(|i| Some(i + 1)).collect();
    typing(&mut app, "5");
    assert_eq!(app.status, "5", "the count waits, shown");
    typing(&mut app, "j");
    assert_eq!(app.selected, 5);
    assert_eq!(app.status, "");
    typing(&mut app, "12G");
    assert_eq!(app.selected, 11, "a count before G is a row");
    typing(&mut app, "gg");
    assert_eq!(app.selected, 0);
    app.key(key(KeyCode::Char(':')));
    typing(&mut app, "$");
    app.key(key(KeyCode::Enter));
    assert_eq!(app.selected, 19);
    app.key(key(KeyCode::Char(':')));
    typing(&mut app, "-4");
    app.key(key(KeyCode::Enter));
    assert_eq!(app.selected, 15);
    app.key(key(KeyCode::Char(':')));
    typing(&mut app, "+3");
    app.key(key(KeyCode::Enter));
    assert_eq!(app.selected, 18);
    typing(&mut app, "3k");
    assert_eq!(app.selected, 15);
    typing(&mut app, "g");
    app.key(key(KeyCode::Esc));
    assert!(app.keys_pending.is_empty(), "Esc drops a pending key");
    assert_eq!(app.page, Page::Tasks);

    let help = app.help();
    assert!(help.contains(":tabn[ext]"), "{help}");
    assert!(help.contains(":q[uit]"), "{help}");
}

#[test]
fn a_key_can_be_bound_to_a_command() {
    let mut app = app();
    app.settings =
        AppSettings::parse(r#"{ "version": 2, "tui": { "keys": { "tasks": { "g h": "filter +home" } } } }"#).unwrap();
    app.keymap = keys::resolve(&app.settings.raw);
    assert_eq!(app.keymap.problems, Vec::<String>::new());
    assert!(app.help().contains("gh         :filter +home"), "{}", app.help());
    app.open(Page::Tasks);
    typing(&mut app, "gh");
    assert_eq!(app.filter, "+home");
}

#[test]
fn tab_completes_a_commands_name() {
    let mut app = app();
    app.key(key(KeyCode::Char(':')));
    typing(&mut app, "tabn");
    app.key(key(KeyCode::Tab));
    assert!(
        matches!(&app.mode, Mode::Prompt(p) if p.input.line == ":tabnext "),
        "{:?}",
        app.mode
    );
    app.key(key(KeyCode::Esc));
    app.key(key(KeyCode::Char(':')));
    typing(&mut app, "st");
    app.key(key(KeyCode::Tab));
    assert!(
        matches!(&app.mode, Mode::Prompt(p) if p.input.line == ":st"),
        "{:?}",
        app.mode
    );
    assert_eq!(app.status, "start stop stopall");
}

/// A kanban of two columns in lanes Home and Work, then Other: `a1 a2 | b1` in Home, `a3 | b2 b3` in Work.
fn laned_app() -> App {
    let card = |t: &str, lane: &str| kanbans::Card {
        uuid: t.to_owned(),
        title: t.to_owned(),
        lane: Some(lane.to_owned()),
        ..Default::default()
    };
    let mut a = app();
    a.kanban_data = Some(KanbanData {
        columns: vec![
            vec![card("a1", "Home"), card("a2", "Home"), card("a3", "Work")],
            vec![card("b1", "Home"), card("b2", "Work"), card("b3", "Work")],
        ],
        other: Vec::new(),
        lanes: vec!["Home".into(), "Work".into()],
    });
    a
}

fn chosen(a: &App) -> Option<String> {
    a.kanban_card().map(|c| c.title.clone())
}

#[test]
fn kanban_lanes_keep_the_lane_across_columns_and_step_by_lane() {
    let mut a = laned_app();
    a.kanban_card = 2; // a3, Work
    a.kanban_action("kanban.next");
    assert_eq!(chosen(&a).as_deref(), Some("b2"), "the same lane in the next column");
    a.kanban_action("kanban.prev");
    assert_eq!(chosen(&a).as_deref(), Some("a3"));
    a.kanban_lane_step(-1);
    assert_eq!(
        chosen(&a).as_deref(),
        Some("a1"),
        "[ goes to the first card of the lane before"
    );
    a.kanban_lane_step(-1);
    assert_eq!(chosen(&a).as_deref(), Some("a1"), "and stays at the first lane");
    a.kanban_lane_step(1);
    assert_eq!(chosen(&a).as_deref(), Some("a3"));
    a.kanban_lane_step(1);
    assert_eq!(chosen(&a).as_deref(), Some("a3"), "and stays at the last lane");
}

#[test]
fn a_folded_kanban_lane_is_one_stop_whose_card_is_not_chosen() {
    let mut a = laned_app();
    a.kanban_card = 1; // a2, Home
    a.kanban_action("kanban.fold");
    assert!(a.kanban_folded.contains("Home"));
    assert_eq!(a.kanban_card, 0, "on the lane's heading: its first card here");
    assert_eq!(
        chosen(&a),
        None,
        "a folded lane's card is not chosen: info and moves do nothing"
    );
    a.kanban_step(Step::By(1));
    assert_eq!(
        chosen(&a).as_deref(),
        Some("a3"),
        "down skips the folded lane's other cards"
    );
    a.kanban_step(Step::By(-1));
    assert_eq!(
        (a.kanban_card, chosen(&a)),
        (0, None),
        "up lands on the folded lane's heading"
    );
    a.kanban_action("kanban.fold");
    assert!(a.kanban_folded.is_empty());
    assert_eq!(chosen(&a).as_deref(), Some("a1"));
}

#[test]
fn a_adds_a_task_from_any_page_and_the_bottom_line_says_so_where_it_does() {
    for keys in ["g4", "g5", "g9", "g7"] {
        let mut app = app();
        typing(&mut app, keys);
        assert!(app.global_keys().contains("a add"), "{keys}: {}", app.global_keys());
        app.key(key(KeyCode::Char('a')));
        assert!(
            matches!(&app.mode, Mode::Prompt(p) if p.kind == PromptKind::Add),
            "{keys}"
        );
    }
    // Where a page gives `a` a meaning of its own, the bottom line doesn't say it adds a task.
    let mut app = app();
    typing(&mut app, "g0");
    app.settings_page = SettingsPage::Commands;
    assert!(!app.global_keys().contains("a add"), "{}", app.global_keys());
}

#[test]
fn o_lists_a_tasks_links_to_choose_from_and_a_count_names_one() {
    let mut a = app();
    a.report.uuids = vec!["u1".into()];
    a.pending = vec![serde_json::json!({
        "uuid": "u1",
        "description": "See [the doc](https://a.example/doc) and https://b.example",
    })];
    a.selected = 0;
    typing(&mut a, "o");
    let Mode::Links {
        options, targets, sel, ..
    } = &a.mode
    else {
        panic!("no list of links: {:?}", a.status);
    };
    assert_eq!(options, &["1 the doc  https://a.example/doc", "2 https://b.example"]);
    let url = |u: &str| crate::info::Target::Url(u.to_owned());
    assert_eq!(targets, &[url("https://a.example/doc"), url("https://b.example")]);
    assert_eq!(*sel, 0);
    a.key(key(KeyCode::Esc));
    assert!(matches!(a.mode, Mode::Normal));
    // A count past the last link says how many there are (and opens nothing).
    typing(&mut a, "9o");
    assert_eq!(a.status, "This task has 2 links.");
}

/// The Tasks page's keys for one task work in its info too: `m` modifies it in the full form, `A` annotates it and `x`
/// takes an annotation off, each on this task (task 16).
#[test]
fn the_info_view_takes_the_task_keys_of_the_tasks_page() {
    let task = serde_json::json!({ "uuid": "u-1", "id": 1, "description": "Fix the tap", "status": "pending" });
    let opened = || {
        let mut a = app();
        a.pending = vec![task.clone()];
        let ctx = crate::info::Ctx {
            cfg: &a.cfg,
            rules: &[],
            now: 0,
        };
        a.mode = Mode::TaskInfo(crate::info::build(&task, &crate::info::Around::default(), &ctx));
        a
    };
    let mut a = opened();
    a.key(key(KeyCode::Char('m')));
    let Mode::Form(f) = &a.mode else {
        panic!("the form is open: {:?}", a.mode);
    };
    assert!(f.fields.iter().any(|x| x.key == "description"), "{f:?}");
    let mut a = opened();
    a.key(key(KeyCode::Char('A')));
    assert!(
        matches!(&a.mode, Mode::Prompt(p) if p.kind == PromptKind::Annotate("u-1".into())),
        "{:?}",
        a.mode
    );
    let mut a = opened();
    a.key(key(KeyCode::Char('x')));
    assert!(
        matches!(&a.mode, Mode::Prompt(p) if p.kind == PromptKind::Console && p.input.line == "u-1 denotate "),
        "{:?}",
        a.mode
    );
    // `d` is still the Details tab, so done is `D`, and `s` starts or stops it.
    let keys = &a.keymap;
    assert_eq!(keys.action("info", "d"), Some("info.details"));
    assert_eq!(keys.action("info", "D"), Some("info.done"));
    assert_eq!(keys.action("info", "s"), Some("info.toggle"));
    assert_eq!(
        keys.action("info", "e"),
        None,
        "e was edit: modify is m, as on the Tasks page"
    );
}

#[test]
fn o_in_the_info_lists_its_links_and_the_tasks_around_it_and_a_task_opens_with_esc_coming_back() {
    let mut a = app();
    a.transformations = vec![tc_core::transform::Rule {
        pattern: r"FUL-\d+".into(),
        replace: "[$0](https://j.example/$0)".into(),
        fields: vec!["description".into()],
        ..Default::default()
    }];
    let task =
        serde_json::json!({ "uuid": "u-1", "id": 1, "description": "Throw the party FUL-7", "status": "pending" });
    let dep = serde_json::json!({ "uuid": "d-1", "id": 2, "description": "Book the venue", "status": "pending" });
    let waiting = serde_json::json!({ "uuid": "w-1", "id": 3, "description": "Clean up after", "status": "pending" });
    let around = crate::info::Around {
        depends: vec![dep],
        blocking: vec![waiting],
        ..Default::default()
    };
    let cfg = a.cfg.clone();
    let rules = a.transformations.clone();
    let ctx = crate::info::Ctx {
        cfg: &cfg,
        rules: &rules,
        now: 0,
    };
    let info = crate::info::build(&task, &around, &ctx);
    a.mode = Mode::TaskInfo(info.clone());
    a.key(key(KeyCode::Char('o')));
    let Mode::Links { options, targets, .. } = &a.mode else {
        panic!("no list of links: {:?}", a.mode);
    };
    assert_eq!(
        options,
        &[
            "1 FUL-7  https://j.example/FUL-7",
            "2 depends on  2  Book the venue",
            "3 blocking  3  Clean up after",
        ]
    );
    assert_eq!(targets[1], crate::info::Target::Task("d-1".into()));
    // Esc closes the list, back to the info.
    a.key(key(KeyCode::Esc));
    assert!(matches!(&a.mode, Mode::TaskInfo(i) if i.uuid == "u-1"));
    // A task opens its info (this `task` can't read it), with the way back kept for Esc.
    a.key(key(KeyCode::Char('o')));
    a.key(key(KeyCode::Char('j')));
    a.key(key(KeyCode::Enter));
    assert_eq!(a.info_trail, vec!["u-1".to_owned()]);
}

#[test]
fn tab_goes_to_the_next_field_where_nothing_completes() {
    let mut app = app();
    app.key(key(KeyCode::Char('a')));
    app.key(key(KeyCode::Down));
    let at = |app: &App| match &app.mode {
        Mode::Form(f) => f.fields.get(f.sel).map(|x| x.key.clone()).unwrap_or_default(),
        _ => panic!("expected the form"),
    };
    assert_eq!(at(&app), "description");
    app.key(key(KeyCode::Tab));
    assert_eq!(at(&app), "project");
    // The project completes: Tab stays on it.
    app.key(key(KeyCode::Tab));
    assert_eq!(at(&app), "project");
    app.key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL));
    assert_eq!(at(&app), "description");
}

/// Iter and Iter type are checked as a pair: `task` refuses either alone, so each alone would always be "wrong", and the
/// form could never be saved. A rule that can't be read is still said.
#[test]
fn an_iterative_task_s_rule_and_type_are_checked_together() {
    let app = app();
    let t = serde_json::json!({
        "uuid": "u", "id": 2, "status": "iterative", "description": "Rent",
        "iter": "monthly", "iter_type": "fixed", "due": "20261220T000000Z"
    });
    let mut f = crate::form::Form::modify(&t, &app.cfg, &[]).for_task(true);
    let at = |f: &crate::form::Form, k: &str| f.fields.iter().position(|x| x.key == k).unwrap();
    let problems = app.task_form_problems(&f);
    assert_eq!(problems[at(&f, "iter")], None, "{problems:?}");
    assert_eq!(problems[at(&f, "iter_type")], None, "{problems:?}");

    let i = at(&f, "iter");
    f.fields[i].input = Input::new("every blue moon");
    assert!(
        app.task_form_problems(&f)[i].is_some(),
        "a rule task can't read is said"
    );
}

/// The fields the Repeat choice brings are drawn as its group: a bar in the accent down their left edge, and only theirs.
#[test]
fn the_repeat_choice_s_fields_are_drawn_as_its_group() {
    use ratatui::{backend::TestBackend, Terminal};
    let mut app = app();
    let t = serde_json::json!({
        "uuid": "u", "id": 2, "status": "iterative", "description": "Rent",
        "iter": "monthly", "iter_type": "fixed", "due": "20261220T000000Z"
    });
    app.mode = Mode::Form(crate::form::Form::modify(&t, &app.cfg, &[]).for_task(true));
    let mut term = Terminal::new(TestBackend::new(110, 40)).unwrap();
    term.draw(|fr| crate::ui::draw(fr, &app)).unwrap();
    let b = term.backend().buffer().clone();
    let lines: Vec<String> = (0..40)
        .map(|y| (0..110).map(|x| b[(x, y)].symbol().to_owned()).collect())
        .collect();
    let row = |label: &str| lines.iter().find(|l| l.contains(label)).unwrap().clone();
    assert!(row("     Iter  monthly").contains("▎"), "{lines:#?}");
    assert!(row("Iter type").contains("▎"));
    assert!(!row("Repeat").contains("▎") && !row("Tags").contains("▎"));
}

/// `Ctrl+O` on the Iter field opens the picker over the form; ↵ puts its rule in the field, Esc leaves the field as it
/// was. Iter type comes before Iter.
#[test]
fn ctrl_o_on_iter_opens_the_picker_and_its_rule_goes_in_the_field() {
    let mut app = app();
    let t = serde_json::json!({
        "uuid": "u", "id": 2, "status": "iterative", "description": "Rent",
        "iter": "monthly", "iter_type": "fixed", "due": "20261225T000000Z"
    });
    let mut f = crate::form::Form::modify(&t, &app.cfg, &[]).for_task(true);
    let at = |f: &crate::form::Form, k: &str| f.fields.iter().position(|x| x.key == k).unwrap();
    assert!(at(&f, "iter_type") < at(&f, "iter"));
    f.sel = at(&f, "iter");
    app.mode = Mode::Form(f);
    let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    app.key(ctrl('o'));
    assert!(matches!(app.mode, Mode::IterPick(_)));
    app.key(key(KeyCode::Esc));
    let Mode::Form(f) = &app.mode else {
        panic!("expected the form back");
    };
    assert_eq!(f.value("iter"), "monthly");
    app.key(ctrl('o'));
    // The Calendar mode: every week on the due date's weekday (a Friday).
    app.key(key(KeyCode::Right));
    app.key(key(KeyCode::Enter));
    let Mode::Form(f) = &app.mode else {
        panic!("expected the form back");
    };
    assert_eq!(f.value("iter"), "FREQ=WEEKLY;BYDAY=FR");
    assert_eq!(f.statements(), vec![vec!["u", "modify", "iter:FREQ=WEEKLY;BYDAY=FR"]]);
}

/// A task command chosen from the menu runs on an iterative task without its `status:` (Taskwarrior refuses it on
/// one), and as it is on another.
#[test]
fn a_task_command_leaves_its_status_out_on_an_iterative_task() {
    let mut app = app();
    app.cfg = tc_core::taskrc::parse("uda.progressState.type=string\n").config;
    app.settings = AppSettings::parse(
        r#"{ "taskCommands": [ { "name": "doing", "command": "modify status:pending progressState:inprogress" } ] }"#,
    )
    .unwrap();
    let (it, plain) = (
        "1499a653-f3c1-4764-b952-39d3a165870f",
        "2599a653-f3c1-4764-b952-39d3a165870f",
    );
    app.report.uuids = vec![it.into(), plain.into()];
    app.report.repeats = vec![Some(crate::model::Repeats::Iterative), None];
    app.key(key(KeyCode::Char('c')));
    app.key(key(KeyCode::Enter));
    let ran = |l: &str| app.log.iter().any(|x| x.to_string() == l);
    assert!(
        ran(&format!("$ task {it} modify progressState:inprogress")),
        "{:?}",
        app.log
    );
    // Running reads the settings again (here, the test's own file): put the command back.
    app.settings = AppSettings::parse(
        r#"{ "taskCommands": [ { "name": "doing", "command": "modify status:pending progressState:inprogress" } ] }"#,
    )
    .unwrap();
    app.report.uuids = vec![it.into(), plain.into()];
    app.report.repeats = vec![Some(crate::model::Repeats::Iterative), None];
    app.selected = 1;
    app.key(key(KeyCode::Char('c')));
    app.key(key(KeyCode::Enter));
    let ran = |l: &str| app.log.iter().any(|x| x.to_string() == l);
    assert!(
        ran(&format!(
            "$ task {plain} modify status:pending progressState:inprogress"
        )),
        "{:?}",
        app.log
    );
}

/// The `c` menu shows what a task command runs: without its `status:` on an iterative task, nothing where that is all
/// it does, and as it is on another task or a marked set that is not all iterative.
#[test]
fn the_command_menu_shows_what_runs_on_an_iterative_task() {
    let mut app = app();
    app.cfg = tc_core::taskrc::parse("uda.progressState.type=string\n").config;
    let (it, plain) = (
        "1499a653-f3c1-4764-b952-39d3a165870f",
        "2599a653-f3c1-4764-b952-39d3a165870f",
    );
    app.report.uuids = vec![it.into(), plain.into()];
    app.report.repeats = vec![Some(crate::model::Repeats::Iterative), None];
    let command = |name: &str, command: &str| TaskCommand {
        name: name.into(),
        command: command.into(),
        icon: None,
        label: None,
    };
    let doing = command("doing", "modify status:pending progressState:inprogress");
    let reopen = command("reopen", "modify status:pending");
    assert_eq!(app.command_shown(&doing, it), "modify progressState:inprogress");
    assert_eq!(app.command_shown(&reopen, it), "");
    assert_eq!(app.command_shown(&doing, plain), doing.command);
    assert_eq!(app.command_shown(&doing, &format!("{it} {plain}")), doing.command);
}
