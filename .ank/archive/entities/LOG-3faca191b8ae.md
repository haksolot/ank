---
id: LOG-3faca191b8ae
type: log
title: Measured after the change, through target/debug/ank, same scratch setup (watch.yml sha256
created: 2026-12-20T15:24:25Z
author: claude-code/opus-5.5+task-1290-watch-unresolved
scope:
  - crates/ank-daemon/src/declare.rs
  - crates/ank-daemon/src/lib.rs
  - crates/ank-cli/tests/watch_declare.rs
  - docs/watch.md
about: TASK-12902342a175
seq: 2
schema: 4
version: 1
---

 bd7cb97f70fc before and after): all resolving, --once exit 0 with 3 'watching' lines; two deleted, --once exit 0, prints 'skipped <id>: <root>/two does not exist' then 'watching' for one and three; --list exit 0 prints the skipped line and 'watching 2 corpora, 2 checkouts'. Running watcher (--interval 100) with two dead, a fourth appended after 1.5s: skipped line at start and again at the re-read, 'watching <id4> <root>/four', four/.ank/index.db.15 written. Regression tests watch_declare::an_entry_that_no_longer_resolves_is_skipped_and_named_and_once_watches_the_rest and ::a_running_watcher_picks_up_a_fourth_checkout_while_the_second_is_dead cover gone, no .ank/ and rerooted; both seen red with crates/ank-daemon reverted (exit 9 refusal), green with it. Choice: when no entry resolves at all the watcher still refuses to start (exit 9, each entry named), which keeps watch.rs's two single-entry refusal tests valid; at a re-read an all-dead file watches nothing and keeps reading.
