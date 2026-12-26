# AGENTS.md — Pelican Stats

A small desktop statistics app (Rust, eframe/egui 0.29) inspired by how Stata works: one command language, a Results log, History, Variables/Properties panes, a Data Editor and simple graphs. It is an independent rebuild: no Stata code, data, names or artwork are copied.

## Layout
- `src/main.rs` — window, panes, toolbar/menus, Data Editor, Graph window. Without a window: `--do file.do`, `--setup`, `--setup-reports`. `--screenshot <png> [command ...]` runs the commands, saves a picture and exits (`ai {plan}` as a command shows the AI steps card).
- `src/commands.rs` — command parser (`cmd args [if exp] [in a/b] [, opts]`, abbreviations), the built-in commands and the few that also work without R (`WITHOUT_R`).
- `src/rcmd.rs` — the commands that run in R (`COMMANDS`); `runtime/pelican/*.R` holds one `pelican_command()` for each. Add a command: write it there, add its name in `rcmd.rs`, a row in `bench/coverage.csv` and a test or benchmark.
- `src/rbridge.rs` — the private R process; `src/jobs.rs` — commands on a background thread, Stop.
- `src/ado.rs` — do-files: macros, loops, programs, `syntax`, stored results, `.ado` files.
- `src/mata.rs`, `runtime/pelican/mata.R` — Mata translated to R.
- `src/report.rs` — `report using`, through Quarto. `runtime/pelican/graphs.R`, `publish.R` — graphs, Table 1, model tables.
- `src/registry.rs`, `registry/procedures.json`, `src/ai.rs`, `src/ai_run.rs` — what Ask AI may propose, and its steps.
- `src/runtime.rs`, `src/packages.rs`, `src/setup_ui.rs` — install and check R, the pinned add-ons and Quarto.
- `src/expr.rs` — expression language for `generate`/`replace`/`if`/`display`.
- `src/data.rs` — dataset, CSV in/out, built-in example data, distributions, matrix inverse.
- `bench/` — benchmarks against Stata (`summarize`) and R's own functions (the rest); `coverage.csv` lists every command and what is missing.
- `MECHANICS.md` / `mechanics.json` — rules taken from the original, with function addresses; keep both in sync.

Build: `cargo build`. Self-check: `cargo run -- --screenshot shots/now.png` (shots/ is ignored).

## Reference: the original install at /Applications/Stata (read-only)
- `StataMP.app/Contents/MacOS/StataMP` — native core (~35 MB, x86-64 Mach-O). Built-in commands (`summarize`, `regress`, `tabulate`, `generate`…) live here; output-printing functions found so far:
  - `sub_10098dd60` summarize, detail (Percentiles / Smallest / Largest / moments; `%11.0gc`, `%11.0fc`)
  - `sub_1007df2c0` estimation header (`Number of obs   = ` at column 50, count width 10)
  - `sub_100946ec0` tabulate chi2 (df = (r−1)(c−1), also LR chi2)
  - Find more with string search on the exact output text, then follow references. Pseudo-C is register-level; arithmetic is hard to read.
- `ado/base/<letter>/` — Stata's own ado-files (`*.ado` readable source for many commands, e.g. `t/ttest.ado`, `r/regress.ado` wrapper), help (`*.sthlp`, lists stored results such as `r(p1)…r(p99)`, `r(Var)`), dialogs (`*.dlg`). Best place to learn command syntax and options.
- `docs/*.pdf` — the manuals (d = data, g = graphics, gs* = getting started, fn = functions…). Use for formulas in "Methods and formulas" sections.
- `auto.dta` — vendor example data. Do not copy it; Pelican Stats ships its own synthetic `sysuse` data.
- `stata.lic`, `isstata.140` — licence files. Never read, copy or commit them.

## Pelican suite: Pelican Down
Pelican Stats is part of the Pelican suite with **Pelican Down**. Its source code is at `/Users/myominnoo/Documents/GitHub/pelican-down` (read-only; do not change it from here).
1. When the owner says "pelican-down", read that source code.
2. Make the UI, UX, visual theme, fonts, font sizes and app layout of Pelican Stats the same as Pelican Down. Start with `src/look.rs` (palette, type scale, controls) and `src/chrome.rs` (title bar, side list, layout).
3. When Pelican Down and `docs/DESIGN.md` differ, follow Pelican Down. Then update `docs/DESIGN.md`.
4. The look code is Pelican Down's own `src/look.rs`, compiled into this app with `#[path = "../../pelican-down/src/look.rs"] mod look;` (no copy). The build needs the pelican-down repository beside this one. `mod platform` in `src/main.rs` gives it our icon. To change the look, change it in Pelican Down (ask the owner first; it changes both apps).

