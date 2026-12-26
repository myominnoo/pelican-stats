# Classical tests: ttest, prtest, sdtest, oneway, ranksum, signrank, kwallis, swilk.
two_groups <- function(d, name, by) {
  x <- pelican_num(d, name); f <- pelican_factor(d[[pelican_find(by)]]); ok <- !is.na(x) & !is.na(f); f <- droplevels(f[ok])
  if (nlevels(f) != 2) stop(if (nlevels(f) > 2) "more than 2 groups found, only 2 allowed" else "1 group found, 2 required", call. = FALSE)
  s <- split(x[ok], f); s
}
# "a == b" or "a == 5" -> the first variable's values and the second's (or a number)
equals <- function(v, d) {
  s <- trimws(strsplit(sub("==", "=", paste(v, collapse = " "), fixed = TRUE), "=", fixed = TRUE)[[1]]); if (length(s) != 2) stop("syntax: var == number, var1 == var2, or var, by(group)", call. = FALSE)
  num <- suppressWarnings(as.numeric(s[2])); a <- pelican_num(d, s[1]); names <- c(pelican_find(s[1]), if (is.na(num)) pelican_find(s[2]))
  if (!is.na(num)) list(a = a[!is.na(a)], value = num, names = names) else { b <- pelican_num(d, s[2]); ok <- !is.na(a) & !is.na(b); list(a = a[ok], b = b[ok], names = names) }
}
tails <- function(what, st, lower, two, upper) say("", sprintf("   Ha: %s < 0               Ha: %s != 0                Ha: %s > 0", what, what, what), sprintf(" Pr(%s < %s) = %.4f         Pr(|%s| > |%s|) = %.4f          Pr(%s > %s) = %.4f", toupper(st), st, lower, toupper(st), st, two, toupper(st), st, upper))
pelican_ttest <- pelican_command(options = c(by = 2, unequal = 3, welch = 1, level = 1, unpaired = 3), run = function(v, o, d) {
  lev <- opt_num(o, "level", 95); q <- function(df) stats::qt(1 - (1 - lev / 100) / 2, df)
  line <- function(name, x) { n <- length(x); se <- stats::sd(x) / sqrt(n); say(sprintf("%9s %s %8d %s %s %s %s %s", short(name, 9), bar, n, fw(mean(x), 10), fw(se, 10), fw(stats::sd(x), 10), fw(mean(x) - q(n - 1) * se, 11), fw(mean(x) + q(n - 1) * se, 10))) }
  head <- function(t, first = "Variable") say("", t, strrep("\u2500", 78), sprintf("%9s %s %8s %10s %10s %10s   [%g%% conf. interval]", first, bar, "Obs", "Mean", "Std. err.", "Std. dev.", lev), rule(10, 67))
  done <- function(what, t, df, extra) { tails(what, "t", stats::pt(t, df), 2 * stats::pt(-abs(t), df), stats::pt(-t, df)); list(r = c(extra, list(t = t, df_t = df, p = 2 * stats::pt(-abs(t), df), p_l = stats::pt(t, df), p_u = stats::pt(-t, df)))) }
  if (is.null(o$by)) {
    e <- equals(v, d)
    if (is.null(e$b)) { x <- e$a; n <- length(x); if (n < 2) stop("insufficient observations", call. = FALSE); head("One-sample t test"); line(e$names, x); say(strrep("\u2500", 78)); se <- stats::sd(x) / sqrt(n); t <- (mean(x) - e$value) / se
      say(sprintf("    mean = mean(%s)%s t = %8.4f", e$names, strrep(" ", max(0, 42 - nchar(e$names))), t), sprintf("%-41s%s = %8s", paste("H0: mean =", g(e$value)), "Degrees of freedom", g(n - 1)))
      return(done("mean", t, n - 1, list(N_1 = n, mu_1 = mean(x), sd_1 = stats::sd(x), se = se))) }
    if (!on(o, "unpaired")) { a <- e$a; b <- e$b; n <- length(a); if (n < 2) stop("insufficient observations", call. = FALSE); head("Paired t test"); line(e$names[1], a); line(e$names[2], b); say(rule(10, 67)); line("diff", a - b); say(strrep("\u2500", 78)); se <- stats::sd(a - b) / sqrt(n); t <- mean(a - b) / se
      say(sprintf("     mean(diff) = mean(%s - %s)   t = %8.4f", e$names[1], e$names[2], t), sprintf("%-41s%s = %8s", "H0: mean(diff) = 0", "Degrees of freedom", g(n - 1)))
      return(done("mean(diff)", t, n - 1, list(N_1 = n, mu_1 = mean(a), mu_2 = mean(b), se = se))) }
    s <- list(e$a, e$b); names(s) <- e$names
  } else s <- two_groups(d, v[1], o$by)
  a <- s[[1]]; b <- s[[2]]; n1 <- length(a); n2 <- length(b); v1 <- stats::var(a) / n1; v2 <- stats::var(b) / n2; w <- on(o, "welch"); un <- w || on(o, "unequal")
  if (un) { se <- sqrt(v1 + v2); df <- if (w) -2 + (v1 + v2)^2 / (v1^2 / (n1 + 1) + v2^2 / (n2 + 1)) else (v1 + v2)^2 / (v1^2 / (n1 - 1) + v2^2 / (n2 - 1)) }
  else { df <- n1 + n2 - 2; se <- sqrt(((n1 - 1) * stats::var(a) + (n2 - 1) * stats::var(b)) / df * (1 / n1 + 1 / n2)) }
  t <- (mean(a) - mean(b)) / se; head(paste("Two-sample t test with", if (un) "unequal" else "equal", "variances"), "Group"); line(names(s)[1], a); line(names(s)[2], b); say(rule(10, 67)); line("Combined", c(a, b)); say(rule(10, 67))
  D <- mean(a) - mean(b); say(sprintf("%9s %s %8s %s %s %10s %s %s", "diff", bar, "", fw(D, 10), fw(se, 10), "", fw(D - q(df) * se, 11), fw(D + q(df) * se, 10)), strrep("\u2500", 78))
  say(sprintf("    diff = mean(%s) - mean(%s)   t = %8.4f", names(s)[1], names(s)[2], t), sprintf("%-32s%s = %8s", "H0: diff = 0", if (w) "Welch's degrees of freedom" else if (un) "Satterthwaite's degrees of freedom" else "Degrees of freedom", g(round(df, 4))))
  done("diff", t, df, list(N_1 = n1, N_2 = n2, mu_1 = mean(a), mu_2 = mean(b), sd_1 = stats::sd(a), sd_2 = stats::sd(b), se = se))
})
pelican_prtest <- pelican_command(options = c(by = 2, level = 1), run = function(v, o, d) {
  if (is.null(o$by)) { e <- equals(v, d); if (is.null(e$value)) s <- stats::setNames(list(e$a, e$b), e$names) else { if (!all(e$a %in% 0:1)) stop(e$names, " must be 0/1", call. = FALSE); n <- length(e$a); p <- mean(e$a); z <- (p - e$value) / sqrt(e$value * (1 - e$value) / n)
      say("", sprintf("One-sample test of proportion    Number of obs = %d", n), sprintf("  %s: proportion %s, H0: p = %s, z = %.4f", e$names, g(p), g(e$value), z)); tails("p", "z", stats::pnorm(z), 2 * stats::pnorm(-abs(z)), stats::pnorm(-z)); return(list(r = list(N = n, P = p, z = z, p = 2 * stats::pnorm(-abs(z))))) } }
  else s <- two_groups(d, v[1], o$by)
  if (!all(unlist(s) %in% 0:1)) stop(v[1], " must be 0/1", call. = FALSE)
  n <- lengths(s); p <- vapply(s, mean, 0); D <- p[[1]] - p[[2]]; se <- sqrt(sum(p * (1 - p) / n)); pp <- sum(n * p) / sum(n); se0 <- sqrt(pp * (1 - pp) * sum(1 / n)); z <- D / se0; k <- stats::qnorm(1 - (1 - opt_num(o, "level", 95) / 100) / 2)
  say("", "Two-sample test of proportions", sprintf("%12s: n = %d, proportion = %s, std. err. = %s", names(s), n, g(p), g(sqrt(p * (1 - p) / n))), sprintf("%12s: %s   [%s, %s]   z = %.4f", "diff", g(D), g(D - k * se), g(D + k * se), z)); tails("diff", "z", stats::pnorm(z), 2 * stats::pnorm(-abs(z)), stats::pnorm(-z))
  list(r = list(N_1 = n[[1]], N_2 = n[[2]], P_1 = p[[1]], P_2 = p[[2]], P_diff = D, z = z, p = 2 * stats::pnorm(-abs(z))))
})
pelican_sdtest <- pelican_command(options = c(by = 2, level = 1), run = function(v, o, d) {
  if (is.null(o$by)) { e <- equals(v, d); if (!is.null(e$value)) { n <- length(e$a); c <- (n - 1) * stats::var(e$a) / e$value^2; l <- stats::pchisq(c, n - 1); say("", sprintf("One-sample test of variance: sd = %s, H0: sd = %s", g(stats::sd(e$a)), g(e$value)), sprintf("chi2(%d) = %.4f   2*Pr = %.4f", n - 1L, c, 2 * min(l, 1 - l))); return(list(r = list(N = n, chi2 = c, p = 2 * min(l, 1 - l)))) }; s <- stats::setNames(list(e$a, e$b), e$names) }
  else s <- two_groups(d, v[1], o$by)
  n <- lengths(s); f <- stats::var(s[[1]]) / stats::var(s[[2]]); l <- stats::pf(f, n[1] - 1, n[2] - 1)[[1]]
  say("", "Variance ratio test", sprintf("%12s: n = %d, std. dev. = %s", names(s), n, g(vapply(s, stats::sd, 0))), sprintf("    ratio = sd(%s) / sd(%s)     F(%d, %d) = %.4f", names(s)[1], names(s)[2], n[1] - 1L, n[2] - 1L, f), sprintf("    2*Pr = %.4f", 2 * min(l, 1 - l)))
  list(r = list(F = f, p = 2 * min(l, 1 - l), sd_1 = stats::sd(s[[1]]), sd_2 = stats::sd(s[[2]])))
})
pelican_oneway <- pelican_command(options = c(tabulate = 1, bonferroni = 1, scheffe = 2, sidak = 2), run = function(v, o, d) {
  if (length(v) != 2) stop("syntax: oneway response group", call. = FALSE)
  y <- pelican_num(d, v[1]); f <- pelican_factor(d[[pelican_find(v[2])]]); ok <- !is.na(y) & !is.na(f); y <- y[ok]; f <- droplevels(f[ok]); k <- nlevels(f); n <- length(y); if (k < 2) stop("insufficient observations", call. = FALSE)
  if (on(o, "tabulate")) pelican_tab_means(f, stats::setNames(data.frame(y), pelican_find(v[1])), v[2], pelican_find(v[1]))
  m <- tapply(y, f, mean); c <- table(f); ssb <- sum(c * (m - mean(y))^2); ssw <- sum((y - m[f])^2); msw <- ssw / (n - k); F <- ssb / (k - 1) / msw; p <- stats::pf(F, k - 1, n - k, lower.tail = FALSE)
  row <- function(a, ss, df, rest = "") say(sprintf("%-16s%s %6d %s%s", a, fw(ss, 12), as.integer(df), fw(ss / df, 13), rest)); say("", "Analysis of variance", sprintf("%-16s%12s %6s %13s %9s %8s", "Source", "SS", "df", "MS", "F", "Prob > F"), strrep("\u2500", 68))
  row("Between groups", ssb, k - 1, sprintf(" %9.2f %8.4f", F, p)); row("Within groups", ssw, n - k); say(strrep("\u2500", 68)); row("Total", ssb + ssw, n - 1)
  v2 <- tapply(y, f, stats::var); if (all(c > 1) && all(v2 > 0)) { b <- ((n - k) * log(msw) - sum((c - 1) * log(v2))) / (1 + (sum(1 / (c - 1)) - 1 / (n - k)) / (3 * (k - 1))); say("", sprintf("Bartlett's equal-variances test: chi2(%d) = %8.4f    Prob>chi2 = %.3f", k - 1L, b, stats::pchisq(b, k - 1, lower.tail = FALSE))) }
  how <- intersect(names(o), c("bonferroni", "scheffe", "sidak"))
  for (h in how) { say("", sprintf("Comparison by group (%s)", h)); N <- k * (k - 1) / 2
    for (i in 2:k) for (j in 1:(i - 1)) { D <- m[[i]] - m[[j]]; t2 <- D^2 / (msw * (1 / c[[i]] + 1 / c[[j]])); q <- 2 * stats::pt(-sqrt(t2), n - k); q <- switch(h, bonferroni = min(1, q * N), sidak = 1 - (1 - q)^N, scheffe = stats::pf(t2 / (k - 1), k - 1, n - k, lower.tail = FALSE)); say(sprintf("  %12s - %-12s %s   p = %.3f", short(names(m)[i], 12), short(names(m)[j], 12), fw(D, 10), q)) } }
  list(r = list(N = n, F = F, df_m = k - 1, df_r = n - k, mss = ssb, rss = ssw, p = p))
})
pelican_ranksum <- pelican_command(options = c(by = 2, porder = 2), run = function(v, o, d) {
  if (is.null(o$by)) stop("option by() required", call. = FALSE)
  s <- two_groups(d, v[1], o$by); n1 <- length(s[[1]]); n2 <- length(s[[2]]); n <- n1 + n2; r <- rank(unlist(s)); w <- sum(r[1:n1]); ex <- n1 * (n + 1) / 2; un <- n1 * n2 * (n + 1) / 12; adj <- n1 * n2 / n * stats::var(r); z <- (w - ex) / sqrt(adj); p <- 2 * stats::pnorm(-abs(z))
  say("", "Two-sample Wilcoxon rank-sum (Mann-Whitney) test", "", sprintf("%12s %s %8s %11s %11s", short(o$by, 12), bar, "Obs", "Rank sum", "Expected"), rule(13, 33), sprintf("%12s %s %8d %s %s", short(names(s), 12), bar, c(n1, n2), fw(c(w, sum(r) - w), 11), fw(c(ex, n2 * (n + 1) / 2), 11)), "", sprintf("Unadjusted variance %s", fw(un, 12)), sprintf("Adjustment for ties %s", fw(adj - un, 12)), sprintf("Adjusted variance   %s", fw(adj, 12)), "", sprintf("         z = %6.3f", z), sprintf("Prob > |z| = %.4f", p))
  if (on(o, "porder")) say("", sprintf("P{%s > %s} = %.3f", names(s)[1], names(s)[2], (w - n1 * (n1 + 1) / 2) / (n1 * n2)))
  list(r = list(N_1 = n1, N_2 = n2, sum_obs = w, sum_exp = ex, Var_a = adj, z = z, p = p))
})
pelican_signrank <- pelican_command(run = function(v, o, d) {
  e <- equals(v, d); x <- e$a - if (is.null(e$b)) e$value else e$b; r <- rank(abs(x)); pos <- sum(r[x > 0]); neg <- sum(r[x < 0]); ex <- (pos + neg) / 2; V <- sum(r[x != 0]^2) / 4; z <- (pos - ex) / sqrt(V); p <- 2 * stats::pnorm(-abs(z))
  say("", "Wilcoxon signed-rank test", "", sprintf("%12s %s %8s %11s %11s", "Sign", bar, "Obs", "Sum ranks", "Expected"), rule(13, 33), sprintf("%12s %s %8d %s %s", c("Positive", "Negative", "Zero"), bar, c(sum(x > 0), sum(x < 0), sum(x == 0)), fw(c(pos, neg, sum(r[x == 0])), 11), fw(c(ex, ex, sum(r[x == 0])), 11)), "", sprintf("Adjusted variance   %s", fw(V, 12)), sprintf("         z = %6.3f", z), sprintf("Prob > |z| = %.4f", p))
  list(r = list(N_pos = sum(x > 0), N_neg = sum(x < 0), N_tie = sum(x == 0), sum_pos = pos, Var_a = V, z = z, p = p))
})
pelican_kwallis <- pelican_command(options = c(by = 2), run = function(v, o, d) {
  if (is.null(o$by)) stop("option by() required", call. = FALSE)
  y <- pelican_num(d, v[1]); f <- pelican_factor(d[[pelican_find(o$by)]]); ok <- !is.na(y) & !is.na(f); r <- rank(y[ok]); f <- droplevels(f[ok]); n <- length(r); c <- table(f); s <- tapply(r, f, sum); h <- 12 / (n * (n + 1)) * sum(s^2 / c) - 3 * (n + 1); ty <- table(r); adj <- h / (1 - sum(ty^3 - ty) / (n^3 - n)); df <- nlevels(f) - 1L
  say("", "Kruskal-Wallis equality-of-populations rank test", "", sprintf("%12s %s %8s %11s", short(o$by, 12), bar, "Obs", "Rank sum"), rule(13, 21), sprintf("%12s %s %8d %s", short(names(c), 12), bar, as.integer(c), fw(s, 11)), "", sprintf("  chi2(%d) = %8.3f   Prob = %.4f", df, h, stats::pchisq(h, df, lower.tail = FALSE)), sprintf("  chi2(%d) with ties = %8.3f   Prob = %.4f", df, adj, stats::pchisq(adj, df, lower.tail = FALSE)))
  list(r = list(df = df, chi2 = h, chi2_adj = adj, p = stats::pchisq(adj, df, lower.tail = FALSE)))
})
pelican_swilk <- pelican_command(run = function(v, o, d) {
  say("", "Shapiro-Wilk W test for normal data", "", sprintf("%12s %s %10s %10s %10s", "Variable", bar, "Obs", "W", "Prob>z"), rule(13, 34)); r <- NULL
  for (n in pelican_vars(v)) { x <- pelican_num(d, n); s <- stats::shapiro.test(x[!is.na(x)]); r <- list(N = sum(!is.na(x)), W = s$statistic[[1]], p = s$p.value); say(sprintf("%12s %s %10d %10.5f %10.5f", short(n, 12), bar, r$N, r$W, r$p)) }
  list(r = r)
})
