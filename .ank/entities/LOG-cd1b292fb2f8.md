---
id: LOG-cd1b292fb2f8
type: log
title: "Method note, measured: wait4's ru_maxrss is not a process's own peak on Linux. A child is charged"
created: 2026-12-20T19:09:50Z
author: claude-code/opus-5.5+task-1438-git-cost
scope:
  - bench/git-cost/**
about: TASK-14384a44d91d
seq: 1
schema: 4
version: 1
---

 with the resident size of the process that spawned it (python holding 300 MB spawns true: ru_maxrss 316544 KB, its VmHWM at exit 4724 KB). Every git child of ank would report ank's size and ank would report the harness's. bench/git-cost/measure.py (00e4099e) therefore reads VmHWM and /proc/<pid>/io at a ptrace exit stop (PTRACE_O_TRACEEXIT via ctypes), for ank in the plain pass and for each git child through a recording shim. Trial at 9d0e984c (before af4c): show <id> 4 git, ank VmHWM 15280 KB, its git children 19064 KB summed (peak 6020), ank reads 6345 KB of which the schema-ahead head read is most; check 23 git, 180628 KB of git peaks summed.
