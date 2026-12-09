# Builds bench/data/auto.dta from datasets::mtcars (base R): Motor Trend road tests of 32 cars
# (Henderson & Velleman, 1981). Run from the project folder with the private R:
#   Rscript --vanilla bench/data/make_auto.R
library(haven)
m <- datasets::mtcars
d <- data.frame(
  make = rownames(m), mpg = m$mpg, cyl = m$cyl, disp = m$disp, hp = m$hp, drat = m$drat,
  wt = m$wt, qsec = m$qsec, vs = m$vs, am = m$am, gear = m$gear, carb = m$carb,
  stringsAsFactors = FALSE
)
lab <- list(
  mpg = list("Miles per US gallon"),
  cyl = list("Number of cylinders"),
  disp = list("Displacement (cu. in.)"),
  hp = list("Gross horsepower"),
  drat = list("Rear axle ratio"),
  wt = list("Weight (1000 lbs)"),
  qsec = list("Quarter-mile time (seconds)"),
  vs = list("Engine shape", c("V-shaped" = 0, "Straight" = 1)),
  am = list("Transmission", c("Automatic" = 0, "Manual" = 1)),
  gear = list("Number of forward gears"),
  carb = list("Number of carburetors")
)
attr(d$make, "label") <- "Make and model"
for (v in names(lab)) {
  x <- as.numeric(d[[v]])
  d[[v]] <- if (length(lab[[v]]) > 1) labelled(x, labels = lab[[v]][[2]], label = lab[[v]][[1]]) else { attr(x, "label") <- lab[[v]][[1]]; x }
}
attr(d, "label") <- "Motor Trend car road tests, 1974 (datasets::mtcars)"
write_dta(d, "bench/data/auto.dta", label = attr(d, "label"))
utils::write.csv(zap_labels(d), "bench/data/auto.csv", row.names = FALSE)
cat(nrow(d), "rows,", ncol(d), "variables\n")
