# Third-party notices — Pelican Stats

Pelican Stats ships or downloads the software below. Each keeps its own licence.

## R (GNU R 4.6.1)
- What: the statistics engine. The "Full" installer carries the official R installer; the "Download" installer and the app fetch it from CRAN (https://cran.r-project.org) and check its SHA-256 (`runtime/r-version.json`).
- Licence: GNU General Public License, version 2 or 3 (GPL-2 | GPL-3). Copyright (C) The R Core Team and the R Foundation for Statistical Computing.
- Source code: https://cran.r-project.org/src/base/R-4/R-4.6.1.tar.gz
- R is installed unchanged into the app's private folder. Pelican Stats runs R as a separate program; it does not link to R.
- Full licence texts: https://www.r-project.org/Licenses/ and `share/licenses/` inside the installed R.

## R packages
Installed from a fixed CRAN snapshot (task B1). Each package keeps its own licence (see each package's DESCRIPTION file). A list with versions and licences is written at install time.

## Example data
Low birth weight study, from the R package MASS (`birthwt`; Venables & Ripley; GPL-2 | GPL-3). Original source: Hosmer, D.W. and Lemeshow, S. (1989) Applied Logistic Regression. Wiley. Data collected at Baystate Medical Center, Springfield, MA, 1986.

Infertility after abortion study, from base R (`datasets::infert`; GPL-2 | GPL-3). Original source: Trichopoulos et al. (1976) Br. J. of Obst. and Gynaec. 83, 645-650.

## Fonts
- Figtree — SIL Open Font License 1.1 (`assets/fonts/OFL-Figtree.txt`).
- JetBrains Mono — SIL Open Font License 1.1 (`assets/fonts/OFL-JetBrainsMono.txt`).

## Pelican Down look
The interface look (`look.rs`) comes from Pelican Down, by the same owner.
