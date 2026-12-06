* Benchmark: summarize (task C3/C4). Run with Stata from this folder:
*   stata-mp -b do summarize.do
* Writes expected.txt: one "name = value" line per stored result.
clear all
set more off
import delimited using "../data/cars.csv", clear varnames(1) case(preserve)
tempname f
file open `f' using "expected.txt", write replace
file write `f' "* Stata `c(stata_version)' summarize, r() results, %21.0g" _n
foreach v of varlist price mpg rep weight length foreign {
    quietly summarize `v'
    foreach s in N mean sd min max sum Var {
        file write `f' "`v'_`s' = " %21.0g (r(`s')) _n
    }
}
file close `f'
