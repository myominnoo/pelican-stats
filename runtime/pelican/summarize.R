# summarize (task C4), Stata rules: missing values dropped; sd and Var with n - 1; string variables N = 0.
pelican_percentile <- function(x, p) {  # x sorted, no missing
  n <- length(x); if (!n) return(NA_real_)
  np <- n * p / 100; i <- floor(np)
  if (abs(np - i) < 1e-11 * max(1, np) && i > 0) { if (i >= n) x[n] else (x[i] + x[i + 1]) / 2 } else x[min(i + 1, n)]
}
pelican_moments <- function(x) {
  x <- x[!is.na(x)]; n <- length(x)
  if (!n) return(list(N = 0, sum_w = 0, sum = 0))
  m <- mean(x); m2 <- mean((x - m)^2)
  list(N = n, sum_w = n, mean = m, Var = if (n > 1) stats::var(x) else NA, sd = if (n > 1) stats::sd(x) else NA,
    skewness = if (m2 > 0) mean((x - m)^3) / m2^1.5 else NA, kurtosis = if (m2 > 0) mean((x - m)^4) / m2^2 else NA,
    sum = sum(x), min = min(x), max = max(x))
}
pelican_summarize <- pelican_command(options = c(detail = 1, meanonly = 5), run = function(v, o, d) {
  vars <- pelican_vars(v); s <- list()
  if (!on(o, "detail") && !on(o, "meanonly")) say(sprintf("%12s %s %10s %10s %10s %10s %10s", "Variable", bar, "Obs", "Mean", "Std. dev.", "Min", "Max"), rule(13, 56))
  for (n in vars) {
    x <- pelican_plain(d[[n]]); if (!is.numeric(x)) x <- numeric()
    s <- pelican_moments(x)
    if (on(o, "detail")) s <- c(s, pelican_detail(sort(x), s, var_label(pelican_data, n)))
    else if (on(o, "meanonly")) s <- s[intersect(names(s), c("N", "sum_w", "sum", "mean", "min", "max"))]
    else if (s$N == 0) say(sprintf("%12s %s %10d", short(n, 12), bar, 0L))
    else say(sprintf("%12s %s %10.0f %s %s %s %s", short(n, 12), bar, s$N, fw(s$mean, 10), fw(s$sd, 10), fw(s$min, 10), fw(s$max, 10)))
  }
  list(r = s)
})
pelican_detail <- function(x, s, title) {
  say("", paste0(strrep(" ", max(0, (61 - nchar(title)) %/% 2)), title), strrep("\u2500", 61))
  if (!s$N) { say("  no observations"); return(list()) }
  at <- c(1, 5, 10, 25, 50, 75, 90, 95, 99)
  p <- vapply(at, function(q) pelican_percentile(x, q), 0)
  small <- fw(x[pmin(1:4, s$N)], 11); large <- fw(x[pmax(s$N - 3:0, 1)], 11)
  row <- function(a, b, c, k = "", val = "") say(sub("\\s+$", "", sprintf("%4s %11s %11s      %-12s%11s", a, b, c, k, val)))
  row("", "Percentiles", "Smallest"); row("1%", fw(p[1], 11), small[1]); row("5%", fw(p[2], 11), small[2])
  row("10%", fw(p[3], 11), small[3], "Obs", g(s$N)); row("25%", fw(p[4], 11), small[4], "Sum of wgt.", g(s$N)); say("")
  row("50%", fw(p[5], 11), "", "Mean", fw(s$mean, 11)); row("", "", "Largest", "Std. dev.", fw(s$sd, 11))
  row("75%", fw(p[6], 11), large[1]); row("90%", fw(p[7], 11), large[2], "Variance", fw(s$Var, 11))
  row("95%", fw(p[8], 11), large[3], "Skewness", fw(s$skewness, 11)); row("99%", fw(p[9], 11), large[4], "Kurtosis", fw(s$kurtosis, 11))
  stats::setNames(as.list(p), paste0("p", at))
}

# tabstat vars, stat(mean sd ...) by(group)
pelican_tabstat <- pelican_command(options = c(statistics = 1, by = 2, columns = 1, nototal = 3), run = function(v, o, d) {
  vars <- pelican_vars(v); want <- opt_words(o, "statistics"); if (!length(want)) want <- "mean"
  one <- function(x, s) {
    x <- sort(x); m <- pelican_moments(x); q <- function(p) pelican_percentile(x, p)
    val <- switch(s, mean = m$mean, n = , count = m$N, sum = m$sum, sd = m$sd, variance = , var = m$Var, min = m$min, max = m$max,
      range = m$max - m$min, cv = m$sd / m$mean, semean = m$sd / sqrt(m$N), skewness = m$skewness, kurtosis = m$kurtosis,
      median = , p50 = q(50), iqr = q(75) - q(25),
      if (grepl("^p[0-9]+$", s)) q(as.numeric(substring(s, 2))) else stop("unknown statistic: ", s, call. = FALSE))
    if (is.null(val)) NA else val
  }
  by <- if (!is.null(o$by)) pelican_find(o$by)
  f <- if (length(by)) pelican_factor(d[[by]]) else factor(rep("", nrow(d)))
  groups <- c(if (length(by)) levels(f), if (!on(o, "nototal")) "Total")
  head <- if (length(by)) by else "Stats"
  say("", paste0(right(head, 12), if (length(by) && length(want) > 1) sprintf(" %8s", "Stats"), " ", bar, paste(right(vars, 11), collapse = "")), rule(13 + if (length(by) && length(want) > 1) 9 else 0, 11 * length(vars) + 1))
  last <- NULL
  for (k in groups) {
    use <- if (k == "Total") if (length(by)) !is.na(f) else rep(TRUE, nrow(d)) else f %in% k
    m <- vapply(vars, function(n) vapply(want, function(s) one(pelican_num(d, n)[use], tolower(s)), 0), numeric(length(want)))
    last <- matrix(m, length(want), dimnames = list(want, vars))
    for (i in seq_along(want)) {
      name <- if (!length(by)) want[i] else if (i == 1) k else ""
      say(paste0(right(name, 12), if (length(by) && length(want) > 1) sprintf(" %8s", want[i]), " ", bar, paste(fw(last[i, ], 11), collapse = "")))
    }
  }
  list(r = list(StatTotal = last))
})

