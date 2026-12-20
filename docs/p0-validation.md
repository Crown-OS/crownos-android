# Android app validation, 2026-12-20

Waydroid ran two interactive apps under nested crownpositor on SwiftShader.
A separate Android graphics test used the physical RTX 4050. The full
NVIDIA desktop test remains open.

## Waydroid and windows

An offline Arch Linux KVM guest ran kernel `7.3.8-arch1-1`, Waydroid 1.6.3,
and nested crownpositor with the winit backend on Xvfb. The pinned x86_64
images were LineageOS 20 VANILLA (2026-04-03) and MAINLINE (2026-04-28).
Setup used a local test signing key and a test copy of the setup binary.
The release key and image pins did not change.

1. Enable Android and wait for setup to report `ready`. With only vgem
   present, `crown-android status` must show `Software`. Check
   `getprop sys.boot_completed` and `dumpsys SurfaceFlinger` inside Android.
   The results were `1` and ANGLE on SwiftShader.
2. Run `crown-android install org.fossify.clock_10.apk` for Fossify Clock
   1.6.0. The command queues the install. Confirm the package with
   `pm path org.fossify.clock` inside Android and check for the host
   launcher entry `waydroid.org.fossify.clock.desktop`.
3. Run `crown-android launch org.fossify.clock` and
   `crown-android launch com.android.calculator2`. Status reported two
   windows. Launching Clock again kept the count at two.
4. Resize the nested compositor from 1280 × 800 to 1080 × 720. The two
   Android tasks resized to 475 × 704 and 581 × 704. Calculator returned
   5 for 7 minus 2 on the keyboard. A pointer click started the stopwatch.
5. Check the composer process maps and the SHA-256 of
   `/vendor/lib64/hw/hwcomposer.waydroid.so`. The loaded file matched the
   bundle from `crownos-waydroid-hwc` revision `78fc50c` with digest
   `d0fd33a592434b98b873061fce349cac79266590a573b832297ab871d55f651e`.
   Its log showed one window per task. The process stayed up and
   `logcat -b crash -d` was empty.
6. Run `crown-android stop`. Status showed zero windows, both the session
   and container units were inactive, and LXC reported `STOPPED`.
   After a guest reboot, Clock still launched from the installed package.

The first test bundle was `2026.1220.1`. Setup then installed
`2026.1220.2` with support for APK updates. A second install changed
`lastUpdateTime` and preserved `firstInstallTime` and the SHA-256 of
Clock's preferences. A clean install, both windows, input, resize and
shutdown also passed on this bundle. Android rejected a malformed APK
and the agent cleared its inbox.

Bundle `2026.1220.4` repeated the test with the P0 changes on
`crownos-android` main at `05b6970`. Setup accepted the test bundle
signed with an Ed25519 key (`minisign -G -E`). The clean install, update,
two windows, resize, input, SwiftShader pixel check and shutdown passed.

## Rust Binder

Run `spikes/s3-platform/binder-roundtrip.sh` as a regular user with a C
compiler, Linux headers and unprivileged user namespaces enabled. The
script mounts private binderfs devices. Two processes compare the bytes of
each request and reply. All 12 round trips passed on Arch Linux
`7.3.8-arch1-1` with `CONFIG_ANDROID_BINDER_IPC_RUST=y` and the C driver
disabled. Each device (`binder`, `hwbinder`, `vndbinder`) carried 4 KiB,
512 KiB, 1 MiB minus 8 KiB and 1 MiB with a 1 MiB mapping. This result
applies to this kernel and workload. It does not settle the ISO kernel choice.

## GPU and software rendering

Build the probe with NDK r27c from the repository root.

```sh
compiler="$ANDROID_NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/x86_64-linux-android33-clang"
"$compiler" -O2 -Wall -Wextra -Werror spikes/s4-venus/buffer-test.c \
    -lEGL -lGLESv2 -lnativewindow -o /tmp/buffer-test
```

Copy the executable to `/data/local/tmp/buffer-test` on the Android test
device. Run it from the Android shell with no arguments for NVIDIA or
with `--software` for SwiftShader. It checks the renderer name, allocates
an Android hardware buffer, imports it as an EGL image, draws red and
green halves and checks all 4,096 RGBA pixels. On NVIDIA it also exports
and waits for a native fence.

| Environment | Result |
|---|---|
| Waydroid in the Arch VM | SwiftShader passed the pixel check. |
| Isolated Android 13 userspace on the host | ANGLE on Virtio-GPU Venus passed the same pixel check. The native fence signaled. The render server logged allocation on the NVIDIA GeForce RTX 4050 Laptop GPU with open driver 620.85.02. |

The host test used the pinned Android libraries and services, private
Binder devices, the rebuilt Venus overlay and the matching host render
server. The same x86_64 test binary ran in both environments. The host
had no Waydroid installation or vgem device. Run
`spikes/s4-venus/runtime-test.sh` on an NVIDIA desktop to check
SurfaceFlinger, app presentation through crownpositor and recovery after
a render server restart in one session.
