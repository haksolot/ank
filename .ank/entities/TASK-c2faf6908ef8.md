---
id: TASK-c2faf6908ef8
type: task
slug: an-mcp-call-refused-at-its-bound-ends-its-whole
title: An MCP call refused at its bound ends its whole process tree on Windows, orphans included
created: 2026-12-30T19:44:38Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - crates/ank-mcp/src/call.rs
  - crates/ank-cli/src/verify.rs
  - crates/ank-cli/tests/mcp.rs
blocked_by: []
done_criteria: |
  On Windows, an ank mcp call that outruns ANK_MCP_CALL_SECONDS under an EDITOR whose shell leaves a child behind ends with no process it started still alive, including one whose parent already exited, and with no pipe left open: a reader of the server's output reaches its end when the session closes. The test names its processes by a marker that a Windows command line carries as well as a Unix one, is shown red on the code before the change, and is repeated at least 20 times under a loaded machine with the count in the log. mcp::a_call_that_would_not_end_is_refused_within_the_stated_bound_and_the_session_goes_on is reported leaky by nextest in none of 20 runs. Linux and macOS keep their behaviour, shown by CI.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: diagnose
schema: 4
version: 1
---

Seen once on 2026-12-30, Windows 11, in a full nextest run: 1675 passed, 1 leaky. A sleep.exe 7292 outlived the run, held its output open and kept the command from returning until it was stopped by hand. Its environment named the test above.

Two causes, read in the code and not yet reproduced apart:

- crates/ank-mcp/src/call.rs ends the tree with taskkill /T, which walks by parentage and misses a process whose parent already exited. TASK-35b2c8095410 met the same in verify.rs and moved it to a Job object; the MCP path kept taskkill.
- the test looks for the words "sleep 7292" in the process table, and Windows shows "...\sleep.exe" 7292, which does not contain them. So it passed with the process alive.
