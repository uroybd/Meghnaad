# 0042: View-only front ends: the engine hands each component what to draw

- **Status:** in progress <!-- draft | ready | in progress | done | dropped -->
- **Created:** 2026-12-01
- **Layer:** 2 (UI), with shared view models in `tc_core` <!-- not Taskwarrior behaviour: nothing `task` does changes -->
- **Front ends:** all (web, Android, terminal)
- **Supersedes / related:** 0001 and 0030 (transformations), 0034 (UDA pills), 0026 (Kanban cards); changes the
  "layer 2 is ported per front end" rule in `AGENTS.md`

## Why

The three front ends should look and behave alike, but each still works out part of what it draws for itself, and
those copies drift. v0.9.9 fixed one: the terminal app re-encoded the transformation rules by hand before passing them
to `tc_core::cells`, kept only the find-and-replace keys, and so ran no Change case, Cut short or Add before and after
rule in its tables (`product_review` stayed as stored while the web showed `Product Review`). Each such bug is found
one front end at a time, by eye.

uroybd's idea, after the BLoC pattern: make every front-end component view-only. The engine decides what a component
shows, what it means and how it is styled; a front end only interprets that for its medium and calculates nothing.
For example, a cell names a Lucide icon and the terminal draws it as its Nerd Font glyph. With one place deciding,
the front ends can't disagree.

Part of this exists. `tc_core::cells::format` already gives all three a table of `Cell`s (the stored `text`, the shown
`label` and Markdown `blocks`, the pill's `choice`, `cls`, `chips`, `uuid`, `links`). What each front end still
computes on its own includes, at least:

- **Colours:** a pill's colour (`web/src/lib/colors.ts` `choiceColor`, `ChoicePill.kt`, `crates/tui/src/theme.rs`
  `choice`), and a row's colour (the engine's `color.rs` for the web and the phone; the terminal asks `task` for ANSI,
  `model::row_styles`).
- **Cards:** how a card shows a field (`cardShape` in `web/src/lib/kanban.ts` and `Kanban.kt`) and their icons
  (`kanbanui.rs` in the terminal).
- **The terminal app's glue:** `crates/tui/src/model.rs` turns `task export` into the engine's rows and context by
  hand, which is where v0.9.9's bug was.

## What

Nothing changes on screen when this is done; the same pages look the same. What changes is where the decisions are
made:

- Every table on every front end comes from one shape: per row and per cell, **the shown form** (text, Markdown tree,
  icon names), **the actual value** (what an operation such as a sort, a filter word, a copy or an edit uses), and
  **the styling** (as named roles, such as `pill 2`, `due overdue` or `priority H`, never as colours or pixels).
- A front end maps those names to its medium: a role to its theme's colour, a Lucide icon to an SVG on the web, to a
  vector on Android, and to a Nerd Font glyph or a plain symbol in the terminal (by `tui.nerdFont`).
- Every place that only shows tasks is view-only. They move in this order: report tables, then the task's details,
  then Kanban cards.
- Colours come from the taskrc first (`color.*`, `color.uda.<name>.<value>`), then the defaults the app already has where
  the taskrc says nothing. The terminal draws its rows from the engine's colour rules (`tc_core::color`), as the web and
  the phone do, no longer from `task`'s ANSI.
- A card's priority ribbon down its left edge stays on every card on every front end, as now: the ribbon is fixed, and
  only its colour comes from the taskrc (`color.uda.priority.*`).

## Not doing

- Any change to what `task` does or how a command line is read (layer 1 stays as it is).
- Drawing in the engine: no layout, no pixels, no widths. A front end still lays out, wraps and scrolls.
- Moving layer-2 behaviour that is not drawing (task commands, chains, review, reminders) into the engine; it stays
  ported per front end, as `AGENTS.md` says, unless a later spec says otherwise.
