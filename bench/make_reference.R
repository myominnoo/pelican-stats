# Expected values made with R's own functions (stats, survival), not with runtime/pelican/*.R.
# This checks Pelican Stats against R. It is NOT a check against Stata.
# Run from the repository folder with the private R:  Rscript --vanilla bench/make_reference.R
out <- function(name, x) writeLines(c("* R's own functions (bench/make_reference.R), not Stata", sprintf("%s = %.17g", names(x), unlist(x))), file.path("bench", name, "expected.txt"))
d <- as.data.frame(lapply(haven::read_dta("bench/data/lowbwt.dta"), function(x) as.numeric(unclass(x))))
t <- table(d$race, d$smoke); c1 <- chisq.test(t, correct = FALSE); o <- d[d$age > 20, ]; w <- rep(d$bwt, d$race); m <- mean(d$bwt); s <- function(k) mean((d$bwt - m)^k)
k <- table(d$low, d$smoke); q <- quantile(d$bwt, c(.01, .25, .5, .9), type = 2, names = FALSE)
out("tables", list(tab_N = 189, tab_chi2 = c1$statistic, tab_p = c1$p.value, tab_lr = 2 * sum(t * log(t / c1$expected)), tab_exact = fisher.test(t)$p.value,
  tabif_chi2 = chisq.test(table(o$race, o$smoke), correct = FALSE)$statistic, corr = cor(d$bwt, d$lwt), spearman = cor(d$bwt, d$lwt, method = "spearman"),
  bwt_p1 = q[1], bwt_p25 = q[2], bwt_p50 = q[3], bwt_p90 = q[4], bwt_skewness = s(3) / s(2)^1.5, bwt_kurtosis = s(4) / s(2)^2, sub_mean = mean(d$bwt[d$race == 2 & d$smoke == 1]),
  fw_mean = mean(w), fw_sd = sd(w), ci_lb = t.test(d$bwt)$conf.int[1], exact_lb = binom.test(sum(d$low), 189)$conf.int[1], exact_ub = binom.test(sum(d$low), 189)$conf.int[2],
  or = k[2, 2] * k[1, 1] / k[1, 2] / k[2, 1], rr = (k[2, 2] / sum(k[, 2])) / (k[2, 1] / sum(k[, 1])), tab1_N = 189, pw = cor(d$bwt, d$lwt)))
short <- c(age = "age", lwt = "lwt", `factor(race)2` = "2race", `factor(race)3` = "3race", smoke = "smoke", `(Intercept)` = "_cons")
keep <- function(tag, b, V) stats::setNames(c(b, sqrt(diag(V))), c(paste0(tag, "_b_", short[names(b)]), paste0(tag, "_se_", short[names(b)])))
rhs <- ~ age + lwt + factor(race) + smoke
fit <- function(y, f) glm(update(rhs, paste(y, "~ .")), f, d, control = glm.control(1e-14, 100))
ols <- lm(update(rhs, bwt ~ .), d); X <- model.matrix(ols); A <- solve(crossprod(X)); hc1 <- 189 / (189 - ncol(X)) * A %*% crossprod(X * resid(ols)) %*% A; dimnames(hc1) <- dimnames(vcov(ols))
lo <- fit("low", binomial()); pb <- fit("low", binomial("probit")); po <- fit("ftv", poisson()); V <- vcov(lo); r <- c("factor(race)2", "factor(race)3")
# observed information for probit (glm gives the expected one)
xb <- drop(X %*% coef(pb)); l <- ifelse(d$low == 1, dnorm(xb) / pnorm(xb), -dnorm(xb) / pnorm(-xb)); pV <- solve(crossprod(X * sqrt(l * (l + xb)))); dimnames(pV) <- dimnames(V)
out("models", as.list(c(keep("ols", coef(ols), vcov(ols)), ols_r2 = summary(ols)$r.squared, ols_F = summary(ols)$fstatistic[[1]], ols_testF = anova(lm(bwt ~ age + lwt + smoke, d), ols)$F[2], keep("hc1", coef(ols), hc1),
  keep("logit", coef(lo), V), logit_ll = as.numeric(logLik(lo)), phat_sd = sd(fitted(lo)), lin_b = coef(lo)[[r[1]]] - coef(lo)[[r[2]]], lin_se = sqrt(sum(V[r, r] * c(1, -1, -1, 1))), aic = AIC(lo),
  keep("probit", coef(pb), pV), keep("poisson", coef(po), vcov(po)), logistic_b = coef(lo)[["age"]], logistic_test = drop(coef(lo)[r] %*% solve(V[r, r]) %*% coef(lo)[r]), auc = unname(wilcox.test(fitted(lo)[d$low == 1], fitted(lo)[d$low == 0], exact = FALSE)$statistic) / (59 * 130), int_b = coef(lm(bwt ~ age * smoke, d))[["age:smoke"]])))
a <- d$bwt[d$smoke == 0]; b <- d$bwt[d$smoke == 1]; e <- t.test(a, b, var.equal = TRUE); u <- t.test(a, b); v <- var.test(a, b); x <- d$age - 23
w <- wilcox.test(a, b, exact = FALSE, correct = FALSE); z <- qnorm(w$p.value / 2, lower.tail = FALSE) * sign(w$statistic - length(a) * length(b) / 2); pp <- prop.test(k["1", ], colSums(k), correct = FALSE)
out("hypothesis", list(t = e$statistic, t_p = e$p.value, tu = u$statistic, tu_df = u$parameter, t1 = t.test(d$bwt, mu = 3000)$statistic, pr_z = -sqrt(pp$statistic), F = v$statistic, F_p = v$p.value,
  aov_F = summary(aov(bwt ~ factor(race), d))[[1]]$`F value`[1], rs_z = z, sr_pos = sum(rank(abs(x))[x > 0]), kw = kruskal.test(bwt ~ race, d)$statistic, sw = shapiro.test(d$bwt)$statistic))
l <- survival::lung; utils::write.csv(l, "bench/data/lung.csv", row.names = FALSE, na = ""); S <- survival::Surv(l$time, l$status == 2)
br <- survival::coxph(S ~ age + sex, l, ties = "breslow"); ef <- survival::coxph(S ~ age + sex, l)
out("survival", list(st_fail = sum(l$status == 2), lr_chi2 = survival::survdiff(S ~ sex, l)$chisq, cox_age = coef(br)[[1]], cox_sex_se = sqrt(vcov(br)[2, 2]), cox_ll = br$loglik[2], efron_age = coef(ef)[[1]], efron_sex = coef(ef)[[2]]))
