# Integration follow-ups

Collected from the lane reports. The lead handles these when merging the lane branches, unless a line says otherwise.

## Lead, at merge
Done on 2026-11-05:
- Setup unit is `Type=exec`. The session unit stops `waydroid-container.service` when it ends. Commit `934c817`.
- Settings' reset now runs `crownos-android-setup enable`. Commit `cec9919` on crownos-settings `android/installer`.
- The supplement calls are folded into contract 4 (wire-identical). The stage doc is fixed. Commit `934c817`.
- Licenses are added (`934c817`) and installed by the PKGBUILD (`10bb0fa` on crownos-pkgbuilds `android/iso`).
- Checked: the autoinstall key `"android_apps": {"enabled": {"google_play": true}}`, and the pkexec `exec.path` `/usr/lib/crownos-android/crownos-android-setup`.

- vgem: the hwc lane uses vgem release and retire fences. `modules-load.d/crownos-android.conf` loads vgem, and `prepare-container` binds its render node with a line Waydroid never writes, so the line follows a renumbered node. Setup always sets `drm_device`. Commit `7349a01`.

Still open:
- **Lockfiles.** Refresh the Cargo.lock files of the existing repos after the merges. Review the installer's lock refresh commit `2991783`, which may reflect the user's uncommitted crownui working copy.
- **Handlers.** Optionally make `crown-android-handler.desktop` (APK) and `crown-android-market-handler.desktop` (market links) the defaults in the ISO's `mimeapps.list`.
- **Venus release asset.** Upload `~/.cache/crownos-android/venus/dist/crownos-android-venus-2026.11.0.tar.zst` as release `venus-2026.11.0` on Crown-OS/crownos-android. `packaging/PKGBUILD` pins its sha256.
- **Spike script.** Done in `60d1835`: `spikes/s4-venus/runtime-test.sh` uses `crownos-android-render.service`.

## User, when merging into their own repos
- crownpositor: `clippy -D warnings` fails on 93 warnings that already exist on `main` (none on lines the compositor lane changed; five of the files carry uncommitted user edits). Decide whether to clean them up before or after merging `android/compositor`.
- **crownos-config.** The `android/base` branch, carrying the android section and `android.ron`, must be merged with the uncommitted clock and lock-transition work in `/e/CrownOS/crownos-config`.
  - Settings and crownpositor build against both.
- **Settings in the lane layout.** Settings only builds in the lane layout through an overlay, because its `crownpositor` dependency points at `/e`'s uncommitted lockscreen code.
- **Windows migration assistant.** `windows-migration-assistant/src/oobe.rs` needs `android_apps`, and it is already missing `ai_features`. That repo has no commits, so no lane could touch it.
- **Rust toolchain.** The rustup `stable` toolchain is half-installed ("missing manifest"). Lanes pinned `1.97-x86_64-unknown-linux-gnu`. Repair it with `rustup toolchain install stable --force` when convenient.

- crownos-process-monitor's `docs/conventions.md` says "Never commit"; the bench lane committed `2f30c94` on its own branch `android/bench` only, per the lane rules.

- Stage enum docs in `crates/setup-state` list WaitingForNetwork before Probing; setup reports Probing first. Done in `494b518`: the doc gives the real order. The variants keep their order, because postcard sends a stage by its index in `SetupProgress`, so a reorder would change the wire.

## Measurement gaps (bench reports "not measured")
- Setup duration: `setup.json` carries no timestamps. `updated_unix_ms` is now appended to `SetupStatus` (contract 5), and `setup_state::store` sets it on each write (`474d9a1`). The bench can read it next.
- Frames, resize and raise latency: need Perfetto inside Android, tracing spans in crownpositor and wp_presentation instrumentation in the HWC.

## Release
- **Artifacts.** Publish crownos-android and crownos-android-venus, plus `bundle-<version>.tar.zst` with `manifest.json` and `manifest.json.minisig` at its root, from the crownos-android release. `packaging/PKGBUILD` (ported from crownos-pkgbuilds `10bb0fa`, `3f68ffe` and `9349b9c`) builds both split packages from the tagged checkout and takes the bundle from the `v<pkgver>` release, so upload the bundle before the package job runs. crownos-android has no package workflow yet.
- **Signing key.** Generate the release minisign key, replacing the dev key in `setup/src/keys.rs` and its test fixture. The dev secret is `~/.cache/crownos-android/keys/crownos-android-dev.key`; it is for development only.
- **CI.** Decide whether CI runs `install-test.sh --android`, which needs e2fsprogs.
- **ISO size.** `crownos-android-venus` pulls `nvidia-utils` into the offline mirror, which makes the ISO bigger.

## Behaviour to confirm with the user
- Back on an app's first screen closes its window but keeps the app alive in Android ("parked"); launching it again restores it where it was. Closing with the window's close button ends the task.
- A refused `crown-android open <uri>` (scheme not market/https) is only logged inside Android; the CLI gets no error.
- **Loader under Do Not Disturb.** DND decides only where a resident notification first lands. A loader the user swiped away keeps updating in the notification center instead of popping up again.
- **Start control.** Settings has no "Start Android" control, because contract 4 has no start-without-launch call.
- **Daemon lifetime.** Settings keeps the daemon alive while its Android page has been opened and the window is still open.
