# D1: kernel after the linux-cachyos 7.3 series

Decided 2026-11-05 by the user. **Needs the user's review:** the facts below, checked by the ISO lane on 2026-12-07, change the problem. The decision itself is not changed here.

## Problem
- **The C binder goes away.** Upstream Linux removes the C binder in 7.4. The Rust binder cannot be built into linux-cachyos, because CachyOS builds with LTO and BTF.
- **The result:** a linux-cachyos 7.4 built the usual way has no binder, and Android support stops working.

Evidence is in `s3-platform.md`.

## Facts checked on 2026-12-07
These facts correct the problem above.
- **linux-cachyos 7.3.7-2:** `CONFIG_ANDROID_BINDER_IPC` is not set and `CONFIG_ANDROID_BINDER_IPC_RUST=y`. The kernel uses ThinLTO, BTF and `CONFIG_RUST=y`. So CachyOS does build the Rust binder with LTO and BTF.
- **The C binder already left linux-cachyos.** It went between 7.3.1 and 7.3.7, before upstream 7.4.
- **linux-cachyos-lts 6.18.66-2:** the C binder is built in (`=y`), with `ANDROID_BINDERFS=y` and `LTO_NONE`.
- **linux-cachyos-lts-nvidia-open 6.18.66-2** exists.

The options are now:
1. Switch to `linux-cachyos-lts` before the next ISO, to keep the C binder.
2. Stay on `linux-cachyos` once the Rust binder passes the large-transaction test (#2422).

## Decision
- **Kernel:** ship `linux-cachyos-lts` (6.18, C binder, supported until December 2028) once linux-cachyos moves past 7.3.
- **NVIDIA:** keep `linux-cachyos-lts-nvidia-open` for NVIDIA machines.

## Consequences
- **Installer:** the installer and the ISO profile switch `base::KERNEL` and the mkinitcpio preset to `linux-cachyos-lts` before the first ISO built on a 7.4 linux-cachyos. That change belongs to lane L9.
- **Hardware support:** newer hardware support lags behind mainline. Revisit when the Rust binder passes the large-transaction test (#2422) in a kernel CrownOS can build.
- **Binder nodes:** the setup service pins the binder nodes to binder, vndbinder and hwbinder on every kernel (the `s3-platform` root step `binder-nodes`). Switching kernels then never leaves Android waiting for servicemanager.
