# switchvisor

A lightweight hypervisor for Nintendo Switch.

Switchvisor occupies the platform's BL33 slot and supports two boot modes. The
default hypervisor mode keeps Switchvisor at EL2 and starts one guest at EL1.
Loader mode starts the raw payload directly at EL2 and releases its boot memory.

The current platform integration boots through Hekate L4T and a compatible
BL31. Early boot messages use Hekate's framebuffer.

```text
Hekate -> BL31 -> Switchvisor (EL2) -> guest entry (EL1) or native payload (EL2)
```

## Build environment

`flake.nix` provides the Rust toolchain and development tools.
From the repository root, enter the Nix development shell:

```sh
nix develop
```

Run the following build and development commands inside this shell.

## Building a payload

Prepare a raw AArch64 binary and a Hekate L4T bootstack directory containing
`bl31.bin`, `bl33.bin`, and `nx-plat.dtimg`. The directory may be anywhere, but
its files must match the
[pinned bootstack configuration](crates/switchvisor-tool/config/bootstack.json);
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

### Choosing the boot mode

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
invalid mode stops boot. The packaged payload or uploaded bundle must
support the selected entry EL.

To use USB bundle upload in either mode, build Switchvisor once with these
options.

```sh
scripts/build-payload.sh path/to/payload.raw 0x100000 path/to/bootstack dist \
  --usb-control --no-fallback
target/release/switchvisorctl deploy path/to/bundle
```

Omit `--no-fallback` to allow the packaged payload to boot. Omit `--usb-control`
for direct boot of the packaged payload. The loader uses the same image
validation, entry address and x0–x7 options as hypervisor mode. It shuts down
the boot-time USB device before transferring control. The native entry runs
in AArch64 EL2h with DAIF masked, MMU and caches off, `SP_EL2=0x8A800000`,
and the firmware's original EL2 vector base.

Loader mode uses the same physical RAM placement during boot. That workspace
can be reclaimed after handoff, so the native payload uses its normal memory
layout. Guest device-tree overlays, `--usb-uart`, and `--usb-net` apply to
hypervisor mode.

### Using U-Boot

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

### Entry and register options

Pass payload options after both directory arguments:

```sh
scripts/build-payload.sh path/to/payload.raw 0x100000 path/to/bootstack dist \
  --entry-offset 0x40 --x0 0x42
```

`--entry-offset` defaults to zero. `--x0` through `--x7` set explicit entry registers. Supplying any register option selects explicit inputs for all eight registers; omitted registers become zero. With no register options, the original BL31 x0-x7 are preserved.

### Replacing the payload

Reuse `dist/bootstrap.raw` to package another raw file without rebuilding Switchvisor:

```sh
target/debug/switchvisor-tool pack-payload \
  dist/bootstrap.raw path/to/bootstack \
  path/to/another.raw 0x100000 dist/another-bl33.bin
```

The same entry and register options can be appended to this command. The output file must be new.

## USB console

Enable the EL2-owned USB composite device and its guest CDC ACM transport when
packaging:

```sh
scripts/build-payload.sh path/to/bootstack/bl33.bin 0x68200 path/to/bootstack dist --usb-uart
```

Copy `dist/bl33.bin` to the configured BL33 path. This build also produces
`dist/usb-uart.dtbo`, an overlay for the supported ODIN/Erista platform DTB. It
adds a bidirectional `ns16550a` at GPA `0x700FF000` with byte-spaced registers and
SPI 44, selects it in `/chosen/stdout-path`, and disables guest USB, PADCTL, its
mailbox, USB-C role control, and USB power domains.

Place the overlay on the microSD card. Apply it to the final working DTB after
that DTB has been selected and configured, immediately before `bootm`. A U-Boot
command sequence has this form:

```sh
load <interface> <device[:partition]> 0x8c000000 <path>/usb-uart.dtbo
fdt addr <working-fdt-address>
fdt resize 8192
fdt apply 0x8c000000
```

Replace the placeholders with the storage and DTB values used by the boot
script. Use a dedicated Switchvisor boot entry so a native entry retains its
original console and USB settings. Package the edited source command file into a
new `boot.scr`:

```sh
cargo run -p switchvisor-tool -- pack-script path/to/boot.cmd dist/boot.scr
```

Install the resulting `boot.scr` at the path loaded by the Hekate entry. The
packer refuses to overwrite an existing output file; use a new output path when
rebuilding it.

