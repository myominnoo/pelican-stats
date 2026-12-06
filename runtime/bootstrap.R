# Install the locked R packages into the app's private library (docs/TASKS.md, B2).
# Usage: PELICAN_LIB=<library> PELICAN_REPO=<snapshot-url> Rscript --vanilla bootstrap.R name=version ...
# (Paths go in the environment: R's start script splits arguments at spaces, and the app's
# folder is under "Application Support".)
# Binary packages only, from one dated snapshot, no other repository, no dependency guessing:
# the lock already lists every dependency. Prints "OK <name> <version>" per package.
args <- commandArgs(trailingOnly = TRUE)
lib <- Sys.getenv("PELICAN_LIB"); repo <- Sys.getenv("PELICAN_REPO")
if (!nzchar(lib) || !nzchar(repo)) stop("PELICAN_LIB and PELICAN_REPO must be set")
want <- do.call(rbind, strsplit(args, "=", fixed = TRUE))
dir.create(lib, recursive = TRUE, showWarnings = FALSE)
.libPaths(lib)
options(repos = c(CRAN = repo), install.packages.check.source = "no", timeout = 600)
have <- installed.packages(lib.loc = lib)[, "Version"]
todo <- want[!(want[, 1] %in% names(have) & have[want[, 1]] == want[, 2]), 1]
if (length(todo)) install.packages(todo, lib = lib, type = "binary", dependencies = FALSE, quiet = TRUE)
have <- installed.packages(lib.loc = lib)[, "Version"]
bad <- 0
for (i in seq_len(nrow(want))) {
  n <- want[i, 1]; v <- want[i, 2]
  if (!n %in% names(have)) { cat("MISSING", n, v, "\n"); bad <- bad + 1 }
  else if (have[[n]] != v) { cat("WRONG", n, v, have[[n]], "\n"); bad <- bad + 1 }
  else cat("OK", n, v, "\n")
}
quit(status = if (bad) 1 else 0)
