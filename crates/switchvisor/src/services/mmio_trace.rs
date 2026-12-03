//! Configure MMIO observation and read the event history from EL1.

use crate::vm::mmio_trace;
use switchvisor::{
    hypercall::{Service, ServiceInfo},
    mmio_trace::StartError,
};

const START: u16 = 1;
const STOP: u16 = 2;
const READ: u16 = 3;

pub struct MmioTrace;

impl Service for MmioTrace {
    const INFO: ServiceInfo = ServiceInfo {
        id: 0x0002,
        name: "mmio_trace",
        abi_version: 1,
    };

    #[deny(unreachable_patterns)]
    fn dispatch(operation: u16, registers: &mut [u64; 8]) -> bool {
        match operation {
            START => match mmio_trace::start(registers[1], registers[2]) {
                Ok(cursor) => {
                    registers[0] = 0;
                    registers[1] = cursor;
                }
                Err(StartError::InvalidRange) => registers[0] = (-2i64) as u64,
                Err(StartError::Busy) => registers[0] = (-3i64) as u64,
            },
            STOP => {
                mmio_trace::stop();
                registers[0] = 0;
            }
            READ => {
                let (event, next) = mmio_trace::read(registers[1]);
                registers[0] = u64::from(event.is_some());
                registers[1] = next;
                registers[2..6].fill(0);
                if let Some(event) = event {
                    registers[2] = event.address;
                    registers[3] = event.pc;
                    registers[4] = event.value;
                    registers[5] = u64::from(event.size)
                        | (u64::from(event.cpu) << 8)
                        | (u64::from(event.write) << 16)
                        | (u64::from(event.value_valid) << 17)
                        | (u64::from(event.size == 0) << 18);
                }
            }
            _ => return false,
        }
        true
    }
}
