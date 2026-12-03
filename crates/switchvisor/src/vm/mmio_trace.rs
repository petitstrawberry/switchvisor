//! EL2 trace state shared by the MMIO fault path and the MmioTrace service.

use crate::arch::aarch64::{
    stage2::{self, DevicePage},
    sync::Mutex,
};
use core::{
    arch::asm,
    sync::atomic::{AtomicBool, Ordering},
};
use switchvisor::{
    mmio::{Access, page_fault_ipa, scalar_mmio_instruction},
    mmio_trace::{Event, StartError, Trace},
    stage2::RAM_BASE,
};

struct State {
    trace: Trace,
    generation: u64,
}

static STATE: Mutex<State> = Mutex::new(State {
    trace: Trace::new(),
    generation: 0,
});
static ACTIVE: AtomicBool = AtomicBool::new(false);

#[derive(PartialEq, Eq)]
pub enum Outcome {
    Unhandled,
    Emulated,
    Retry,
}

pub fn start(address: u64, length: u64) -> Result<u64, StartError> {
    unsafe {
        STATE.with(|state| {
            let cursor = state.trace.start(address, length)?;
            state.generation = state.generation.wrapping_add(1);
            stage2::watch_device_pages(state.trace.range().unwrap(), true);
            ACTIVE.store(true, Ordering::Release);
            Ok(cursor)
        })
    }
}

pub fn stop() {
    unsafe { STATE.with(stop_locked) };
}

fn stop_locked(state: &mut State) {
    if let Some(range) = state.trace.range() {
        stage2::watch_device_pages(range, false);
        state.trace.stop();
        ACTIVE.store(false, Ordering::Release);
    }
}

pub fn read(cursor: u64) -> (Option<Event>, u64) {
    unsafe { STATE.with(|state| state.trace.read(cursor)) }
}

pub(super) fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

pub(super) fn record(address: u64, pc: u64, access: Access, registers: &[u64; 31]) {
    let event = event(address, pc, access, registers);
    unsafe { STATE.with(|state| state.trace.record(event)) };
}

fn event(address: u64, pc: u64, access: Access, registers: &[u64; 31]) -> Event {
    Event {
        address,
        pc,
        value: access.store_data(registers),
        cpu: super::vcpu::index() as u8,
        size: access.size,
        write: access.write,
        value_valid: access.write || access.register != 31,
    }
}

pub fn emulate_passthrough(
    esr: u64,
    far: u64,
    hpfar: u64,
    pc: u64,
    spsr: u64,
    registers: &mut [u64; 31],
    instruction: impl FnOnce() -> Option<u32>,
) -> Outcome {
    let Some(address) = page_fault_ipa(esr, far, hpfar).filter(|&ipa| ipa < RAM_BASE) else {
        return Outcome::Unhandled;
    };
    // A second vCPU may have trapped while Stop was restoring the leaf.
    // Inspect the descriptor under the same lock that publishes the change.
    let (page, generation) =
        unsafe { STATE.with(|state| (stage2::device_page(address), state.generation)) };
    match page {
        DevicePage::Other => return Outcome::Unhandled,
        DevicePage::Direct => return Outcome::Retry,
        DevicePage::Watched => (),
    }

    let mode = spsr & 0x1f;
    let decoded = if matches!(mode, 4 | 5) && little_endian_el1() {
        instruction().and_then(|instruction| {
            if scalar_mmio_instruction(instruction) {
                Access::decode_region(esr, far, hpfar, 0, RAM_BASE).map(|access| (access, None))
            } else {
                Access::decode_store_post_index_region(
                    esr,
                    far,
                    hpfar,
                    instruction,
                    0,
                    RAM_BASE,
                    registers,
                )
                .map(|(access, update)| (access, Some(update)))
            }
        })
    } else {
        None
    };
    let Some((access, writeback)) = decoded else {
        unsafe {
            STATE.with(|state| {
                if state.generation == generation && state.trace.range().is_some() {
                    state
                        .trace
                        .record_interruption(address, pc, super::vcpu::index() as u8);
                    stop_locked(state);
                }
            });
        }
        return Outcome::Retry;
    };

    // Do the single guest access with its original width. No trace lock is held
    // across MMIO because a bus error can itself raise an EL2 exception.
    unsafe { passthrough(address, access, registers) };
    if let Some(writeback) = writeback {
        registers[writeback.register] = writeback.value;
    }
    let event = event(address, pc, access, registers);
    unsafe {
        STATE.with(|state| {
            if state.generation == generation {
                state.trace.record(event);
            }
        });
    }
    Outcome::Emulated
}

fn little_endian_el1() -> bool {
    let sctlr: u64;
    unsafe { asm!("mrs {sctlr}, sctlr_el1", sctlr = out(reg) sctlr, options(nomem, nostack)) };
    sctlr & (1 << 25) == 0
}

unsafe fn passthrough(address: u64, access: Access, registers: &mut [u64; 31]) {
    unsafe {
        asm!("dmb sy", options(nostack));
        if access.write {
            let value = access.store_data(registers);
            match access.size {
                1 => (address as *mut u8).write_volatile(value as u8),
                2 => (address as *mut u16).write_volatile(value as u16),
                4 => (address as *mut u32).write_volatile(value as u32),
                8 => (address as *mut u64).write_volatile(value),
                _ => unreachable!(),
            }
        } else {
            let value = match access.size {
                1 => u64::from((address as *const u8).read_volatile()),
                2 => u64::from((address as *const u16).read_volatile()),
                4 => u64::from((address as *const u32).read_volatile()),
                8 => (address as *const u64).read_volatile(),
                _ => unreachable!(),
            };
            access.load_data(value, registers);
        }
        asm!("dmb sy", options(nostack));
    }
}
