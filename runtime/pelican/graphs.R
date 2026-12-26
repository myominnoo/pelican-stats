# Graphs (phase F), drawn with ggplot2 and shown as a picture in the Graph window.
pelican_graph_dir <- file.path(tempdir(), "graphs"); pelican_graph_n <- 0; pelican_new_graph <- ""; pelican_last_graph <- NULL
graph_colors <- c("#1659C4", "#D55E00", "#009E73", "#CC79A7", "#E69F00", "#56B4E9", "#6B6B6B", "#7A5195")
graph_options <- c(title = 2, xtitle = 3, ytitle = 3, note = 4)
graph_size <- c(width = 7, height = 5)

pelican_show <- function(p, o = list(), color = TRUE) {
  lab <- list(title = o$title, x = o$xtitle, y = o$ytitle, caption = o$note)
  p <- p + do.call(ggplot2::labs, lab[!vapply(lab, is.null, NA)]) + ggplot2::theme_minimal(base_size = 13) +
    ggplot2::theme(panel.grid.minor = ggplot2::element_blank(), plot.title = ggplot2::element_text(face = "bold"), plot.background = ggplot2::element_rect(fill = "white", colour = NA), legend.position = "bottom")
  if (color) p <- p + ggplot2::scale_colour_manual(values = graph_colors, aesthetics = c("colour", "fill"))
  dir.create(pelican_graph_dir, showWarnings = FALSE, recursive = TRUE)
  pelican_graph_n <<- pelican_graph_n + 1
  f <- file.path(pelican_graph_dir, sprintf("graph%d.png", pelican_graph_n))
  suppressMessages(ggplot2::ggsave(f, p, width = graph_size[["width"]], height = graph_size[["height"]], dpi = 200))
  pelican_last_graph <<- p; pelican_new_graph <<- normalizePath(f)
  NULL
}
# The app asks for the new picture after each command.
pelican_take_graph <- function() { cat(pelican_new_graph); pelican_new_graph <<- "" }
graph_data <- function(d, vars, by = NULL) {
  out <- d[complete(d, c(vars, by)), , drop = FALSE]; if (!nrow(out)) stop("no observations", call. = FALSE)
  r <- as.data.frame(lapply(vars, function(v) pelican_num(out, v))); names(r) <- vars
  if (!is.null(by)) { r$.by <- droplevels(pelican_factor(take(d, complete(d, c(vars, by)))[[by]])); levels(r$.by) <- paste0(var_label(d, by), ": ", levels(r$.by)) }
  r
}
tolower_first <- function(x, yes) if (yes) paste0(tolower(substr(x, 1, 1)), substring(x, 2)) else x
by_var <- function(o, name = "by") if (!is.null(o[[name]])) pelican_find(o[[name]])
aes <- function(...) ggplot2::aes(...)