The supported U-Boot payload provides `fdt apply`. The supplied overlay targets
the supported ODIN/Erista node paths. A different guest DTB must declare the same
UART and disable its physical USB, PHY, and role-control nodes.

Connect the Switch to a host with a USB data cable. The composite device exposes
separate guest-console and Switchvisor-control CDC ports. On macOS, open the
guest-console port with minicom:

```sh
ls /dev/cu.usbmodem*
USB_PORT=/dev/cu.usbmodemSWV00011
minicom -D "$USB_PORT" -b 115200
```

Set `USB_PORT` to the actual port name printed by `ls`.

USB transmits the guest's UART bytes unchanged. Handle terminal newline conversion in the guest console or TTY layer, or configure it in the host terminal.

With `--usb-uart` or `--usb-control`, Switchvisor normally services USB for two
seconds before starting the packaged payload and prints the port/endpoint
state, event/setup counts, and last error on Hekate's framebuffer. Connect the
host cable before boot to capture enumeration progress.

Baud and line-coding settings are USB metadata. Guest transmit uses THR and polls LSR.THRE/TEMT; both stay ready even when the host is absent. Host input enters the receive FIFO, updates LSR.DR, and raises the UART receive interrupt when enabled through IER. The UART buffers up to 64 KiB of guest output and 4 KiB of host input. Later output bytes are dropped if the TX queue fills; completed USB input is backpressured until the guest makes RX space. Opening the host port asserts DTR and drains queued output.

XUDC events use physical SPI 44 (architectural INTID 76), which EL2 services before delivering the same hardware-backed interrupt as the virtual UART RX line. Guest WFI remains native and USB traffic wakes EL2 through the physical interrupt. The boot probe and trapped guest exits retain bounded polling as a fallback. Guest USB controller accesses return an absent bus, while shared clock/reset/PMC writes preserve USB-owned resources and the XUDC SMMU client stays in bypass.

## USB network

Package with `--usb-net` to terminate USB CDC-NCM in Switchvisor and expose a
`virtio,mmio` network device to the guest. The same Ethernet link also carries
Switchvisor management at `192.168.77.1`; the existing USB control and loader
remain available. Add `--usb-uart` to use the guest console alongside networking.
The builder emits `usb-net.dtbo` for guest discovery and physical USB ownership.

See [USB networking bring-up](docs/usb-network.md) for build/DTB instructions,
static host/guest addresses, the required Scarlet virtio compatibility patch,
and the exact boundary between automated testing and pending hardware checks.

## USB control and guest bundle loading

Enable the management interfaces while packaging. Add `--usb-uart` as well if
the guest needs the virtual console and its DT overlay.

```sh
scripts/build-payload.sh path/to/default.raw 0x100000 path/to/bootstack dist \
  --usb-control
```

For a required-upload boot that never starts the packaged payload automatically,
add `--no-fallback`:

```sh
scripts/build-payload.sh path/to/default.raw 0x100000 path/to/bootstack dist \
  --usb-control --no-fallback
```

This mode waits for an upload and `BOOT` without a deadline. If USB cannot be
initialized, Switchvisor reports the failure on the framebuffer and remains in
EL2. The control port stays available for `status`, `reboot`, and `reboot-rcm`
while waiting. `status` reports `fallback=disabled`.

This profile produces `dist/usb-control.dtbo` for the supported ODIN/Erista
platform DTB. Apply it to the final working DTB immediately before boot, using
the same `fdt addr`, `fdt resize`, and `fdt apply` sequence shown for the console
overlay. It disables the guest's physical USB, PHY, role-control, mailbox, and
power-domain nodes without adding a virtual UART.

Build the host utility inside the Nix development shell:

```sh
cargo build -p switchvisorctl --release
```

On macOS, the development shell also provides the pinned `nxboot` command used
for RCM payload injection.

The control port remains available after the guest starts. `switchvisorctl`
selects the CDC function by its USB interface number. If automatic selection is
unavailable, pass `--port /dev/cu.usbmodem...` before the command or set
`SWITCHVISOR_CONTROL_PORT`.

```sh
target/release/switchvisorctl ping
target/release/switchvisorctl status
target/release/switchvisorctl reboot
target/release/switchvisorctl reboot-rcm
```

To initialize several guest RAM regions and boot one of them, place a
`bundle.json` beside the opaque input files:

