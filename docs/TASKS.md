# Pelican Stats — Implementation tasks (tracker)

Source: `docs/PLAN.md` (sections 6 and 7 are the decisions). Design: `docs/DESIGN.md`.
Status: Phases A, S, B, C, D, E, F, G, H and M done (2026-12-26), except E4, which needs a computer with Stata. Only `summarize` is checked against Stata; the other benchmarks are checked against R's own functions.

## Rules
1. Do one task at a time. Do the tasks in the given order.
2. Each task gives a working result that you can test.
3. Each task changes 3 files or fewer, and approximately 150 lines or fewer. If a task is larger, divide it.
4. Do not mix refactor work and new features in one task.
5. Each task has one verification command. Make sure that it passes before you start the next task.
6. After each task, update its status. Then stop and wait for the owner to say "proceed".

Status: [ ] to do · [~] in progress · [x] done. Type: F = feature, R = refactor.
Test names: unit tests sit in a `tests` module, so the full name is `<module>::tests::<test>` (example: `runtime::tests::detect`).
Checked 2026-12-26: the private R runs on a Mac without a system R (all R tests pass there). `pelican-stats --setup [installer file]` does the first-start setup without a window.
Pin: R 4.6.1 (owner decision 2026-12-05). SHA-256 values computed from the CRAN files on 2026-12-05.
"(needs R)" = the test runs only on a computer with the private R installed (`-- --ignored`).

## Phase A — Private R runtime
| # | St | Type | Task | Files | Verify |
|---|---|---|---|---|---|
| A1 | [x] | F | Write the pinned R version, download URL per platform and SHA-256 in a file. Load the file in Rust. | `runtime/r-version.json`, `src/runtime.rs`, `src/main.rs` (+ `Cargo.toml`: serde) | `cargo test runtime::tests::loads_pin` |
| A2 | [x] | F | Find R in the app's private folder only. Give the status: found, missing or wrong version. | `src/runtime.rs` | `cargo test runtime::tests::detect` |
| A3 | [x] | F | Calculate the SHA-256 of a file. Compare it with the pinned value. | `src/runtime.rs`, `Cargo.toml` | `cargo test runtime::tests::checksum` |
| A4 | [x] | F | Download a file with progress. Continue after an interruption. Check the SHA-256 at the end. | `src/download.rs`, `src/main.rs`, `Cargo.toml` | `cargo test download::tests::file_url` |
| A5 | [x] | F | Install R into `<app data>/runtimes/R-<version>/`. Do macOS first. | `src/runtime.rs` | `cargo test runtime::tests::install_fixture` |
| A6 | [x] | F | Install R from a local file that the user selects (no internet). Use the same checksum step. | `src/runtime.rs` | `cargo test runtime::tests::offline_file` |
| A7 | [x] | F | Add the "Full" option: ship R in the installer. Use the download (A4) only when the shipped copy is missing. | `packaging/macos.sh`, `src/runtime.rs` | `cargo test runtime::tests::prefers_shipped` |
| A8 | [x] | F | Start the private R with `--vanilla`, a private library and no user profile. Print the R version. | `src/rbridge.rs`, `src/main.rs` | `cargo test rbridge::tests::hello -- --ignored` (needs R) |
| A9 | [x] | F | Show a first-start screen: R status, "Install", "Install from file", progress bar. | `src/setup_ui.rs`, `src/main.rs` | `cargo run -- --screenshot shots/setup.png` |
| A10 | [x] | F | Add licence notices for R (GPL) to the app package. | `packaging/NOTICES.md`, `packaging/macos.sh` | `test -s packaging/NOTICES.md` |
| A11 | [x] | F | Make the build give two installers: "Full" (R installer inside) and "Download" (a macOS installer package that downloads and checks the pinned R during installation). | `packaging/macos.sh`, `packaging/postinstall` | `sh packaging/macos.sh --both && ls target/release/*.pkg` |

## Phase S — Pelican suite look (source of truth: Pelican Down, screenshot 2026-12-05)
Gaps found (Pelican Down → Pelican Stats today):
1. Pelican Down is on egui 0.31; Pelican Stats on 0.29. Shared look code needs one version.
2. Settings is a real OS window (traffic lights, native title) in Pelican Down; an overlay with a grey dim in Stats (the whole window turns grey).
3. Icons are drawn line glyphs (`look::glyph`, 41 names) in Pelican Down; Stats uses text symbols (⚙ ▣ R, 🗁 ...).
4. Title bar: Pelican Down is taller, app mark is the brand logo, one framed button, a divider, then a quiet page title; Stats has five framed menu buttons.
5. Segment controls (Simple/Advanced, theme): grey tile, chosen cell is a white card with bold text. Stats "Ask AI / Command" uses a blue tint.
6. Toolbar: Pelican Down `tool` buttons (outlined, glyph + word, radius 8, quiet when off). Stats uses default buttons.
7. Settings rows: switches, segments and "Set up" buttons; Stats uses a slider (looks broken).
8. Settings sidebar runs full height; footer sits under the content only.
9. Composer: one rounded card (radius 12, 1.3 px quiet edge) with inline buttons and a blue arrow button. Stats input is different.
10. Page: `page` background with cards for panes (radius 12). Stats panes are flat panels.

