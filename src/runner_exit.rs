//! Suppresses duplicate pause-menu "Exit Game" patches injected by host runtimes
//! so players only see `NativeQuit`'s Save & Quit entry while this plugin is loaded.
//!
//! Safety contract:
//! - Only activates on verified build `1.0.2.1` images large enough to cover both sites.
//! - Probes page readability via `VirtualQuery` before reading any title bytes.
//! - Requires an exact 15-byte match at the pause-menu visibility setter AND an exact
//!   8-byte match on the patched `mov dl, 1; nop; call <setter>` site before writing.
//! - On any mismatch (stock build, future host update, or opt-out), does nothing.
//! - Restores the host's 3 patched bytes cleanly on non-quitting plugin unload.

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::System::Memory::{
    VirtualProtect, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE_READ,
    PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY,
    PAGE_READWRITE, PAGE_WRITECOPY,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use crate::log;

#[link(name = "kernel32")]
extern "system" {
    fn FlushInstructionCache(process: *mut c_void, base_address: *const c_void, size: usize)
        -> i32;
}

const TARGET_BUILD: &str = "1.0.2.1";

/// Pause-menu platform-check call site (`mov edx, r14d; call <setter>`).
const EXIT_GAME_RVA: usize = 0x0235_6CC2;
/// Pause-menu visibility setter target verified alongside `EXIT_GAME_RVA`.
const SETTER_RVA: usize = 0x023A_D380;

/// Host-patched 8 bytes (`mov dl, 1; nop; call +0x566B6`).
const PATCHED_SITE: [u8; 8] = [0xB2, 0x01, 0x90, 0xE8, 0xB6, 0x66, 0x05, 0x00];
/// Original 8 bytes (`mov edx, r14d; call +0x566B6`).
const STOCK_SITE: [u8; 8] = [0x44, 0x89, 0xF2, 0xE8, 0xB6, 0x66, 0x05, 0x00];
/// Original 15 bytes at `SETTER_RVA` (`add rcx, 12; mov r8d, "pause_menu"; jmp ...`).
const SETTER_CODE: [u8; 15] = [
    0x48, 0x83, 0xC1, 0x0C, 0x41, 0xB8, 0xD2, 0x6A, 0xC4, 0x01, 0xE9, 0xB1, 0xFE, 0xFF, 0xFF,
];

/// Non-zero virtual address of `base + EXIT_GAME_RVA` while our restoration is active.
static SUPPRESSED_ADDR: AtomicUsize = AtomicUsize::new(0);

fn build_and_size_ok(build: &str, image_size: usize) -> bool {
    let min_size = SETTER_RVA.saturating_add(SETTER_CODE.len());
    build == TARGET_BUILD && image_size >= min_size
}

fn should_suppress(site_bytes: [u8; 8], setter_bytes: &[u8; 15]) -> bool {
    site_bytes == PATCHED_SITE && *setter_bytes == SETTER_CODE
}

fn should_restore_on_unload(site_bytes: [u8; 8]) -> bool {
    site_bytes == STOCK_SITE
}

fn is_readable_page(addr: usize, len: usize) -> bool {
    if addr == 0 || len == 0 {
        return false;
    }
    let Some(end) = addr.checked_add(len) else {
        return false;
    };
    let mut mbi = MEMORY_BASIC_INFORMATION {
        BaseAddress: std::ptr::null_mut(),
        AllocationBase: std::ptr::null_mut(),
        AllocationProtect: 0,
        PartitionId: 0,
        RegionSize: 0,
        State: 0,
        Protect: 0,
        Type: 0,
    };
    // SAFETY: `VirtualQuery` reads VM metadata for `addr` into the initialized stack struct `mbi`.
    let got = unsafe {
        VirtualQuery(
            addr as *const c_void,
            &raw mut mbi,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    if got < size_of::<MEMORY_BASIC_INFORMATION>() || mbi.State != MEM_COMMIT {
        return false;
    }
    let region_end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
    if end > region_end {
        return false;
    }
    if (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0 {
        return false;
    }
    let base_prot = mbi.Protect & 0xFF;
    matches!(
        base_prot,
        PAGE_READONLY
            | PAGE_READWRITE
            | PAGE_WRITECOPY
            | PAGE_EXECUTE_READ
            | PAGE_EXECUTE_READWRITE
            | PAGE_EXECUTE_WRITECOPY
    )
}

fn write_code_3(addr: usize, bytes: [u8; 3]) -> bool {
    if !is_readable_page(addr, bytes.len()) {
        return false;
    }
    let mut old_protect: u32 = 0;
    // SAFETY: `addr` was verified committed and readable above; temporarily granting RWX for 3 bytes
    // and restoring `old_protect` immediately afterward matches standard Windows inline patching.
    let ok = unsafe {
        VirtualProtect(
            addr as *mut c_void,
            bytes.len(),
            PAGE_EXECUTE_READWRITE,
            &raw mut old_protect,
        )
    };
    if ok == 0 {
        return false;
    }
    // SAFETY: `VirtualProtect` succeeded with `PAGE_EXECUTE_READWRITE` over `bytes.len()` bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), addr as *mut u8, bytes.len());
        let _ = FlushInstructionCache(GetCurrentProcess(), addr as *const c_void, bytes.len());
        let mut ignored: u32 = 0;
        let _ = VirtualProtect(
            addr as *mut c_void,
            bytes.len(),
            old_protect,
            &raw mut ignored,
        );
    }
    true
}

/// Inspects the mapped title image and suppresses a host-injected duplicate pause-menu
/// "Exit Game" row if the exact expected patch signature is present.
pub(crate) fn suppress_if_patched(base_address: u64, image_size: u64, build: &str) -> bool {
    if SUPPRESSED_ADDR.load(Ordering::Acquire) != 0 {
        return false;
    }
    let Ok(base) = usize::try_from(base_address) else {
        return false;
    };
    let Ok(size) = usize::try_from(image_size) else {
        return false;
    };
    if base == 0 || !build_and_size_ok(build, size) {
        return false;
    }
    let Some(site_addr) = base.checked_add(EXIT_GAME_RVA) else {
        return false;
    };
    let Some(setter_addr) = base.checked_add(SETTER_RVA) else {
        return false;
    };
    if !is_readable_page(site_addr, PATCHED_SITE.len())
        || !is_readable_page(setter_addr, SETTER_CODE.len())
    {
        return false;
    }

    // SAFETY: both `site_addr` (8 bytes) and `setter_addr` (15 bytes) were verified committed
    // and readable via `VirtualQuery` above.
    let (site_bytes, setter_bytes) = unsafe {
        (
            std::ptr::read_unaligned(site_addr as *const [u8; 8]),
            std::ptr::read_unaligned(setter_addr as *const [u8; 15]),
        )
    };
    if !should_suppress(site_bytes, &setter_bytes) {
        return false;
    }
    if write_code_3(site_addr, [STOCK_SITE[0], STOCK_SITE[1], STOCK_SITE[2]]) {
        SUPPRESSED_ADDR.store(site_addr, Ordering::Release);
        log::line("NativeQuit: suppressed duplicate host Exit Game pause-menu row");
        return true;
    }
    false
}

/// Restores the host's original 3 patched bytes during a non-quitting plugin unload
/// (such as hot-reload or plugin disable).
pub(crate) fn restore_on_unload() {
    let addr = SUPPRESSED_ADDR.swap(0, Ordering::AcqRel);
    if addr == 0 || !is_readable_page(addr, STOCK_SITE.len()) {
        return;
    }
    // SAFETY: `addr` was previously recorded from a valid mapped title page and re-verified
    // committed and readable via `VirtualQuery`.
    let current = unsafe { std::ptr::read_unaligned(addr as *const [u8; 8]) };
    if should_restore_on_unload(current) {
        let _ = write_code_3(addr, [PATCHED_SITE[0], PATCHED_SITE[1], PATCHED_SITE[2]]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_displacement_targets_setter_rva() {
        let disp = i32::from_le_bytes([STOCK_SITE[4], STOCK_SITE[5], STOCK_SITE[6], STOCK_SITE[7]]);
        let target = EXIT_GAME_RVA
            .saturating_add(STOCK_SITE.len())
            .wrapping_add_signed(disp as isize);
        assert_eq!(target, SETTER_RVA);
        assert_eq!(PATCHED_SITE[3..], STOCK_SITE[3..]);
    }

    #[test]
    fn build_and_size_checks_gate_patching() {
        assert!(build_and_size_ok("1.0.2.1", 0x0B07_3000));
        assert!(!build_and_size_ok("1.0.2.2", 0x0B07_3000));
        assert!(!build_and_size_ok("", 0x0B07_3000));
        assert!(!build_and_size_ok("1.0.2.1", SETTER_RVA));
    }

    #[test]
    fn exact_signature_match_required() {
        assert!(should_suppress(PATCHED_SITE, &SETTER_CODE));
        assert!(!should_suppress(STOCK_SITE, &SETTER_CODE));

        let mut mutated_site = PATCHED_SITE;
        mutated_site[2] ^= 0x01;
        assert!(!should_suppress(mutated_site, &SETTER_CODE));

        let mut mutated_setter = SETTER_CODE;
        mutated_setter[0] ^= 0x01;
        assert!(!should_suppress(PATCHED_SITE, &mutated_setter));

        assert!(should_restore_on_unload(STOCK_SITE));
        assert!(!should_restore_on_unload(PATCHED_SITE));
    }
}
