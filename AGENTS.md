# Working on Meghnaad

Taskwarrior 3.6.0 in the browser: a pure engine (`crates/tc-core`) that runs **in the page** as WebAssembly
(`crates/browser`, in a Web Worker, with its replica saved in IndexedDB), a Svelte 5 app (`web/`) that draws what it
returns, a small Rust → WASM Cloudflare Worker (`crates/worker`) that checks Access, holds the secret and opens and seals
versions, and the TaskChampion store: an R2 bucket or a branch of a git repository (the static flavour reaches the branch
from the page itself, with no Worker). The same engine runs natively in the Android app (`crates/android`,
`app/`), and a terminal app (`crates/tui`) drives the real `task` on the desktop. The README and `docs/architecture.md`
explain the design; this file is how to change it.

## Architecture map

The terse version of `docs/architecture.md` (which has a diagram per platform). One line per unit: path, what it is,
what calls it, what it must not do.

```text
LAYER 1: Taskwarrior/TaskChampion rules
crates/tc-core      pure Rust lib, no I/O. Engine (cli/{mod,write,lists,tables,views,dom}.rs, filter, report, recur, …),
                    sync (cloud, wire, crypto, store), replica storage (live, warm), helpers (helpers::call by name, JSON),
                    board, keymap, sortspec, request (what a request to an engine means), webapi (settings routes),
                    hooks + lua_hooks (feature "lua"). Hosts only; never knows which front end calls it.

HOSTS of tc-core (add no behaviour)
crates/browser      tc-core → WASM, run in a Web Worker. Syncs via RemoteServer → Worker /api/tc/* (server.rs);
                    hooks via POST /api/run (hooks.rs). No "lua" feature. Built to web/src/engine/pkg.
                    Feature "git" (git.rs): the static web app's engine, the branch reached from the page over fetch.
crates/browser-hooks tc-core "lua" → WASM: the static app's hook runner, loaded by the page on first use (pkg/hooks).
crates/worker       Cloudflare Worker, Rust → WASM, <1 MB gz (never grow it). auth.rs (Access JWT), session.rs
                    (derived key), store.rs (R2 ObjectStore), hooknet.rs (Lua fetch/secrets). Runs no commands.
                    Routes: /api/tc/*, /api/config*, /api/settings, /api/run, /api/hooks*, /api/secrets*, /api/health;
                    /api/setup is the one route without sign-in (names of missing settings only).
crates/android      tc-core native + JNI (jni.rs, JSON in/out, handles). engine.rs (replica, save/restore bytes),
                    s3.rs+sigv4.rs (any S3), syncserver.rs (TaskChampion sync server), files.rs+filesync.rs (settings
                    folder kept in step with bucket, never secrets), secrets.rs, net.rs, helpers.rs (re-exports).
crates/hook-shim    meghnaad-hook: the Lua script as `task` hooks (run.rs protocol, convert.rs JSON↔engine task,
                    net.rs; secrets = env vars by exact name).
crates/native-net   tc-native-net: a hooks script's request sent with ureq (timeout, no redirect, 1 MB cap), shared by
                    crates/android and crates/hook-shim. Each keeps its own secrets.

LAYER 2: front ends (send command lines, draw results; never touch the replica)
web/                Svelte 5. src/engine/ (engine.worker.ts, client.svelte.ts, persist.ts → IndexedDB, protocol.ts,
                    helpers.ts = sync helper calls on page thread), src/lib/ (store.svelte.ts + store/ = the one store, in
                    parts: base, settings, navigation, console, tasks; settingsData.svelte.ts = what
                    the settings screens read, fetched once and shared; pages.ts + lazy.svelte.ts + LazyView.svelte =
                    pages, settings tabs and dialogs loaded on demand; api.ts, route.ts Place,
                    pages, boards.ts, taskCommands.ts, review.svelte.ts, keymap.ts). Keys asset: public/keymaps/default.json.
app/                Kotlin + Compose. shared/commonMain (Store.kt, Sync.kt, screens; ports of web/src/lib with tests),
                    jvmCommonMain/NativeEngine.kt (JNI names: keep package me.utsob.meghnaad), androidMain (AndroidVault
                    = Keystore), androidApp (MainActivity, ReminderReceiver, widgets/, SyncWorker). desktopApp = preview.
crates/tui          meghnaad (crate meghnaad-tui), ratatui. Backend = real `task` 3.6.0, 3.5 also works (task.rs); tc-core for helpers
                    and tables (export::read, cells, color: spec 0042).
                    app/{mod,actions,menus,prompt,sort,keyhelp,settings_page,settings_form,taskinfo,tests}.rs,
                    settingsui.rs (Settings' pages, drawn as the map's controls), info.rs; settings.json in
                    $MEGHNAAD_CONFIG_DIR or ~/.config/meghnaad; sync = background `task sync`. Never reaches the bucket.

DATA in the store: a bucket holds salt, latest, v-<parent>-<child>, s-<version> (TaskChampion); a git branch holds
TaskChampion's git layout (meta, snapshot). Both: web/rc/* (taskrc files), web/config.json (+ rc.prev.json),
web/settings.json (taskCommands, boards, homepage, keys), web/devices/<id>.json (one device's own: homepage, keys,
reminders), web/hooks.lua (+ previous), web/hook-secrets.enc. Secrets:
Worker secrets TC_ENCRYPTION_SECRET (+ GIT_TOKEN); phone Keystore; never on a page served by the Worker (the static
flavour holds them in the browser, sealed at rest).

SHARED ACROSS FRONT ENDS via tc_core::helpers only: dates/dateformat, command-line split, completion, highlight, cells,
preview, markdown, time log, urgency names, sortspec, board, keymap. Everything else in layer 2 is ported per front end.
```

