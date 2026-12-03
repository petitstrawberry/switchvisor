//! Guest-facing operations for the monitor's diagnostic log.

use crate::diagnostics;
use switchvisor::hypercall::{Service, ServiceInfo};

const READ_LOG: u16 = 0x0001;

pub struct Diagnostics;

impl Service for Diagnostics {
    const INFO: ServiceInfo = ServiceInfo {
        id: 0x0001,
        name: "diagnostics",
        abi_version: 1,
    };

    #[deny(unreachable_patterns)]
    fn dispatch(operation: u16, registers: &mut [u64; 8]) -> bool {
        match operation {
            READ_LOG => read_log(registers),
            _ => return false,
        }
        true
    }
}

fn read_log(registers: &mut [u64; 8]) {
    let mut bytes = [0; 48];
    let (count, next) = diagnostics::read_log(registers[1], &mut bytes);
    for (register, chunk) in registers[2..].iter_mut().zip(bytes.as_chunks::<8>().0) {
        *register = u64::from_le_bytes(*chunk);
    }
    registers[0] = count as u64;
    registers[1] = next;
}
