# tabulate (one- and two-way), correlate, pwcorr, and 2x2 tables for epidemiology (cc, cs).
pelican_tabulate <- pelican_command(options = c(chi2 = 2, lrchi2 = 2, exact = 1, v = 1, gamma = 1, row = 1, column = 3, cell = 2, nofreq = 6, missing = 1, nolabel = 3, sort = 2, summarize = 2, generate = 3), run = function(v, o, d) {
  vars <- pelican_vars(v); if (length(vars) > 2) stop("too many variables specified", call. = FALSE)
  plain <- function(n) { x <- d[[n]]; if (on(o, "nolabel")) attr(x, "labels") <- NULL; f <- pelican_factor(x); if (on(o, "missing") && anyNA(f)) { f <- addNA(f); levels(f)[is.na(levels(f))] <- "." }; f }
  if (length(vars) == 1) {
    f <- plain(vars); if (!is.null(o$summarize)) return(pelican_tab_means(f, d, vars, o$summarize))
    t <- table(f); if (on(o, "sort")) t <- sort(t, decreasing = TRUE)
    n <- sum(t); if (!n) { say("no observations"); return(list(r = list(N = 0, r = 0))) }
    say("", sprintf("%20s %s      Freq.     Percent        Cum.", short(var_label(pelican_data, vars), 20), bar), rule(21, 35))
    pc <- 100 * t / n
    say(sprintf("%20s %s %10.0f %10.2f %11.2f", short(names(t), 20), bar, as.numeric(t), as.numeric(pc), cumsum(as.numeric(pc))), rule(21, 35), sprintf("%20s %s %10.0f %10.2f", "Total", bar, n, 100))
    return(list(r = list(N = n, r = length(t))))
  }
  t <- table(plain(vars[1]), plain(vars[2])); n <- sum(t); w <- 10 * ncol(t)
  if (!n) { say("no observations"); return(list(r = list(N = 0))) }
  title <- short(var_label(pelican_data, vars[2]), w); pad <- (w - nchar(title)) %/% 2
  say("", sprintf("%12s %s %s %s", "", bar, formatC(paste0(strrep(" ", pad), title), width = -w), bar), paste0(right(vars[1], 12), " ", bar, paste(right(colnames(t), 10), collapse = ""), " ", bar, sprintf(" %9s", "Total")), rule(13, w + 1, 11))
  show <- function(name, x, total, f) say(paste0(right(name, 12), " ", bar, paste(sprintf(f, x), collapse = ""), " ", bar, sprintf(f, total)))
  lines <- function(name, x, all) {
    if (!on(o, "nofreq")) { show(name, x, sum(x), "%10.0f"); name <- "" }
    if (on(o, "row")) { show(name, 100 * x / sum(x), 100, "%10.2f"); name <- "" }
    if (on(o, "column")) { show(name, 100 * x / colSums(t), 100 * sum(x) / n, "%10.2f"); name <- "" }
    if (on(o, "cell")) show(name, 100 * x / n, 100 * sum(x) / n, "%10.2f")
  }
  for (i in seq_len(nrow(t))) lines(rownames(t)[i], as.numeric(t[i, ]))
  say(rule(13, w + 1, 11)); lines("Total", as.numeric(colSums(t)))
  r <- list(N = n, r = nrow(t), c = ncol(t)); df <- (nrow(t) - 1) * (ncol(t) - 1); e <- outer(rowSums(t), colSums(t)) / n
  if (df == 0) return(list(r = r))
  x2 <- sum((t - e)^2 / e)
  if (on(o, "chi2") || on(o, "exact") || on(o, "v") || on(o, "lrchi2")) say("")
  if (on(o, "chi2")) { r$chi2 <- x2; r$p <- stats::pchisq(x2, df, lower.tail = FALSE); say(sprintf("%22s = %8.4f   Pr = %.3f", sprintf("Pearson chi2(%d)", df), x2, r$p)) }
  if (on(o, "lrchi2")) { k <- t > 0; r$chi2_lr <- 2 * sum(t[k] * log(t[k] / e[k])); r$p_lr <- stats::pchisq(r$chi2_lr, df, lower.tail = FALSE); say(sprintf("%22s = %8.4f   Pr = %.3f", sprintf("likelihood-ratio chi2(%d)", df), r$chi2_lr, r$p_lr)) }
  if (on(o, "v")) { r$CramersV <- if (all(dim(t) == 2)) (t[1, 1] * t[2, 2] - t[1, 2] * t[2, 1]) / sqrt(prod(rowSums(t), colSums(t))) else sqrt(x2 / (n * (min(dim(t)) - 1))); say(sprintf("%22s = %8.4f", "Cramer's V", r$CramersV)) }
  if (on(o, "exact")) { r$p_exact <- stats::fisher.test(t, workspace = 2e7)$p.value; say(sprintf("%22s =            %.3f", "Fisher's exact", r$p_exact))
    if (all(dim(t) == 2)) { h <- stats::phyper(c(t[1, 1], t[1, 1] - 1), sum(t[1, ]), sum(t[2, ]), sum(t[, 1])); r$p1_exact <- min(h[1], 1 - h[2]); say(sprintf("%22s =            %.3f", "1-sided Fisher's exact", r$p1_exact)) } }
  list(r = r)
})
pelican_tab_means <- function(f, d, group, name) {
  x <- pelican_num(d, name); ok <- !is.na(f) & !is.na(x)
  say("", sprintf("%12s %s %s", "", bar, paste("Summary of", var_label(pelican_data, name))), sprintf("%12s %s %11s %11s %11s", short(group, 12), bar, "Mean", "Std. dev.", "Freq."), rule(13, 37))
  for (k in c(levels(f), "Total")) { s <- x[ok & (k == "Total" | f %in% k)]; if (k == "Total") say(rule(13, 37)); say(sprintf("%12s %s %s %s %11d", short(k, 12), bar, fw(mean(s), 11), fw(stats::sd(s), 11), length(s))) }
  list(r = list(N = sum(ok)))
}

