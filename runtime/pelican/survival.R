# Survival: stset, stsum/sts list, sts test, stcox. The survival package ships with R.
pelican_st <- NULL
dec <- function(x) ifelse(is.finite(x), sprintf("%.4f", x), ".")
st_data <- function(d) {
  s <- pelican_st; if (is.null(s) || !all(c(s$time, s$fail) %in% names(pelican_data))) stop("data not st; use stset time, failure(event)", call. = FALSE)
  t <- pelican_num(d, s$time); f <- if (is.null(s$fail)) rep(1, length(t)) else { x <- pelican_num(d, s$fail); if (is.null(s$values)) !is.na(x) & x != 0 else x %in% s$values }
  list(time = t, event = as.integer(f), ok = !is.na(t) & t > 0)
}
pelican_stset <- pelican_command(options = c(failure = 1, clear = 5), run = function(v, o, d) {
  if (on(o, "clear") && !length(v)) { pelican_st <<- NULL; say("(st settings cleared)"); return(NULL) }
  if (length(v) != 1) stop("syntax: stset timevar, failure(event[==value])", call. = FALSE)
  f <- if (is.null(o$failure)) NULL else trimws(strsplit(o$failure, "==?")[[1]]); vals <- if (length(f) == 2) as.numeric(strsplit(f[2], "\\s+")[[1]])
  new <- list(time = pelican_find(v), fail = if (length(f)) pelican_find(f[1]), values = vals); pelican_num(d, new$time); pelican_st <<- new; s <- st_data(d); k <- s$ok
  say("", sprintf("Survival-time data: time %s, failure event %s", new$time, if (is.null(o$failure)) "(every observation)" else o$failure), strrep("\u2500", 61), sprintf("%10s  %s", g(c(nrow(d), sum(!k), sum(k), sum(s$event[k]), sum(s$time[k]))), c("total observations", "left out (missing or not above zero)", "observations used", "failures", "total time at risk")))
  list(r = list(N = sum(k), N_fail = sum(s$event[k]), risk = sum(s$time[k])))
})
pelican_sts <- pelican_command(options = c(by = 2, at = 2, wilcoxon = 1, logrank = 1, ci = 2, failure = 4, title = 2, xtitle = 3, ytitle = 3, note = 4), run = function(v, o, d) {
  what <- if (length(v)) v[1] else "list"; s <- st_data(d); by <- if (!is.null(o$by)) pelican_find(o$by) else if (startsWith(what, "t") && length(v) > 1) pelican_find(v[2])
  f <- if (is.null(by)) factor(rep("", nrow(d))) else pelican_factor(d[[by]]); k <- s$ok & !is.na(f); t <- s$time[k]; e <- s$event[k]; f <- droplevels(f[k])
  if (startsWith(what, "t")) {
    if (is.null(by)) stop("syntax: sts test group", call. = FALSE); w <- on(o, "wilcoxon"); u <- sort(unique(t[e == 1])); L <- levels(f); O <- E <- rep(0, length(L)); U <- rep(0, length(L)); V <- matrix(0, length(L), length(L))
    for (x in u) { n <- vapply(L, function(l) sum(t >= x & f == l), 0); m <- vapply(L, function(l) sum(t == x & e == 1 & f == l), 0); N <- sum(n); D <- sum(m); ex <- n * D / N; wt <- if (w) N else 1; O <- O + m; E <- E + ex; U <- U + wt * (m - ex); if (N > 1) V <- V + wt^2 * D * (N - D) / (N - 1) * (diag(n / N, length(n)) - outer(n, n) / N^2) }
    i <- seq_len(length(L) - 1); chi <- drop(U[i] %*% solve(V[i, i, drop = FALSE], U[i])); df <- length(i); p <- stats::pchisq(chi, df, lower.tail = FALSE)
    say("", paste(if (w) "Wilcoxon (Breslow-Gehan)" else "Log-rank", "test for equality of survivor functions"), "", sprintf("%12s %s %10s %10s", short(by, 12), bar, "Observed", "Expected"), rule(13, 22), sprintf("%12s %s %10.0f %10.2f", short(L, 12), bar, O, E), rule(13, 22), sprintf("%12s %s %10.0f %10.2f", "Total", bar, sum(O), sum(E)), "", sprintf("%20s = %7.2f", sprintf("chi2(%d)", df), chi), sprintf("%20s = %7.4f", "Pr>chi2", p)); return(list(r = list(chi2 = chi, df = df, p = p)))
  }
  if (startsWith(what, "g")) { km_graph(t, e, f, by, o, d); return(NULL) }
  fit <- summary(survival::survfit(survival::Surv(t, e) ~ f, conf.type = "log-log"), censored = FALSE); grp <- if (is.null(fit$strata)) rep(levels(f)[1], length(fit$time)) else levels(f)[as.integer(fit$strata)]
  say("", sprintf("%12s %8s %8s %10s %10s   [95%% conf. int.]", "Time", "At risk", "Fail", "Survivor", "Std. err.")); for (l in levels(f)) { if (nzchar(l)) say(paste0(" ", by, " = ", l)); i <- which(grp == l); say(sprintf("%12s %8.0f %8.0f %10.4f %10s %8s %8s", g(fit$time[i]), fit$n.risk[i], fit$n.event[i], fit$surv[i], dec(fit$std.err[i]), dec(fit$lower[i]), dec(fit$upper[i]))) }
  NULL
})
pelican_stcox <- pelican_command(options = c(nohr = 4, efron = 3, robust = 1, level = 1, vce = 3, cluster = 2), run = function(v, o, d) {
  s <- st_data(d); rows <- attr(d, "rows"); d <- take(d, s$ok); attr(d, "rows") <- rows[s$ok]; d$.pelican_t <- s$time[s$ok]; d$.pelican_e <- s$event[s$ok]; o2 <- o; o2$noconstant <- TRUE
  m <- pelican_setup(v, o2, d, need_y = FALSE); X <- m$X; colnames(X) <- NULL; S <- survival::Surv(m$d$.pelican_t, m$d$.pelican_e); ctl <- survival::coxph.control(eps = 1e-11, iter.max = 100); tie <- if (on(o, "efron")) "efron" else "breslow"
  fit <- survival::coxph(S ~ X, ties = tie, control = ctl); b <- unname(stats::coef(fit)); V <- fit$var
  if (m$robust) { sc <- as.matrix(stats::residuals(fit, type = "score")); G <- if (is.null(m$groups)) nrow(X) else length(unique(m$groups)); V <- V %*% meat(sc, m$groups) %*% V * G / (G - 1) }
  df <- length(b); chi <- if (m$robust) wald(b, V, seq_len(df)) else 2 * diff(fit$loglik); p <- stats::pchisq(chi, df, lower.tail = FALSE)
  say("", beside(paste("Cox regression with", if (tie == "efron") "Efron" else "Breslow", "method for ties"), "", "") |> sub(pattern = "\\s*=\\s*$", replacement = ""), "", beside(sprintf("No. of subjects = %d", nrow(X)), "Number of obs", g(nrow(X))), sprintf("No. of failures = %d", sum(m$d$.pelican_e)), beside(sprintf("Time at risk    = %s", g(sum(m$d$.pelican_t))), sprintf("%s chi2(%d)", if (m$robust) "Wald" else "LR", df), sprintf("%.2f", chi)), beside(sprintf("Log likelihood  = %s", fw(fit$loglik[2], 10)), "Prob > chi2", sprintf("%.4f", p)), "")
  pelican_table("_t", b, sqrt(diag(V)), m$info, NULL, opt_num(o, "level", 95), if (on(o, "nohr")) "Coefficient" else "Haz. ratio", !on(o, "nohr"), m$robust); m$cons <- FALSE; m$yname <- "_t"
  pelican_e(m, b, V, cmd = "stcox", df_m = df, ll = fit$loglik[2], ll_0 = fit$loglik[1], chi2 = chi, p = p, N_fail = sum(m$d$.pelican_e))
})
