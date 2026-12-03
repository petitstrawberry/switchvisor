use core::sync::atomic::{AtomicU64, Ordering};
use core::{arch::asm, cell::UnsafeCell};
use switchvisor::drivers::interrupt::gicv2::Layout as GicLayout;
use switchvisor::{
    BLOCK_SIZE, PAGE_SIZE,
    memory::AddressRange,
    stage2::{self, ADDRESS_MASK, ENTRIES, GIB, RAM_BASE, Table},
};

// CPU0 owns construction; the tables are immutable after the EL1 handoff.
struct SharedTable(UnsafeCell<Table>);
unsafe impl Sync for SharedTable {}
static ROOT: SharedTable = SharedTable(UnsafeCell::new(Table::zeroed()));
static SPLIT: SharedTable = SharedTable(UnsafeCell::new(Table::zeroed()));
static MMIO: SharedTable = SharedTable(UnsafeCell::new(Table::zeroed()));
static PAGES: SharedTable = SharedTable(UnsafeCell::new(Table::zeroed()));
static CAR: SharedTable = SharedTable(UnsafeCell::new(Table::zeroed()));
static GIC_L2: SharedTable = SharedTable(UnsafeCell::new(Table::zeroed()));
static GIC_PAGES: SharedTable = SharedTable(UnsafeCell::new(Table::zeroed()));

const DEVICE_GIBS: usize = (RAM_BASE / GIB) as usize;
const DEVICE_BLOCKS: usize = (RAM_BASE / BLOCK_SIZE) as usize;
#[unsafe(link_section = ".stage2_device")]
static DEVICE_L2: [SharedTable; DEVICE_GIBS] =
    [const { SharedTable(UnsafeCell::new(Table::zeroed())) }; DEVICE_GIBS];
#[unsafe(link_section = ".stage2_device")]
static DEVICE_PAGES: [SharedTable; DEVICE_BLOCKS] =
    [const { SharedTable(UnsafeCell::new(Table::zeroed())) }; DEVICE_BLOCKS];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DevicePage {
    Direct,
    Watched,
    Other,
}

// The original map was built entirely from our own static tables. Convert
// Device blocks to leaves while preserving existing traps and GICC aliases.
unsafe fn split_device_space(root: &mut Table) {
    for (gib, table) in DEVICE_L2.iter().enumerate() {
        let root_entry = root.0[gib];
        let blocks = unsafe { &mut *table.0.get() };
        for (block, entry) in blocks.0.iter_mut().enumerate() {
            let block_index = gib * ENTRIES + block;
            let base = block_index as u64 * BLOCK_SIZE;
            let pages = unsafe { &mut *DEVICE_PAGES[block_index].0.get() };
            let old = if root_entry & 3 == 3 {
                let original = unsafe { &*((root_entry & ADDRESS_MASK) as *const Table) };
                original.0[block]
            } else {
                root_entry & !ADDRESS_MASK
            };
            match old & 3 {
                1 => {
                    for (page, desc) in pages.0.iter_mut().enumerate() {
                        *desc = stage2::identity_device_page(base + page as u64 * PAGE_SIZE);
                    }
                }
                3 => {
                    let original = unsafe { &*((old & ADDRESS_MASK) as *const Table) };
                    pages.0.copy_from_slice(&original.0);
                }
                _ => pages.0.fill(0),
            }
            *entry = pages as *mut Table as u64 | 3;
        }
        root.0[gib] = table.0.get() as u64 | 3;
    }
}

fn device_entry(address: u64) -> Option<&'static AtomicU64> {
    let table = DEVICE_PAGES.get((address / BLOCK_SIZE) as usize)?;
    let index = ((address % BLOCK_SIZE) / PAGE_SIZE) as usize;
    // The tables are initialized before launch, then only accessed by aligned
    // atomic descriptor loads/stores and the hardware translation walker.
    let entries = table.0.get().cast::<u64>();
    Some(unsafe { AtomicU64::from_ptr(entries.add(index)) })
}

pub fn device_page(address: u64) -> DevicePage {
    let Some(entry) = device_entry(address) else {
        return DevicePage::Other;
    };
    let descriptor = stage2::identity_device_page(address & !(PAGE_SIZE - 1));
    match entry.load(Ordering::Acquire) {
        value if value == descriptor => DevicePage::Direct,
        value if value == descriptor & !3 => DevicePage::Watched,
        _ => DevicePage::Other,
    }
}

/// The trace lock serializes all callers. Only identity Device leaves change.
pub fn watch_device_pages(range: AddressRange, watch: bool) {
    let mut changed = false;
    for page in (range.start() & !(PAGE_SIZE - 1)..range.end()).step_by(PAGE_SIZE as usize) {
        let Some(entry) = device_entry(page) else {
            break;
        };
        let direct = stage2::identity_device_page(page);
        // Keep the identity descriptor's software-ignored bits while invalid
        // so it can be distinguished from the monitor's original fault pages.
        let trapped = direct & !3;
        let (old, new) = if watch {
            (direct, trapped)
        } else {
            (trapped, direct)
        };
        if entry.load(Ordering::Relaxed) == old {
            entry.store(new, Ordering::Release);
            changed = true;
        }
    }
    if changed {
        // Complete descriptor stores and broadcast to every core using our VMID
        // before returning from the configuring HVC.
        unsafe {
            asm!(
                "dsb ishst",
                "tlbi vmalls12e1is",
                "dsb ish",
                "isb",
                options(nostack)
            )
        };
    }
}

pub fn prepare(physical_usb: bool, gic: GicLayout) -> Result<(), stage2::MapError> {
    let root = ROOT.0.get();
    let split = SPLIT.0.get();
    let mmio = MMIO.0.get();
    let pages = PAGES.0.get();
    // EL2 is still identity-addressed with its MMU/D-cache off.
    unsafe {
        stage2::build(
            &mut *root,
            &mut *split,
            &mut *mmio,
            &mut *pages,
            [root as u64, split as u64, mmio as u64, pages as u64],
        )?;
        stage2::protect_gic(
            &mut *root,
            &mut *mmio,
            &mut *GIC_L2.0.get(),
            &mut *GIC_PAGES.0.get(),
            [GIC_L2.0.get() as u64, GIC_PAGES.0.get() as u64],
            &[root as u64, split as u64, mmio as u64, pages as u64],
            gic,
        )?;
        if physical_usb {
            stage2::protect_usb(
                &mut *mmio,
                &mut *pages,
                &mut *CAR.0.get(),
                CAR.0.get() as u64,
                &[
                    root as u64,
                    split as u64,
                    mmio as u64,
                    pages as u64,
                    GIC_L2.0.get() as u64,
                    GIC_PAGES.0.get() as u64,
                ],
            )?;
        }
        split_device_space(&mut *root);
    };
    Ok(())
}

/// CPU0 completed and published these immutable tables before any guest CPU_ON.
pub unsafe fn enable() {
    let vttbr = (stage2::VMID << 48) | ROOT.0.get() as u64;
    unsafe {
        asm!(
            "dsb sy",
            "msr vtcr_el2, {vtcr}",
            "msr vttbr_el2, {vttbr}",
            "isb",
            "tlbi vmalls12e1is",
            "dsb sy",
            "isb",
            vtcr = in(reg) stage2::VTCR,
            vttbr = in(reg) vttbr,
            options(nostack),
        );
    }
}
