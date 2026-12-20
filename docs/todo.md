# CrownOS Android apps: task list

Plan: `~/.claude/plans/create-complete-production-grade-transient-sunbeam.md`

Status keys: `[ ]` open, `[~]` in progress, `[x]` done, `[!]` blocked (reason noted).

Ground rules for every agent:
- No agent starts Waydroid, a nested compositor or a VM without the user's approval. Runtime steps go into `spikes/<id>/runtime-test.sh`.
- No agent uses sudo. Root steps go into one reviewed script, `spikes/<id>/root-steps.sh`, which the user runs.
- Large build output goes in `~/.cache/crownos-android/<id>/`, not on `/e`, which has about 20 GB free.
- Builds run with at most `-j4`.

## Wave 0: spikes

### Offline half
- [~] S1 Android windowing: static analysis of the pinned image, plus the agent prototype and the experiment kit.
- [x] S2 HWC build: NDK out-of-tree build of the stock HWC, then symbol resolution.
  - H1, H2 and H3 GO: 290/290 imports resolve as `std::__1`, the HIDL ABI matches the image, and the gralloc handle layout matches. H4 passed on the pinned VANILLA image.
  - Cold build 1 min 42 s, cache 127 MB. No LineageOS tree needed.
  - Details: `docs/decisions/s2-hwc-build.md`. Build: `crownos-waydroid-hwc/ndk/`.
- [x] S3 Platform: linux-cachyos kernel config check, plus the measurement scripts.
  - K1 GO: linux-cachyos 7.2 and 7.3 have the C binder built in.
  - K2 GO: no kernel has SW_SYNC. The HWC fork uses drm_syncobj for acquire fences and vgem for release fences.
  - K3 GO: measurement scripts ready.
  - DECISION DUE 2026-12-15: upstream drops the C binder in 7.4. Options are linux-cachyos-lts 6.18, or a CrownOS-built kernel without LTO using the Rust binder.
  - Checked 2026-12-07 (ISO lane): linux-cachyos 7.3.7-2 has `CONFIG_ANDROID_BINDER_IPC` not set and `CONFIG_ANDROID_BINDER_IPC_RUST=y` (ThinLTO, BTF, `CONFIG_RUST=y`). So CachyOS builds the Rust binder, and the C binder already left linux-cachyos between 7.3.1 and 7.3.7. linux-cachyos-lts 6.18.66-2 has the C binder `=y` with `ANDROID_BINDERFS=y` and `LTO_NONE`. linux-cachyos-lts-nvidia-open 6.18.66-2 exists.
  - Details: `docs/decisions/s3-platform.md`.
- [x] S4 Venus: chain analysis, the Mesa/ANGLE Android build, and the host render server build.
  - V1 GO, V2 GO, V4 GO but we would own about 3,000 lines of out-of-tree Mesa and virglrenderer patches, V3 NEEDS-RUNTIME.
  - Details: `docs/decisions/s4-venus.md`.

### Runtime half (approved: nested crownpositor, zen kernel, runbook `spikes/run-wave0.sh`)
- [ ] S1 runtime experiments (needs the user to run the runbook)
- [x] S2 overlay load and rendering test for the CrownOS HWC. See [P0 validation](p0-validation.md).
- [ ] S3 baseline measurements (needs the user to run the runbook). The QEMU snapshot is deferred to E2.
- [~] S4 passed the Android graphics buffer and fence test on the RTX 4050. The full NVIDIA desktop session and recovery test remain open.

### Decisions
- [x] D1: kernel after 7.3 is linux-cachyos-lts 6.18 (`docs/decisions/d1-kernel.md`).
  - [!] Needs the user's review after the 2026-12-07 facts. The options are now: switch to linux-cachyos-lts before the next ISO to keep the C binder, or stay on linux-cachyos once the Rust binder passes the large-transaction test (#2422).

### Decision gate
- [ ] Go/no-go review of S1 and S2, and the fallbacks chosen.

