//! Shared definitions for Switchvisor's guest-facing services.

pub struct ServiceInfo {
    pub id: u16,
    pub name: &'static str,
    pub abi_version: u16,
}

pub trait Service {
    const INFO: ServiceInfo;

    /// Report an unsupported operation by returning false with the registers untouched.
    fn dispatch(operation: u16, registers: &mut [u64; 8]) -> bool;
}