## Where a feature goes

Two layers. Ask which one the feature is about.

1. **Taskwarrior and TaskChampion** (`crates/tc-core`, carried by `crates/browser`, `crates/worker`, `crates/android` and
   the bucket). It does what the real `task` 3.6.0 CLI does, command for command: what a filter, report, date, urgency,
   recurrence, confirmation, `calc`, setting or hook means, and the sync format. Check against the real `task`; where it
   is odd, so are we. The Worker, the browser engine, the phone library and the bucket only host this layer (storage,
   sync, the secret, running hooks) and add no behaviour.
2. **UI** (`web/`, `app/`, `crates/tui`). Everything a TUI or a shell adds around `task`, and everything custom: screens, the console,
   task commands, `&&` `||` `;` chains, bulk actions, review, reminders, themes, routes. It uses the task CLI as its
   backend to our instance: it sends command lines (and `_` hidden commands, as Taskwarrior has) and draws what comes
   back. It never reaches into the replica and never re-implements layer 1.

Test: would the real `task` do this with the same command line? Layer 1. Would a person do it with a shell alias, tasksh
or a TUI around `task`? Layer 2.

- A UI feature never changes how the engine runs a command. If it needs structured data, use `<filter> export`, which
  gives Taskwarrior's own JSON, and work from that in the UI; `_rows` is fine too when it already has everything the
  screen needs. Don't add another command of our own for a screen. The existing app-only ones (`_rows`, `_history`,
  `_remind`, `_names`) stay as they are; nothing needs migrating.