## Wave 1: lead
- [x] Freeze contracts 1 to 13 in `contracts/`.
  - Contracts 4, 5, 6, 7, 8, 9 and 10 are frozen. Crates `android-protocol`, `setup-state` and `bundle` hold the golden tests, and fmt, clippy and test are green.
  - Contracts 1, 2, 3, 11, 12 and 13 frozen after the offline spikes (the user deferred runtime tests).
- [x] Scaffold the workspace, plus the `android/base` branches of crownos-protocols (protocol + macro) and crownos-config (android section, android.ron).
- [x] Fakes: each lane builds the ones it needs (see its brief).
- [x] Lane briefs in `docs/briefs/`, worktrees under `~/crownos-lanes/<lane>` (`tools/lane.sh`), builds serialized by `~/crownos-lanes/bin/build-slot`.

## Wave 2: lanes
- [x] L1 compositor protocol server and trust check: crownpositor cd89e60, 85b7ded, f12456a; crownos-protocols 4547114 on android/compositor
- [x] L2 compositor window behaviour (same commits; 652 + 150 + 7 tests)
- [x] L3 HWC fork: 2ce4a85, b25e8f4, a3cf05e, 26dea9d, c5b4409, 72f13ec on crownos-waydroid-hwc android/hwc; 76 host tests; checks green
- [x] L4 agent: 5a3fbb6, b7dc287, fed984a, 2aa49a5, d519ac5, 55880c2 (Back parking) on android/agent; 35 host tests
- [x] L5 crown-androidd and crown-android: e57f79e, 6c19111, a8bcd27, c926476, bfcb6a1 on android/daemon; ~100 tests
- [x] L6 setup service and bundle tooling: 823e34f, 5253387 on android/setup; 78 tests (workspace 100)
- [x] L7 crownotify (crownui unchanged): commits dd2b4e8, 75a3385, a05209b, 22b4445 on android/notify; 364 tests
- [x] L8 installer and settings: installer 2991783, 1fe3c44; settings 8e7a2a9 on android/installer; 311 + 178 tests
- [x] L9 ISO and pkgbuilds: crownos-android 2eb491f, crownos-pkgbuilds 3f68ffe, crownos-iso 9a4453b..4d40021 on android/iso
- [x] L10 Venus tier: crownos-android 209a1d7, fce7d14; crownos-pkgbuilds 9349b9c on android/venus; 22 tests, reproducible build

## Wave 2.5: merge
- [x] crownos-android lanes merged into main; contract 4 fold, unit fixes, licenses, vgem binding; 269 tests green (`7349a01`)
- [x] Cross-repo fixes on lane branches: settings `cec9919`, pkgbuilds `10bb0fa`

## Wave 3: integration
- [~] E1 hardware end-to-end. See [P0 validation](p0-validation.md) for the two test environments.
  - [x] Install and update an APK, launch two apps, resize, use the keyboard and pointer, then stop Waydroid under nested crownpositor.
  - [x] Check Rust Binder through 1 MiB on Arch Linux 7.3.8-arch1-1.
  - [x] Check the loaded HWC against the bundle and verify separate app windows.
  - [x] Render to an Android hardware buffer on NVIDIA Venus and on SwiftShader.
  - [ ] Verify SurfaceFlinger, window presentation and render server recovery together on the NVIDIA desktop.
- [ ] E2 ISO and QEMU install test
- [x] E3 bench harness and process-monitor identity: crownos-android 035cfac, crownos-process-monitor 2f30c94 on android/bench; 45 + 96 tests

## Wave 4: optimization
- [ ] P1 Android memory and boot
- [ ] P2 frame path
- [ ] P3 host side

## Wave 5: review
- [~] Code review (Rust and Java; C++ and repo diffs) and cross-component consistency review
- [~] Security review
- [x] Review fixes on branches `fix/android-review` (crownpositor, crownos-settings, crownos-waydroid-hwc, crownos-iso, migration-assistant) and `fix/android-agent-setup` (crownos-android, with `fix/android-runtime` merged). Every finding is fixed except R4-L2 (documented) and X-L2 (accepted). See `review-findings.md` and [P0 validation](p0-validation.md).
- [ ] Release checklist