## Interface design (source of truth)
**`docs/DESIGN.md` is the source of truth** for design principles, visual theme, UI/UX, fonts, font sizes and layout. Follow it for all interface work; when code differs, the doc wins. Update the doc first when the owner asks for a design change. `docs/craft-anything-design.md` is background only.

**`docs/PLAN.md`** holds the agreed upgrade direction (Stata syntax on an R engine, pinned R runtime, AI command registry, node workflow). Follow it for new features. **`docs/TASKS.md`** is the step-by-step tracker. Implement the tasks one by one; never do several at once:
1. Do only the next unchecked task, in order.
2. Keep to its limits (3 files or fewer, approximately 150 lines; no refactor mixed with features).
3. Run its verification command. It must pass.
4. Mark it [x] in docs/TASKS.md and set the next action.
5. In the reply, tell the owner where to test it and how, in plain words: where to look in the app (for example "status bar, bottom right") and what to do or expect, plus the test command. If nothing is visible in the app yet, say so and say which later task makes it visible.
6. Commit after each task (owner standing permission). Stage only the task's files and its tracker/doc updates; never stage Craft Anything records (craft.json, feed.json, usage.json, build-activity*.log, agent-session.jsonl, inbox/, checks/, capture/, attachments/, investigation.cany/, pinned/, shots/) or secrets. Message: `<task id>: <short summary>`.
7. Push to `main` after a major task is complete: the last task of a phase (A, B, C, ...) or a task the owner calls major. Check first which workflows the push triggers; watch them with `gh run watch`.
8. Stop. Wait for the owner to say "proceed" before the next task.

- Applied in `apply_theme` and `install_fonts` (`src/main.rs`): Studio Light palette, accent #1659C4, danger #B3261E; Figtree (interface) and JetBrains Mono 12.5 pt (results/commands), embedded from `assets/fonts/` with their OFL licences.

## Reference: Craft Anything source at /Users/myominnoo/Documents/References/craft-anything-main (read-only)
The tool that builds and checks this project (Rust workspace, egui UI). Useful places:
- `AGENTS.md`, `CLAUDE.md`, `docs/` — its own conventions and docs.
- `crates/ui-egui/src/theme.rs` — its egui theme. Fonts: **Figtree** (variable, proportional UI) and **JetBrains Mono** (monospace), embedded from `assets/fonts/`; extra script fallbacks (e.g. Nanum Gothic, BIZ UDPGothic).
- `apps/craft-anything-web/src/viewer.rs` — web viewer, uses **DM Sans** (Regular/Bold).
- `crates/engine/src/tools/` — tool implementations (reports, website capture…); `crates/ai/src/rebuild/` — the rebuild/check loop.
- Licensed MIT/Apache-2.0; its fonts are OFL. Copy nothing without keeping their licences.

## Code review: lean, efficient, fast
Do this review before each push, and when the owner asks.
1. Read the whole codebase. Do not read only the changed files.
2. Remove code that is not used. Remove duplicate code.
3. Keep each function short. Give each function one job.
4. Do not do slow work in the frame loop. Do file, network and R work on a background thread. Calculate values one time and keep them (cache).
5. Do not copy large data when a reference is sufficient.
6. Add a dependency only when it removes much of our own code. Remove dependencies that are not used.
7. Make the release build small and fast (`cargo build --release`).
8. Keep refactor changes separate from feature changes (one commit each).
9. Run `cargo clippy` and `cargo test`. Make sure that both pass.
10. Write the findings and the changes in the commit message.

## Rules for future work
- After every completed change, summarize what changed, where to check it in the app, how to test it, and what comes next. Use plain words for the non-coding owner.
- Write our own code from the rules; never paste decompiled code or Stata text/help into this repo.
- Mark any formula not confirmed from the binary, ado-files or manuals as `estimated` in mechanics.json.
- Ideas next: a do-file editor; Stata values for the benchmarks (E4).