- `tc_core::helpers` (a date in `dateformat`, a line split as the engine reads it, completion, a report's cells) is
  layer 1 knowledge handed to both UIs, so they never copy it. Shell-level logic does not go there, with the exceptions
  below.
- Layer 2 is per front end: the web app's logic is ported to Kotlin with its tests, not shared through Rust. Three
  exceptions, because they are pure functions every UI would otherwise write again and drift apart on: the header-sort
  helpers (`sortspec`), boards (`tc_core::board`: what a saved board means, the numbers a section shows from an
  `export`, and the grid layout) and the keys (`tc_core::keymap`: how a key is written, the user's keys over the
  defaults, which action or command a key runs in a context, the `:` commands, counts and keys of two presses), all
  reached through `helpers`. Sorting and trimming a chart's
  groups, all drawing, and what each action is called and does stay in each UI.
- The default keys are an asset, as the colour themes are: `web/public/keymaps/default.json`, fetched by the web app,
  built into the terminal app and copied into the phone's resources by `scripts/gen-lucide.mjs` (a test fails when the
  copy drifts). A new key-driven action goes there, under its front end, with a context naming its group; the engine
  holds no table of its own.
- The commands of the `:` line are described once, for people, in `web/public/keymaps/commands.json` (a summary, the
  words each takes, a longer text and `since`, the version that brought it in), carried like the default keys
  (`scripts/gen-lucide.mjs` copies it to the phone). `docs/commands.md` is made from it (`node scripts/commands-doc.mjs`;
  a test fails when it drifts), one anchor per command for the front ends to link to. The engine's `COMMANDS` keeps
  only name, shortest form and action, and a test keeps the two in step. A new command is written with
  `"since": "unreleased"`; the bump writes the version in, and a tagged release refuses one left.
- Charts are drawn by a charting library on each front end (Chart.js on the web), never by hand; the table is the one thing
  that stays ours, and the one exception is the heatmap on Android, a grid of cells (`Heatmap` in `BoardCharts.kt`), because Koala
  Plot has no plot for it. The web draws it with Chart.js's matrix plugin. The engine's `Chart` (labels and a dataset for each series, `tc_core::board::aggregate::chart`) is the
  shared contract, shaped like Chart.js's `data`: a front end maps it to its library and never computes chart data itself.

## Working from a spec

Bigger changes may come as a spec in `specs/` at the root (`NNNN-name.md`, from `TEMPLATE.md`; the index and the
statuses are in `specs/README.md`). When pointed at one:

1. Read it, the index, and any spec it supersedes or relates to. Its **Status** must be `ready` or `in progress`; for a
   `draft`, or where an **Open question** changes what you would build, ask before writing code.
2. Check it against this file: which layer it is (the test under "Where a feature goes"), and for layer 1 run the real
   `task` 3.6.0 on a scratch `TASKRC` and data directory. Where the spec disagrees with `task` or with the rules here,
   say so and ask; don't quietly follow either.
3. If **Design** is empty or `TBD`, write your proposal there and wait for a yes before building. Then set **Status** to
   `in progress` in the spec and in the index row.
4. Build to the **Acceptance criteria**, no more: anything under **Not doing** stays out, and a good idea the spec
   doesn't ask for goes under **Open questions** instead of into the code.
5. Keep **Implementation notes** current as you go (dated: what was done and where, departures from the design and why,
   sizes measured, what is left), so the work can be picked up in another session.
6. Tick each criterion only once it is verified (the checks below pass, the docs it names are updated). When all are
   ticked, set **Status** to `done` in the spec and the index. Change **Why**, **What** or the criteria only
   with the person's explicit yes to that change: show the exact wording, then apply it once they confirm it. A yes
   covers that change alone, not the next one; without it, leave them as they are.

Asked to write a spec, copy the template to the next free number, fill it from the conversation, leave what is
undecided as `TBD` or an open question, set it to `draft` and add its row to the index. Specs are working notes kept in the repository; never move
them under `docs/`, which the documentation site publishes whole.

## Before you say a change is done

Format, lint and test, in that order. CI runs the same checks and fails on any of them. `just check` runs them all
(the `justfile` at the root wraps the npm scripts for the common tasks; `just` lists them).

