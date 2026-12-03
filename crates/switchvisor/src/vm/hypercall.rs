//! Switchvisor's private AArch64 HVC interface.

use crate::services::{diagnostics::Diagnostics, mmio_trace::MmioTrace};
use switchvisor::{
    hypercall::{Service, ServiceInfo},
    payload::EXIT_HVC,
};

const HVC64: u64 = 0x16;
const EL1T: u64 = 4;
const EL1H: u64 = 5;
const CALL_HVC: u16 = 0x5357;
const NOT_SUPPORTED: u64 = u64::MAX;

macro_rules! hypercall_table {
    ($($service:ty),+ $(,)?) => {
        const SERVICES: &[ServiceInfo] = &[$(<$service as Service>::INFO,)+];

        const _: () = {
            let mut index = 1;
            while index < SERVICES.len() {
                let mut previous = 0;
                while previous < index {
                    assert!(SERVICES[index].id != SERVICES[previous].id, "duplicate hypercall service ID");
                    previous += 1;
                }
                index += 1;
            }
        };

        fn dispatch_registered(id: u16, operation: u16, registers: &mut [u64; 8]) -> bool {
            match id {
                $(id if id == <$service as Service>::INFO.id => {
                    <$service as Service>::dispatch(operation, registers)
                },)+
                _ => false,
            }
        }
    };
}

hypercall_table! {
    Diagnostics,
    MmioTrace,
}

fn dispatch_service(registers: &mut [u64; 8]) -> bool {
    let Ok(function) = u32::try_from(registers[0]) else {
        return false;
    };
    dispatch_registered((function >> 16) as u16, function as u16, registers)
}

pub enum Action {
    Resume,
    Exit(u64),
}

pub fn dispatch(esr: u64, spsr: u64, registers: &mut [u64; 31]) -> Option<Action> {
    let mode = spsr & 0x1f;
    if esr >> 26 != HVC64 || !matches!(mode, EL1T | EL1H) {
        return None;
    }

    match esr as u16 {
        EXIT_HVC if mode == EL1H => Some(Action::Exit(registers[0])),
        CALL_HVC => {
            if !dispatch_service(registers.first_chunk_mut::<8>().unwrap()) {
                registers[0] = NOT_SUPPORTED;
            }
            Some(Action::Resume)
        }
        _ => None,
    }
}
