use "bench/data/lung.csv"
quietly stset time, failure(status == 2)
scalar st_fail = r(N_fail)
quietly sts test sex
scalar lr_chi2 = r(chi2)
quietly stcox age sex
scalar cox_age = _b[age]
scalar cox_sex_se = _se[sex]
scalar cox_ll = e(ll)
quietly stcox age sex, efron
scalar efron_age = _b[age]
scalar efron_sex = _b[sex]
