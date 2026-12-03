//! Monitor output and its in-memory history.

use crate::{
    arch::aarch64::sync::Mutex,
    platform::tegra210::framebuffer::{self, Screen},
};
use core::fmt::{self, Write};
use switchvisor::{diagnostic_log::Log, framebuffer::FramebufferError};

static LOG: Mutex<Log> = Mutex::new(Log::new());

pub struct Console(Screen);

impl Console {
    pub fn new() -> Result<Self, FramebufferError> {
        framebuffer::console().map(Self)
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

impl Write for Console {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        // EL2 startup and exception entry mask DAIF. Keep rendering outside the lock.
        unsafe { LOG.with(|log| log.append(text.as_bytes())) };
        self.0.write_str(text)
    }
}

pub fn read_log(cursor: u64, output: &mut [u8]) -> (usize, u64) {
    // HVC entry masks DAIF before the service can read the log.
    unsafe { LOG.with(|log| log.read(cursor, output)) }
}
