# Regression models: regress, logit, logistic, probit, poisson, and what follows them: predict, test,
# testparm, lincom, margins, estat. Standard errors follow Stata's documented choices:
#   regress: s2 * inv(X'X); robust n/(n-k); cluster G/(G-1) * (n-1)/(n-k), t with G-1 df
#   likelihood models: observed information; robust n/(n-1); cluster G/(G-1); z

# ---- terms: x, i.x, ib2.x, c.x, a#b, a##b
pelican_piece <- function(t, d, factor_default, levels) {
  m <- regmatches(t, regexec("^(i|c|ib?([0-9.]+)|b([0-9.]+))\\.(.+)$", t))[[1]]
  name <- pelican_find(if (length(m)) m[5] else t, names(d))
  if (if (length(m)) m[2] == "c" else !factor_default) return(list(var = name, cont = TRUE, cols = matrix(pelican_num(d, name)), key = name, label = name, base = FALSE))
  x <- pelican_num(d, name)
  lv <- if (!is.null(levels[[name]])) levels[[name]] else sort(unique(x[!is.na(x)]))
  if (any(lv < 0 | lv != round(lv))) stop(name, ": factor variables may not contain negative or noninteger values", call. = FALSE)
  base <- if (length(m)) suppressWarnings(as.numeric(paste0(m[3], m[4]))) else NA
  base <- if (is.na(base)) lv[1] else base
  if (!base %in% lv) stop("base level ", g(base), " is not in ", name, call. = FALSE)
  list(var = name, cont = FALSE, cols = outer(x, lv, `==`) + 0, key = paste0(g(lv), ".", name), label = level_names(d[[name]], lv), base = lv == base, levels = lv)
}
pelican_design <- function(tokens, d, levels = list()) {
  terms <- unlist(lapply(tokens, function(t) {
    if (!grepl("##", t, fixed = TRUE)) return(if (grepl("[.#]", t)) t else pelican_vars(t, names(d)))
    p <- strsplit(t, "##", fixed = TRUE)[[1]]; p <- ifelse(grepl(".", p, fixed = TRUE), p, paste0("i.", p))
    unlist(lapply(seq_along(p), function(k) utils::combn(p, k, paste, collapse = "#")))
  }))
  cols <- list(); info <- NULL; vars <- character(); main <- terms[!grepl("#", terms, fixed = TRUE)]
  for (t in unique(terms)) {
    p <- strsplit(t, "#", fixed = TRUE)[[1]]
    ps <- lapply(p, pelican_piece, d = d, factor_default = length(p) > 1, levels = levels)
    has_main <- vapply(p, function(q) any(sub("^i\\.", "", main) == sub("^i\\.", "", q)), TRUE)
    at <- expand.grid(rev(lapply(ps, function(q) seq_along(q$key)))); at <- at[, rev(seq_along(ps)), drop = FALSE]
    for (r in seq_len(nrow(at))) {
      j <- as.integer(at[r, ]); base <- mapply(function(q, i) q$base[i], ps, j)
      if (if (all(has_main) || length(p) == 1) any(base) else all(base | vapply(ps, `[[`, TRUE, "cont")) && any(base)) next
      key <- paste(mapply(function(q, i) if (q$cont && length(ps) > 1) paste0("c.", q$key[i]) else q$key[i], ps, j), collapse = "#")
      cols[[key]] <- Reduce(`*`, mapply(function(q, i) q$cols[, i], ps, j, SIMPLIFY = FALSE))
      cont <- all(vapply(ps, `[[`, TRUE, "cont"))
      info <- rbind(info, data.frame(key = key, group = if (cont) "" else paste(vapply(ps, `[[`, "", "var"), collapse = "#"),
        label = if (cont) key else paste(mapply(function(q, i) if (q$cont) "" else q$label[i], ps, j), collapse = "#")))
    }
    for (q in ps) { vars <- union(vars, q$var); if (!q$cont) levels[[q$var]] <- q$levels }
  }
  X <- if (length(cols)) do.call(cbind, cols) else matrix(0, nrow(d), 0)
  list(X = X, info = info, vars = vars, levels = levels)
}
# Rows with everything present, the design matrix with _cons last, and collinear terms left out.
pelican_setup <- function(v, o, d, need_y = TRUE) {
  if (!length(v)) stop("varlist required", call. = FALSE)
  y <- if (need_y) pelican_find(v[1]); x <- if (need_y) v[-1] else v
  extra <- c(if (!is.null(o$vce)) sub("^cl\\S*\\s+", "", trimws(grep("^\\s*cl", o$vce, value = TRUE))), o$cluster, o$exposure, o$offset)
  used <- pelican_design(x, d)$vars
  rows <- attr(d, "rows"); keep <- complete(d, c(y, used, vapply(extra, pelican_find, ""))); d <- take(d, keep)
  m <- pelican_design(x, d); X <- m$X; info <- m$info
  if (!on(o, "noconstant")) { X <- cbind(X, `_cons` = rep(1, nrow(X))); info <- rbind(info, data.frame(key = "_cons", group = "", label = "_cons")) }
  if (!nrow(X)) stop("no observations", call. = FALSE)
  if (ncol(X) > 1) {
    first <- if (on(o, "noconstant")) seq_len(ncol(X)) else c(ncol(X), seq_len(ncol(X) - 1))
    q <- qr(X[, first, drop = FALSE], tol = 1e-9); out <- sort(first[q$pivot[seq_along(q$pivot) > q$rank]])
    if (length(out)) { say(paste0("note: ", info$key[out], " omitted because of collinearity")); X <- X[, -out, drop = FALSE]; info <- info[-out, , drop = FALSE] }
  }
  if (nrow(X) <= ncol(X)) stop("insufficient observations", call. = FALSE)
  vce <- if (!is.null(o$vce)) trimws(o$vce) else if (!is.null(o$cluster)) paste("cluster", o$cluster) else if (on(o, "robust")) "robust" else ""
  cl <- if (startsWith(vce, "cl")) pelican_find(sub("^cl\\S*\\s+", "", vce))
  if (!vce %in% "" && is.null(cl) && !startsWith("robust", vce)) stop("vce(", vce, ") not allowed", call. = FALSE)
  list(y = if (need_y) pelican_num(d, y), yname = y, X = X, info = info, d = d, rows = rows[keep], tokens = x, levels = m$levels, cons = !on(o, "noconstant"),
    robust = nzchar(vce), cluster = cl, groups = if (!is.null(cl)) as.character(pelican_plain(d[[cl]])))
}
meat <- function(s, groups) crossprod(if (is.null(groups)) s else rowsum(s, groups))
wald <- function(b, V, idx) { if (!length(idx)) return(NA); drop(crossprod(b[idx], solve(V[idx, idx, drop = FALSE], b[idx]))) }

