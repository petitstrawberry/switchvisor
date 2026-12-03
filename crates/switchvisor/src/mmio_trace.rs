//! Address filtering and cursor-based history for observed MMIO accesses.

use crate::{memory::AddressRange, stage2::RAM_BASE};

pub const CAPACITY: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub address: u64,
    pub pc: u64,
    pub value: u64,
    pub cpu: u8,
    pub size: u8,
    pub write: bool,
    pub value_valid: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartError {
    InvalidRange,
    Busy,
}

pub struct Trace {
    range: Option<AddressRange>,
    events: [Option<Event>; CAPACITY],
    oldest: u64,
    next: u64,
}

impl Default for Trace {
    fn default() -> Self {
        Self::new()
    }
}

impl Trace {
    pub const fn new() -> Self {
        Self {
            range: None,
            events: [None; CAPACITY],
            oldest: 0,
            next: 0,
        }
    }

    pub fn start(&mut self, address: u64, length: u64) -> Result<u64, StartError> {
        let range = AddressRange::new(address, length).map_err(|_| StartError::InvalidRange)?;
        if range.end() > RAM_BASE {
            return Err(StartError::InvalidRange);
        }
        if self.range.is_some() {
            return Err(StartError::Busy);
        }
        self.oldest = self.next;
        self.range = Some(range);
        Ok(self.next)
    }

    pub fn stop(&mut self) {
        self.range = None;
    }

    pub fn range(&self) -> Option<AddressRange> {
        self.range
    }

    pub fn record(&mut self, event: Event) {
        let Ok(access) = AddressRange::new(event.address, u64::from(event.size)) else {
            return;
        };
        if self.range.is_some_and(|range| range.overlaps(access)) {
            self.push(event);
        }
    }

    /// Report a fault that ended the capture. The access itself will be retried
    /// by the guest with the original mapping, including any writeback.
    pub fn record_interruption(&mut self, address: u64, pc: u64, cpu: u8) {
        self.push(Event {
            address,
            pc,
            value: 0,
            cpu,
            size: 0,
            write: false,
            value_valid: false,
        });
    }

    fn push(&mut self, event: Event) {
        self.events[(self.next % CAPACITY as u64) as usize] = Some(event);
        self.next += 1;
        self.oldest = self.oldest.max(self.next.saturating_sub(CAPACITY as u64));
    }

    pub fn read(&self, cursor: u64) -> (Option<Event>, u64) {
        let cursor = cursor.clamp(self.oldest, self.next);
        if cursor == self.next {
            return (None, cursor);
        }
        (self.events[(cursor % CAPACITY as u64) as usize], cursor + 1)
    }
}

impl Event {
    /// One record in the same text format as Scarlet's `swvctl trace read`.
    pub fn write_line(&self, output: &mut impl core::fmt::Write, cursor: u64) -> core::fmt::Result {
        write!(
            output,
            "{cursor} cpu={} ipa={:#010x} pc={:#018x}",
            self.cpu, self.address, self.pc
        )?;
        if self.size == 0 {
            return writeln!(output, " capture-stopped");
        }
        let direction = if self.write { "write" } else { "read" };
        write!(output, " {direction} bytes={}", self.size)?;
        if self.value_valid {
            writeln!(output, " value={:#x}", self.value)
        } else {
            writeln!(output, " value=unavailable")
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use std::string::String;

    #[test]
    fn formats_records_like_swvctl() {
        let mut line = String::new();
        event(0x700e_21c8, 0x1234).write_line(&mut line, 7).unwrap();
        assert_eq!(
            line,
            "7 cpu=0 ipa=0x700e21c8 pc=0x0000000080000000 write bytes=4 value=0x1234\n"
        );
        line.clear();
        let mut read = event(0x700e_21c8, 0);
        read.write = false;
        read.value_valid = false;
        read.write_line(&mut line, 8).unwrap();
        assert!(line.ends_with(" read bytes=4 value=unavailable\n"));
        line.clear();
        let mut trace = Trace::new();
        trace.start(0x700e_21c8, 4).unwrap();
        trace.record_interruption(0x700e_21c8, 0x8000_0000, 2);
        trace.read(0).0.unwrap().write_line(&mut line, 0).unwrap();
        assert!(line.ends_with(" capture-stopped\n"));
    }

    fn event(address: u64, value: u64) -> Event {
        Event {
            address,
            pc: 0x8000_0000,
            value,
            cpu: 0,
            size: 4,
            write: true,
            value_valid: true,
        }
    }

    #[test]
    fn filters_by_overlapping_ipa_and_preserves_events_on_stop() {
        let mut trace = Trace::new();
        assert_eq!(trace.start(u64::MAX, 2), Err(StartError::InvalidRange));
        assert_eq!(trace.start(RAM_BASE, 1), Err(StartError::InvalidRange));
        assert_eq!(trace.start(0x7001_9002, 2), Ok(0));
        assert_eq!(trace.start(0x7001_9100, 4), Err(StartError::Busy));
        trace.record(event(0x7001_9004, 1));
        trace.record(event(0x7001_9000, 2));
        trace.stop();
        trace.record(event(0x7001_9000, 3));
        assert_eq!(trace.read(0), (Some(event(0x7001_9000, 2)), 1));
        assert_eq!(trace.read(1), (None, 1));
        assert_eq!(trace.start(0x7001_9000, 4), Ok(1));
        assert_eq!(trace.read(0), (None, 1));
    }

    #[test]
    fn clamps_stale_and_future_cursors() {
        let mut trace = Trace::new();
        trace.start(0x7001_9000, 4).unwrap();
        for index in 0..CAPACITY as u64 + 3 {
            trace.record(event(0x7001_9000, index));
        }
        assert_eq!(trace.read(0), (Some(event(0x7001_9000, 3)), 4));
        assert_eq!(trace.read(0), trace.read(3));
        assert_eq!(trace.read(u64::MAX), (None, CAPACITY as u64 + 3));
    }
}
