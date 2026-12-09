# Plan

1. [done] Add AI procedure selection — The AI receives the fixed registry and privacy-filtered dataset context and must return one typed JSON selection.
2. [done] Validate typed arguments — Unknown procedures and arguments, missing required fields, wrong JSON types, absent variables, nonnumeric variables, and underdetermined regressions are rejected.
3. [done] Test and rebuild — The D5 unit test and cargo build pass; rebuild_check passes the build and app screenshot.
4. [done] Update the tracker — D5 is marked complete and D6 is the next action.
5. [blocked] Record task commits — Git index-write approval failed before git add could run, so D4 and D5 remain uncommitted.
