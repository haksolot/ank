---
id: LOG-b97ed64ea6f7
type: log
title: "green: release_counts 5/5; doc_replay+prose(vale ran)+skill 86/86; clippy -D warnings clean; fmt"
created: 2026-12-20T15:48:23Z
author: claude-code/opus-5.5+task-9f7c-release-counts
scope:
  - docs/releasing.md
  - .github/scripts/check-version.sh
  - npm/ank/README.md
  - .claude-plugin/marketplace.json
  - crates/ank-cli/tests/release_counts.rs
  - crates/ank-cli/tests/main.rs
about: TASK-9f7caf7e8530
seq: 8
schema: 4
version: 1
---

 clean; ank check ok. releasing.md now shows 'disagrees with 12 of 12' and 'agrees with all 12', 'seven of the eight files'; script header 'Twelve literals across eight files' (comment only, checks unchanged); README lists linux arm64 and seven skills; marketplace entry carries the stub, no count. Not run here: the script test on Windows (cfg(unix), bash there may be WSL's).