```json
{
  "version": 1,
  "entry": "0xaa000000",
  "preserve_boot_args": true,
  "images": [
    {
      "path": "bootloader.bin",
      "address": "0xaa000000",
      "runtime_size": "0x100000"
    },
    {
      "path": "kernel.img",
      "address": "0xa0000000"
    },
    {
      "path": "initramfs",
      "address": "0x92000000"
    }
  ]
}
```

Then deploy the directory while Switchvisor is in preboot:

```sh
target/release/switchvisorctl deploy path/to/bundle
```

`deploy` waits up to 15 seconds for the USB device, uploads every image,
verifies each CRC32, commits the complete bundle, and boots its entry in the
mode selected at Switchvisor startup.
`runtime_size` defaults to the file size; a larger value zero-fills the tail.
`switchvisorctl hello` reports the accepted low guest RAM envelope. Images must
fit within that envelope, must not overlap each other, and cannot overwrite the
active initial EL1 stack or inherited framebuffer. Switchvisor assigns no
meaning to image names or contents. A bootloader-specific handoff block or magic
value can therefore be generated by an external project and included as another
image.

The bundle must designate an aligned entry inside the file extent of one
uploaded image. This image is the guest's initial firmware entry and normally
serves the BL33 role, but Switchvisor does not require U-Boot or a BL33-specific
file format. By default the original BL31 x0-x7 values are preserved. Set
`preserve_boot_args` to `false` for zero registers, or provide exactly eight
numeric values in `registers` for explicit x0-x7. JSON numbers and strings may
use decimal notation; strings may also use `0x` hexadecimal notation.

For a single replacement at the conventional BL33 address, the compatibility
command builds a one-image bundle and leaves it ready for an explicit boot:

```sh
target/release/switchvisorctl upload-bl33 path/to/payload.raw \
  --runtime-size 0x100000 --entry-offset 0
target/release/switchvisorctl boot
```

`runtime-size`, entry, and x0-x7 follow the same contract as packaged
payloads. With no `--x0` through `--x7` options, the original BL31 registers are
preserved. Once a transfer begins, the packaged fallback is no longer safe to
use because guest RAM may have been overwritten. `abort` discards the transfer
and permits a new one; it does not restore overwritten memory. Without
`--no-fallback`, the packaged payload starts normally if no transfer begins in
the preboot window. Transfers are rejected after guest execution begins.

The loader status and abort operations are also available directly:

```sh
target/release/switchvisorctl hello
target/release/switchvisorctl loader-status
target/release/switchvisorctl abort
```

### Automatic payload cycle

With a no-fallback Switchvisor entry installed on the microSD card, a single
command can return a running guest to RCM, inject Hekate, select the Switchvisor
entry by ID, upload a raw payload or bundle, and boot it:

```sh
scripts/run-payload.sh path/to/hekate.bin path/to/payload.raw 0x100000 \
  --entry-offset 0

scripts/run-payload.sh path/to/hekate.bin --bundle path/to/bundle
```

The Hekate entry ID defaults to `SWV-NX`. Set `SWITCHVISOR_HEKATE_ID` when the
installed entry uses another ID. `SWITCHVISOR_CONTROL_PORT` and the upload
register options work as described above. The Hekate payload path is always
explicit; the script does not depend on a local Hekate checkout or download
location. On macOS the script waits for APX enumeration and IOKit interface
readiness before invoking nxboot.

## Guest entry contract

In hypervisor mode, the packaged fallback and `upload-bl33` use a raw binary at the fixed
BL33 load address. A deployed bundle may choose another EL1 entry within any of
its uploaded images. File bytes are copied unchanged, and each runtime tail is
cleared through its declared `runtime_size`.

| Item                | Value                                                                                                                      |
| ------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| Image addresses     | Packaged/single upload: `0xAA000000`; bundle: selected per image by its manifest                                           |
| Entry address       | Packaged/single upload: load address plus `--entry-offset`; bundle: an aligned address inside one uploaded file            |
| CPU state           | AArch64 EL1h, DAIF masked, MMU and caches off                                                                              |
| Guest address space | GPA=HPA, 36-bit Stage-2; VMM RAM `0xFEC00000`–`0xFFC00000` is unmapped                                                     |
| Memory discovery    | MC page `0x70019000` is trapped; disabled GSC5 advertises the VMM reservation                                              |
| Interrupts          | Physical IRQs forwarded through the GICv2 virtual CPU interface; FIQ/SError remain at EL1                                  |
| Firmware calls      | PSCI CPU_ON, CPU_OFF, CPU-level AFFINITY_INFO and their FEATURES queries; other native SMCs forwarded; suspend unsupported |
| x0-x7               | Original BL31 inputs, or explicit register options                                                                         |
| x8-x30              | Zero                                                                                                                       |
| Initial stack       | SP_EL1=`0x8A800000`; the preceding 64 KiB are cleared                                                                      |
| Size limits         | Composite package and conventional BL33 runtime each at most 64 MiB; bundle images must fit accepted guest RAM             |