# ---- the coefficient table (layout as in src/commands.rs)
pelican_table <- function(name, b, se, info, df = NULL, level = 95, head = "Coefficient", eform = FALSE, robust = FALSE) {
  a <- (1 - level / 100) / 2; z <- b / se; q <- if (is.null(df)) stats::qnorm(1 - a) else stats::qt(1 - a, df)
  p <- if (is.null(df)) 2 * stats::pnorm(-abs(z)) else 2 * stats::pt(-abs(z), df)
  lo <- b - q * se; hi <- b + q * se
  if (eform) { se <- exp(b) * se; b <- exp(b); lo <- exp(lo); hi <- exp(hi) }
  say(strrep("\u2500", 78)); if (robust) say(sprintf("%12s %s               Robust", "", bar))
  stat <- if (is.null(df)) "z" else "t"
  say(sprintf("%12s %s %11s  Std. err.      %s    P>|%s|     [%g%% conf. interval]", short(name, 12), bar, head, stat, stat, level), rule(13, 64))
  now <- ""
  for (i in seq_along(b)) {
    if (nzchar(info$group[i]) && info$group[i] != now) say(sprintf("%12s %s", short(info$group[i], 12), bar))
    now <- info$group[i]
    say(sprintf("%12s %s %s %s %8.2f %8.3f %s %s", short(info$label[i], 12), bar, fw(b[i], 10), fw(se[i], 10), z[i], p[i], fw(lo[i], 11), fw(hi[i], 11)))
  }
  say(strrep("\u2500", 78))
}
beside <- function(l, k, val) paste0(formatC(l, width = -50), sprintf("%-16s= %10s", k, val))
pelican_e <- function(m, b, V, ...) { V <- (V + t(V)) / 2; dimnames(V) <- list(m$info$key, m$info$key); list(e = c(list(...), list(depvar = m$yname, N = nrow(m$X), b = stats::setNames(as.numeric(b), m$info$key), V = V, info = m$info, tokens = m$tokens, levels = m$levels, cons = m$cons, rows = m$rows))) }