```bash
npm run format                # clippy --fix (the fixes it can make itself), cargo fmt (rustfmt.toml, 120 columns) and
                              # Prettier (.prettierrc.json): fixes in place. `fix:rust` is the clippy half
npm run lint                  # Rust: rustfmt check + clippy -D warnings (engine, and the Worker and browser engine for wasm32)
                              # JS/TS/Svelte: Prettier check + ESLint (eslint.config.js)
cargo test                    # engine, end-to-end command tests, sync cost, memory budgets
npm --prefix web test         # web unit tests
npm run check                 # svelte-check (types, accessibility)
node --test scripts/*.test.mjs  # the build and deploy scripts
cargo check -p tw-worker --target wasm32-unknown-unknown
cargo check -p tc-browser --target wasm32-unknown-unknown
```

`npm run lint:rust` and `npm run lint:js` run each half alone. Everything is formatted and linted, Rust and web alike:
run `npm run format` after editing any code, not just at the end.

- Clippy is clean; keep it so. Fix a warning rather than allowing it. An `#[allow]` needs a reason, written as
  `reason = "..."` (the existing `too_many_arguments` ones are for the async command functions that thread the replica
  and its context).
- The lints are set once for the workspace (`[workspace.lints]` in `Cargo.toml`, inherited by each crate with
  `[lints] workspace = true`; `clippy.toml` keeps `#[test]` code out of the panic-family lints) and CI makes every one an
  error. Beyond clippy's defaults they forbid `unwrap`, `expect`, `panic!`, `todo!`, `dbg!`, printing, and `let _ =` on a
  `#[must_use]` value in code that ships: return the error, or fall back as the function already does, and where a
  value truly cannot be missing say so with a pattern (`let Some(x) = .. else`) rather than a panic. An integration test
  file under `tests/` opens with one `#![allow(.., reason = "test code: a failure is the point")]`. To ignore a result
  on purpose use `.ok();` with a comment saying why. Add to the list when a new lint earns its place; don't remove one to
  get a change through.
- ESLint is clean too. Fix a finding rather than disabling it; a `// eslint-disable-next-line` needs a reason after `--`.
  Two Svelte rules are off in `eslint.config.js`, each with the reason beside it (`prefer-svelte-reactivity`,
  `no-unused-svelte-ignore`); don't add to that list to get a change through.
- A Svelte `{#each}` needs a key. Use something unique (an id, a name); for display-only lists whose values can repeat
  (table headers, cells, lines), key by index, because a duplicate key breaks the list.
- A bare `store.x;` inside `$effect` to subscribe to it is written `void store.x;`.
- Don't hand-format around the formatters. Markdown in `docs/` and the README is hand-wrapped and not run through Prettier.
- A change to what a table cell shows changes spec 0042's shared fixture (`crates/tc-core/tests/fixtures/view/`), which
  the engine, the terminal, the web and the phone all draw: `UPDATE_VIEW_FIXTURE=1 cargo test -p tc-core --test
  view_fixture` writes its `expected.json` anew; review that diff. A new role a cell's look can carry goes in each front
  end's `CELL_ROLES` (how it is drawn), or their tests fail.
- If a change touches sync, the Worker or crypto, also run `./scripts/interop-local.sh` (needs the `tw-s3` Docker
  container and a built Worker; see the README).

## Conventions

- **Follow Taskwarrior 3.6.0, not a lookalike.** For behaviour (filters, dates, reports, confirmations, `calc`, settings)
  read the C++ first and check against the real `task` run on a scratch `TASKRC` and data directory. Don't guess.
- **Settings follow the map.** `docs/settings-map.md` lists every setting: its page, its part, its control (switch,
  choice, input, rows, form, picker, action) and its key, for the web, the phone and the terminal at once, with what a
  front end leaves out and why. A new, moved or removed setting changes the map in the same change, and each front end
  draws it as the map says; a front end that leaves one out says why there. Don't add a settings page or a control kind
  that isn't in it.
- **Every page has an address** (`web/src/lib/route.ts`, `Place`): a new page or view adds its place, a round-trip test and a
  row in the address table of `docs/using/pages.md`, so it can be linked and the back button works.