- A new command of our own for a screen (`AGENTS.md`: work from `export` or the existing `_rows`).
- Places where something is edited (the task form, inline edits, settings, the console's input). They are more
  involved and get their own plan later.

## Design

Decided with uroybd, 2026-12-01:

- **This is the rule now.** `AGENTS.md`'s "layer 2 is ported per front end" dates from before `tc-core` ran in the
  browser beside a thin Worker, when deciding more in the engine was costly. Now the engine ships on every platform,
  so what a read-only component shows is decided in `tc_core`, and `AGENTS.md` is amended to say so (layer 2 keeps
  behaviour that isn't drawing, and the editing places, for now).
- **Colours:** the taskrc first, then our existing defaults; the engine's `tc_core::color` for every front end,
  the terminal included.
- **The priority ribbon** is fixed on every card; its colour is the taskrc's `color.uda.priority.*`.
- **Role names:** the taskrc's own colour names where one exists (`due.today`, `uda.priority.H`, `tag.next`,
  `project.Work`), and names of ours only where the taskrc has none (a pill's place among a UDA's values, the muted dot
  between a project's parts).
- **Cost:** measured (Implementation notes, 2026-12-01). A role and a value on every cell make a table's answer about
  55% bigger and add about 1 ms at 2000 rows: no reason to change how the front ends call the engine. The phone keeps
  one call per table result.
- **In steps, each shipped on its own:** the cell only grows (new fields beside the old, the old dropped once no front
  end reads them), so every step works with the others not yet done:
  1. The terminal app's glue (`crates/tui/src/model.rs`): a reader in `tc_core` from `task export` JSON to the
     engine's facts (dates as `export` writes them, the UDAs beside the rest, `blocked` and `blocking` as `task` works
     them out), the taskrc read with `rc._forcecolor=on`, and the rows coloured by `tc_core::color`, no longer by
     asking `task` for ANSI. Terminal only.
  2. Cells carry their value and roles; the web and the phone draw pill and row colours from them. Cells are made
     for the rows shown, not the whole table: the engine formats a range of rows, and each front end asks for the rows
     on screen and a margin, more as they scroll in, keeping what it has. The engine also says whether a cell is empty
     and which columns are empty in every row (for `print.empty.columns`), without formatting the rows; a column a
     transformation can fill from nothing (`^$` to `Todo`) is checked row by row. Column widths come from the rows
     made so far, a column widening when a wider cell scrolls in. The web draws only those rows (a virtual list). On
     the phone a report is mostly cards, which need no column widths.
  3. The task's details from the engine.
  4. Kanban cards from the engine (`cardShape` moves in), the ribbon on each.

### Proposal (2026-12-01, agreed by uroybd the same day)

**Where things stand.** The web and the phone already get each row's colour from the engine (`tc_core::run::Row`'s
`style`, from `tc_core::color`, with `color.alternate` laid under every other row), and a table's cells from
`format_cells`. What is still worked out per front end: a choice pill's colour (`choiceColor` in the web's
`colors.ts`, `theme::choice` in the terminal, the phone's own), what `cls` (`pri-h`, `urg-crit`, `dim`, …) looks
like, and, in the terminal app, the whole input: `model::row` builds the engine's rows from `export` by hand,
`model::ctx` builds the cells' context by hand (where v0.9.9's bug was), and `row_styles` asks `task` for ANSI.

**Types: `tc_core::cells` grows; no new module.** One place makes a table's cells today; it stays the one.

- `Cell` gains, beside what it has:
  - `value`: the value stored, when it differs from `text` (a date as seconds, `in_progress` under `In Progress`, a
    project under its parts). What an operation reads: copying, sorting by hand, a form's starting value.
  - `empty`: true when the cell shows nothing (after its transformations).
  - `look`: how it is styled, as `{ roles: [..], style }`. `roles` name what the cell is, most particular last;
    `style` is the taskrc's own style for the most particular role it sets (`color.uda.progressState.review`), already
    resolved by `tc_core::color`. A front end draws `style` when there is one (the taskrc first), else its own default
    for the roles (ours second). It never reads the taskrc for a colour.
  - `cls` and `choice` stay until no front end reads them, then go (step 2 ends with their removal).