# ci means | ci proportions   and   mean varlist
pelican_ci <- pelican_command(options = c(level = 1, exact = 2, wald = 2, wilson = 2), run = function(v, o, d) {
  kind <- if (length(v) && startsWith("proportions", v[1]) && nchar(v[1]) >= 4) "p" else "m"
  if (length(v) && (kind == "p" || startsWith("means", v[1]) && nchar(v[1]) >= 4)) v <- v[-1]
  lev <- opt_num(o, "level", 95); a <- 1 - lev / 100; r <- list()
  say("", sprintf("%12s %s %10s %11s %11s   [%g%% conf. interval]", "Variable", bar, "Obs", if (kind == "p") "Proportion" else "Mean", "Std. err.", lev), rule(13, 62))
  for (n in pelican_vars(v)) {
    x <- pelican_num(d, n); x <- x[!is.na(x)]; N <- length(x); m <- mean(x)
    if (kind == "p") {
      if (!all(x %in% 0:1)) stop(n, " must be 0/1", call. = FALSE)
      k <- sum(x); se <- sqrt(m * (1 - m) / N); z <- stats::qnorm(1 - a / 2)
      ci <- if (on(o, "wald")) m + c(-1, 1) * z * se
        else if (on(o, "wilson")) ((m + z^2 / (2 * N)) + c(-1, 1) * z * sqrt(m * (1 - m) / N + z^2 / (4 * N^2))) / (1 + z^2 / N)
        else c(if (k == 0) 0 else stats::qbeta(a / 2, k, N - k + 1), if (k == N) 1 else stats::qbeta(1 - a / 2, k + 1, N - k))
    } else { se <- stats::sd(x) / sqrt(N); ci <- m + c(-1, 1) * stats::qt(1 - a / 2, N - 1) * se }
    say(sprintf("%12s %s %10.0f %s %s  %s %s", short(n, 12), bar, N, fw(m, 11), fw(se, 11), fw(ci[1], 11), fw(ci[2], 11)))
    r <- list(N = N, mean = m, se = se, lb = ci[1], ub = ci[2], level = lev)
    if (kind == "p") names(r)[2] <- "proportion"
  }
  list(r = r)
})

# codebook and misstable
pelican_codebook <- pelican_command(options = c(compact = 1), run = function(v, o, d) {
  for (n in pelican_vars(v)) {
    x <- d[[n]]; p <- pelican_plain(x); miss <- if (is.numeric(p)) is.na(p) else !nzchar(p) | is.na(p); u <- sort(unique(p[!miss]))
    say("", paste0(n, "  ", if (var_label(d, n) != n) var_label(d, n)), strrep("\u2500", 61),
      sprintf("  Type: %-10s  Unique values: %-8d  Missing: %d/%d", if (is.numeric(p)) "numeric" else "string", length(u), sum(miss), length(p)))
    if (length(u) && length(u) <= 9) { t <- table(factor(p[!miss], levels = u)); lab <- level_names(x, u)
      say("  Tabulation:  Freq.  Value", sprintf("  %18d  %s%s", as.integer(t), if (is.numeric(u)) g(u) else u, ifelse(lab != (if (is.numeric(u)) g(u) else u), paste0("  ", lab), ""))) }
    else if (is.numeric(p) && length(u)) { s <- pelican_moments(p); q <- vapply(c(10, 25, 50, 75, 90), function(k) pelican_percentile(sort(p), k), 0)
      say(sprintf("  Range: [%s, %s]   Mean: %s   Std. dev.: %s", g(s$min), g(s$max), g(s$mean), g(s$sd)), paste0("  Percentiles 10/25/50/75/90: ", paste(g(q), collapse = "  "))) }
    else if (length(u)) say(paste0("  Examples: ", paste(utils::head(u, 4), collapse = ", ")))
  }
  NULL
})
pelican_misstable <- pelican_command(options = c(all = 1), run = function(v, o, d) {
  if (length(v) && startsWith("summarize", v[1]) && nchar(v[1]) >= 3) v <- v[-1]
  say("", sprintf("%12s %s %10s %10s %10s", "Variable", bar, "Missing", "Obs", "Percent"), rule(13, 34)); any <- 0
  for (n in pelican_vars(v)) { p <- pelican_plain(d[[n]]); k <- sum(if (is.numeric(p)) is.na(p) else is.na(p) | !nzchar(p)); any <- any + k
    if (k || on(o, "all")) say(sprintf("%12s %s %10d %10d %10.2f", short(n, 12), bar, k, length(p) - k, 100 * k / length(p))) }
  if (!any && !on(o, "all")) say("(no missing values)")
  list(r = list(N_missing = any))
})
