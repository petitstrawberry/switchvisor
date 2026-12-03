//! Resident VM state and dispatch, separate from device models and physical drivers.
pub mod console;
pub mod hypercall;
pub mod interrupt;
pub mod mmio;
pub mod mmio_trace;
pub mod network;
pub mod vcpu;