pelican_regress <- pelican_command(options = c(noconstant = 5, robust = 1, level = 1, vce = 3, cluster = 2, beta = 1), run = function(v, o, d) {
  m <- pelican_setup(v, o, d); X <- m$X; y <- m$y; n <- nrow(X); k <- ncol(X); level <- opt_num(o, "level", 95)
  q <- qr(X, tol = 1e-12); b <- qr.coef(q, y); i <- order(q$pivot); XX <- chol2inv(qr.R(q))[i, i, drop = FALSE]
  e <- y - drop(X %*% b); rss <- sum(e^2); tss <- if (m$cons) sum((y - mean(y))^2) else sum(y^2)
  df_m <- k - m$cons; df_r <- n - k; s2 <- rss / df_r; r2 <- 1 - rss / tss; ar2 <- 1 - (1 - r2) * (n - m$cons) / df_r
  V <- s2 * XX; df <- df_r
  if (m$robust) {
    M <- meat(X * e, m$groups); G <- length(unique(m$groups))
    if (!is.null(m$groups)) { if (G < 2) stop("insufficient clusters", call. = FALSE); df <- G - 1 }
    V <- XX %*% M %*% XX * if (is.null(m$groups)) n / df_r else G / (G - 1) * (n - 1) / df_r
  }
  slopes <- seq_len(df_m); F <- if (m$robust) tryCatch(wald(b, V, slopes) / df_m, error = function(e) NA) else (tss - rss) / df_m / s2
  pF <- if (df_m) stats::pf(F, df_m, df, lower.tail = FALSE) else NA; num <- function(x) if (is.na(x)) "." else sprintf("%.2f", x); pr <- function(x) if (is.na(x)) "." else sprintf("%.4f", x)
  if (!df_m) F <- NA
  say(""); H <- list(c("Number of obs", g(n)), c(sprintf("F(%d, %d)", df_m, df), num(F)), c("Prob > F", pr(pF)), c("R-squared", sprintf("%.4f", r2)), c("Adj R-squared", sprintf("%.4f", ar2)), c("Root MSE", if (sqrt(s2) < 1e5) sprintf("%.5g", sqrt(s2)) else fw(sqrt(s2), 10)))
  if (m$robust) { say(beside("Linear regression", H[[1]][1], H[[1]][2])); for (h in H[c(2:4, 6)]) say(beside("", h[1], h[2])); if (!is.null(m$cluster)) say(sprintf("(standard errors adjusted for %d clusters in %s)", G, m$cluster)) }
  else { line <- function(name, ss, f) sprintf("%12s %s %s %6s %s", name, bar, fw(ss, 10), g(f), fw(ss / f, 11))
    L <- c(sprintf("%12s %s %10s %6s %11s", "Source", bar, "SS", "df", "MS"), rule(13, 33), line("Model", tss - rss, df_m), line("Residual", rss, df_r), rule(13, 33), line("Total", tss, df_m + df_r))
    for (i in 1:6) say(beside(L[i], H[[i]][1], H[[i]][2])) }
  say(""); pelican_table(m$yname, b, sqrt(diag(V)), m$info, df, level, robust = m$robust)
  if (on(o, "beta")) { sb <- b * apply(X, 2, stats::sd) / stats::sd(y); say("Standardized coefficients (beta):", sprintf("%12s %s %s", short(m$info$key, 12), bar, fw(sb, 10))[slopes]) }
  pelican_e(m, b, V, cmd = "regress", df_m = df_m, df_r = df, F = F, r2 = r2, r2_a = ar2, rmse = sqrt(s2), rss = rss, mss = tss - rss, ll = -n / 2 * (log(2 * pi) + log(rss / n) + 1))
})