- **Docs move with the code.** A new or changed feature updates the guide in `docs/using/`, and `docs/taskrc-support.md` for a
  setting, `docs/architecture.md` for a module, and the README if it is user-visible. Keep the Mermaid diagram identical
  in the README and `docs/architecture.md`.
- **Taskwarrior logic lives in `tc-core`**; the page only draws. The engine runs in the page (`crates/browser`); the
  Worker runs no commands and holds no tasks. The page talks to the store only through the Worker's `/api/tc/*`
  (`tc_core::wire`), or, in the static flavour, to the git branch through the forge's API (`crates/browser` feature `git`). To run commands from a shell (seeding, interop, poking a deployment) use
  `node scripts/engine-cli.mjs --api URL '<command>'`, which runs the same engine under Node.
- **Secrets never leave the Worker.** The encryption secret is only ever in the Worker (it derives the key and opens
  and seals versions; the page gets plain versions over HTTPS). The taskrc importer, `show` and `config` refuse sync and
  credential-like names and never echo their values, and `PUT /api/config/engine` refuses them too; keep tests that
  prove it passing, and add one for any new path that handles settings.
- **Mind the Worker's size.** The rule is for the Worker alone: it is compressed WebAssembly with Cloudflare's 1 MB
  limit (about 707 KB with the Lua and its network; `gzip -9 -c crates/worker/build/index_bg.wasm | wc -c`), and a
  change must not grow it without need. The browser engine has no such limit (about 1.2 MB, a quarter of it what iterative tasks brought: `rrule`, its time-zone database, `text2rrule`;
  `gzip -9 -c web/src/engine/pkg/tc_browser_bg.wasm | wc -c` after `npm run build:engine`): report its size when a
  change moves it, but don't trade clarity for its bytes. For the Worker, measure a release build before and after, and prefer reusing what
  is already compiled in (an existing `BTreeSet<String>`, `serde_json::from_slice`, the `config` line editing) over a
  new instantiation. `twiggy` on a build made in a scratch directory shows where bytes go. The builds drop the debug
  names (`KEEP_WASM_NAMES=1` keeps them); measure with them left out, as the deploy does.