- `Table` gains `alternate` (the `color.alternate` style, for a front end that shades every other row itself) and
  keeps `empty` per column.
- The row's colour stays where it is for the web and the phone (`Row::style`); the terminal app gets it from the same
  `Rules::style_for`.

**Role names.** The taskrc's colour names where one exists: `uda.priority.H`, `uda.progressState.review`,
`uda.progressState.none`, `tag.next`, `project.Work`, `due`, `due.today`, `overdue`, `active`, `blocked`, … Ours
only where the taskrc has none, written so they can never be one of its: `choice.0`, `choice.1`, … (a value's place
among a UDA's values, which picks a pill's default hue), `choice.other` (a value not among them), `dim`,
`multiline`, `urgency.high`, `segment.dot` (the dot between a project's parts). The engine lists every role it can
give, as a pattern (`tc_core::cells::ROLES`); each front end has a test that it maps each one.

**Each front end's defaults** stay in its theme, as now: CSS variables on the web, the Compose theme on the phone,
`theme.rs` in the terminal. No new asset: what a role looks like is drawing, and drawing is each medium's. Icons
stay Lucide names (`:icon[git-branch]`) in the engine's Markdown nodes; the web and the phone draw Lucide, the
terminal its Nerd Font glyph (`md.rs`), as today.

**Calls.** Through `tc_core::helpers`, as every front end reaches the engine now (the page's helpers, JNI, the
terminal app linking `tc-core`):

- `format_cells(cols, rows, ctx, from?, to?)`: the cells of rows `from..to` (all of them when left out).
- `empty_columns(cols, rows, ctx)`: which columns are empty in every row, from the values, without making cells; a
  column a transformation can fill from nothing (a rule whose match succeeds on empty text) is made row by row.
- `cells_ctx(config, look, now, offsets)`: the cells' context from the taskrc as parsed (`taskrc::Config`) and
  `settings.json`'s appearance. The terminal app calls it in step 1; the web and the phone, which build theirs by hand
  today, move to it in step 2.

**The terminal app's input (step 1).** Nothing written by hand:

- `tc_core::export::read(json, pending, clock) -> Vec<Facts>`: `task export` read as `import` reads it (its dates,
  annotations, UDAs beside the rest), with `blocked` and `blocking` as `task` works them out from the pending tasks
  (`pending` is `+PENDING export`, which the app already reads; a report's own rows are not enough, since a task can
  be blocked by one the report leaves out). `cells::Row` is then made from `Facts` the way `_rows` makes it.
- The taskrc from `task rc._forcecolor=on _show` (without it `task` says `color=off` to a pipe).
- Row colours from `Rules::style_for`; `row_styles` and its extra `task` run per refresh go.
- `model::row` and `model::ctx` go; pills draw `look`.
- The parity test (`crates/tui/tests/colour_parity.rs`) moves onto `export::read`, its conversion code dropped.

**Tests that run one table through all three.** A fixture in `crates/tc-core/tests/fixtures/view/`: an `export`, a
taskrc, a `settings.json` with every kind of transformation and a UDA with values, and the cells the engine must make
from them (checked in, regenerated by a flag). The engine's test checks the cells; the web's (Vitest), the phone's
(`:shared:testDebugUnitTest`) and the terminal's tests draw the fixture's table and check each cell's text and roles
reach the drawing, and that `ROLES` is mapped in full. A front end that reads the taskrc for a colour or computes a
pill's hue fails a test (a grep test over the drawing code, as the keymap's drift test does).

**Sizes.** The Worker does not make cells: untouched, checked. The browser engine measured before and after each
step.

## Acceptance criteria