# ---- maximum likelihood by Newton steps. For each family: log likelihood, d/dxb, -d2/dxb2.
pelican_families <- list(
  logit = list(ll = function(y, xb) ifelse(y == 1, stats::plogis(xb, log.p = TRUE), stats::plogis(-xb, log.p = TRUE)), s = function(y, xb) y - stats::plogis(xb), h = function(y, xb) stats::dlogis(xb), mean = stats::plogis),
  probit = list(ll = function(y, xb) stats::pnorm((2 * y - 1) * xb, log.p = TRUE),
    s = function(y, xb) { q <- 2 * y - 1; q * exp(stats::dnorm(xb, log = TRUE) - stats::pnorm(q * xb, log.p = TRUE)) },
    h = function(y, xb) { q <- 2 * y - 1; l <- q * exp(stats::dnorm(xb, log = TRUE) - stats::pnorm(q * xb, log.p = TRUE)); l * (l + xb) }, mean = stats::pnorm),
  poisson = list(ll = function(y, xb) stats::dpois(y, exp(xb), log = TRUE), s = function(y, xb) y - exp(xb), h = function(y, xb) exp(xb), mean = exp))
pelican_newton <- function(f, y, X, off, start) {
  b <- start; ll <- sum(f$ll(y, drop(X %*% b) + off)); ok <- FALSE; trace <- ll
  for (i in 1:300) {
    xb <- drop(X %*% b) + off; H <- crossprod(X, X * f$h(y, xb)); s <- crossprod(X, f$s(y, xb))
    step <- tryCatch(drop(solve(H, s)), error = function(e) stop("the model cannot be estimated: a predictor may separate the outcome exactly", call. = FALSE)); k <- 1
    repeat { new <- sum(f$ll(y, drop(X %*% (b + k * step)) + off)); if (is.finite(new) && new >= ll - 1e-10 * abs(ll) || k < 1e-8) break; k <- k / 2 }
    b <- b + k * step; done <- sum(step * s) < 1e-12 * max(1, abs(ll)); ll <- new; trace <- c(trace, ll); if (done) { ok <- TRUE; break }
  }
  xb <- drop(X %*% b) + off; if (max(abs(b)) > 30 && any(abs(xb) > 30) && !identical(f, pelican_families$poisson)) say("note: a predictor separates the outcome (almost) exactly; its coefficient is not reliable")
  list(b = b, ll = ll, V = solve(crossprod(X, X * f$h(y, xb))), scores = X * f$s(y, xb), ok = ok)
}
pelican_ml <- function(kind, title, eform = NULL, head = "Coefficient") pelican_command(options = c(noconstant = 5, robust = 1, level = 1, vce = 3, cluster = 2, or = 2, irr = 2, coef = 2, exposure = 1, offset = 3), run = function(v, o, d) {
  m <- pelican_setup(v, o, d); X <- m$X; y <- m$y; n <- nrow(X); level <- opt_num(o, "level", 95); f <- pelican_families[[kind]]
  if (kind == "poisson") { if (any(y < 0)) stop(m$yname, " must be greater than or equal to zero", call. = FALSE) } else { y <- (y != 0) + 0; if (length(unique(y)) < 2) stop("outcome does not vary", call. = FALSE) }
  off <- if (!is.null(o$exposure)) log(pelican_num(m$d, o$exposure)) else if (!is.null(o$offset)) pelican_num(m$d, o$offset) else rep(0, n)
  if (any(!is.finite(off))) stop("exposure must be greater than zero", call. = FALSE)
  k <- ncol(X); start <- rep(0, k); if (kind == "poisson" && m$cons) start[k] <- log(sum(y) / sum(exp(off)))
  fit <- pelican_newton(f, y, X, off, start); V <- fit$V; df <- k - m$cons
  ll0 <- if (m$cons) pelican_newton(f, y, X[, k, drop = FALSE], off, start[k])$ll else sum(f$ll(y, off))
  if (m$robust) { G <- if (is.null(m$groups)) n else length(unique(m$groups)); V <- V %*% meat(fit$scores, m$groups) %*% V * G / (G - 1) }
  chi <- if (m$robust) wald(fit$b, V, seq_len(df)) else 2 * (fit$ll - ll0); if (!df) chi <- NA; p <- if (df) stats::pchisq(chi, df, lower.tail = FALSE) else NA
  say("", beside(title, "Number of obs", g(n)), beside("", sprintf("%s chi2(%d)", if (m$robust) "Wald" else "LR", df), if (df) sprintf("%.2f", chi) else "."), beside("", "Prob > chi2", if (df) sprintf("%.4f", p) else "."))
  say(beside(sprintf("%s = %s", if (m$robust) "Log pseudolikelihood" else "Log likelihood", fw(fit$ll, 10)), "Pseudo R2", sprintf("%.4f", 1 - fit$ll / ll0)), "")
  if (!fit$ok) say("note: convergence not achieved")
  if (!is.null(m$cluster)) say(sprintf("(standard errors adjusted for %d clusters in %s)", G, m$cluster))
  ex <- if (kind == "logit") (!is.null(eform) && !on(o, "coef")) || on(o, "or") else kind == "poisson" && on(o, "irr")
  pelican_table(m$yname, fit$b, sqrt(diag(V)), m$info, NULL, level, if (ex) if (kind == "logit") "Odds ratio" else "IRR" else "Coefficient", ex, m$robust)
  pelican_e(m, fit$b, V, cmd = kind, df_m = df, ll = fit$ll, ll_0 = ll0, chi2 = chi, p = p, r2_p = 1 - fit$ll / ll0, offset = c(o$exposure, o$offset), log_offset = !is.null(o$exposure))
})
pelican_logit <- pelican_ml("logit", "Logistic regression")
pelican_logistic <- pelican_ml("logit", "Logistic regression", eform = TRUE)
pelican_probit <- pelican_ml("probit", "Probit regression")
pelican_poisson <- pelican_ml("poisson", "Poisson regression")

