* The same results as summarize.do, from Pelican Stats
use "bench/data/cars.csv"
foreach v of varlist price mpg rep weight length foreign {
    quietly summarize `v'
    foreach s in N mean sd min max sum Var {
        scalar `v'_`s' = r(`s')
    }
}
