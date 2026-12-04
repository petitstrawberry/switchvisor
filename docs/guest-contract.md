# Guest entry contract

In hypervisor mode, the packaged fallback and `upload-bl33` use a raw binary at the fixed
BL33 load address. A [deployed bundle](usb-control.md#deploying-a-bundle) may
choose another EL1 entry within any of its uploaded images. File bytes are
copied unchanged, and each runtime tail is cleared through its declared
`runtime_size`.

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

## Memory controller emulation

MC emulation supports aligned 32-bit loads/stores with valid AArch64 abort syndrome information, including signed loads. The virtual GSC5 address and size registers are read-only; other accesses in the MC page pass through to hardware. Unsupported MC accesses stop the payload.

## Secondary CPUs

The initial BL33 runs on CPU0. A guest may start CPUs 1–3 through PSCI using MPIDR affinities 1–3. Each CPU enters EL2, installs private stacks/vectors and the shared memory maps, then enters the supplied guest address at EL1h with MMU/caches off and DAIF masked. x0 receives the context, x1-x30 are zero, and SP_EL1 is zero; the secondary entry must install its own stack. CPU_ON entry addresses must be 4-byte aligned, in Normal guest memory, and outside the VMM region. CPU_OFF leaves the physical CPU waiting in EL2 for another virtual CPU_ON. Physical timers and IPIs remain assigned to the guest and are forwarded through vGICv2.

## Interrupt controller

Guest software keeps the platform GICv2 MMIO addresses. Stage-2 maps the guest GICC range to the hardware GICV interface, so guest interrupt acknowledge and EOI do not exit to EL2. A physical IRQ enters EL2 once to populate a hardware List Register; the GIC then handles guest delivery and PPI/SPI deactivation.

## VMM region

Keep the VMM region out of bootloader allocations, OS memory banks, and device DMA buffers. A CPU access to this region faults at EL2 and parks the faulting CPU. Stage-2 does not constrain device DMA. The fixed VMM placement requires usable RAM throughout that region on the target boot configuration.
