# Benchmarks: Pelican Stats against Stata

Each folder is one benchmark: a do-file, and `expected.txt` that Stata wrote from it (`name = value`).
All benchmarks use the same data, `data/cars.csv` (the app's synthetic example data; written by
`cargo test bench::tests::export_cars -- --ignored`).

Make or refresh the expected values (needs the owner's Stata; run from the benchmark's folder):

    /Applications/Stata/StataMP.app/Contents/MacOS/stata-mp -b do summarize.do

Each Pelican Stats run compares its values with `expected.txt` (relative tolerance, 1e-6 unless the
benchmark says otherwise) and appends a line to `results.jsonl`: pass/fail, the largest difference,
the time, the R version and the add-on snapshot.

| Benchmark | Stata | Values | Task |
|---|---|---|---|
| summarize | 14.1 | N, mean, sd, min, max, sum, Var for 6 variables | C4 |
