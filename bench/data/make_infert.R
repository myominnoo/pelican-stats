# Builds bench/data/infert.dta from datasets::infert (base R): a matched case-control study of
# infertility after spontaneous and induced abortion (Trichopoulos et al., 1976). Run from the project
# folder with the private R:  Rscript --vanilla bench/data/make_infert.R
library(haven)
d <- datasets::infert
d <- data.frame(
  id = seq_len(nrow(d)), case = d$case, age = d$age, education = as.integer(d$education) - 1L,
  parity = d$parity, induced = d$induced, spontaneous = d$spontaneous,
  stratum = d$stratum, pooled_stratum = d$pooled.stratum
)
n2 <- c("0" = 0, "1" = 1, "2 or more" = 2)
lab <- list(
  id = list("Woman identifier"),
  case = list("Infertile (case)", c("Control" = 0, "Case" = 1)),
  age = list("Age (years)"),
  education = list("Education", c("0-5 years" = 0, "6-11 years" = 1, "12+ years" = 2)),
  parity = list("Number of births"),
  induced = list("Prior induced abortions", n2),
  spontaneous = list("Prior spontaneous abortions", n2),
  stratum = list("Matched set"),
  pooled_stratum = list("Pooled matched set")
)
for (v in names(lab)) {
  x <- as.numeric(d[[v]])
  d[[v]] <- if (length(lab[[v]]) > 1) labelled(x, labels = lab[[v]][[2]], label = lab[[v]][[1]]) else { attr(x, "label") <- lab[[v]][[1]]; x }
}
attr(d, "label") <- "Infertility after abortion, case-control (Trichopoulos 1976; datasets::infert)"
write_dta(d, "bench/data/infert.dta", label = attr(d, "label"))
utils::write.csv(zap_labels(d), "bench/data/infert.csv", row.names = FALSE)
cat(nrow(d), "rows,", ncol(d), "variables\n")
