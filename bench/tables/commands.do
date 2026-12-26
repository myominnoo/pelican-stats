use "bench/data/lowbwt.dta"
quietly tabulate race smoke, chi2 lrchi2 exact
scalar tab_N = r(N)
scalar tab_chi2 = r(chi2)
scalar tab_p = r(p)
scalar tab_lr = r(chi2_lr)
scalar tab_exact = r(p_exact)
quietly tabulate race smoke if age > 20, chi2
scalar tabif_chi2 = r(chi2)
quietly correlate bwt lwt
scalar corr = r(rho)
quietly spearman bwt lwt
scalar spearman = r(rho)
quietly summarize bwt, detail
foreach s in p1 p25 p50 p90 skewness kurtosis {
    scalar bwt_`s' = r(`s')
}
quietly summarize bwt if race == 2 & smoke == 1
scalar sub_mean = r(mean)
quietly summarize bwt [fweight = race]
scalar fw_mean = r(mean)
scalar fw_sd = r(sd)
quietly ci means bwt
scalar ci_lb = r(lb)
quietly ci proportions low, exact
scalar exact_lb = r(lb)
scalar exact_ub = r(ub)
quietly cc low smoke
scalar or = r(or)
quietly cs low smoke
scalar rr = r(rr)
quietly tab1 race
scalar tab1_N = r(N)
quietly pwcorr bwt lwt, sig
scalar pw = r(rho)
