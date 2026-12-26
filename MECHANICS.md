# Mechanics sheet

Decompiled from StataMP (sha256 9b870ae7…), evidence ev_974f1495… (pseudo-C) and ev_aa487b9a…, ev_2fa83f10… (strings).

## Observed in code
| Rule | Value | Function |
|---|---|---|
| summarize, detail layout | columns Percentiles · Smallest/Largest (4 each) · Obs, Sum of Wgt., Mean, Std. dev., Variance, Skewness, Kurtosis | sub_10098dd60 |
| summarize, detail number formats | %11.0gc values, %11.0fc counts (width 11) | sub_10098dd60 |
| Estimation header | "Number of obs   = " starts at column 50, count printed width 10 | sub_1007df2c0 (0x1007df2c0) |
| tabulate chi2 degrees of freedom | (rows − 1) × (cols − 1); also stores chi2, p, likelihood-ratio chi2 | sub_100946ec0 |
| replace message | "(N real change(s) made" + ", K to missing" when any value became missing + ")" — pseudo-C ev_637961ee | sub_10044cb70 |
| new-variable name clash | "<name> already defined" | sub_10061f490 |
| set obs | message "number of observations (_N)  was X, now Y"; new rows filled with missing values — pseudo-C ev_48101e8b | sub_1008bc420 |

| Collinear term in a model | dropped with note "<var> omitted because of collinearity"; fit continues | sub_100653bd0 (0x100653bd0), ev_790b397f |
| Model degrees of freedom | df_m = k − constant flag; df_r = N − k; error r(506) "insufficient residual degrees of freedom" when too few | sub_100727f30 (0x100727f30), ev_a7036255 |

## Stata MP 14.1 (person's copy, update zip `mac_mp/StataMP.zip`, sha256 9b6a0e6f…)
Also stripped (no symbols). summarize, detail lives at sub_100882450 ("Smallest", ev_c57da758); it fetches each value through the data accessor sub_1004d6fa0 (ev_d28ff4b2, reads one double from the dataset store) and prints through sub_1007794c0. The arithmetic is again SSE register code, and Ghidra's decompiler isn't built for this Mac, so the formulas below stay estimated.

## Confirmed with Ghidra (decompiler built 2026-12-05)
| Rule | Value | Function |
|---|---|---|
| Mean | Σw·x / Σw | FUN_10098dd60, ev_237f889b |
| Variance | N/(N−1) · m2, m2 = Σw(x−mean)²/Σw | FUN_10098dd60 |
| Std. dev. | √Variance | FUN_10098dd60 |
| Skewness | m3 / m2^1.5 (population moments); missing when m2 = 0 | FUN_10098dd60 |
| Kurtosis | m4 / m2² ; missing when m2 = 0 | FUN_10098dd60 |
| Percentiles shown | 1, 5, 10, 25, 50, 75, 90, 95, 99 | FUN_10098dd60 |
| Percentile (default) | P = p·n/100, h = ⌊P⌋; if p·n mod 100 ≈ 0 and h < n → (x_h + x_{h+1})/2; h = n → x_n; else x_{h+1} | FUN_100812b60 (0x100812b60), ev_5a2f8cad |
| Percentile (altdef) | P = p(n+1)/100, linear interpolation (1−f)x_h + f·x_{h+1}; clamps to x_1 / x_n | FUN_100812b60 |

| tabulate Pearson chi2 | Σ(O−E)²/E, E = row total × column total / N; p = upper-tail chi2(df) | FUN_100946ff0 / FUN_100946ec0, ev_99adfdd2, ev_c1ed5b42 |
| tabulate likelihood-ratio chi2 (lrchi2) | 2·Σ O·ln(O/E), zero cells skipped; stored as chi2_lr, p_lr | FUN_100946ff0 |

OLS, t and F distributions remain standard formulas (estimated).

| ttest, unequal / welch | Satterthwaite df or Welch df (−2 + v²/Σ((s²/n)²/(n+1))); SE = √(s1²/n1 + s2²/n2) | ado/base/t/ttesti.ado 148–161 |

| Logistic result header | title "Logistic regression"; estimation header; chi2 and `Prob > chi2`; `Pseudo R2`; coefficient table or odds-ratio table | FUN_100844b30 (0x100844b30), ev_429257bc; FUN_1007df3b0 (0x1007df3b0), ev_814ac922 |

The logit optimizer uses Newton/IRLS with step halving. The ML wrapper defaults coefficient and log-likelihood tolerance to 1e-6 and takes the iteration limit from `c(maxiter)` (`ml_5.ado` 852, ev_958cd89e); the installed optimizer help identifies that default as 16,000 (`optimize_11.sthlp` 1683, ev_d46104fe).

## Commands that run in R (2026-12-26)
The commands in `runtime/pelican/*.R` use the standard published formulas through R. The benchmarks in `bench/` compare them with R's own functions, not with Stata, so their agreement with Stata is estimated until task E4 is done. `summarize` is checked against Stata 14.1 output.
