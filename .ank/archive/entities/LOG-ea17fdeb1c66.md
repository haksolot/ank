---
id: LOG-ea17fdeb1c66
type: log
title: "Baseline, measured at 1d91b58e (main with TASK-af4c904627be, PR #933; this branch 15853287 has"
created: 2026-12-20T20:11:12Z
author: claude-code/opus-5.5+task-1438-git-cost
scope:
  - bench/git-cost/**
about: TASK-14384a44d91d
seq: 3
schema: 4
version: 1
---

 identical crates/), ank 0.9.5 release build, git 2.47.3, Linux, by: python3 bench/git-cost/measure.py <frozen mirror of this repo> <work> --rev 1d91b58e --reps 3 --ank <release ank>. Warm index (no run hashed a file). git = processes from GIT_TRACE at an absolute path (ADR-cc65f1388a71; the recording shim is used only for each git's own resources, never for the count). ank hwm = ank's own VmHWM; git hwm = each git child's own VmHWM, summed, and the largest; syscr/KB read = /proc/<pid>/io, ank's own less its git children's; all read at a ptrace exit stop. ms = best of 3, a ratio only (another worker was building beside this run); x show = wall over show <id>.

verb               exit  git  ank hwm KB  git hwm KB (sum)  git peak KB  ank syscr  ank KB read  git syscr  git KB read    ms  x show
status                0    8       11688             37192         5408       1213         4547        777          148   128    0.54
context               0    6       13372             28728         5692       1518         4219        727          131   238    1.01
context <path>        0    6       13692             28872         5568       1126         3971        727          131   318    1.35
show <id>             0    4       15596             18996         5868       1132         3830        672           97   235    1.00
show <id> <id>        0    6       16076             30368         6048       2359         6973        732          154   379    1.61
find <word>           0    6       12872             29376         5560       1160         4268        724          145   136    0.58
recall <question>     0    4       14348             18572         5620       2388         9228        664           88   331    1.41
log <id>              0    2       12972              8404         4340        216          702         36           20   125    0.53
scope <path>          0    5       13068             23964         5532       1285         3768        697          119   214    0.91
graph                 0    4       12116             18784         5532        992         3733        664           88   100    0.43
check                 0   23       34248            180720        36332      27079       115553       8292         6394  4427   18.84

The git calls, each with the question it answers (the script prints them per verb, with each git's own peak and bytes):
- where are this checkout's git dir, common dir and top level: status, context, context <path>, show <id>, show <id> <id>, find <word>, recall <question>, log <id>, scope <path>, graph, check
- which git is this, and is it new enough (the version gate): status, context, context <path>, show <id>, show <id> <id>, find <word>, recall <question>, log <id>, scope <path>, graph, check
- which branch is checked out: status
- which branch is origin's default: status, context, context <path>, check
- the url and fetch specs of the origin and ank remotes: status, check
- every refs/ank/* ref and the object it names: status, context, context <path>, show <id>, show <id> <id>, find <word>, recall <question>, scope <path>, graph, check
- the contents of the objects named on stdin: status, contextx2, context <path>x2, show <id>, show <id> <id>x2, find <word>x2, recall <question>, scope <path>x2, graph, checkx5
- the commit the default branch main points at, if any: status, check
- the commit HEAD points at, if any: show <id> <id>, find <word>, check
- every tracked or untracked, not ignored, file of the work tree: check
- the tracked files deleted from the work tree: check
- the blob id of each path on stdin, as git would store it: check
- is the history shallow, so incomplete: check
- every commit reachable from any ref: check
- the commits that touched paths no longer present (dead-scope history): check
- what each commit on stdin changed, renames followed: check
- every commit's id, dates, subject and body (the ratification walk): check
- the gpg.* settings: which signature format and program verify a ratification: check
- where this branch forked from main: check
- whether 1d91b58e49f1c9b403abbc90ef811a321a3a1699 names a commit: check
What the cat-file --batch calls are asked (the shim records stdin, classified by the ref naming each object; re-run at ecf0cf07 for show and check, whose batch overflowed the first run's 4 KB record): show <id>, show <id> <id> and check read 223 records, 4 refs/ank/claims/* and 219 refs/ank/proof/*; status, context, find, recall, scope and graph read 4 claims (status adds 1 refs/ank/watch/*); context, context <path>, show <id> <id>, find, scope and check read the 61 refs/ank/ratify/* tag objects in a second batch; check's other three batches read trees and blobs at main.
Shape: every verb but log pays rev-parse (dirs) + git version + for-each-ref refs/ank/ + one cat-file batch = 4 processes, ~18-19 MB of git peaks summed (each git 4-6 MB) and ~700 read calls; context, find and scope add a second batch for ratifications; status adds the checked-out branch, origin's default, the remote config and main's tip. git's bytes are small (88-154 KB); ank's own reads (3.7-4.5 MB, 9.2 MB for recall) are the index, not git.
