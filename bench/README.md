# Benchmarks

Two kinds of expected values. The first line of each `expected.txt` says which one it is:
- **Stata**: written by Stata itself. Only `summarize` has these today.
- **R**: written by `make_reference.R` with R's own functions (`lm`, `glm`, `t.test`, `coxph` ...), not with
  Pelican Stats' code. This finds mistakes in our code. It does not prove that Stata gives the same.

The app runs `commands.do` of each folder and compares its scalars with `expected.txt`.
`coverage.csv` lists every command; `report.md` gives the pass rate.

Each folder is one benchmark: a do-file, and `expected.txt` that Stata wrote from it (`name = value`).
`summarize` uses `data/cars.csv` (the app's synthetic example data; written by
`cargo test bench::tests::export_cars -- --ignored`).

Make or refresh the expected values (needs the owner's Stata; run from the benchmark's folder):

    /Applications/Stata/StataMP.app/Contents/MacOS/stata-mp -b do summarize.do

Each Pelican Stats run compares its values with `expected.txt` (relative tolerance, 1e-6 unless the
benchmark says otherwise) and appends a line to `results.jsonl`: pass/fail, the largest difference,
the time, the R version and the add-on snapshot.

| Benchmark | Stata | Values | Task |
|---|---|---|---|
| summarize | 14.1 | N, mean, sd, min, max, sum, Var for 6 variables | C4 |
| tables | R only | tabulate, correlate, spearman, summarize with if and weights, ci, cc, cs | E3 |
| models | R only | regress, logit, logistic, probit, poisson, predict, test, lincom, estat | E3 |
| hypothesis | R only | ttest, prtest, sdtest, oneway, ranksum, signrank, kwallis, swilk | E3 |
| survival | R only | stset, sts test, stcox (Breslow and Efron ties) | E3 |