pelican_correlate <- pelican_command(options = c(covariance = 1, means = 1), run = function(v, o, d) {
  vars <- pelican_vars(v); m <- vapply(vars, function(n) pelican_num(d, n), numeric(nrow(d))); m <- matrix(m, ncol = length(vars))
  m <- m[stats::complete.cases(m), , drop = FALSE]; if (nrow(m) < 2) stop("insufficient observations", call. = FALSE)
  r <- if (on(o, "covariance")) stats::cov(m) else suppressWarnings(stats::cor(m)); dimnames(r) <- list(vars, vars)
  say(sprintf("(obs=%d)", nrow(m)), "", paste0(strrep(" ", 13), bar, paste(right(vars, 9), collapse = "")), rule(13, 9 * length(vars) + 1))
  for (i in seq_along(vars)) say(paste0(right(vars[i], 12), " ", bar, paste(if (on(o, "covariance")) fw(r[i, 1:i], 9) else ifelse(is.na(r[i, 1:i]), sprintf("%9s", "."), sprintf("%9.4f", r[i, 1:i])), collapse = "")))
  list(r = c(list(N = nrow(m)), if (length(vars) > 1) list(rho = r[2, 1]), list(C = r)))
})
pelican_pairs <- function(method) pelican_command(options = c(sig = 3, obs = 1, star = 2, bonferroni = 1, stats = 3, pw = 2), run = function(v, o, d) {
  vars <- pelican_vars(v); k <- length(vars); star <- if (on(o, "star")) if (isTRUE(o$star)) 0.05 else opt_num(o, "star", 0.05); r <- list()
  say("", paste0(strrep(" ", 13), bar, paste(right(vars, 10), collapse = "")), rule(13, 10 * k + 1))
  for (i in seq_len(k)) { a <- b <- n <- character()
    for (j in seq_len(i)) {
      x <- pelican_num(d, vars[i]); y <- pelican_num(d, vars[j]); ok <- !is.na(x) & !is.na(y); N <- sum(ok); x <- x[ok]; y <- y[ok]
      if (method == "spearman") { x <- rank(x); y <- rank(y) }
      c <- if (i == j) 1 else suppressWarnings(stats::cor(x, y)); p <- 2 * stats::pt(-abs(c * sqrt((N - 2) / (1 - c^2))), N - 2)
      if (on(o, "bonferroni")) p <- min(1, p * k * (k - 1) / 2)
      a[j] <- paste0(sprintf("%9.4f", c), if (i != j && !is.null(star) && p < star) "*" else " "); b[j] <- if (i == j) sprintf("%10s", "") else sprintf("%9.4f ", p); n[j] <- sprintf("%9d ", N)
      if (i != j) r <- list(rho = c, N = N, p = p)
    }
    say(paste0(right(vars[i], 12), " ", bar, paste(a, collapse = "")))
    if (on(o, "sig") || method == "spearman") say(paste0(strrep(" ", 13), bar, paste(b, collapse = "")))
    if (on(o, "obs")) say(paste0(strrep(" ", 13), bar, paste(n, collapse = "")))
  }
  list(r = r)
})
pelican_pwcorr <- pelican_pairs("pearson")
pelican_spearman <- pelican_pairs("spearman")