Tasks (one at a time; R = refactor, F = feature):
| # | St | Type | Task | Files | Verify |
|---|---|---|---|---|---|
| S1 | [x] | R | Upgrade eframe/egui 0.29 → 0.31 (same as Pelican Down). No visual change. | `Cargo.toml`, `src/main.rs`, `src/setup_ui.rs` | `cargo build && cargo test` |
| S2 | [x] | R | Add `src/look.rs`: palette, type scale, `theme()`, `card`, `primary`, `seg`, `switch`, `row`, `nav`, `tool`, `icon_button`, `theme_toggle`, `glyph`, `mark` — same API and numbers as Pelican Down (owner's code; later a shared `pelican-look` crate). | `src/look.rs`, `src/main.rs` | `cargo test look::` |
| S3 | [x] | R | Use `look::theme()` and `look::glyph`; remove our duplicate palette, studio() and glyph code. | `src/main.rs` | `cargo run -- --screenshot shots/s3.png` |
| S4 | [x] | F | Title bar like Pelican Down: logo mark, name (Card bold), menus, divider, quiet page title, `seg` for Ask AI / Command, `theme_toggle`, settings `icon_button`. | `src/main.rs` | screenshot vs picture-11 |
| S5 | [x] | F | Toolbar with `look::tool` buttons and glyph icons. | `src/main.rs` | screenshot |
| S6 | [x] | F | Settings as a native window (`show_viewport_immediate`), no dim; full-height sidebar with `nav`; `card` groups; footer `primary` Close under the content. | `src/main.rs`, `src/settings.rs` | screenshot of the Settings window |
| S7 | [x] | F | Settings controls: `switch`, `seg` (results text size: Small / Normal / Large), no slider. | `src/settings.rs` | screenshot |
| S8 | [x] | F | Composer card like Pelican Down (radius 12, inline Run, blue arrow). | `src/main.rs` | screenshot |
| S9 | [x] | F | Panes as cards on the `page` background (History, Results, Variables, Properties). | `src/main.rs` | screenshot |
| S10 | [x] | R | Use Pelican Down's own `src/look.rs` directly (`#[path]` module; owner decision 2026-12-05). No copy, so the apps cannot drift. | `Cargo.toml`, `src/look.rs` | `cargo build` in both apps |

## Phase B — Package and tool versions
Rule (owner 2026-12-05): add R add-ons one at a time, only when a feature needs them. Start with `haven`. Later candidates: `data.table`, `arrow`, `vroom` (fast reading of large data). Each add-on: one task, lock updated, its dependencies listed by the lock tool, not by hand.
| # | St | Type | Task | Files | Verify |
|---|---|---|---|---|---|
| B1 | [x] | F | Add `runtime/renv.lock` with `haven` only (plus its required dependencies) and one fixed package-snapshot URL. Read the lock in Rust. | `runtime/renv.lock`, `src/packages.rs`, `src/main.rs` | `cargo test packages::tests::parse_lock` |
| B2 | [x] | F | Install the locked packages into the private library. Use binary packages only (snapshot binaries, no renv needed). | `src/packages.rs`, `runtime/bootstrap.R` | `cargo test packages::tests::restore -- --ignored` (needs R, internet) |
| B3 | [x] | F | Compare the installed packages with the lock. Show missing and wrong versions. | `src/packages.rs` (reads each DESCRIPTION; no R start, no check.R) | `cargo test packages::tests::check` |
| B4 | [x] | F | Add the package step to the first-start screen, with progress and "Try again". | `src/setup_ui.rs` | `cargo run -- --screenshot shots/setup-pkgs.png` |
| B5 | [x] | F | Pin Quarto (version, URL, SHA-256). Install it with the same steps as R. | `runtime/quarto-version.json`, `src/runtime.rs` | `cargo test runtime::tests::quarto_pin` |
| B6 | [x] | F | Save the R version and the lock in each project file. Show a warning when the project and the app runtime are different. | `src/project.rs`, `src/main.rs` | `cargo test project::tests::records_runtime` |
| B7 | [x] | F | Keep each runtime in its own versioned folder. Open an old project with its own runtime. | `src/runtime.rs`, `src/project.rs` | `cargo test runtime::tests::per_project` |
| B8 | [x] | F | Write the session information (R, packages, snapshot date) at the top of each log and report. | `src/rbridge.rs`, `src/main.rs` | `cargo test rbridge::tests::session_info` (reads files; no R start) |

## Phase C — R bridge and first command
| # | St | Type | Task | Files | Verify |
|---|---|---|---|---|---|
| C1 | [x] | F | Keep one R process open. Send code, read printed output (line protocol, no add-on). Measured: start + first answer 0.13 s, round trip 0.05 ms. | `src/rbridge.rs`, `runtime/server.R` | `cargo test rbridge::tests::roundtrip -- --ignored` (needs R) |
| C2 | [x] | F | Keep the dataset in R. Load the example data. Return the number of variables and observations. | `src/rbridge.rs`, `runtime/server.R` | `cargo test rbridge::tests::load_data -- --ignored` (needs R) |
| C3 | [x] | F | Add the benchmark harness: a do-file, saved Stata output, a tolerance per value, a result file (pass/fail, largest difference, date, versions). | `tests/bench.rs`, `bench/README.md`, `bench/summarize/` | `cargo test bench::tests::harness` |
| C4 | [x] | F | Run `summarize` in R with Stata rules (percentiles, variance). Show the output in Results. Return `r()` values. | `runtime/pelican/summarize.R`, `src/commands.rs` | `cargo test bench::tests::summarize -- --ignored` (needs R) — matches Stata 14.1 to 4e-16 |
| C5 | [x] | R | Send all R commands through one dispatch table. Do not change the output. | `src/commands.rs` | `cargo test` |
| C6 | [x] | F | Open and save data with `rio` (csv, xlsx, dta, sav, rds and more); keep Stata/SPSS labels. `sysuse` loads the real low birth weight study (MASS::birthwt, labelled). | `runtime/pelican/io.R`, `src/rbridge.rs`, `src/commands.rs` | `cargo test rbridge::tests::dta_roundtrip -- --ignored` (needs R) |

## Phase M — Many datasets in memory (owner request 2026-12-05; see PLAN §10)
| # | St | Type | Task | Files | Verify |
|---|---|---|---|---|---|
| M1 | [x] | F | Keep a list of named datasets in the app; one is active. `use`/`sysuse` add a dataset. | `src/frames.rs`, `src/commands.rs` | `cargo test frames::tests::list` |
| M2 | [x] | F | Add commands `frame list`, `frame change`, `frame drop`, `frame rename`, `frame copy`. | `src/frames.rs`, `src/commands.rs` | `cargo test frames::tests::commands` |
| M3 | [x] | F | Add the "Datasets" panel above History: tree, active at the top, expand to see variables, click to make active. | `src/main.rs` | screenshot |
| M4 | [x] | F | Keep every dataset in R (`pelican_frames`); only the active one is copied to the app. | `runtime/pelican/frames.R`, `src/rbridge.rs`, `src/commands.rs` | `cargo test rbridge::tests::frames -- --ignored` (needs R) |

## Phase D — AI detection and use
| # | St | Type | Task | Files | Verify |
|---|---|---|---|---|---|
| D1 | [x] | R | Move the AI detection into one function that you can test. Do not change the behaviour. | `src/ai.rs` | `cargo test ai::detect` |
| D2 | [x] | F | Make the metadata for the AI: names, labels, types and summaries. Hide counts below 5. Hide min and max of ID and date-of-birth variables. Never add values. | `src/ai_meta.rs`, `src/main.rs` | `cargo test ai_meta::privacy_rules` |
| D3 | [x] | F | Add the privacy setting. The default is "metadata only". Only Settings can change it. | `src/ai.rs`, `src/main.rs` | `cargo test ai::no_raw_data` |
| D4 | [x] | F | Add the procedure registry with 3 entries (summarize, tabulate, regress). Each entry has: id, title, Stata command, R function, typed arguments, checks, output type, example prompts, version. | `registry/procedures.json`, `src/registry.rs`, `src/main.rs` | `cargo test registry::loads` |
| D5 | [x] | F | Let the AI select an entry and fill its arguments. Check the arguments against the dataset. | `src/ai.rs`, `src/registry.rs` | `cargo test registry::validate_args` |
| D6 | [x] | F | Add two run modes: "approve each step" and "run all". "Run all" stops at an error or a failed check and shows a summary. | `src/ai.rs`, `src/main.rs` | `cargo test ai::run_modes` |
| D7 | [x] | F | Save each AI step in History as a Stata command and an R command. | `src/ai.rs`, `src/main.rs` | `cargo test ai::records_commands` |
| D8 | [x] | F | When no entry fits, show AI code in "draft" mode only. Never run draft code automatically. | `src/ai.rs`, `src/main.rs` | `cargo test ai::draft_never_runs` |

## Phase E — Tier-1 commands (approximately 50)
| # | St | Type | Task | Files | Verify |
|---|---|---|---|---|---|
| E1 | [x] | F | Coverage list: command, tier, status, options, benchmark, what it was checked against. The test fails when a command of the app is missing from the list, or when a benchmark does not run it. | `bench/coverage.csv`, `src/coverage.rs` | `cargo test coverage::tests::valid` |
| E2 | [x] | F | Pass-rate report per tier, from the newest benchmark results. | `src/coverage.rs`, `bench/report.md` | `cargo test coverage::tests::report` |
| E3 | [x] | F | One frame for all R commands (options, if/in, frequency weights, factor variables, r() and e()), then the tier-1 commands on it. Commands that were not run in Stata say so: they are checked against R's own functions (`bench/make_reference.R`). | `runtime/pelican/*.R`, `src/rcmd.rs`, `registry/procedures.json`, `bench/<group>/` | `cargo test bench:: -- --ignored`, `cargo test rcmd::tests -- --ignored` (needs R) |
| E4 | [ ] | F | Make the Stata values for the other benchmarks. Needs a computer with Stata: run each `commands.do` there and save the scalars. | `bench/<group>/expected.txt` | `cargo test bench:: -- --ignored` (needs R) |

Rule for E3 onward: when a result cannot be the same by design (random numbers, optimizer path), write it down in the coverage list and set a seed rule.

## Phase F — Tables, graphs and reports
| # | St | Type | Task | Files | Verify |
|---|---|---|---|---|---|
| F1 | [x] | F | `table1` in R: groups, tests, missing values. Shown in Results; saved as Word, HTML, Markdown or CSV. | `runtime/pelican/publish.R`, `registry/procedures.json` | `cargo test report::tests::publish -- --ignored` (needs R and Quarto) |
| F2 | [x] | F | Histogram with ggplot2 (add-on and what it needs added to the lock), shown in the Graph window; `graph export`. | `runtime/pelican/graphs.R`, `runtime/renv.lock`, `src/main.rs` | the same test |
| F3 | [x] | F | `report using "file.html"` (or .docx): the session's commands, results and graphs, with the versions used. Quarto is installed only when wanted (Settings, or `pelican-stats --setup-reports`). | `src/report.rs`, `src/setup_ui.rs` | the same test |
| F4 | [x] | F | Model table (`etable`), scatter, line, box and bar plot, normal plot, Kaplan-Meier (`sts graph`), forest plot of a model (`coefplot`). | `runtime/pelican/graphs.R`, `runtime/pelican/publish.R` | the same test |

## Phase G — Ado interpreter
| # | St | Type | Task | Files | Verify |
|---|---|---|---|---|---|
| G1 | [x] | F | Run local and global macros and `display`. | `src/ado.rs`, `src/main.rs` | `cargo test ado::tests::macros` |
| G2 | [x] | F | Run `program define … end` and call the program. | `src/ado.rs` | `cargo test ado::tests::program` |
| G3 | [x] | F | Run `syntax` and `args`. | `src/ado.rs` | `cargo test ado::tests::syntax` |
| G4 | [x] | F | Run `foreach`, `forvalues`, `while`, `if/else`. | `src/ado.rs` | `cargo test ado::tests::loops` |
| G5 | [x] | F | Read and set `r()` and `e()`. | `src/ado.rs`, `src/commands.rs` | `cargo test ado::tests::stored_results` |
| G6 | [x] | F | Find and load `.ado` files from the ado path. | `src/ado.rs` | `cargo test ado::tests::autoload` |

## Phase H — Mata interpreter (our own code, subset first)
| # | St | Type | Task | Files | Verify |
|---|---|---|---|---|---|
| H1 | [x] | F | Parse Mata expressions and matrices. Do the maths in R. | `src/mata.rs`, `runtime/pelican/mata.R`, `src/main.rs` | `cargo test mata::tests::matrix_ops` |
| H2 | [x] | F | Add data access: `st_data`, `st_view`, `st_store`, `st_matrix`. | `src/mata.rs`, `runtime/pelican/mata.R` | `cargo test mata::tests::st_functions -- --ignored` (needs R) |
| H3 | [x] | F | Add `invsym` and `cholesky`. | `runtime/pelican/mata.R` | `cargo test mata::tests::linear_algebra -- --ignored` (needs R) |
| H4 | [x] | F | Add `optimize` and `moptimize`. | `runtime/pelican/mata.R`, `src/mata.rs` | `cargo test mata::tests::optimize -- --ignored` (needs R) |
| H5 | [x] | F | Add Mata rows to the coverage list. Put pointers, classes, structs and `.mo` libraries in tier 3. | `bench/coverage.csv` | `cargo test coverage::tests::valid` |

## Phase I — Node board
Plan only. Do not divide into tasks until the owner asks.

## Next action
E4, when a computer with Stata is available. Phase I only when the owner asks for it.
