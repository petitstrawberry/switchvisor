// A headerless raw BL33 used by the QEMU EL1 and EL2 handoff verification.
// The verifier supplies SV_NONCE and enters at offset 64, rather than offset 0.
.text
.global _start
_start:
    b failure
.org 64
entry:
    mov x9, #0xaa080000
    mov x10, #12
    mov x12, x9
check_zero_tail:
    ldr x11, [x12], #8
    cbnz x11, failure
    subs x10, x10, #1
    b.ne check_zero_tail
    mrs x13, CurrentEL
    str x13, [x9]
    cmp x13, #4
    b.eq check_stack
    cmp x13, #8
    b.ne failure
check_stack:
    mov x10, sp
    str x10, [x9, #8]
    mov x11, #0x8a800000
    cmp x10, x11
    b.ne failure
    stp x0, x1, [x9, #16]
    stp x2, x3, [x9, #32]
    stp x4, x5, [x9, #48]
    stp x6, x7, [x9, #64]
    cmp x13, #8
    b.eq read_el2_sctlr
    mrs x10, sctlr_el1
    b check_sctlr
read_el2_sctlr:
    mrs x10, sctlr_el2
check_sctlr:
    str x10, [x9, #80]
    tbnz x10, #0, failure
    tbnz x10, #2, failure
    tbnz x10, #12, failure
    cmp x13, #8
    b.ne check_hypercall
    mrs x10, vbar_el2
    mov x11, #0x80000000
    add x11, x11, #0x800
    cmp x10, x11
    b.ne failure
    mrs x10, hcr_el2
    mov x11, #0x80000000
    cmp x10, x11
    b.ne failure
    mov x11, #0xfec00000
    str xzr, [x11]
    ldr x12, [x11]
    cbnz x12, failure
    b success
check_hypercall:
    mov x0, #0
    mov x1, #0x234
    mov x7, #0x567
    cmp x0, #1
    hvc #0x5357
    cmn x0, #1
    b.ne failure
    cmp x1, #0x234
    b.ne failure
    cmp x7, #0x567
    b.ne failure
    mov w0, #1
    movk w0, #1, lsl #16
    mov x1, #0
    hvc #0x5357
    cmp x0, #48
    b.ne failure
    cmp x1, #48
    b.ne failure
    adr x10, log_prefix
    ldp x11, x12, [x10]
    cmp x2, x11
    b.ne failure
    cmp x3, x12
    b.ne failure

    // A cursor beyond the end returns the current end and no data.
    mov w0, #1
    movk w0, #1, lsl #16
    mov x1, #-1
    hvc #0x5357
    cbnz x0, failure
    cmp x1, #48
    b.ls failure
    orr x10, x2, x3
    orr x10, x10, x4
    orr x10, x10, x5
    orr x10, x10, x6
    orr x10, x10, x7
    cbnz x10, failure

    // An unimplemented operation in a known service preserves its arguments.
    mov w0, #2
    movk w0, #1, lsl #16
    mov x1, #0x789
    hvc #0x5357
    cmn x0, #1
    b.ne failure
    cmp x1, #0x789
    b.ne failure
success:
    mov x10, #SV_NONCE
    str x10, [x9, #88]
    cmp x13, #8
    b.eq park
    mov x0, #0
    hvc #0x5356
failure:
    mrs x13, CurrentEL
    cmp x13, #8
    b.eq park
    mov x0, #0xbad
    hvc #0x5356
    b failure
park:
    wfe
    b park
.balign 8
log_prefix:
    .ascii "SWITCHVISOR\n\nCUR"
