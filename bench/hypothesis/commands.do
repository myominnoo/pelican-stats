use "bench/data/lowbwt.dta"
quietly ttest bwt, by(smoke)
scalar t = r(t)
scalar t_p = r(p)
quietly ttest bwt, by(smoke) unequal
scalar tu = r(t)
scalar tu_df = r(df_t)
quietly ttest bwt == 3000
scalar t1 = r(t)
quietly prtest low, by(smoke)
scalar pr_z = r(z)
quietly sdtest bwt, by(smoke)
scalar F = r(F)
scalar F_p = r(p)
quietly oneway bwt race
scalar aov_F = r(F)
quietly ranksum bwt, by(smoke)
scalar rs_z = r(z)
quietly signrank age = 23
scalar sr_pos = r(sum_pos)
quietly kwallis bwt, by(race)
scalar kw = r(chi2_adj)
quietly swilk bwt
scalar sw = r(W)
