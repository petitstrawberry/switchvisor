# Building a payload

Run these commands inside the Nix development shell (`nix develop`).

Prepare a raw AArch64 binary and a Hekate L4T bootstack directory containing
`bl31.bin`, `bl33.bin`, and `nx-plat.dtimg`. The directory may be anywhere, but
its files must match the
[pinned bootstack configuration](../crates/switchvisor-tool/config/bootstack.json);
the packager uses them to verify the bootstack and extract the Hekate probe FDT.
Supply the AArch64 payload as a separate raw file.

```text
scripts/build-payload.sh <payload.raw> <runtime-size> <bootstack-directory> [output-directory] [payload options...]
```

For example:

```sh
scripts/build-payload.sh path/to/payload.raw 0x100000 path/to/bootstack
```

`runtime-size` is the full memory extent of the payload, including BSS. It must be at least the file size. Numeric arguments accept decimal or `0x` hexadecimal notation.

The script builds Switchvisor and writes these files to `dist/`:

| File | Contents |
|---|---|
| `bl33.bin` | Composite BL33 containing Switchvisor, the Hekate probe, and the raw payload |
| `manifest.json` | Payload entry, sizes, hashes, and bootstack pins |
| `bootstrap.raw` | Switchvisor bootstrap for packaging another payload |

The bootstack directory is required. An optional output-directory argument
overrides `dist/`. The three output files are replaced after the build and
packaging succeed. A build with `--usb-uart` also writes `usb-uart.dtbo`. Pass
`--usb-control` to enable USB control and guest bundle loading without adding a
virtual UART to the guest; that profile writes `usb-control.dtbo`. The build
removes stale overlay variants from the output directory. Add `--no-fallback`
with either USB option to require an uploaded payload instead of starting the
packaged payload automatically.

Copy `dist/bl33.bin` to the microSD path configured for BL33 by the selected
Hekate L4T boot entry.

## Choosing the boot mode

Select the mode in Hekate's Launch menu. Make two L4T entries with different
IDs and the same `boot_prefixes`, then set `switchvisor_mode` in each entry.
Both entries load the same `bl33.bin`.

```ini
[Switchvisor Hypervisor]
l4t=1
id=SWV-HV
boot_prefixes=/switchroot/switchvisor/
switchvisor_mode=hypervisor

[Switchvisor Loader]
l4t=1
id=SWV-LDR
boot_prefixes=/switchroot/switchvisor/
switchvisor_mode=loader
```

If the entry omits `switchvisor_mode`, Switchvisor uses the packaged default
from `--boot-mode`, which defaults to `hypervisor`. A duplicate key or an
invalid mode stops boot.

`switchvisor_usb=off` keeps a USB-packaged Switchvisor resident but leaves the
physical USB controller, its interrupt and its DMA path with the guest for that
boot. The guest can then drive USB-C itself, for example DisplayPort through
the dock. USB console, control, bundle upload and the virtual NIC are
unavailable in that boot; hypercalls, including MMIO tracing, still work. A
`--no-fallback` package has nothing to start without USB and stops. Omitting
the key, or `switchvisor_usb=on`, uses the packaged USB options.

```ini
[Switchvisor Hypervisor (no USB)]
l4t=1
id=SWV-NOUSB
boot_prefixes=/switchroot/switchvisor/
switchvisor_mode=hypervisor
switchvisor_usb=off
``` The packaged payload or uploaded bundle must
support the selected entry EL. USB bundle upload works in either mode; see
[USB control and guest bundle loading](usb-control.md).

The loader uses the same image validation, entry address and x0–x7 options as
hypervisor mode. It shuts down the boot-time USB device before transferring
control. The native entry runs in AArch64 EL2h with DAIF masked, MMU and caches
off, `SP_EL2=0x8A800000`, and the firmware's original EL2 vector base.

Loader mode uses the same physical RAM placement during boot. That workspace
can be reclaimed after handoff, so the native payload uses its normal memory
layout. Guest device-tree overlays, `--usb-uart`, and `--usb-net` apply to
hypervisor mode.

## Using U-Boot

The BL33 from the supported bootstack can be used directly as the external
payload:

```sh
scripts/build-payload.sh path/to/bootstack/bl33.bin 0x68200 path/to/bootstack
```

The runtime size above applies to the pinned BL33 in the bootstack configuration. For another image, supply its own full runtime extent.

U-Boot can retain its normal microSD layout and boot script. It discovers RAM
through the virtualized MC registers, keeps its relocation and allocations below
`0xFEC00000`, and writes the reduced memory banks into the OS DTB. No U-Boot
source patch, control-DTB preparation, or additional boot-script reservation is
required for this memory policy.

This path requires the Erista Hekate L4T memory layout with GSC5 disabled and usable low RAM through `0xFFC00000`. Switchvisor checks the physical MC geometry before copying itself to the resident region. Existing firmware carveouts and RAM above 4 GiB are preserved in U-Boot's memory discovery. The 2 MiB alignment leaves a 1 MiB gap before the default GPU firmware carveout, so the low memory bank loses 17 MiB in this profile.

Another bootloader must respect the VMM reservation in its own allocations and OS handoff. If it loads a standalone OS DTB, prepare that file with:

```sh
cargo run -p switchvisor-tool -- prepare-dtb path/to/input.dtb path/to/guest.dtb
```

This subtracts the VMM from memory banks and preserves existing firmware reservations. Use the resulting DTB in that bootloader's normal OS loading flow.

## Entry and register options

Pass payload options after both directory arguments:

```sh
scripts/build-payload.sh path/to/payload.raw 0x100000 path/to/bootstack dist \
  --entry-offset 0x40 --x0 0x42
```

`--entry-offset` defaults to zero. `--x0` through `--x7` set explicit entry registers. Supplying any register option selects explicit inputs for all eight registers; omitted registers become zero. With no register options, the original BL31 x0-x7 are preserved.

## Replacing the payload

Reuse `dist/bootstrap.raw` to package another raw file without rebuilding Switchvisor:

```sh
target/debug/switchvisor-tool pack-payload \
  dist/bootstrap.raw path/to/bootstack \
  path/to/another.raw 0x100000 dist/another-bl33.bin
```

The same entry and register options can be appended to this command. The output file must be new.
