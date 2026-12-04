# Guest hypercalls

An AArch64 EL1 guest can issue `hvc #0x5357` with a service ID in `x0[31:16]`
and an operation ID in `x0[15:0]`. The high 32 bits of `x0` must be zero.
Each service defines its operation arguments and results in `x0`–`x7`.
Switchvisor preserves `x8`–`x30` and resumes at the next instruction. An
unknown service or operation returns `-1` in `x0` and preserves the other
registers. Existing test payloads use `hvc #0x5356` to report an exit code and
park the CPU.

## Diagnostics service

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

## MmioTrace service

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

### Tracing over USB

The same capture is reachable from the development machine over the
[USB control port](usb-control.md), without guest support:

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

## Adding a service

Each service implements `Service` with its ID, name, and ABI version in `INFO`,
and handles its own operation IDs in `dispatch`. Register the service type in
`hypercall_table!` in
[`crates/switchvisor/src/vm/hypercall.rs`](../crates/switchvisor/src/vm/hypercall.rs).
The macro generates the metadata list and routes calls by service ID. Duplicate
service IDs fail compilation. The entry point receives the operation ID and the
saved `x0`–`x7` registers.
