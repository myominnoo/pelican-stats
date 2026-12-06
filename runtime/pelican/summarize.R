# summarize, Stata rules (task C4): missing values dropped; sd and Var with n - 1;
# string variables give N = 0. Prints "name=value" lines with full precision.
pelican_summarize <- function(v) {
  x <- pelican_data[[v]]
  if (!is.numeric(x)) { cat("N=0\n"); return(invisible()) }
  x <- x[!is.na(x)]
  n <- length(x)
  vals <- if (n) c(n, mean(x), if (n > 1) stats::sd(x) else NA, min(x), max(x), sum(x), if (n > 1) stats::var(x) else NA) else c(0, rep(NA, 6))
  cat(sprintf("%s=%.17g", c("N", "mean", "sd", "min", "max", "sum", "Var"), vals), sep = "\n")
}