# ---- after a model
last_model <- function(kinds = NULL) { e <- pelican_results$e; if (is.null(e$b)) stop("last estimates not found", call. = FALSE); if (length(kinds) && !e$cmd %in% kinds) stop("not available after ", e$cmd, call. = FALSE); e }
model_matrix <- function(e, d) { m <- pelican_design(e$tokens, d, e$levels); X <- if (e$cons) cbind(m$X, `_cons` = rep(1, nrow(d))) else m$X; X[, names(e$b), drop = FALSE] }
model_offset <- function(e, d) if (is.null(e$offset)) 0 else { x <- pelican_num(d, e$offset); if (isTRUE(e$log_offset)) log(x) else x }

pelican_predict <- pelican_command(options = c(xb = 1, residuals = 1, stdp = 4, pr = 1, n = 1, hr = 2), run = function(v, o, d) {
  e <- last_model(); name <- utils::tail(v, 1); if (length(name) != 1 || !grepl("^[A-Za-z_][A-Za-z0-9_]*$", name)) stop("syntax: predict newvar [, xb pr residuals stdp]", call. = FALSE)
  if (name %in% names(pelican_data)) stop("variable ", name, " already defined", call. = FALSE)
  X <- model_matrix(e, d); xb <- drop(X %*% e$b) + model_offset(e, d); f <- pelican_families[[e$cmd]]
  what <- if (length(o)) names(o)[1] else if (e$cmd == "regress") "xb" else if (e$cmd == "stcox") "hr" else "pr"
  x <- switch(what, xb = xb, stdp = sqrt(rowSums((X %*% e$V) * X)), hr = exp(xb), pr = , n = if (is.null(f)) stop("pr not available after ", e$cmd, call. = FALSE) else f$mean(xb),
    residuals = pelican_num(d, e$depvar) - if (is.null(f)) xb else f$mean(xb))
  if (!length(o)) say(paste0("(option ", what, " assumed)"))
  full <- pelican_data; new <- rep(NA_real_, nrow(full)); new[attr(d, "rows")] <- x
  attr(new, "label") <- switch(what, xb = "Linear prediction", stdp = "S.E. of the prediction", residuals = "Residuals", hr = "Relative hazard", if (e$cmd == "poisson") "Predicted number of events" else paste0("Pr(", e$depvar, ")"))
  full[[name]] <- new; if (anyNA(new)) say(sprintf("(%d missing values generated)", sum(is.na(new)))); pelican_set(full); NULL
})
coef_index <- function(e, t) {  # a name, i.x, 2.x or an abbreviation -> positions in e$b
  k <- names(e$b); if (t %in% k) return(match(t, k)); x <- sub("^i\\.", "", t)
  hit <- which(e$info$group == x | k == x); if (!length(hit)) hit <- which(k == tryCatch(pelican_find(x), error = function(...) ""))
  if (!length(hit)) stop(t, " not found in the model", call. = FALSE); hit
}
# A linear expression in the coefficients -> its weights and constant.
coef_linear <- function(e, text) {
  k <- names(e$b); t <- text; at <- order(-nchar(k)); id <- paste0("\u00a7", seq_along(k), "\u00a7")
  for (i in at) t <- gsub(paste0("(?<![A-Za-z0-9_.#\u00a7])", gsub("([.#])", "\\\\\\1", k[i]), "(?![A-Za-z0-9_.#\u00a7])"), id[i], t, perl = TRUE)
  t <- gsub("\u00a7([0-9]+)\u00a7", "b_[\\1]", t); x <- tryCatch(parse(text = t)[[1]], error = function(...) stop("cannot read: ", text, call. = FALSE))
  bad <- setdiff(all.names(x), c("b_", "[", "+", "-", "*", "/", "(")); if (length(bad)) stop(bad[1], " not found in the model", call. = FALSE)
  f <- function(b_) eval(x, list(b_ = b_)); c0 <- f(rep(0, length(k))); w <- vapply(seq_along(k), function(i) f(replace(rep(0, length(k)), i, 1)) - c0, 0)
  r <- seq_along(k) / 7; if (abs(f(r) - c0 - sum(w * r)) > 1e-8) stop("not a linear expression", call. = FALSE); list(w = w, c = c0)
}
pelican_test <- pelican_command(run = function(v, o, d) {
  e <- last_model(); text <- paste(v, collapse = " "); K <- length(e$b); R <- NULL; r <- NULL; label <- NULL; if (!nzchar(text)) stop("syntax: test varlist, or test a = b", call. = FALSE)
  parts <- if (grepl("=", text)) if (grepl("^\\(", text)) strsplit(gsub("^\\(|\\)$", "", text), "\\)\\s*\\(")[[1]] else text else v
  for (p in parts) {
    if (grepl("=", p)) { s <- strsplit(sub("==", "=", p, fixed = TRUE), "=", fixed = TRUE)[[1]]; a <- coef_linear(e, s[1]); b <- coef_linear(e, s[2]); R <- rbind(R, a$w - b$w); r <- c(r, b$c - a$c); label <- c(label, paste(trimws(s), collapse = " = ")) }
    else for (i in coef_index(e, p)) { R <- rbind(R, replace(rep(0, K), i, 1)); r <- c(r, 0); label <- c(label, paste(names(e$b)[i], "= 0")) }
  }
  diff <- R %*% e$b - r; W <- drop(crossprod(diff, solve(R %*% e$V %*% t(R), diff))); q <- nrow(R); say("", sprintf(" (%2d)  %s", seq_along(label), label), "")
  if (!is.null(e$df_r)) { F <- W / q; p <- stats::pf(F, q, e$df_r, lower.tail = FALSE); say(sprintf("%20s = %7.2f", sprintf("F(%3d, %5d)", q, as.integer(e$df_r)), F), sprintf("%20s = %8.4f", "Prob > F", p)); return(list(r = list(F = F, df = q, df_r = e$df_r, p = p))) }
  p <- stats::pchisq(W, q, lower.tail = FALSE); say(sprintf("%20s = %7.2f", sprintf("chi2(%3d)", q), W), sprintf("%20s = %8.4f", "Prob > chi2", p)); list(r = list(chi2 = W, df = q, p = p))
})
pelican_testparm <- pelican_test
pelican_lincom <- pelican_command(options = c(or = 2, hr = 2, irr = 2, eform = 2, level = 1), run = function(v, o, d) {
  e <- last_model(); text <- paste(v, collapse = " "); l <- coef_linear(e, text); b <- sum(l$w * e$b) + l$c; se <- sqrt(drop(t(l$w) %*% e$V %*% l$w)); ex <- length(setdiff(names(o), "level")) > 0
  say("", paste0(" ( 1)  ", text, " = 0"), ""); pelican_table(e$depvar, b, se, data.frame(key = "(1)", group = "", label = "(1)"), e$df_r, opt_num(o, "level", 95), if (ex) c(or = "Odds ratio", hr = "Haz. ratio", irr = "IRR", eform = "exp(b)")[[setdiff(names(o), "level")[1]]] else "Coefficient", ex)
  list(r = list(estimate = if (ex) exp(b) else b, se = if (ex) exp(b) * se else se, p = if (is.null(e$df_r)) 2 * stats::pnorm(-abs(b / se)) else 2 * stats::pt(-abs(b / se), e$df_r)))
})
# margins [factor] | margins, dydx(vars) : averages over the estimation sample, delta-method errors.
pelican_margins <- pelican_command(options = c(dydx = 2, level = 1), run = function(v, o, d) {
  e <- last_model(c("regress", "logit", "probit", "poisson")); d <- take(pelican_data, e$rows); f <- pelican_families[[e$cmd]]; mean_of <- if (is.null(f)) identity else f$mean
  off <- model_offset(e, d); at <- function(d) { X <- model_matrix(e, d); function(b) mean(mean_of(drop(X %*% b) + off)) }; set <- function(x, val) { d[[x]][] <- val; d }
  out <- list(); info <- NULL; add <- function(fn, group, label) { out[[length(out) + 1]] <<- fn; info <<- rbind(info, data.frame(key = paste0(group, label), group = group, label = label)) }
  if (!is.null(o$dydx)) { vars <- if (trimws(o$dydx) %in% c("*", "_all")) pelican_design(e$tokens, d, e$levels)$vars else pelican_vars(opt_words(o, "dydx"))
    for (x in vars) if (!is.null(e$levels[[x]])) { lv <- e$levels[[x]]; b0 <- at(set(x, lv[1])); for (i in seq_along(lv)[-1]) local({ b1 <- at(set(x, lv[i])); add(function(b) b1(b) - b0(b), x, level_names(d[[x]], lv[i])) }) }
      else local({ z <- pelican_num(d, x); h <- 1e-5 * max(stats::sd(z), 1e-8); up <- at(set(x, z + h)); dn <- at(set(x, z - h)); add(function(b) (up(b) - dn(b)) / (2 * h), "", x) }) }
  else if (length(v)) for (x in pelican_vars(v)) { lv <- e$levels[[x]]; if (is.null(lv)) stop(x, " is not a factor variable in the model", call. = FALSE); for (l in lv) add(at(set(x, l)), x, level_names(d[[x]], l)) }
  else add(at(d), "", "_cons")
  est <- vapply(out, function(k) k(e$b), 0); J <- t(vapply(out, function(k) vapply(seq_along(e$b), function(i) { h <- 1e-6 * max(1, abs(e$b[i])); (k(replace(e$b, i, e$b[i] + h)) - k(replace(e$b, i, e$b[i] - h))) / (2 * h) }, 0), numeric(length(e$b))))
  if (length(e$b) == 1) J <- t(J); se <- sqrt(rowSums((J %*% e$V) * J))
  say("", beside(if (is.null(o$dydx)) "Predictive margins" else "Average marginal effects", "Number of obs", g(nrow(d))), ""); pelican_table("", est, se, info, e$df_r, opt_num(o, "level", 95), if (is.null(o$dydx)) "Margin" else "dy/dx")
  list(r = list(b = stats::setNames(est, info$key), se = se))
})
pelican_estat <- pelican_command(options = c(group = 1), run = function(v, o, d) {
  e <- last_model(); k <- length(e$b); what <- if (length(v)) v[1] else ""; d <- take(pelican_data, e$rows)
  if (what == "ic") { a <- -2 * e$ll + 2 * k; b <- -2 * e$ll + k * log(e$N); say("", sprintf("%12s %s %8s %11s %5s %10s %10s", "Model", bar, "N", "ll(model)", "df", "AIC", "BIC"), rule(13, 50), sprintf("%12s %s %8.0f %s %5d %s %s", ".", bar, e$N, fw(e$ll, 11), k, fw(a, 10), fw(b, 10))); return(list(r = list(AIC = a, BIC = b))) }
  if (what == "vce") { say("", sprintf("%12s %s%s", "", bar, paste(right(names(e$b), 11), collapse = "")), rule(13, 11 * k + 1)); for (i in seq_len(k)) say(paste0(right(names(e$b)[i], 12), " ", bar, paste(fw(e$V[i, 1:i], 11), collapse = ""))); return(NULL) }
  X <- model_matrix(e, d)
  if (what == "vif") { last_model("regress"); Z <- X[, colnames(X) != "_cons", drop = FALSE]; if (ncol(Z) < 2) { vif <- stats::setNames(1, colnames(Z)) } else vif <- diag(solve(stats::cor(Z))); vif <- sort(vif, decreasing = TRUE)
    say("", sprintf("%12s %s %10s %10s", "Variable", bar, "VIF", "1/VIF"), rule(13, 23), sprintf("%12s %s %10.2f %10.6f", short(names(vif), 12), bar, vif, 1 / vif), rule(13, 23), sprintf("%12s %s %10.2f", "Mean VIF", bar, mean(vif))); return(list(r = list(vif = max(vif)))) }
  if (what == "hettest") { last_model("regress"); xb <- drop(X %*% e$b); u <- pelican_num(d, e$depvar) - xb; z <- u^2 / mean(u^2); chi <- sum((stats::fitted(stats::lm(z ~ xb)) - mean(z))^2) / 2; p <- stats::pchisq(chi, 1, lower.tail = FALSE)
    say("", "Breusch-Pagan test for constant variance (fitted values)", sprintf("    chi2(1) = %8.2f", chi), sprintf("Prob > chi2 = %8.4f", p)); return(list(r = list(chi2 = chi, p = p))) }
  if (what %in% c("gof", "classification", "roc")) { last_model("logit"); y <- (pelican_num(d, e$depvar) != 0) + 0; pr <- stats::plogis(drop(X %*% e$b) + model_offset(e, d)); return(pelican_logit_fit(what, y, pr, opt_num(o, "group", 0))) }
  stop("estat supports: ic, vce, vif, hettest, gof, classification, roc", call. = FALSE)
})
pelican_logit_fit <- function(what, y, p, groups) {
  if (what == "roc") { a <- pelican_auc(y, p); say("", sprintf("Number of obs = %d", length(y)), sprintf("Area under ROC curve = %.4f", a)); return(list(r = list(N = length(y), area = a))) }
  if (what == "classification") { c1 <- p >= 0.5; t <- c(sum(c1 & y), sum(c1 & !y), sum(!c1 & y), sum(!c1 & !y))
    say("", "Classified + if predicted probability >= .5", sprintf("%-28s %7.2f%%", c("Sensitivity", "Specificity", "Positive predictive value", "Negative predictive value", "Correctly classified"), 100 * c(t[1] / (t[1] + t[3]), t[4] / (t[2] + t[4]), t[1] / (t[1] + t[2]), t[4] / (t[3] + t[4]), (t[1] + t[4]) / sum(t))))
    return(list(r = list(P_corr = 100 * (t[1] + t[4]) / sum(t)))) }
  key <- signif(p, 10); if (groups > 0) { s <- sort(p); cut <- vapply(seq_len(groups) * 100 / groups, function(q) pelican_percentile(s, q), 0); key <- findInterval(p, cut, left.open = TRUE) }
  o <- tapply(y, key, sum); n <- tapply(y, key, length); ex <- tapply(p, key, sum); keep <- n > 0; chi <- sum(((o - ex)^2 / (ex * (1 - ex / n)))[keep]); J <- sum(keep)
  df <- if (groups > 0) J - 2 else J - length(pelican_results$e$b); pv <- stats::pchisq(chi, df, lower.tail = FALSE)
  say("", if (groups > 0) "Goodness-of-fit test (Hosmer-Lemeshow groups)" else "Goodness-of-fit test (covariate patterns)", sprintf("%28s = %8d", c("Number of obs", if (groups > 0) "Number of groups" else "Number of covariate patterns"), c(length(y), J)), sprintf("%28s = %8.2f", sprintf("%s chi2(%d)", if (groups > 0) "Hosmer-Lemeshow" else "Pearson", as.integer(df)), chi), sprintf("%28s = %8.4f", "Prob > chi2", pv)); list(r = list(chi2 = chi, df = df, p = pv))
}
pelican_auc <- function(y, x) { r <- rank(x); n1 <- sum(y == 1); (sum(r[y == 1]) - n1 * (n1 + 1) / 2) / (n1 * sum(y == 0)) }