In the order they move: tables, then the task's details, then Kanban cards.

- [ ] A table cell carries its shown form, its actual value and its styling roles, from one function in `tc_core`, for
      the web, the phone and the terminal alike.
- [ ] No front end works out a pill's colour, a row's colour, a cell's icon or how a transformation applies; each
      only maps the engine's roles and icon names to its medium.
- [ ] The terminal app passes the engine nothing written by hand: its input is `task export` and the taskrc as `task`
      gives them.
- [x] The terminal's row colours come from `tc_core::color`, and match the real `task`'s for the same tasks and taskrc
      (a test against `task`'s own colours on a scratch `TASKRC`).
- [ ] The task's details are view-only on every front end: the same fields, shown text, values and roles from
      `tc_core`.
- [ ] Kanban cards are view-only on every front end, the priority ribbon on each in the taskrc's
      `color.uda.priority.*`.
- [ ] Tests: one fixture (tasks, a taskrc, settings.json with every kind of transformation and a UDA with values) run
      through each front end's table code gives the same cells; a test fails when a front end computes what the
      engine gives.
- [ ] Docs: `docs/architecture.md` (who decides what a component shows), `AGENTS.md` (the layer-2 rule as amended:
      read-only components are decided in `tc_core`).
- [ ] Size: the browser engine measured before and after (no limit, but reported); the Worker untouched.

## Open questions

## Implementation notes

Filled in while building: what was done, where, anything that differed from the design and why, sizes measured, and
what is left. Dated entries, newest last.

**2026-12-01, measured before any building.**

- *Colours against the real `task` 3.6.0* (`crates/tui/tests/colour_parity.rs`): 30-odd tasks covering due, due
  today, overdue, active, tags, projects and sub-projects, keywords, priority, blocked and blocking, recurring,
  scheduled, until, UDAs with and without a value, `nocolor`, completed, deleted and waiting; under three taskrcs:
  rules of every kind merged; merging off with a precedence of our own, case-insensitive keywords, a project named by
  its start, `.none` rules and colours of every form; and `include dark-256.theme`. `tc_core::color` gives every row
  the colour `task` gives it. No gap in the engine. Two things the terminal's glue must do (step 1): `task _show` says
  `color=off` when it writes to anything but a terminal, so the taskrc is read with `rc._forcecolor=on`; and `tc_core`
  has no reader of `export` JSON (the hooks' reader takes seconds, and the UDAs under `uda`), so the test converts for
  now.
- *Cost of a table* (`format_cells`, as the web and the phone call it; 10 columns, uroybd's 7 transformation rules, a
  UDA with values; median of 15). In the web's engine (WebAssembly, under Node, this Mac): 100 rows 2.3 ms, 500 rows
  9.0 ms, 2000 rows 34.9 ms; the answer about 0.5 KB a row (999 KB at 2000), `JSON.parse` 3.7 ms at 2000. Natively
  (what the phone runs; this Mac): 500 rows 4.4 ms, 2000 rows 18.6 ms, of which writing the JSON is 0.4 and 2.4 ms. A
  role list and a value on every cell: the answer 55% bigger (1545 KB at 2000), `JSON.parse` 4.5 ms instead of 3.7;
  natively about 1.3 ms more to write. The time is the per-row work done today, not the size of the answer.

**2026-12-01, the cost at scale, decided with uroybd.** A table need not be formatted whole: rows are independent, so
step 2 formats the rows shown (above), which keeps a first screen to about 50 rows (under 2 ms on the web, about
1 ms natively) whatever the table's size. That also settles the phone's UI thread (it formatted every row there).
Parallelising was weighed and dropped: the transformations are about a third of a table's time (6 of 18 ms at
2000 rows natively; the Jira rule, with its condition, 4.6 ms of it), threads in the browser's WebAssembly need
cross-origin isolation the static flavour on GitHub Pages cannot have and cannot wait on the page's thread, and the
phone's gain would be smaller than formatting only what is shown.

**2026-12-01, step 1 built (the terminal app's input).**

- `tc_core::export`: `read` (and `task` for one already parsed) turns `task export` into `Exported` (the engine's
  `Facts`, with the id and urgency `task` gave): dates by `from_iso`, a date UDA as its stored seconds, a number
  without trailing zeros, `depends` as 2.x wrote it too, `waiting` read as the stored `pending`. `WorkingSet` (from
  `( status:pending or status:waiting or status:recurring ) export`; `+PENDING` leaves out waiting tasks and
  recurring templates, which TaskChampion's dependency map counts) sets `blocked` and `blocking` as TaskChampion does
  and makes the `cells::Row` as `_rows` does (`pending_deps` counts dependencies in the working set).
- `tc_core::cells`: `Row::of` (from `Facts`) and `Ctx::of` (from `taskrc::Config` and the appearance), replacing the
  terminal app's hand-built `model::row` and its JSON `model::ctx`.
- `crates/tui/src/model.rs`: `report` reads through those; `load_config` reads `rc._forcecolor=on _show` (else
  `color=off`); rows are coloured by `Rules::style_for`, drawn by `theme::engine` (pulled out of `style_with`).
  `row_styles` is gone, and with it one `task` run per refresh (the working-set export replaces `+PENDING _uuids`).
- Tests: `export::tests` (the reader; blocked and blocking against TaskChampion's rule), `model.rs`'s tests on real
  UUIDs through the reader, and `crates/tui/tests/colour_parity.rs` now compares `model::report`'s own colours with
  `task`'s (its copy of the old ANSI query is the reference) under the three taskrcs: all match.
- Departure: the proposal put "pills draw `look`" in step 1; `look` is a cell field, so it moves to step 2 with the
  rest of the cell's growth, which keeps step 1 to the terminal app.
- Docs: `docs/using/terminal.md` (Colours), `docs/architecture.md` (the terminal app), `AGENTS.md` (its map line and
  "The terminal app").
- Sizes: the browser engine 4,218,308 bytes (1,258,413 gzipped) against 4,218,343 before: nothing in it calls the new
  code. The Worker does not either.
- Checks: `npm run format`, `npm run lint`, `cargo test` (1340), `npm --prefix web test` (1074), `npm run check`,
  the scripts' tests, both wasm checks, `mdbook build docs`: all pass. Kotlin not run: nothing it calls changed.
- Left: the criterion "the terminal app passes the engine nothing written by hand" holds for its tables; its task info
  (`info.rs`) still reads `export` itself, which step 3 moves. Next: step 2.

**2026-12-01, step 2a built (the engine's cells grow).** Step 2 is committed in parts: (a) the engine, (b) the
terminal draws from it, (c) the web, (d) the phone, (e) `cls` and `choice` go and one fixture holds every front end
to the same cells.

- `tc_core::cells::Cell` gains `value` (the stored value where it differs from `text`: a date's seconds, the whole
  uuid under a short one, the urgency unrounded), `empty`, and `look` (`roles`, and `style`: the taskrc's own for the
  last role it sets, from `Ctx`'s new `colors`, which `Ctx::of` fills with `color::palette_for_page`). `ROLES` lists
  every role. Roles given: a pill `uda.<name>`, `uda.<name>.<value|none>`, `choice.<n>|choice.other`; priority
  `uda.priority`, `uda.priority.<P>`; urgency `urgency`, `urgency.<low|mid|high|crit>`; `dim`; `multiline`.
- `empty_columns` (and the helper of that name): which columns are empty in every row, a column's cells made only
  until one shows something. `format`'s `empty` now counts a pill's words too (a filled pill with no value and only
  its words was counted empty).
- Departures: `segment.dot` dropped from the roles (the dots are drawn inside a project's parts, not a cell's style);
  `cells_ctx` waits for step 2c, where the web first needs it.
- Decided with uroybd: Taskwarrior's built-in colours count as the taskrc's (`color.uda.priority.H/M/L` are
  `color255`, `color250`, `color245` by default), so a priority cell carries them, as the web already draws them.
  "Taskwarrior default" stays the default theme (since `a5095c1f`, so rows match the real `task`); "Meghnaad", with
  its own priority colours, is a choice in the picker.
- Checks: format, lint, `cargo test` (1343), web tests (1074), `npm run check`, Kotlin `:shared:testDebugUnitTest`
  (513): all pass.

**2026-12-01, step 2b built (the terminal draws from the look).** `Look::choice` (is it a pill, at which place) and
`Look::is` in `tc_core::cells`. The terminal's table draws a pill with `theme::pill_style(look)`: the taskrc's colour
(its foreground, else its background, or the background when inverse, as the web takes it; before, a background-only
colour was ignored here), else its place's colour, grey for `choice.other` and under `mono`; and `dim` from the role.
`theme::choice` stays for the task info and the Kanban cards until steps 3 and 4. Checks: format, lint, `cargo test`
(1344).

**2026-12-01, step 2c built (the web draws from the look, the rows drawn only).**

- `web/src/lib/format.ts`: the context sends the taskrc's `colors`; `formatRows` makes the cells of the rows drawn
  (the `lazyRows` window: 200, then 300 more at a time), each row once, kept per table and dropped when its settings
  or columns change; `emptyColumns` asks the engine which columns are empty in every row; `pillPlace` and
  `roleClasses` read the look (`uda.priority.H` is the existing `pri-h` class, `urgency.crit` `urg-crit`, `dim`,
  `multiline`).
- `colors.ts`: `hueOf` (a taskrc colour as one hue, shared with the charts' value colours) and `pillColor`;
  `ChoicePill` takes a `look`, its old props kept for the task's details and Kanban cards until steps 3 and 4.
- `ReportTable`, `ReportRows`, `ReportCell`: a table's cells are no longer worked out for every row up front; a cell
  that is not a pill takes `look.style` as its colour (as the priority cell did from the config), a pill draws its
  own; `blank` is the engine's `empty`.
- Moved to 2e: the web building its cell context from the engine (`Ctx::of`) rather than by hand. It rewrites the
  hand-made contexts of several web test files, which 2e's shared fixture replaces anyway, and is the same change
  for the phone.
- Checks: web tests (1079), `npm run check`, `npm run lint:js`.

**2026-12-01, step 2d built (the phone draws from the look, the rows reached only).**

- `Format.kt`: `Cell` gains `value`, `empty`, `look` (`CellLook`, with `pillPlace`, `has` and `after` to read it);
  `Ctx` sends the taskrc's `colors` (`Store.cellCtx` fills them). `rowCells` makes a row's cells when a screen reaches
  it, with the next ones not made yet, `CHUNK` (100) at a time, each row once, for the last six reports;
  `shownColumns` asks the engine's `empty_columns`; `firstCells` (the first chunk) is what a wide table's column
  widths are measured from. `tableOf` and `cellsOf` are gone.
- `BoardColors.kt`: `hueOf` (shared with the value colours) and `pillColor`; `ChoicePill` has a form drawn from a
  look, the old one kept for the task's details until step 3.
- `ReportTable.kt` and `TaskCard.kt` (a report's rows as cards): the tone of a priority, an urgency band or a quiet
  value from the roles, a pill from the look, the priority's wash from `look.style` (the same `color.uda.priority.*`
  it read from the config), `multiline` from its role. Nothing on screen changes.
- Checks: Kotlin `:shared:testDebugUnitTest` (515) and `:androidApp:assembleDebug`.


**2026-12-01, step 2e, first part: every front end's cells are made in the engine's context.**

- `cells::Ctx::of` takes the report shown, whose own `dateformat` comes before `dateformat.report`; an empty
  `recurrence.indicator` is none. `cells::View` is what the web and the phone now send for `format_cells` and
  `empty_columns`: the taskrc as the engine parsed it (the config's `config`), the report, the transformations,
  `idFallback` and the clock; `cells::Given` reads either that or a context made already (what the engine's own tests
  and the old callers send), so no front end builds its dates, indicators, journal or colours by hand any more.
  `ReportDef::name` defaults, as the config sent back has it only as the key.
- Web: `ReportTable.svelte` sends `config` and `report` (its `formatFor` and indicator reading gone). Phone:
  `Store.cellCtx` the same; the config is sent with its defaults encoded. The terminal passes the report to `Ctx::of`.
- Tests: the engine reads a view (`a_view_is_made_into_the_context_every_front_end_shares`); the web and the phone each
  check a report's own `dateformat`, Taskwarrior's default priority colour and a choice's place through it.
- Left for the second part: the shared fixture, and removing `cls`/`choice` once steps 3 and 4 move the details and
  the Kanban cards off them.

**2026-12-02, step 2e, second part: one fixture through every front end's table.**

- `crates/tc-core/tests/fixtures/view/`: `export.json` made by the real `task` 3.6.0 (imported with fixed times on a
  scratch taskrc, then exported), its `taskrc` (UDAs with values, a report with its own `dateformat`, colour lines),
  `settings.json` (version 7: trim, truncate, regex, case, an affix, an affix under a condition, `idFallback`),
  `view.json` (the report, the clock pinned, the tasks the condition matched) and `expected.json` (the columns, the rows
  read from the export, the taskrc as parsed, the table), written by `UPDATE_VIEW_FIXTURE=1`.
- Engine (`tests/view_fixture.rs`): the cells are the checked-in ones; every pattern of `ROLES` is among them and every
  role among them is in `ROLES`; every kind of transformation shows; the settings need no migration. The helper
  `cell_roles` gives `ROLES` to the front ends.
- Terminal (`crates/tui/tests/view_fixture.rs`): its columns (now the engine's `run::describe_columns`, with kinds and
  Taskwarrior's labels), its context (`model::ctx_in`, the zone given), the export read as it reads `task export`: the
  same rows and cells; `theme::CELL_ROLES` says how each role is drawn; the table's drawing (`is_pill` to
  `report_table`) reads nothing of the taskrc.
- Web (`viewFixture.test.ts`): `formatTable` makes the same cells; `CELL_ROLES` in `format.ts` matches `cell_roles`;
  `ReportTable` renders every cell's words, role classes and pills; the table's three components work out no colour.
- Phone (`ViewFixtureTest.kt`): `parseSettings`, `Ctx` and `formatTable` make the same cells; `CELL_ROLES` in
  `Format.kt` matches; every pill has its colour; `ReportTable.kt` and `TaskCard.kt` work out none.
- The grep tests leave out one thing by name, the priority ribbon of a report's card (`ribbon` in `ReportRows.svelte`,
  `stripe` in `TaskCard.kt`), which still reads `color.uda.priority.*`: step 4 takes it from the engine and removes the
  exception. The fixture criterion is ticked then.
- A gap the fixture found, fixed in the engine: a transformation whose result is plain text (trim, truncate, a case, an
  affix) on a description, an annotation or a free-text UDA was not shown; the cell kept what was stored. Now its
  `text` is the result and `value` what is stored (`shown_as` in `cells.rs`, with a unit test).
- Size: the browser engine 4,284,836 bytes, 1,280,563 gzipped (1,258,413 before step 2c; the taskrc's reader for the
  view the web sends back, and `cell_roles`). The Worker is untouched.
- Left: step 3 (the task's details; the terminal's info still colours a choice from the taskrc), step 4 (Kanban cards,
  the ribbon), then `cls` and `choice` go.
