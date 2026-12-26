# Publication tables (phase F): table1 and etable, with export to Word, HTML, Markdown or CSV.
cells <- function(t) { w <- vapply(seq_along(t), function(j) max(nchar(c(names(t)[j], t[[j]]))), 0); line <- function(x) paste0("  ", paste(c(formatC(x[1], width = -w[1]), if (length(w) > 1) sprintf("%*s", as.integer(w[-1] + 2), x[-1])), collapse = " ")); c(line(names(t)), paste0("  ", strrep("\u2500", nchar(line(names(t))) - 2)), apply(t, 1, line)) }
publish <- function(t, title, note, o) {
  say("", title, "", cells(t), "", note)
  if (is.null(o$export)) return(invisible())
  f <- o$export; ext <- tolower(tools::file_ext(f)); if (file.exists(f) && !on(o, "replace")) stop("file ", f, " already exists (add replace)", call. = FALSE)
  esc <- function(x) gsub("([|*_<>\\[\\]#`~$^])", "\\\\\\1", x, perl = TRUE); first <- ifelse(startsWith(t[[1]], "  "), paste0("&nbsp;&nbsp;&nbsp;", esc(trimws(t[[1]]))), esc(t[[1]])); body <- cbind(first, vapply(t[-1], esc, rep("", nrow(t)))); if (nrow(t) == 1) body <- matrix(c(first, vapply(t[-1], esc, "")), 1)
  md <- c(paste0("**", esc(title), "**"), "", paste0("| ", paste(ifelse(nzchar(names(t)), esc(names(t)), "&nbsp;"), collapse = " | "), " |"), paste0("|", paste(c(":---", rep("---:", ncol(t) - 1)), collapse = "|"), "|"), apply(body, 1, function(r) paste0("| ", paste(r, collapse = " | "), " |")), "", esc(note))
  if (ext == "csv") utils::write.csv(t, f, row.names = FALSE)
  else if (ext == "md") writeLines(md, f)
  else if (ext %in% c("docx", "html")) {
    q <- Sys.getenv("PELICAN_QUARTO"); if (!file.exists(q)) stop("saving Word and HTML tables needs the report tool: Settings \u2192 Runtime \u2192 Install; .csv works without it", call. = FALSE)
    m <- tempfile(fileext = ".md"); writeLines(enc2utf8(md), m, useBytes = TRUE); s <- system2(q, c("pandoc", shQuote(m), "--from", "markdown-smart", "--standalone", "--metadata", shQuote(paste0("pagetitle=", gsub("[\"\\\\]", "", title))), "-o", shQuote(path.expand(f))), stdout = TRUE, stderr = TRUE); unlink(m); if (!is.null(attr(s, "status"))) stop("could not make ", f, ": ", paste(s, collapse = " "), call. = FALSE)
  } else stop("export() makes .docx, .html, .md or .csv", call. = FALSE)
  say(paste("file", f, "saved"))
}
pfmt <- function(p) if (is.na(p)) "" else if (p < 0.001) "<0.001" else sprintf("%.3f", p)

