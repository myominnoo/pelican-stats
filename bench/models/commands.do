use "bench/data/lowbwt.dta"
program keep_
    args tag
    foreach v in age lwt 2.race 3.race smoke _cons {
        local n = subinstr("`v'", ".", "", .)
        scalar `tag'_b_`n' = _b[`v']
        scalar `tag'_se_`n' = _se[`v']
    }
end
quietly regress bwt age lwt i.race smoke
keep_ ols
scalar ols_r2 = e(r2)
scalar ols_F = e(F)
quietly test 2.race 3.race
scalar ols_testF = r(F)
quietly regress bwt age lwt i.race smoke, vce(robust)
keep_ hc1
quietly logit low age lwt i.race smoke
keep_ logit
scalar logit_ll = e(ll)
quietly predict phat
quietly summarize phat
scalar phat_sd = r(sd)
quietly lincom 2.race - 3.race
scalar lin_b = r(estimate)
scalar lin_se = r(se)
quietly estat ic
scalar aic = r(AIC)
quietly probit low age lwt i.race smoke
keep_ probit
quietly poisson ftv age lwt i.race smoke
keep_ poisson
quietly regress bwt c.age##i.smoke
scalar int_b = _b[1.smoke#c.age]
quietly logistic low age lwt i.race smoke
scalar logistic_b = _b[age]
quietly testparm i.race
scalar logistic_test = r(chi2)
quietly estat roc
scalar auc = r(area)