- **Hooks** are user code, and not Rust: a Lua script the user edits in Settings, kept in the store and run on the Worker
  (`tc_core::lua_hooks`, behind the `lua` feature the Worker turns on; the browser engine does not carry it, and the static
  flavour loads it separately as `crates/browser-hooks`). The engine
  calls hooks through the async `HookHost`; `RemoteHooks` (`crates/browser`) is the one that asks the Worker. A hook is a
  task in and a task out as JSON, so change `task_to_json` / `task_from_json` and `lua/prelude.lua` together, and keep the
  tests in `crates/tc-core/tests/lua_hooks.rs` passing (plain `cargo test` runs them: the workspace's other crates turn `lua` on, so no separate run with `--features lua` is needed). The Lua
  must stay a sandbox: nothing in the prelude or the host functions may reach a file, or a real clock. The network and secrets
  exist only through the `Net` a host passes in (the Worker's `hooknet.rs`); the runner, not the host, enforces the
  allowlist, https, the request limits and the redaction of a secret's value, and the tests for that are `tests/lua_net.rs`.

## Releases

**Smell reviews.** A commit that fixes what a holistic code-smell review found takes the scope `smells`, with its
honest type: `fix(smells): …` for a bug the review turned up, `refactor(smells): …` for the rest (so the release notes
still group it by what it is). Nothing else uses that scope. The last such commit is the last review:

```bash
last=$(git log -1 --format=%H -E --grep='^[a-z]+\(smells\)!?:')
git diff --shortstat "$last"..HEAD -- crates web/src app
```

When you cut a release (`just release`, `just ship`), run that; at 10,000 lines added or more, remind uroybd in your
reply that a smell review is due. Don't start one unasked.

The Release workflow builds once and publishes a prebuilt package (`scripts/package-release.mjs`) to the `release`
branch and, for a tag, a GitHub release: that is what the Deploy to Cloudflare button and `npm run setup` in a release
clone use, with no Rust. Nothing user-specific may be compiled into the build (hooks, secrets and config live in the
bucket), and `setup.mjs`, `deploy.mjs` and `deploy-lib.mjs` must keep working in a release, which has no `crates/`
(`isSourceCheckout`). A new file the deploy needs at run time has to be added to `assemble`, with a test.

## Versions

One version, the root `package.json`'s: the web app's label in Settings (`__APP_VERSION__`), the Android versionName and
versionCode (`scripts/version.mjs`), the prebuilt package, and the crates (`[workspace.package]` in `Cargo.toml`, which
`meghnaad --version` and `meghnaad-hook --version` print). Cargo cannot read `package.json`, so that one copy is
written for you: `just bump [patch|minor|major|1.2.3]` (`npm version <x> --no-git-tag-version`, whose `version`
script runs `node scripts/version.mjs sync` for Cargo.toml and Cargo.lock); a script test and the Release workflow
refuse a mismatch. `just release [level] [tidy]` does the whole release: bumps, commits `chore: bump to <version>`,
tags `v<version>` and pushes both (the Release workflow refuses a tag that does not match); with `tidy` it runs `just tidy`
(lint and test) first. `just ship` takes the same arguments and deploys after.
Don't hard-code a version anywhere else. A release's notes are its commits since the previous tag, grouped by conventional
type (`scripts/release-notes.mjs`, `just notes` to preview), so a `feat:`/`fix:` subject is written for the person reading them.

## The Android app

`crates/android` is `tc-core` natively (S3 sync with its own SigV4, a TaskChampion sync-server client, the settings routes over a folder, hooks on the
phone) behind a JNI layer; `app/` is the app that loads it (below); see `docs/android.md` and `docs/building.md`. `node scripts/build-android.mjs`
builds the APK. Anything the screens need from a server must also be answered by the app (the engine's `api` call answers
`/api/…` on the phone), so a new settings route goes in `tc_core::webapi` where the Worker and the app share it. A request's meaning is in `tc_core::request`, shared with the browser engine: change it there, not in
one host. Nothing may put the bucket keys or the encryption secret anywhere a screen can read them. The few files a phone may keep
in step with the bucket (settings, hooks; never secrets) are listed in `crates/android/src/filesync.rs`, which checks what it
takes from the bucket the way the app checks what a person enters.

## The Kotlin app

`app/` is the Android app, in Kotlin and Compose (see `app/README.md`): `shared` has the engine's types and API, the
state and the screens; `androidApp` is the activity, the reminder alarm and the widgets. It loads the `crates/android`
library, so `NativeEngine` keeps its package (`me.utsob.meghnaad`) for the JNI names. The page-side rules hold here too: Taskwarrior
behaviour is the engine's, and the screens only draw what it returns; mirror `web/src/lib/types.ts` and `api.ts` when the
engine's answers change. **Never port Rust to Kotlin:** where `tc-core` already does something (splitting a command line,
writing a date in `dateformat`, `format_vague`, completion, highlighting, urgency terms, a report's cells, Markdown) call it through `tc_core::helpers` (`crates/android/src/helpers.rs` re-exports it for
JNI, and the page calls the same functions through `web/src/engine/helpers.ts`), and add a function there when a screen
needs another; only the web app's own view logic (`web/src/lib`: task commands, bulk, reminders, the screens' state) is ported,
with its tests. `./gradlew :desktopApp:hotRun --auto` (see `app/README.md`) opens a live preview of the screens. Colours the user sets in the taskrc are drawn as a subtle tint, never as full colour; the one exception is a card's ribbon down its left edge, which is only ever the priority, in `color.uda.priority.*`, on every front end. Check it with
`cd app && ./gradlew :shared:testDebugUnitTest :androidApp:assembleDebug` (build the engine for the host first:
`cargo build --profile android -p tc-android`); CI runs the same on the `kotlin-app` job. It has no formatter or linter in CI yet.

