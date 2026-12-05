# AGENTS.md — Pelican Stats

A small desktop statistics app (Rust, eframe/egui 0.29) inspired by how Stata works: one command language, a Results log, History, Variables/Properties panes, a Data Editor and simple graphs. It is an independent rebuild: no Stata code, data, names or artwork are copied.

## Layout
- `src/main.rs` — window, panes, toolbar/menus, Data Editor, Graph window, `--screenshot <png>` mode (draws ~120 frames, saves, exits; window opens without focus).
- `src/commands.rs` — command parser (`cmd args [if exp] [in a/b] [, opts]`, abbreviations) and every command's output.
- `src/expr.rs` — expression language for `generate`/`replace`/`if`/`display`.
- `src/data.rs` — dataset, CSV in/out, built-in synthetic example data, distributions (t, F, chi2), matrix inverse.
- `MECHANICS.md` / `mechanics.json` — rules taken from the original, with function addresses; keep both in sync.

Build: `cargo build`. Self-check: `cargo run -- --screenshot shots/now.png` (shots/ is ignored).

## Reference: the original install at /Applications/Stata (read-only)
- `StataMP.app/Contents/MacOS/StataMP` — native core (~35 MB, x86-64 Mach-O). Built-in commands (`summarize`, `regress`, `tabulate`, `generate`…) live here; output-printing functions found so far:
  - `sub_10098dd60` summarize, detail (Percentiles / Smallest / Largest / moments; `%11.0gc`, `%11.0fc`)
  - `sub_1007df2c0` estimation header (`Number of obs   = ` at column 50, count width 10)
  - `sub_100946ec0` tabulate chi2 (df = (r−1)(c−1), also LR chi2)
  - Find more with string search on the exact output text, then follow references. Pseudo-C is register-level; arithmetic is hard to read.
- `ado/base/<letter>/` — Stata's own ado-files (`*.ado` readable source for many commands, e.g. `t/ttest.ado`, `r/regress.ado` wrapper), help (`*.sthlp`, lists stored results such as `r(p1)…r(p99)`, `r(Var)`), dialogs (`*.dlg`). Best place to learn command syntax and options.
  - `ttest ..., by()` defaults to equal variances; options `unequal` (Satterthwaite) and `welch` exist — not implemented here yet.
- `docs/*.pdf` — the manuals (d = data, g = graphics, gs* = getting started, fn = functions…). Use for formulas in "Methods and formulas" sections.
- `auto.dta` — vendor example data. Do not copy it; Pelican Stats ships its own synthetic `sysuse` data.
- `stata.lic`, `isstata.140` — licence files. Never read, copy or commit them.

## Fonts
Full design notes on Craft Anything (fonts, type scale, themes, spacing): `docs/craft-anything-design.md`.

- Pelican Stats: Menlo (results/commands) and Helvetica (UI) from `/System/Library/Fonts`, falling back to egui's Hack / Ubuntu-Light (`install_fonts` in `src/main.rs`). The Stata binary names Menlo-Regular, Monaco, Helvetica and Courier.

## Reference: Craft Anything source at /Users/myominnoo/Documents/References/craft-anything-main (read-only)
The tool that builds and checks this project (Rust workspace, egui UI). Useful places:
- `AGENTS.md`, `CLAUDE.md`, `docs/` — its own conventions and docs.
- `crates/ui-egui/src/theme.rs` — its egui theme. Fonts: **Figtree** (variable, proportional UI) and **JetBrains Mono** (monospace), embedded from `assets/fonts/`; extra script fallbacks (e.g. Nanum Gothic, BIZ UDPGothic).
- `apps/craft-anything-web/src/viewer.rs` — web viewer, uses **DM Sans** (Regular/Bold).
- `crates/engine/src/tools/` — tool implementations (reports, website capture…); `crates/ai/src/rebuild/` — the rebuild/check loop.
- Licensed MIT/Apache-2.0; its fonts are OFL. Copy nothing without keeping their licences.

## Rules for future work
- Write our own code from the rules; never paste decompiled code or Stata text/help into this repo.
- Mark any formula not confirmed from the binary, ado-files or manuals as `estimated` in mechanics.json.
- Ideas next: `ttest, unequal`, `logit`, a do-file editor, reading `.dta` files.
