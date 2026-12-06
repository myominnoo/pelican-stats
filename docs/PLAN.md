# Pelican Stats — Upgrade plan (proposal, not implemented)

Written in ASD-STE100 style: short sentences, one instruction per sentence.
Status: owner approved. Sections 6 and 7 are the current decisions; they replace earlier [S] notes where they differ. Not implemented yet.

## 1. Stata commands on an R engine
- The user types Stata commands. Our parser reads Stata syntax: `cmd varlist [if] [in] [weight] [, options]`.
- Statistics and maths go to R. Do not write statistics in Rust.
- Other commands (data management, macros, loops, display, file and log commands) run in our own code.
- If a Stata feature has no R equal, write our own code (in R first, Rust only for the interpreter).
- **[S]** Define "full features" by a coverage list: command, options, status (done / partial / missing), test. Ship by tiers: tier 1 = top 50 commands; tier 2 = ado language; tier 3 = Mata (largest gap, plan last).
- **[S]** Match Stata results, not only R defaults. Example: Stata `regress` and R `lm` differ in robust standard errors (HC1), `tabulate` and `summarize` differ in percentiles and variance. Each command maps to one wrapper in our R package `pelican` that applies Stata conventions.
- **[S]** Golden tests: run the same do-file in Stata (owner's licence) and in Pelican Stats. Compare numbers to a set tolerance. This is the proof of "full features".
- **[S]** Keep stored results: each wrapper returns `r()` / `e()` values, so ado files and later commands can use them.
- Read and write data with `rio` (owner decision 2026-12-05): .dta, .sav, .xlsx, .csv, .rds and more; labels kept (rio uses haven). Extra formats (Parquet, ODS, JSON) are added one at a time at a fixed version; rio never installs add-ons by itself.

## 2. R runtime (pinned and isolated)
- Check whether the user has the exact R version. If not, download it at first start, with the packages.
- **[S]** Always use a private R in the app's own folder, also when the user has the same version. The user's site library and `.Rprofile` can change results. Start R with `--vanilla` and a private library path. This is the sandbox.
- **[S]** Lock packages with `renv.lock`. Download binaries from a fixed Posit Package Manager snapshot date. Do not compile on the user's computer.
- **[S]** Check every download with a SHA-256 checksum. Show progress. Allow retry and offline install from a file (for clinics or networks without internet).
- **[S]** Store each runtime by version (`runtimes/R-4.x.y+snapshot-date/`). Old projects keep the runtime they were made with. Upgrades are explicit.
- **[S]** Write R version, package versions and snapshot date into every log, report and saved workflow.
- **[S]** Licence note: R is GPL. Downloading it at first start (not bundling) keeps our app licence free.

## 3. AI with a procedure registry
- Keep a registry of ready-made procedures: analyses, workflows, publication-ready tables and graphs.
- The AI selects entries and fills arguments. It does not write R from scratch.
- Two run modes: approve each step, or run all.
- **[S]** Each entry: id, title, Stata command, R wrapper, typed arguments, checks (e.g. "outcome must be binary"), output kind, example prompts, version.
- **[S]** "Run all" still checks arguments against the data before each step. It stops on an error or on a failed assumption check. It shows a summary at the end.
- **[S]** Never send raw data to the AI by default. Send only variable names, labels, types and summaries. A setting allows more, with a clear warning.
- **[S]** Every AI action becomes a normal command in History and the do-file. So AI work is reproducible without the AI.
- **[S]** Fallback: if no entry fits, the AI may propose free code only in a separate "draft" mode, shown and never run automatically.

## 4. Visual workflow (node board)
- ComfyUI-style board. Each box has properties, inputs and required arguments.
- Each board makes the R code, with session info. The whole workflow can be saved.
- **[S]** One registry entry = one box type. Ports are typed: dataset, variables, model, table, graph, report. Wrong connections are refused.
- **[S]** Save as one project file with three views kept in sync: the board, the Stata do-file, the R script. Edit in any view.
- **[S]** Cache each box output. Rerun only boxes after a change.
- **[S]** Export: R script + `renv.lock` + session info, so a person without Pelican Stats can rerun it.
- **[S]** Start with a minimum set: Load → Clean → Model → Table/Graph → Report.

## 5. Order of work
1. R runtime and bridge (persistent R process, JSON messages).
2. `pelican` R package with Stata-convention wrappers; move current commands; golden tests.
3. Coverage list and tier-1 commands.
4. Registry; connect menus and AI.
5. Tables, graphs, reports.
6. Ado interpreter.
7. Node board.

## 6. Owner decisions (2026-12-05)
- Proof: keep the coverage list. Run Stata-vs-Pelican benchmarks; track results over time (pass/fail, max difference, run date, versions).
- R: always the private R with pinned packages. The build makes two installers (owner decision 2026-12-05):
  1. "Full": the R installer is packaged inside the app installer. No download for R.
  2. "Download": the app installer downloads the pinned R during installation, with a checksum check.
  In both, packages install from the lock file. If R is still missing at first start (for example the download failed), the app offers download or "install from file".
- Projects store R version and exact package versions.
- AI privacy: strictly metadata (names, labels, types, summaries) by default. Only a setting can change this.
- AI record: every AI action is saved as R and/or Stata commands.
- Board: plan only. Revisit later.
- Reports: Quarto.
- Tier 1: commonly used commands.
- Mata: translate into our interpreter (see 7).

## 7. Accepted additions (owner approved 2026-12-05)
- Installer: two builds, "Full" and "Download" (see section 6). Note: packages still download unless binaries are bundled; for full offline, bundle binary packages too. Bundling R means GPL notices must ship with the app.
- Use `renv.lock` (not a custom JSON). It already stores exact versions and sources. One lock per app release; projects copy it.
- Quarto: pin the Quarto version too and install it the same way as R.
- Benchmarks: one do-file per command with fixed example data; store expected Stata output in the repo; run in CI on every change; tolerance per value (e.g. 1e-6 relative); a dashboard of pass rate per tier.
- Define "commonly used": take the top commands from the owner's own do-files plus a public list; freeze tier 1 at about 50 commands with their main options.
- Metadata summaries can still reveal people (e.g. min/max of a rare group). Default: no value lists, no min/max for ID-like or date-of-birth variables; small counts (<5) hidden.
- Mata: do not clone Stata code. Write our own Mata interpreter: parse Mata syntax; run matrix maths in R (base matrices, `Matrix`); map common Mata functions (st_data, st_view, st_store, st_matrix, invsym, cholesky, optimize, moptimize) first. Full Mata (compiled .mo libraries, pointers, classes, structs) is very large; plan it as tier 3 and measure coverage the same way as commands.
- Results not identical by design (random numbers, optimizer paths): document each and set a seed rule so runs repeat inside Pelican Stats.

## 8. R speed and latency (plan)
Goal: a command answers as fast as Stata's for normal data. Rules:
1. Start R once, at app start, in the background. Keep it open. Never start R per command (a cold start is about 0.2–1 s; with packages loaded, more).
2. Load the common add-ons (haven, later data.table) one time at start-up, while the user reads the window.
3. Keep the dataset inside R. Send only the command and get back only the printed result and a small summary (variable list, counts). Never copy the whole dataset between the app and R for each command.
4. Talk over a local pipe (stdin/stdout) with short line-based messages. A round trip is under 1 ms; the time is the calculation itself.
5. Run each command on a background thread. The window never freezes. Long work shows progress and a Cancel button (interrupt R, keep the session).
6. Large data: use `data.table`/`arrow`/`vroom` for reading (task later); use the Data Editor with paging, so only visible rows come from R.
7. Measure: a benchmark per command (C3) also records time; a slow command is a bug.
Expected latency: start-up 1–2 s one time (hidden behind the window); simple commands (summarize, tabulate on ~100k rows) ~5–50 ms; model fitting depends on the data, like in Stata.

## 9. Example data (owner decision 2026-12-05)
`sysuse` loads the classic low birth weight study (Hosmer & Lemeshow; MASS::birthwt, Baystate Medical Center 1986, 189 mothers), with variable and value labels (`bench/data/make_lowbwt.R`). Also shipped: `sysuse infert` (infertility after abortion, matched case-control, Trichopoulos 1976; datasets::infert, 248 women; `bench/data/make_infert.R`). Later candidates: survival::pbc or survival::lung (survival), NHANES (large data).

## 10. Many datasets in memory (owner request 2026-12-05; ASD-STE100)
Requirement, rewritten:
1. Pelican Stats keeps many datasets in memory at the same time (like R). Stata keeps only one.
2. One dataset is the active dataset. Commands use the active dataset.
3. A "Datasets" panel shows above the History panel.
4. The panel shows each dataset as a tree. The active dataset is at the top.
5. Expand a dataset to see its variable names.
6. The Variables panel, the Properties panel and the Data Editor show only the active dataset.

Suggestions [S]:
- Each dataset has a short name (the file name without the extension, e.g. `lowbwt`). Rename is possible.
- Click a dataset name to make it active. Double-click a variable to put its name in the command box (same as the Variables panel).
- Show the size beside each name: variables × observations. A dot shows unsaved changes.
- Commands (Stata style, new): `frame list` (show datasets), `frame change <name>` (make active), `frame copy`, `frame drop <name>`, `frame rename`. Stata 16+ has "frames" with these words, so Stata users know them. `use` and `sysuse` load into a new dataset; they do not replace another dataset.
- In R, all datasets are in one list (`pelican_frames`); `pelican_data` is the active one. R code can use every dataset by name.
- The History panel records `frame change` lines, so a do-file replays the same steps.
- Memory: each dataset stays in R only (not copied to the app) when it is not active. Only the active dataset has a copy in the app for the panels. This keeps memory low for large data.
- Close the panel or make it smaller with the same resize handle as the other panels.
