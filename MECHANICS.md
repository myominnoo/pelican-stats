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

## Not recoverable from the register-level pseudo-C (estimated)
The arithmetic in sub_10098dd60 is SSE register code without symbols; the exact percentile interpolation, variance divisor and skewness/kurtosis moments could not be read reliably. Standard definitions are used: variance /(n−1), skewness and kurtosis from population moments, percentile averaged at exact n·p/100 boundaries. OLS, t and F distributions are standard formulas (estimated).
