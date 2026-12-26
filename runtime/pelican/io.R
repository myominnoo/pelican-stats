# Open and save data with rio (task C6): .csv .tsv .xlsx .xls .dta .sav .sas7bdat .rds and more.
# Stata/SPSS labels are kept (rio uses haven): variable labels in attr "label", value labels as
# haven "labelled" columns, so a .dta saved back keeps them.
pelican_import <- function(path) {
  d <- rio::import(path, setclass = "data.frame")
  text <- grepl("\\.(csv|tsv|txt)$", path, ignore.case = TRUE)
  names(d) <- pelican_names(names(d), lower = text)
  pelican_data <<- pelican_columns(d)
  pelican_shape()
}
# The names the app can use (the same rule as read_csv in src/data.rs): letters, digits and _.
pelican_names <- function(n, lower = FALSE) {
  if (lower) n <- tolower(n)
  clean <- gsub("[^[:alnum:]_]", "_", n)
  bad <- is.na(clean) | !grepl("^[[:alpha:]_]", clean) | nchar(clean, "bytes") > 32
  clean[bad] <- paste0("v", which(bad))
  for (i in seq_along(clean)) while (clean[i] %in% clean[seq_len(i - 1)]) clean[i] <- paste0(clean[i], "_")
  clean
}
# Logical columns become 0/1, and factors become numbers with value labels, as in Stata.
pelican_columns <- function(d) {
  for (v in names(d)) {
    x <- d[[v]]; label <- attr(x, "label", exact = TRUE)
    if (is.logical(x)) x <- as.integer(x)
    else if (is.factor(x)) x <- haven::labelled(as.integer(x), stats::setNames(seq_along(levels(x)), levels(x)))
    else next
    attr(x, "label") <- label
    d[[v]] <- x
  }
  d
}
pelican_export <- function(path) {
  if (is.null(pelican_data)) stop("no data")
  rio::export(pelican_data, path)
  cat("saved", path, "\n")
}
# A column as the app shows it: numbers (value labels off) or text.
pelican_plain <- function(x) if (is.numeric(x) && !inherits(x, c("Date", "POSIXct", "difftime"))) as.numeric(x) else as.character(x)
# name <TAB> variable label <TAB> number of value labels <TAB> n (number) or s (text), one line per variable
pelican_varinfo <- function() {
  for (v in names(pelican_data)) {
    x <- pelican_data[[v]]
    l <- attr(x, "label", exact = TRUE)
    cat(v, if (is.null(l)) "" else gsub("[\t\r\n]", " ", l), length(attr(x, "labels", exact = TRUE)), if (is.numeric(pelican_plain(x))) "n" else "s", sep = "\t")
    cat("\n")
  }
}
# Write the app's copy of the active dataset, numbers with all their digits.
pelican_view <- function(path) {
  text <- lapply(pelican_data, function(x) {
    x <- pelican_plain(x)
    if (is.numeric(x)) ifelse(is.finite(x), sprintf("%.17g", x), "") else ifelse(is.na(x), "", paste0("\"", gsub("\"", "\"\"", x, fixed = TRUE), "\""))
  })
  lines <- if (length(text)) do.call(paste, c(unname(text), sep = ",")) else character()
  con <- file(path, "wb"); on.exit(close(con))
  writeLines(enc2utf8(c(paste(names(pelican_data), collapse = ","), lines)), con, useBytes = TRUE)
}
# Take the app's edited copy. types: "numeric" or "character" per column, so "007" stays text.
# keep = TRUE: R holds the same dataset from before the edit, so columns that did not change stay as
# they are (dates too), and edited number columns keep their value labels.
pelican_update <- function(path, types, labels, keep) {
  new <- utils::read.csv(path, check.names = FALSE, colClasses = types, na.strings = "", stringsAsFactors = FALSE, encoding = "UTF-8", blank.lines.skip = FALSE)
  for (i in seq_along(new)) {
    v <- names(new)[i]
    old <- if (keep) pelican_data[[v]]
    if (is.character(new[[i]])) new[[i]][is.na(new[[i]])] <- ""
    if (!is.null(old)) {
      was <- pelican_plain(old)
      if (is.character(was)) was[is.na(was)] <- ""
      same <- length(was) == nrow(new) && is.character(was) == is.character(new[[i]]) && isTRUE(all.equal(was, new[[i]], tolerance = 1e-14))
      if (same) new[[i]] <- old
      else if (is.numeric(new[[i]]) && !is.null(attr(old, "labels", exact = TRUE))) new[[i]] <- haven::labelled(new[[i]], attr(old, "labels", exact = TRUE))
    }
    attr(new[[i]], "label") <- if (nzchar(labels[i])) labels[i]
  }
  pelican_data <<- new
  pelican_shape()
}
