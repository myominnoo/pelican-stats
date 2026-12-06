# Open and save data with rio (task C6): .csv .tsv .xlsx .xls .dta .sav .sas7bdat .rds and more.
# Stata/SPSS labels are kept (rio uses haven): variable labels in attr "label", value labels as
# haven "labelled" columns, so a .dta saved back keeps them.
pelican_import <- function(path) {
  pelican_data <<- rio::import(path, setclass = "data.frame")
  pelican_shape()
}
pelican_export <- function(path) {
  if (is.null(pelican_data)) stop("no data")
  rio::export(pelican_data, path)
  cat("saved", path, "\n")
}
# name <TAB> variable label <TAB> number of value labels, one line per variable
pelican_varinfo <- function() {
  for (v in names(pelican_data)) {
    x <- pelican_data[[v]]
    l <- attr(x, "label", exact = TRUE)
    cat(v, if (is.null(l)) "" else gsub("[\t\n]", " ", l), length(attr(x, "labels", exact = TRUE)), sep = "\t")
    cat("\n")
  }
}