pelican_histogram <- pelican_command(options = c(bin = 3, width = 1, frequency = 4, percent = 3, density = 3, normal = 4, by = 2, graph_options), run = function(v, o, d) {
  if (length(v) != 1) stop("syntax: histogram varname", call. = FALSE); x <- pelican_vars(v); by <- by_var(o); D <- graph_data(d, x, by); n <- nrow(D); r <- range(D[[x]])
  k <- if (!is.null(o$width)) max(1, ceiling(diff(r) / opt_num(o, "width", 1) - 1e-9)) else opt_num(o, "bin", max(1, trunc(min(sqrt(n), 10 * log10(n)))))
  if (k < 1) stop("bin() needs a number above 0", call. = FALSE); w <- if (!is.null(o$width)) opt_num(o, "width", 1) else max(diff(r) / k, 1e-12)
  say(sprintf("(bin=%d, start=%s, width=%s)", as.integer(k), g(r[1]), g(w)))
  kind <- if (on(o, "frequency")) "Frequency" else if (on(o, "percent")) "Percent" else "Density"; breaks <- r[1] + w * 0:k; f <- if (is.null(by)) factor(rep("", n)) else D$.by
  B <- do.call(rbind, lapply(levels(f), function(l) { y <- D[[x]][f == l]; c <- tabulate(pmin(findInterval(y, breaks, rightmost.closed = TRUE), k), k); data.frame(.by = factor(l, levels(f)), at = breaks[-1] - w / 2, h = switch(kind, Frequency = c, Percent = 100 * c / length(y), c / length(y) / w)) }))
  p <- ggplot2::ggplot(B, aes(.data$at, .data$h)) + ggplot2::geom_col(width = w, fill = graph_colors[1], colour = "white", linewidth = 0.3) + ggplot2::labs(x = var_label(d, x), y = kind)
  if (on(o, "normal")) { s <- seq(r[1], r[2], length.out = 200); N <- do.call(rbind, lapply(levels(f), function(l) { y <- D[[x]][f == l]; m <- switch(kind, Frequency = length(y) * w, Percent = 100 * w, 1); data.frame(.by = factor(l, levels(f)), at = s, h = m * stats::dnorm(s, mean(y), stats::sd(y))) })); p <- p + ggplot2::geom_line(data = N, colour = graph_colors[2], linewidth = 0.9) }
  if (!is.null(by)) p <- p + ggplot2::facet_wrap(~.by)
  pelican_show(p, o); list(r = list(N = n, bin = k, start = r[1], width = w))
})
# twoway (scatter y x) (lfit y x) (line y x) ...; also: scatter y x, by(g) and line y x
layers <- function(v) { t <- paste(v, collapse = " "); if (!grepl("(", t, fixed = TRUE)) return(list(strsplit(trimws(t), "\\s+")[[1]])); lapply(regmatches(t, gregexpr("\\([^()]*\\)", t))[[1]], function(s) strsplit(trimws(gsub("[()]", "", s)), "\\s+")[[1]]) }
pelican_twoway_with <- function(first) pelican_command(options = c(by = 2, group = 2, lfit = 4, fit = 3, graph_options), run = function(v, o, d) {
  L <- if (is.null(first)) layers(v) else list(c(first, v)); if (on(o, "lfit") || on(o, "fit")) L <- c(L, list(c("lfit", tail(L[[1]], -1)))); by <- by_var(o); grp <- by_var(o, "group"); p <- ggplot2::ggplot(); ys <- character(); xs <- NULL
  for (l in L) {
    kind <- match.arg(l[1], c("scatter", "line", "connected", "lfit", "lfitci", "qfit", "lowess")); vars <- pelican_vars(l[-1]); if (length(vars) < 2) stop(kind, " needs y and x", call. = FALSE); x <- utils::tail(vars, 1); xs <- c(xs, x)
    for (y in utils::head(vars, -1)) {
      D <- graph_data(d, c(y, x), by); D$.y <- D[[y]]; D$.x <- D[[x]]; fit <- kind %in% c("lfit", "lfitci", "qfit", "lowess"); D$.s <- if (!is.null(grp)) droplevels(pelican_factor(take(d, complete(d, c(y, x, by)))[[grp]])) else paste0(if (fit) c(lfit = "Fitted: ", lfitci = "Fitted: ", qfit = "Quadratic fit: ", lowess = "Smoothed: ")[[kind]], var_label(d, y)); D <- D[!is.na(D$.s), ]; ys <- union(ys, y); m <- aes(.data$.x, .data$.y, colour = .data$.s)
      p <- p + switch(kind, scatter = ggplot2::geom_point(m, D, size = 1.9, alpha = 0.8), line = ggplot2::geom_line(m, D, linewidth = 0.8), connected = list(ggplot2::geom_line(m, D, linewidth = 0.8), ggplot2::geom_point(m, D, size = 1.9)),
        lowess = ggplot2::geom_smooth(m, D, method = "loess", formula = y ~ x, se = FALSE, linewidth = 0.9), ggplot2::geom_smooth(m, D, method = "lm", formula = if (kind == "qfit") y ~ x + I(x^2) else y ~ x, se = kind == "lfitci", linewidth = 0.9))
    }
  }
  p <- p + ggplot2::labs(x = var_label(d, xs[1]), y = if (length(ys) == 1) var_label(d, ys) else NULL, colour = if (!is.null(grp)) var_label(d, grp)); if (!is.null(by)) p <- p + ggplot2::facet_wrap(~.by)
  if (is.null(grp) && length(L) == 1 && length(ys) == 1) p <- p + ggplot2::guides(colour = "none"); pelican_show(p, o)
})
pelican_twoway <- pelican_twoway_with(NULL); pelican_scatter <- pelican_twoway_with("scatter"); pelican_line <- pelican_twoway_with("line")

