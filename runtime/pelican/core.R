# The frame every Pelican command uses (phase E). A command is a function(v, o, d):
#   v = the words after the command, o = its options, d = the rows it uses (if/in/weights applied).
# It prints its table with cat() and returns list(r = ...) or list(e = ...), the stored results.
pelican_results <- list(r = list(), e = list())
pelican_saved <- list()  # datasets put aside by preserve

# options: full name = shortest abbreviation. Call: pelican_x("a", c("b", "c"), option = TRUE).
pelican_command <- function(run, options = integer(), data = TRUE) {
  force(run); force(options); force(data)
  function(..., .rows = NULL, .fweight = NULL) {
    a <- list(...)
    n <- if (is.null(names(a))) rep("", length(a)) else names(a)
    v <- as.character(unlist(a[n == ""]))
    o <- a[n != ""]
    names(o) <- vapply(names(o), pelican_option, "", options)
    if (data && is.null(pelican_data)) stop("no variables defined")
    d <- pelican_data
    if (!is.null(d)) {
      if (is.null(.rows)) .rows <- seq_len(nrow(d))
      if (!is.null(.fweight)) {
        w <- pelican_num(d, .fweight)[.rows]
        if (any(w < 0 | w != round(w), na.rm = TRUE)) stop("may not use noninteger frequency weights")
        w[is.na(w)] <- 0
        .rows <- rep(.rows, w)
      }
      if (!identical(as.integer(.rows), seq_len(nrow(d)))) d <- take(d, .rows)
      attr(d, "rows") <- .rows
    }
    out <- run(v, o, d)
    for (k in intersect(names(out), c("r", "e"))) pelican_results[[k]] <<- out[[k]]
    invisible(out)
  }
}
# Rows of a dataset, with every column's labels kept.
take <- function(d, i) {
  out <- d[i, , drop = FALSE]
  for (n in names(d)) for (a in c("label", "labels")) attr(out[[n]], a) <- attr(d[[n]], a, exact = TRUE)
  out
}
pelican_option <- function(name, options) {
  for (full in names(options)) if (nchar(name) >= options[[full]] && startsWith(full, tolower(name))) return(full)
  stop("option ", name, " not allowed", call. = FALSE)
}
on <- function(o, name) !is.null(o[[name]]) && !identical(o[[name]], FALSE)
opt_num <- function(o, name, default) {
  if (is.null(o[[name]])) return(default)
  x <- suppressWarnings(as.numeric(o[[name]]))
  if (length(x) != 1 || is.na(x)) stop("option ", name, "() needs a number", call. = FALSE)
  x
}
opt_words <- function(o, name) { x <- o[[name]]; if (is.null(x) || isTRUE(x)) character() else strsplit(trimws(x), "\\s+")[[1]] }

# ---- numbers as text (the same rules as fmt_g and fw in src/data.rs)
g <- function(x) vapply(as.numeric(x), function(x) {
  if (is.na(x)) return(".")
  a <- abs(x)
  if (is.infinite(x)) return(".")
  if (x == trunc(x) && a < 1e9) return(sprintf("%.0f", x))
  if (a >= 1e7 || a < 1e-4) return(sub("e([-+])0*", "e\\1", sub("e\\+0*", "e", sprintf("%.3e", x))))
  sub("\\.?0+$", "", sprintf("%.*f", as.integer(min(max(6 - floor(log10(a)), 0), 7)), x))
}, "")
fw <- function(x, w) vapply(as.numeric(x), function(x) {
  s <- g(x)
  if (nchar(s) > w) { for (p in 6:0) { s <- sprintf("%.*f", p, x); if (nchar(s) <= w) break }
    if (nchar(s) > w) s <- sprintf("%.2e", x) }
  formatC(s, width = w)
}, "")
short <- function(s, w) ifelse(nchar(s) <= w, s, paste0(substr(s, 1, w - 1), "~"))
left <- function(s, w) formatC(short(s, w), width = -w)
right <- function(s, w) formatC(short(s, w), width = w)
rule <- function(...) paste(vapply(c(...), function(n) strrep("\u2500", n), ""), collapse = "\u253c")
say <- function(...) writeLines(as.character(c(...)))
bar <- "\u2502"

# ---- variables
pelican_find <- function(name, all = names(pelican_data)) {
  if (name %in% all) return(name)
  hit <- all[startsWith(all, name)]
  if (length(hit) == 1) return(hit)
  stop(if (length(hit)) paste(name, "ambiguous abbreviation") else paste("variable", name, "not found"), call. = FALSE)
}
# Expand names, abbreviations, * ? wildcards and a-b ranges. Empty = every variable.
pelican_vars <- function(v, all = names(pelican_data)) {
  if (!length(v) || identical(v, "_all")) return(all)
  unique(unlist(lapply(v, function(t) {
    if (grepl("[*?]", t)) { hit <- all[grepl(utils::glob2rx(t), all)]; if (!length(hit)) stop("variable ", t, " not found", call. = FALSE); return(hit) }
    if (grepl("-", t, fixed = TRUE)) {
      ends <- match(vapply(strsplit(t, "-", fixed = TRUE)[[1]], pelican_find, "", all), all)
      return(all[min(ends):max(ends)])
    }
    pelican_find(t, all)
  })))
}
pelican_num <- function(d, name) {
  x <- pelican_plain(d[[pelican_find(name, names(d))]])
  if (!is.numeric(x)) stop(name, ": string variables not allowed", call. = FALSE)
  x
}
var_label <- function(d, name) { l <- attr(d[[name]], "label", exact = TRUE); if (is.null(l) || !nzchar(l)) name else l }
# A categorical variable as a factor in value order, shown with its value labels.
pelican_factor <- function(x) {
  p <- pelican_plain(x)
  if (is.character(p)) p[!nzchar(p)] <- NA
  lv <- sort(unique(p[!is.na(p)]))
  factor(p, levels = lv, labels = make.unique(level_names(x, lv)))
}
level_names <- function(x, lv) {
  shown <- if (is.numeric(lv)) g(lv) else as.character(lv)
  l <- attr(x, "labels", exact = TRUE)
  if (length(l)) { i <- match(lv, unclass(l)); shown[!is.na(i)] <- names(l)[i[!is.na(i)]] }
  shown
}
complete <- function(d, vars) {
  ok <- rep(TRUE, nrow(d))
  for (v in vars) { x <- pelican_plain(d[[v]]); ok <- ok & !is.na(x) & (is.numeric(x) | nzchar(x)) }
  ok
}
# Stored results for the app: "name=value" for numbers, "name~text" for words.
pelican_stored <- function(which = "r") {
  x <- pelican_results[[which]]
  if (which == "e" && !is.null(x$b)) {
    cat(sprintf("_b[%s]=%.17g\n", names(x$b), x$b), sep = "")
    if (!is.null(x$V)) cat(sprintf("_se[%s]=%.17g\n", names(x$b), sqrt(diag(as.matrix(x$V)))), sep = "")
  }
  for (n in names(x)) if (is.numeric(x[[n]]) && length(x[[n]]) == 1) cat(sprintf("%s=%.17g\n", n, x[[n]])) else if (is.character(x[[n]]) && length(x[[n]]) == 1) cat(n, "~", gsub("\n", " ", x[[n]]), "\n", sep = "")
}
# Replace the active dataset (commands that manage data).
pelican_set <- function(d) { attr(d, "rows") <- NULL; row.names(d) <- NULL; pelican_data <<- d }
