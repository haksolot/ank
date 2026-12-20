---
id: LOG-28d7da088ea1
type: log
title: After the change (main.rs reads std::env::args_os and refuses the first argument that is not
created: 2026-12-20T12:30:47Z
author: claude-code/opus-5.5+task-40ef-non-unicode-args
scope:
  - crates/ank-cli/src/main.rs
  - crates/ank-cli/tests/main.rs
about: TASK-40ef60b67edf
seq: 2
schema: 4
version: 1
---

 Unicode), built binary invoked directly on Linux: 'ank context $'\xff'' exits 1 with stderr 'error[1]: argument 2 is not valid Unicode: '\u{fffd}'' (1 line); 'ank find --json $'a\xffb'' exits 1 with one refusal document, code 1 name Generic, next []; '--json' past '--' is a value, so 'ank find -- --json $'\xff'' gets the prose. Tests non_unicode_argument::* in tests/main.rs: red before the fix (2 of 2 failed on the env.rs:878 panic, exit 101), green after. Platforms: Linux exercised here; macOS runs the same #[cfg(unix)] byte-0xff argument in CI; Windows builds the argument from the unpaired surrogate 0xD800 under #[cfg(windows)], not run locally. Exit 1 is Generic in the contract table, the code every other usage refusal (unknown command, unknown flag) already uses.