Package overhead reduces the maximum raw file size. The Hekate environment window preceding `0xAA000000` is preserved. Payloads must keep any required pointed-to data outside the composite package that is overwritten during installation.

MC emulation supports aligned 32-bit loads/stores with valid AArch64 abort syndrome information, including signed loads. The virtual GSC5 address and size registers are read-only; other accesses in the MC page pass through to hardware. Unsupported MC accesses stop the payload.

The initial BL33 runs on CPU0. A guest may start CPUs 1–3 through PSCI using MPIDR affinities 1–3. Each CPU enters EL2, installs private stacks/vectors and the shared memory maps, then enters the supplied guest address at EL1h with MMU/caches off and DAIF masked. x0 receives the context, x1-x30 are zero, and SP_EL1 is zero; the secondary entry must install its own stack. CPU_ON entry addresses must be 4-byte aligned, in Normal guest memory, and outside the VMM region. CPU_OFF leaves the physical CPU waiting in EL2 for another virtual CPU_ON. Physical timers and IPIs remain assigned to the guest and are forwarded through vGICv2.

Guest software keeps the platform GICv2 MMIO addresses. Stage-2 maps the guest GICC range to the hardware GICV interface, so guest interrupt acknowledge and EOI do not exit to EL2. A physical IRQ enters EL2 once to populate a hardware List Register; the GIC then handles guest delivery and PPI/SPI deactivation.

Keep the VMM region out of bootloader allocations, OS memory banks, and device DMA buffers. A CPU access to this region faults at EL2 and parks the faulting CPU. Stage-2 does not constrain device DMA. The fixed VMM placement requires usable RAM throughout that region on the target boot configuration.

### Guest hypercalls

An AArch64 EL1 guest can issue `hvc #0x5357` with a service ID in `x0[31:16]`
and an operation ID in `x0[15:0]`. The high 32 bits of `x0` must be zero.
Each service defines its operation arguments and results in `x0`–`x7`.
Switchvisor preserves `x8`–`x30` and resumes at the next instruction. An
unknown service or operation returns `-1` in `x0` and preserves the other
registers. Each service implements `Service` with its ID, name, and ABI version
in `INFO`, and handles its own operation IDs in `dispatch`. Register the service
type in `hypercall_table!` in `crates/switchvisor/src/vm/hypercall.rs`. The macro
generates the metadata list and routes calls by service ID. Duplicate service
IDs fail compilation. The entry point receives the operation ID and the saved
`x0`–`x7` registers. Existing test payloads use `hvc #0x5356` to report an exit
code and park the CPU.

#### Diagnostics service

The monitor keeps a 16 KiB ring of the diagnostic text it writes to the
framebuffer, starting at boot. Clearing the framebuffer leaves the history
available. Multiple readers can use independent cursors.

| Operation | `x0` on entry | Arguments        | Results                                                                                         |
| --------- | ------------- | ---------------- | ----------------------------------------------------------------------------------------------- |
| ReadLog   | `0x00010001`  | `x1` byte cursor | `x0` byte count, `x1` next cursor, `x2`–`x7` up to 48 bytes, little-endian within each register |

A reader starts with cursor zero and passes the returned cursor to its next
call. A zero count means the reader has reached the current end. A cursor
older than the retained history advances to the oldest available byte. The
reader can detect overwritten bytes when `next_cursor - byte_count` exceeds
the requested cursor. A cursor beyond the current end returns zero bytes and
the current end. Unused bytes in result registers are zero.

#### MmioTrace service

`MmioTrace` observes guest MMIO accesses in a half-open guest physical address
interval below `0x80000000`. It uses existing EL2 trap paths and temporarily
traps the identity-mapped Stage-2 Device pages that overlap the interval.
The guest GICC alias retains its hardware GICV mapping. Each event is
filtered to accesses whose bytes overlap the requested interval.