# cc case exposed (odds ratio) and cs case exposed (risk ratio): both variables 0/1.
pelican_two_by_two <- function(cohort) pelican_command(options = c(level = 1, or = 2, exact = 2, woolf = 1), run = function(v, o, d) {
  if (length(v) != 2) stop("syntax: ", if (cohort) "cs" else "cc", " case exposed", call. = FALSE)
  y <- pelican_num(d, v[1]); x <- pelican_num(d, v[2]); ok <- !is.na(y) & !is.na(x); y <- y[ok] != 0; x <- x[ok] != 0
  a <- sum(y & x); b <- sum(y & !x); c <- sum(!y & x); e <- sum(!y & !x); n <- a + b + c + e; lev <- opt_num(o, "level", 95); z <- stats::qnorm(1 - (1 - lev / 100) / 2)
  say("", sprintf("%16s %s %10s %10s %s %10s", "", bar, "Exposed", "Unexposed", bar, "Total"), rule(17, 23, 11))
  say(sprintf("%16s %s %10d %10d %s %10d", c("Cases", if (cohort) "Noncases" else "Controls", "Total"), bar, c(a, c, a + c), c(b, e, b + e), bar, c(a + b, c + e, n)))
  x2 <- n * (a * e - b * c)^2 / ((a + b) * (c + e) * (a + c) * (b + e)); p <- stats::pchisq(x2, 1, lower.tail = FALSE); r <- list(N = n, chi2 = x2, p = p); say("")
  show <- function(name, est, lo, hi) say(sprintf("%22s  %s   [%g%% conf. interval] %s %s", name, fw(est, 10), lev, fw(lo, 10), fw(hi, 10)))
  if (cohort) { r1 <- a / (a + c); r0 <- b / (b + e); se <- sqrt(c / (a * (a + c)) + e / (b * (b + e))); rr <- r1 / r0; sd <- sqrt(r1 * (1 - r1) / (a + c) + r0 * (1 - r0) / (b + e))
    show("Risk difference", r1 - r0, r1 - r0 - z * sd, r1 - r0 + z * sd); show("Risk ratio", rr, rr * exp(-z * se), rr * exp(z * se))
    r <- c(r, list(rd = r1 - r0, rr = rr, lb_rr = rr * exp(-z * se), ub_rr = rr * exp(z * se))) }
  if (!cohort || on(o, "or")) { or <- a * e / (b * c)
    ci <- if (on(o, "woolf") || cohort) or * exp(c(-1, 1) * z * sqrt(1 / a + 1 / b + 1 / c + 1 / e)) else pelican_exact_or(a, b, c, e, 1 - lev / 100)
    show("Odds ratio", or, ci[1], ci[2]); r <- c(r, list(or = or, lb_or = ci[1], ub_or = ci[2])) }
  say("", sprintf("%22s = %8.2f   Pr>chi2 = %.4f", "chi2(1)", x2, p))
  if (on(o, "exact")) { r$p_exact <- stats::fisher.test(matrix(c(a, b, c, e), 2))$p.value; say(sprintf("%22s = %8.4f", "Fisher's exact (2-sided)", r$p_exact)) }
  list(r = r)
})
pelican_exact_or <- function(a, b, c, e, alpha) stats::fisher.test(matrix(c(a, b, c, e), 2, byrow = TRUE), conf.level = 1 - alpha)$conf.int
pelican_cc <- pelican_two_by_two(FALSE)
pelican_cs <- pelican_two_by_two(TRUE)