# graph box y, over(g) | graph bar (mean) y, over(g) | graph export "file"
pelican_graph <- pelican_command(options = c(over = 2, by = 2, replace = 3, width = 5, height = 6, graph_options), data = FALSE, run = function(v, o, d) {
  what <- if (length(v)) v[1] else ""; v <- v[-1]
  if (what == "export") {
    if (is.null(pelican_last_graph)) stop("no graph to save", call. = FALSE); if (length(v) != 1) stop("syntax: graph export \"file.png\" (or .pdf, .tif, .jpg)", call. = FALSE)
    if (file.exists(v) && !on(o, "replace")) stop("file ", v, " already exists (add , replace)", call. = FALSE); ext <- tolower(tools::file_ext(v)); if (!ext %in% c("png", "pdf", "tif", "tiff", "jpg", "jpeg")) stop("save graphs as .png, .pdf, .tif or .jpg", call. = FALSE)
    suppressMessages(ggplot2::ggsave(v, pelican_last_graph, width = opt_num(o, "width", graph_size[["width"]]), height = opt_num(o, "height", graph_size[["height"]]), dpi = 300, device = if (ext == "pdf" && capabilities("aqua")) function(filename, width, height, ...) grDevices::quartz(file = filename, type = "pdf", width = width, height = height)))
    if (!file.exists(v)) stop("the graph could not be saved to ", v, call. = FALSE); say(paste("file", v, "saved")); return(NULL)
  }
  if (what == "twoway") return(do.call(pelican_twoway, c(as.list(v), o))); if (is.null(d)) stop("no variables defined", call. = FALSE)
  stat <- "mean"; if (length(v) && grepl("^\\(", v[1])) { stat <- gsub("[()]", "", v[1]); v <- v[-1] }; vars <- pelican_vars(v); over <- by_var(o, "over"); by <- by_var(o); if (!what %in% c("box", "bar", "hbar", "hbox")) stop("graph supports: box, hbox, bar, hbar, twoway, export", call. = FALSE)
  D <- do.call(rbind, lapply(vars, function(y) { q <- graph_data(d, y, by); k <- complete(d, c(y, by)); data.frame(y = q[[y]], var = var_label(d, y), .by = if (is.null(by)) "" else q$.by, over = if (is.null(over)) factor("") else pelican_factor(take(d, k)[[over]])) })); D <- D[!is.na(D$over), ]; D$var <- factor(D$var, unique(D$var))
  if (what %in% c("box", "hbox")) p <- ggplot2::ggplot(D, aes(.data$over, .data$y, fill = .data$var)) + ggplot2::geom_boxplot(alpha = 0.75, width = 0.6, outlier.size = 1.4)
  else { A <- stats::aggregate(y ~ over + var + .by, D, function(x) pelican_stat(stat, x)); p <- ggplot2::ggplot(A, aes(.data$over, .data$y, fill = .data$var)) + ggplot2::geom_col(position = ggplot2::position_dodge(0.75), width = 0.7) }
  p <- p + ggplot2::labs(x = if (!is.null(over)) var_label(d, over), fill = NULL, y = paste0(if (grepl("bar", what)) paste0(toupper(substr(stat, 1, 1)), substring(stat, 2), " of "), if (length(vars) == 1) tolower_first(var_label(d, vars), grepl("bar", what)) else "values")); if (length(vars) == 1) p <- p + ggplot2::guides(fill = "none")
  if (startsWith(what, "h")) p <- p + ggplot2::coord_flip(); if (!is.null(by)) p <- p + ggplot2::facet_wrap(~.by); pelican_show(p, o)
})
pelican_qnorm <- pelican_command(options = graph_options, run = function(v, o, d) {
  x <- pelican_vars(v)[1]; y <- sort(graph_data(d, x)[[x]]); n <- length(y); D <- data.frame(q = mean(y) + stats::sd(y) * stats::qnorm(seq_len(n) / (n + 1)), y = y)
  pelican_show(ggplot2::ggplot(D, aes(.data$q, .data$y)) + ggplot2::geom_abline(slope = 1, intercept = 0, colour = graph_colors[7]) + ggplot2::geom_point(colour = graph_colors[1], size = 1.9, alpha = 0.8) + ggplot2::labs(x = "Inverse normal", y = var_label(d, x)), o)
})
# Kaplan-Meier curves: sts graph, by(g) ci
km_graph <- function(t, e, f, by, o, d) {
  s <- survival::survfit(survival::Surv(t, e) ~ f, conf.type = "log-log"); G <- if (is.null(s$strata)) rep(levels(f)[1], length(s$time)) else rep(levels(f), s$strata)
  D <- do.call(rbind, lapply(levels(f), function(l) { i <- G == l; data.frame(group = l, time = c(0, s$time[i]), surv = c(1, s$surv[i]), lo = c(1, s$lower[i]), hi = c(1, s$upper[i]), cens = c(0, s$n.censor[i])) })); D$group <- factor(D$group, levels(f)); if (on(o, "failure")) { D$surv <- 1 - D$surv; z <- 1 - D$hi; D$hi <- 1 - D$lo; D$lo <- z }
  p <- ggplot2::ggplot(D, aes(.data$time, .data$surv, colour = .data$group, fill = .data$group))
  if (on(o, "ci")) { R <- do.call(rbind, lapply(split(D, D$group), function(x) { n <- nrow(x); if (n < 2) return(x); i <- c(1, rep(2:n, each = 2)); y <- x[c(rep(seq_len(n - 1), each = 2), n), ]; y$time <- x$time[i]; y })); p <- p + ggplot2::geom_ribbon(aes(ymin = .data$lo, ymax = .data$hi), R[is.finite(R$lo) & is.finite(R$hi), ], alpha = 0.15, colour = NA) }
  p <- p + ggplot2::geom_step(linewidth = 0.9) + ggplot2::geom_point(data = D[D$cens > 0, ], shape = 3, size = 1.6) + ggplot2::scale_y_continuous(limits = c(0, 1), breaks = seq(0, 1, 0.25)) + ggplot2::labs(x = "Analysis time", y = if (on(o, "failure")) "Kaplan-Meier failure" else "Kaplan-Meier survival", colour = if (!is.null(by)) var_label(d, by), fill = if (!is.null(by)) var_label(d, by)); if (is.null(by)) p <- p + ggplot2::guides(colour = "none", fill = "none"); pelican_show(p, o)
}
# The last model's coefficients (odds, rate or hazard ratios) with confidence intervals.
pelican_coefplot <- pelican_command(options = c(level = 1, eform = 2, graph_options), data = FALSE, run = function(v, o, d) {
  T <- model_rows(last_model(), opt_num(o, "level", 95), on(o, "eform")); T <- T[T$key != "_cons", ]; T$label <- factor(T$label, rev(unique(T$label))); ex <- attr(T, "ratio"); p <- ggplot2::ggplot(T, aes(.data$b, .data$label)) + ggplot2::geom_vline(xintercept = if (ex) 1 else 0, linetype = 2, colour = graph_colors[7]) + ggplot2::geom_errorbar(aes(xmin = .data$lo, xmax = .data$hi), width = 0.18, colour = graph_colors[1], orientation = "y") + ggplot2::geom_point(size = 2.8, colour = graph_colors[1]) + ggplot2::labs(x = sprintf("%s (%g%% CI)", attr(T, "head"), opt_num(o, "level", 95)), y = NULL)
  if (ex) p <- p + ggplot2::scale_x_log10(); pelican_show(p, o)
})