For newly trapped pages, the monitor replays supported little-endian AArch64
EL1 integer load/store instructions at their original width. An unsupported
instruction restores the original mappings, ends the capture, and retries the
instruction at its original PC. This can happen on any byte of a trapped
page. Use ranges backed by working physical MMIO. An external bus abort
during a replay follows Switchvisor's EL2 fault handling.

| Operation | `x0` on entry | Arguments | Results |
|---|---|---|---|
| Start | `0x00020001` | `x1` IPA base, `x2` length in bytes | `x0` status, `x1` first cursor on success |
| Stop | `0x00020002` | — | `x0 = 0`, retained records stay available |
| Read | `0x00020003` | `x1` cursor | `x0` event count (0 or 1), `x1` next cursor, `x2` IPA, `x3` guest PC, `x4` access value, `x5` flags |

Start returns `0` on success, `-2` for an invalid range, and `-3` while a
capture is active. A successful Start discards the previous capture and keeps
cursors monotonic across captures. Read uses independent cursors and retains up
to 256 events. A stale cursor advances to the oldest retained event. For a
returned event, `next_cursor - 1` is its cursor. A read at or beyond the current
end returns zero events, the current end, and zeroes `x2`–`x5`.

In `x5`, bits 0–7 contain the access width in bytes, bits 8–15 contain the
vCPU index, bit 16 marks a write, bit 17 marks a valid value, and bit 18 marks
an interruption that ended the capture. An interruption record has width and
value zero. A load into the zero register returns an invalid value because
the guest discards it.

The same capture is reachable from the development machine over the USB
control port, without guest support:

```sh
target/release/switchvisorctl trace start 0x700e21c8 4
target/release/switchvisorctl trace read            # or: trace read --cursor <n>
target/release/switchvisorctl trace stop
```

`trace start` is accepted only after the guest is running and replies
`OK cursor=<n>`, `ERR invalid-range`, `ERR busy`, or `ERR guest-not-running`.
On the wire, `trace read <cursor>` returns up to 16 records followed by
`OK next=<cursor>`. `switchvisorctl trace read` repeats it until a reply carries
no records. Each record uses the same line format as Scarlet's
`swvctl trace read`. The USB control port and the hypercall share one capture
and its history.

### Scarlet guest control

The [external driver and CLI](scarlet/) are an opt-in component for the
Scarlet Switch project. The driver exposes `/dev/switchvisor` through
Scarlet's existing handle control interface. It checks the active Scarlet
principal on each request and translates the four supported operations to HVC.

For local development, add the module and the desired image layers to the
Switch project's `scarlet.local.toml`. Replace the paths with your Switchvisor
checkout. The module and BSP must use the same Scarlet kernel revision.

```toml
[modules.scarlet-switchvisor]
enabled = true
path = "/path/to/switchvisor/scarlet"

[[images.initramfs.layers]]
kind = "bundle"
path = "/path/to/switchvisor/scarlet/bundle.toml"

[[images.rootfs.layers]]
kind = "bundle"
path = "/path/to/switchvisor/scarlet/bundle.toml"
```

Build the Switch project's kernel and the image used by your boot entry. Compile
[the control overlay](scarlet/switchvisor-control.dts) with
`dtc -@ -I dts -O dtb -o switchvisor-control.dtbo scarlet/switchvisor-control.dts`.
Apply it to the final guest DTB in the resident Switchvisor boot entry.
The overlay selects Scarlet principal 0. Set `switchvisor,operator` to the
operator's principal if your image uses a different account.

In the Switch project's U-Boot script, load the overlay from the boot directory
and apply it after selecting and expanding the ODIN DTB.

```sh
if load mmc ${devnum}:${distro_bootpart} 0x8c000000 ${boot_dir}/switchvisor-control.dtbo; then
    fdt addr ${fdtraddr}
    fdt resize 8192
    fdt apply 0x8c000000
fi
```

```sh
swvctl log --follow
swvctl trace start 0x70019050 4
swvctl trace read
swvctl trace stop
ssh root@SCARLET_HOST /bin/swvctl log --follow
```

Both readers accept `--cursor N` and `--follow`.

## Development

```sh
cargo test --workspace
cargo check-el2
cargo build-hv
```

## License

Switchvisor is licensed under the GNU General Public License version 2 only. See [LICENSE](LICENSE).
See [THIRD_PARTY.md](THIRD_PARTY.md) for Hekate attribution.
