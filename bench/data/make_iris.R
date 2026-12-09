# Builds bench/data/iris.dta from datasets::iris (base R): Anderson's iris flowers measured by
# Fisher (1936). Run from the project folder with the private R:
#   Rscript --vanilla bench/data/make_iris.R
library(haven)
i <- datasets::iris
d <- data.frame(
  sepal_length = i$Sepal.Length, sepal_width = i$Sepal.Width,
  petal_length = i$Petal.Length, petal_width = i$Petal.Width,
  species = as.integer(i$Species)
)
lab <- list(
  sepal_length = list("Sepal length (cm)"),
  sepal_width = list("Sepal width (cm)"),
  petal_length = list("Petal length (cm)"),
  petal_width = list("Petal width (cm)"),
  species = list("Species", c("setosa" = 1, "versicolor" = 2, "virginica" = 3))
)
for (v in names(lab)) {
  x <- as.numeric(d[[v]])
  d[[v]] <- if (length(lab[[v]]) > 1) labelled(x, labels = lab[[v]][[2]], label = lab[[v]][[1]]) else { attr(x, "label") <- lab[[v]][[1]]; x }
}
attr(d, "label") <- "Iris flowers (Fisher 1936; datasets::iris)"
write_dta(d, "bench/data/iris.dta", label = attr(d, "label"))
utils::write.csv(zap_labels(d), "bench/data/iris.csv", row.names = FALSE)
cat(nrow(d), "rows,", ncol(d), "variables\n")