## The terminal app

`crates/tui` (the program `meghnaad`, the crate `meghnaad-tui`; ratatui) is a front end whose backend is the real
`task` 3.6.0 (or 3.5), not the engine: every read and change is a `task` command line (`_show`, `<filter> export <report>`, `_projects`, …) on the desktop's own data. It
links `tc-core` for helpers `task` has no command for (completion, the add preview, report cells) and for what a table
shows (`tc_core::export::read` reads `export`, `tc_core::color` colours the rows: spec 0042); its glue (chains, task commands, the Projects and Tags lists, the task form,
review, reminders, and boards' glue from Android's `Boards.kt`, drawn with ratatui's charts) lives in the crate, ported with the web app's tests. Syncing is `task sync` run in the background, when
the `sync` key of its `settings.json` says. It never reaches the bucket: `settings.json` is read and written in
place in `$MEGHNAAD_CONFIG_DIR` (else `~/.config/meghnaad`) and nothing else there is touched. Its tests that run `task` use a scratch `TASKRC` and `TASKDATA` and skip where `task` 3.6.0 is missing.

## Running it

`npm run dev` is the dev server: it builds the engine (`scripts/build-engine.mjs`, which needs the `wasm-bindgen` tool at
the version in `Cargo.lock` and installs it once), rebuilds it when Rust under `crates/tc-core` or `crates/browser`
changes, runs `wrangler dev --local` (8787) and Vite (5273, hot reload, `/api` proxied). `--api-port`, `--web-port` and
`--persist-to` move it. The generated engine package (`web/src/engine/pkg`) is git-ignored, formatted and linted by
nobody; `web/src/engine/tc-engine.d.ts` types it by hand, so keep it in step with `crates/browser/src/lib.rs`.
`npm run build:web` and `npm run build` build the engine first. The engine in the page does not exist under Vitest
(jsdom has no Web Worker), so `api.ts` takes the server path there unless a test mocks `../engine/client.svelte`. The page's
helpers are different: they are the engine's WebAssembly called at once from the page's thread (`web/src/engine/helpers.ts`:
dates in the user's `dateformat`), so the web tests load the built engine (`web/src/test-setup.ts`), and
`npm --prefix web test` builds it first when it is out of date (CI installs the Rust toolchain before them for this).

## The documentation site

`docs/` is also an mdBook (`docs/book.toml`, contents in `docs/SUMMARY.md`), published to GitHub Pages by
`.github/workflows/docs.yml` on a push to `main` that touches `docs/`. The pages are the same Markdown files the README
links to, so a new page or chapter goes in `SUMMARY.md` as well. Build it with `mdbook build docs` (output in `docs/book`, git-ignored)
and keep it free of warnings; a bare `<name>` outside backticks is read as an HTML tag and swallowed. The custom domain is
the repository variable `DOCS_DOMAIN` (for the sitemap) and the Pages setting.

## Running things without disturbing the person using the app

The user may have dev servers running and real tasks in them (`wrangler dev` on 8787, Vite on 5273; 5173 is an
unrelated app). Never kill servers broadly, never write test tasks into their data.

- Test anything that writes on an isolated stack: build, copy `crates/worker/build` and `web/dist` somewhere scratch,
  write a small `wrangler.jsonc` there (no `build` command), and run
  `wrangler dev --local --config <that> --port <unused> --persist-to <scratch>/state`. Stop only your own processes.
- Keep scratch files (copies, screenshots, throwaway scripts) out of the repo.
- Reads against the running server (`count`, `next`) are fine.

## Git

Don't commit or push unless asked. When asked, use a conventional message (`feat:`, `fix:`, `doc:`, `ci:`) that says what
and why, and keep a formatting-only change in its own commit.
