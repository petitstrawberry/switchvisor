# Scarlet guest control

This external driver and CLI are an opt-in component for the Scarlet Switch
project. The driver exposes `/dev/switchvisor` through Scarlet's existing
handle control interface. It checks the active Scarlet principal on each
request and translates the four supported operations to
[Switchvisor hypercalls](../docs/hypercalls.md).

## Setup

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

Build the Switch project's kernel and the image used by your boot entry. From
the Switchvisor checkout, compile [the control overlay](switchvisor-control.dts)
with `dtc -@ -I dts -O dtb -o switchvisor-control.dtbo scarlet/switchvisor-control.dts`.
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

## Usage

```sh
swvctl log --follow
swvctl trace start 0x70019050 4
swvctl trace read
swvctl trace stop
ssh root@SCARLET_HOST /bin/swvctl log --follow
```

Both readers accept `--cursor N` and `--follow`.
