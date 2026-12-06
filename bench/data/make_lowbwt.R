# Builds bench/data/lowbwt.{dta,csv} from MASS::birthwt (Baystate Medical Center, Springfield MA,
# 1986; Hosmer & Lemeshow). MASS ships with R (GPL). Run from the project folder with the private R:
#   Rscript --vanilla bench/data/make_lowbwt.R
library(haven)
d <- MASS::birthwt
names(d) <- c("low", "age", "lwt", "race", "smoke", "ptl", "ht", "ui", "ftv", "bwt")
d <- cbind(id = seq_len(nrow(d)), d)
yn <- c("No" = 0, "Yes" = 1)
lab <- list(
  id = list("Mother identifier"),
  low = list("Birth weight below 2500 g", c("2500 g or more" = 0, "Below 2500 g" = 1)),
  age = list("Age of mother (years)"),
  lwt = list("Weight at last menstrual period (lb)"),
  race = list("Race", c("White" = 1, "Black" = 2, "Other" = 3)),
  smoke = list("Smoked during pregnancy", yn),
  ptl = list("Previous premature labours"),
  ht = list("History of hypertension", yn),
  ui = list("Uterine irritability", yn),
  ftv = list("Physician visits, first trimester"),
  bwt = list("Birth weight (g)")
)
for (v in names(lab)) {
  x <- as.numeric(d[[v]])
  d[[v]] <- if (length(lab[[v]]) > 1) labelled(x, labels = lab[[v]][[2]], label = lab[[v]][[1]]) else { attr(x, "label") <- lab[[v]][[1]]; x }
}
attr(d, "label") <- "Low birth weight study (Hosmer & Lemeshow; MASS::birthwt)"
write_dta(d, "bench/data/lowbwt.dta", label = attr(d, "label"))
utils::write.csv(zap_labels(d), "bench/data/lowbwt.csv", row.names = FALSE)
cat(nrow(d), "rows,", ncol(d), "variables\n")
