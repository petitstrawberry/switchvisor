# USB console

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

## Applying the overlay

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

## Connecting from the host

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

## UART behavior

Baud and line-coding settings are USB metadata. Guest transmit uses THR and polls LSR.THRE/TEMT; both stay ready even when the host is absent. Host input enters the receive FIFO, updates LSR.DR, and raises the UART receive interrupt when enabled through IER. The UART buffers up to 64 KiB of guest output and 4 KiB of host input. Later output bytes are dropped if the TX queue fills; completed USB input is backpressured until the guest makes RX space. Opening the host port asserts DTR and drains queued output.

XUDC events use physical SPI 44 (architectural INTID 76), which EL2 services before delivering the same hardware-backed interrupt as the virtual UART RX line. Guest WFI remains native and USB traffic wakes EL2 through the physical interrupt. The boot probe and trapped guest exits retain bounded polling as a fallback. Guest USB controller accesses return an absent bus, while shared clock/reset/PMC writes preserve USB-owned resources and the XUDC SMMU client stays in bypass.
