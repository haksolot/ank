---
id: LOG-f13dab39f143
type: log
title: Build caches on the measured runs, quoted from each restore step's own log line
created: 2026-12-20T19:13:59Z
author: claude-code/opus-5.5+task-b62d-ci-wall
scope:
  - .github/workflows/**
about: TASK-b62d97ef4643
seq: 3
schema: 4
version: 1
---

 (actions/cache/restore@v4). Every restore hit; the ci test legs hit by restore-key, which is by design: their key ends in the run id and attempt, so it never matches exactly (ci.yml, TASK-0c23f3551e65), and the workspace crates recompile on top of main's newest target (cargo printed 'Finished test ... in 24.15s' ubuntu, 25.78s macOS, 38.30s Windows). PR 918, ci 50639656672: ubuntu-latest 'Cache hit for restore-key: Linux-cargo-test-e931d97c...-50638271132-1' (~335 MB); macos-latest 'Cache hit for restore-key: macOS-cargo-test-e931d97c...-50635717794-1' (~309 MB); windows-latest 'Cache hit for restore-key: Windows-cargo-test-5966ff54...-50635717794-1' (~265 MB); msrv / ubuntu-latest 'Cache hit for: Linux-cargo-msrv-1.95-e931d97c...' (~250 MB); msrv / macos-latest 'Cache hit for: macOS-cargo-msrv-1.95-e931d97c...' (~226 MB); msrv / windows-latest 'Cache hit for: Windows-cargo-msrv-1.95-5966ff54...' (~221 MB). install 50639656696: 'Cache hit for: Linux-X64-cargo-install-e931d97c...' (ubuntu-latest), 'Cache hit for: Linux-ARM64-cargo-install-...' (arm), 'Cache hit for: macOS-ARM64-cargo-install-...' (macos-latest), 'Cache hit for: macOS-X64-cargo-install-...' (macos-15-intel), 'Cache hit for: Windows-X64-cargo-install-5966ff54...' (windows-latest). PR 853, ci 45404861691: ubuntu-latest 'Cache hit for restore-key: Linux-cargo-test-e931d97c...-45208509633-1' (~420 MB); the other legs skipped the restore step (step-gated on RUN). install 45404861614: all five 'Cache hit for: <OS>-<ARCH>-cargo-install-...'. docs.yml restores no build cache. So no measured wall is a cold-cache artefact; the Windows wall is test execution (1175 s of nextest Summary), not compilation.
