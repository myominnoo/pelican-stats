# Pelican Stats R server (docs/TASKS.md, C1). One R process stays open for the whole app session.
# Protocol, line based over stdin/stdout (no add-on needed):
#   app -> R : the code, then a line "\036END"
#   R -> app : the printed output, then a line "\036OK" or "\036ERR <message>"
con <- file("stdin", open = "r")
mark <- "\036"
repeat {
  code <- character()
  repeat {
    l <- readLines(con, n = 1)
    if (!length(l)) quit(save = "no")
    if (l == paste0(mark, "END")) break
    code <- c(code, l)
  }
  err <- NULL
  out <- tryCatch(
    utils::capture.output({
      for (e in parse(text = code)) {  # like the R prompt: print only visible results
        r <- withVisible(eval(e, envir = globalenv()))
        if (r$visible) print(r$value)
      }
    }),
    error = function(e) { err <<- conditionMessage(e); character() }
  )
  if (length(out)) writeLines(out)
  if (is.null(err)) writeLines(paste0(mark, "OK")) else writeLines(paste0(mark, "ERR ", gsub("\n", " ", err)))
  flush(stdout())
}
