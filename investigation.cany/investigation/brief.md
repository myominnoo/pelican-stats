# Brief

**Question:** Implement Pelican Stats task D5: let the AI select a registered procedure, fill typed arguments, and validate them against the active dataset.

**Purpose:** Constrain AI-generated analyses to the app's supported, typed procedure catalog before any execution mode is added.

**Targets:**
- /Users/myominnoo/Documents/GitHub/pelican-stats/src/ai.rs
- /Users/myominnoo/Documents/GitHub/pelican-stats/src/registry.rs
- /Users/myominnoo/Documents/GitHub/pelican-stats/docs/TASKS.md

**Constraints:**
- Do D5 only; do not implement D6 execution modes.
- Preserve unrelated working-tree changes and generated Craft Anything records.
- Verify with cargo test registry::tests::validate_args, cargo build, and rebuild_check.

**Done when:** AI procedure selection accepts only registered procedures and typed arguments that refer to suitable variables in the dataset; checks pass and D5 is marked complete.