# table1 age i.race smoke, by(low): mean (SD) or n (%), with a test for each variable
pelican_table1 <- pelican_command(options = c(by = 2, export = 3, replace = 3, median = 3, nop = 3, nototal = 3, digits = 3, title = 2), run = function(v, o, d) {
  if (!length(v)) stop("varlist required", call. = FALSE); cat_ <- unlist(lapply(v[startsWith(v, "i.")], function(x) pelican_vars(substring(x, 3)))); vars <- unique(unlist(lapply(sub("^[ic]\\.", "", v), pelican_vars))); num_ <- unlist(lapply(v[startsWith(v, "c.")], function(x) pelican_vars(substring(x, 3))))
  by <- by_var(o); if (!is.null(by)) d <- take(d, complete(d, by)); f <- if (is.null(by)) factor(rep("Total", nrow(d))) else droplevels(pelican_factor(d[[by]])); if (!nrow(d)) stop("no observations", call. = FALSE); med <- if (isTRUE(o$median)) vars else unlist(lapply(opt_words(o, "median"), pelican_vars)); dg <- opt_num(o, "digits", 1); vars <- setdiff(vars, by)
  groups <- c(if (is.null(by) || !on(o, "nototal")) list(Total = rep(TRUE, nrow(d))), if (!is.null(by)) stats::setNames(lapply(levels(f), function(l) f == l), levels(f))); test <- !is.null(by) && nlevels(f) > 1 && !on(o, "nop"); rows <- list(); add <- function(name, x, p = "") rows[[length(rows) + 1]] <<- c(name, x, if (test) p); used <- c()
  add("N", vapply(groups, function(i) as.character(sum(i)), "")); P <- list()
  for (x in vars) {
    q <- pelican_plain(d[[x]]); y <- droplevels(pelican_factor(d[[x]])); L <- attr(d[[x]], "labels", exact = TRUE); is_cat <- x %in% cat_ || (!x %in% num_ && (!is.numeric(q) || length(L) > 0 || nlevels(y) <= 5)); lab <- var_label(d, x); miss <- sum(is.na(y)); p <- NA
    if (!is_cat) {
      m <- x %in% med; k <- !is.na(q); if (test) p <- tryCatch(if (m) stats::kruskal.test(q[k], f[k])$p.value else stats::oneway.test(q[k] ~ f[k], var.equal = TRUE)$p.value, error = function(e) NA); used <- c(used, if (m) "rank" else "mean")
      add(paste0(lab, if (m) ", median (IQR)" else ", mean (SD)"), vapply(groups, function(i) { z <- sort(q[i & k]); if (!length(z)) "" else if (m) sprintf("%.*f (%.*f to %.*f)", dg, pelican_percentile(z, 50), dg, pelican_percentile(z, 25), dg, pelican_percentile(z, 75)) else sprintf("%.*f (%.*f)", dg, mean(z), dg, stats::sd(z)) }, ""), pfmt(p))
    } else {
      t <- table(y, f); if (test && all(dim(t) > 1)) { E <- outer(rowSums(t), colSums(t)) / sum(t); fisher <- any(E < 5); p <- tryCatch(if (fisher) stats::fisher.test(t, workspace = 2e7)$p.value else stats::chisq.test(t, correct = FALSE)$p.value, error = function(e) NA); used <- c(used, if (fisher) "exact" else "chi2") }
      add(paste0(lab, ", n (%)"), rep("", length(groups)), pfmt(p)); for (l in levels(y)) add(paste0("  ", l), vapply(groups, function(i) { n <- sum(i & !is.na(y)); a <- sum(i & y == l, na.rm = TRUE); sprintf("%d (%.*f)", a, dg, if (n) 100 * a / n else 0) }, ""))
    }
    if (miss) add("  Missing", vapply(groups, function(i) as.character(sum(i & is.na(y))), "")); P[[x]] <- p
  }
  t <- as.data.frame(do.call(rbind, rows), stringsAsFactors = FALSE); names(t) <- c("", names(groups), if (test) "p-value"); say_test <- c(mean = "one-way ANOVA (t test for two groups)", rank = "Kruskal-Wallis test", chi2 = "Pearson chi-squared test", exact = "Fisher's exact test (an expected count below 5)")
  note <- if (test) paste0("p-values: ", paste(say_test[unique(used)], collapse = "; "), ".") else "Values are mean (SD), median (IQR) or n (%)."; publish(t, if (!is.null(o$title)) o$title else paste0("Table 1. Characteristics", if (!is.null(by)) paste0(" by ", var_label(d, by))), note, o)
  names(P) <- if (length(P)) paste0("p_", names(P)); list(r = c(list(N = nrow(d)), P))
})
# A model's rows: label, estimate, interval, p; ratios for logistic, Poisson and Cox models.
model_rows <- function(e, level = 95, eform = FALSE) {
  se <- sqrt(diag(as.matrix(e$V))); q <- if (is.null(e$df_r)) stats::qnorm(0.5 + level / 200) else stats::qt(0.5 + level / 200, e$df_r); p <- if (is.null(e$df_r)) 2 * stats::pnorm(-abs(e$b / se)) else 2 * stats::pt(-abs(e$b / se), e$df_r); ratio <- e$cmd %in% c("logit", "poisson", "stcox") || eform; f <- if (ratio) exp else identity
  t <- data.frame(key = names(e$b), label = ifelse(nzchar(e$info$group), paste0(vapply(e$info$group, nice_group, ""), ": ", e$info$label), vapply(e$info$label, nice_group, "")), b = f(e$b), lo = f(e$b - q * se), hi = f(e$b + q * se), p = p, row.names = NULL); attr(t, "ratio") <- ratio; attr(t, "head") <- if (!ratio) "Coefficient" else switch(e$cmd, logit = "Odds ratio", poisson = "Rate ratio", stcox = "Hazard ratio", "exp(b)"); t
}
nice_group <- function(n) if (n %in% names(pelican_data)) var_label(pelican_data, n) else if (n == "_cons") "Constant" else n
pelican_stored_models <- list()
pelican_estimates <- pelican_command(data = FALSE, run = function(v, o, d) { if (length(v) && startsWith("store", v[1]) && nchar(v[1]) >= 3 && length(v) == 2) { pelican_stored_models[[v[2]]] <<- last_model(); return(NULL) }; if (identical(v, "clear")) { pelican_stored_models <<- list(); return(NULL) }; if (identical(v, "dir")) { say(names(pelican_stored_models)); return(NULL) }; stop("estimates supports: store name, dir, clear", call. = FALSE) })
# etable [, estimates(m1 m2) export("file.docx")]: models side by side
pelican_etable <- pelican_command(options = c(estimates = 3, export = 3, replace = 3, level = 1, title = 2, eform = 2), data = FALSE, run = function(v, o, d) {
  w <- c(v, opt_words(o, "estimates")); level <- opt_num(o, "level", 95); M <- if (length(w)) lapply(w, function(n) { m <- pelican_stored_models[[n]]; if (is.null(m)) stop("estimates ", n, " not found", call. = FALSE); m }) else list(last_model()); names(M) <- if (length(w)) w else M[[1]]$depvar
  R <- lapply(M, model_rows, level, on(o, "eform")); keys <- unique(unlist(lapply(R, `[[`, "key"))); keys <- c(setdiff(keys, "_cons"), intersect(keys, "_cons")); lab <- vapply(keys, function(k) { for (r in R) if (k %in% r$key) return(r$label[match(k, r$key)]); k }, ""); t <- data.frame(unname(lab), stringsAsFactors = FALSE); names(t) <- ""
  for (n in names(R)) { r <- R[[n]]; i <- match(keys, r$key); h <- sprintf("%s: %s (%g%% CI)", n, attr(r, "head"), level); t[[h]] <- ifelse(is.na(i), "", sprintf("%.2f (%.2f to %.2f)", r$b[i], r$lo[i], r$hi[i])); t[[paste0("p", if (length(R) > 1) paste0(" (", n, ")"))]] <- ifelse(is.na(i), "", vapply(r$p[i], pfmt, "")) }
  t[nrow(t) + 1, ] <- c("N", unlist(lapply(M, function(m) c(as.character(m$N), "")))); publish(t, if (!is.null(o$title)) o$title else "Model results", paste0("CI: ", level, "% confidence interval."), o); NULL
})
