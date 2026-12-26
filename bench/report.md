# Coverage report

Made by `cargo test coverage::tests::report` from `coverage.csv` and `results.jsonl`.
"Checked against R" means R's own functions gave the same numbers. It is not a check against Stata.

| Tier | Commands | Done | Partial | Missing | Passed against Stata | Passed against R |
|---|---|---|---|---|---|---|
| 1 | 72 | 56 | 16 | 0 | 1 | 29 |
| 2 | 7 | 4 | 3 | 0 | 0 | 0 |
| 3 | 4 | 0 | 0 | 4 | 0 | 0 |

| Benchmark | Result | Largest relative difference |
|---|---|---|
| hypothesis | pass | 1.2e-15 |
| models | pass | 6.9e-9 |
| summarize | pass | 4.3e-16 |
| survival | pass | 2.7e-9 |
| tables | pass | 3.4e-21 |
