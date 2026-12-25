//! `PlayStation` pads (`DualShock 4`, `DualSense`, `DualSense Edge`) read straight from HID, over USB or
//! Bluetooth.
//!
//! `XInput` never lists these pads, and a host may keep them out of SDL3 (reading them from HID
//! itself and having SDL ignore them). `winmm` lists them but cannot follow them over Bluetooth once
//! the host has switched the pad to its full input report (0x31 on the `DualSense`, 0x11 on the
//! `DualShock 4`, needed for rumble, light bar and adaptive triggers): the HID descriptor only maps
//! the short report, so `winmm` keeps returning the stick centred and no button down.
//!
//! HID gives every open handle its own copy of each input report, and the pad is opened shared,
//! so reading it here takes nothing from the game or the host. One thread reads, and only while
//! the confirmation panel asks for the pad ([`buttons`] is polled every frame it is open): after
//! [`IDLE`] without a call it closes the pads and sleeps. The report layouts are those of Linux's
//! `hid-playstation` and `hid-sony` drivers.

use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const PAD_UP: u16 = 0x0001;
const PAD_DOWN: u16 = 0x0002;
const PAD_LEFT: u16 = 0x0004;
const PAD_RIGHT: u16 = 0x0008;
const PAD_A: u16 = 0x1000;
const PAD_B: u16 = 0x2000;

/// The pad is read while the panel asked for it this recently.
const IDLE: Duration = Duration::from_secs(1);

static LATEST: AtomicU16 = AtomicU16::new(0);
static CONNECTED: AtomicBool = AtomicBool::new(false);
static REMEMBERED_CONNECTED: AtomicBool = AtomicBool::new(false);
static WANTED: Mutex<Option<Instant>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);
static ACTIVE_SHUTDOWN: AtomicBool = AtomicBool::new(false);
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

/// The buttons of the `PlayStation` pads as `XInput` bits (d-pad, A, B), the left stick folded into
/// the d-pad; 0 without one. Starts (or restarts after [`stop`]) the reader when needed.
pub fn buttons() -> u16 {
    if ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        return 0;
    }
    *WANTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Instant::now());
    let mut thread = THREAD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if thread.is_none() && !ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        STOP.store(false, Ordering::Release);
        *thread = std::thread::Builder::new()
            .name("nativequit-sony-hid".into())
            .spawn(reader::run)
            .ok();
    }
    LATEST.load(Ordering::Acquire)
}

/// Whether a `PlayStation` HID pad is currently open (or was seen before going idle).
pub fn is_connected() -> bool {
    CONNECTED.load(Ordering::Acquire) || REMEMBERED_CONNECTED.load(Ordering::Acquire)
}

/// Stops the reader, clears cached state, and waits for it (plugin shutdown).
pub fn stop() {
    ACTIVE_SHUTDOWN.store(true, Ordering::Release);
    STOP.store(true, Ordering::Release);
    let handle = THREAD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if let Some(thread) = handle {
        let _ = thread.join();
    }
    CONNECTED.store(false, Ordering::Release);
    REMEMBERED_CONNECTED.store(false, Ordering::Release);
    LATEST.store(0, Ordering::Release);
    *WANTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    ACTIVE_SHUTDOWN.store(false, Ordering::Release);
}

fn wanted() -> bool {
    WANTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_some_and(|at| at.elapsed() <= IDLE)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sony {
    DualShock4,
    DualSense,
}

impl Sony {
    pub fn of(vendor: u16, product: u16) -> Option<Sony> {
        match (vendor, product) {
            // Both DualShock 4 revisions and the wireless adapter.
            (0x054C, 0x05C4 | 0x09CC | 0x0BA0) => Some(Sony::DualShock4),
            // DualSense and DualSense Edge.
            (0x054C, 0x0CE6 | 0x0DF2) => Some(Sony::DualSense),
            _ => None,
        }
    }
}

/// Offsets of the left stick and of the three button bytes in an input report, by report id.
fn offsets(pad: Sony, report_id: u8, bluetooth: bool) -> Option<(usize, usize)> {
    match (pad, report_id, bluetooth) {
        (Sony::DualSense, 0x01, false) => Some((1, 8)),
        (Sony::DualSense, 0x31, _) => Some((2, 9)),
        // Short DualSense Bluetooth report (before full report) and DualShock 4 USB/BT report 0x01.
        (Sony::DualSense, 0x01, true) | (Sony::DualShock4, 0x01, _) => Some((1, 5)),
        (Sony::DualShock4, 0x11, _) => Some((3, 7)),
        _ => None,
    }
}

/// The pad in one input report, `None` for a report of another kind.
pub fn parse(pad: Sony, report: &[u8], bluetooth: bool) -> Option<u16> {
    let (stick, at) = offsets(pad, *report.first()?, bluetooth)?;
    if report.len() < stick + 2 || report.len() < at + 3 {
        return None;
    }
    let b = report[at];
    // The d-pad is a hat in the low nibble: 0 up, clockwise in eighths, 8 and above centred.
    let mut out = match b & 0x0F {
        0 => PAD_UP,
        1 => PAD_UP | PAD_RIGHT,
        2 => PAD_RIGHT,
        3 => PAD_RIGHT | PAD_DOWN,
        4 => PAD_DOWN,
        5 => PAD_DOWN | PAD_LEFT,
        6 => PAD_LEFT,
        7 => PAD_LEFT | PAD_UP,
        _ => 0,
    };
    // Cross is A (confirm), circle is B (cancel).
    if b & 0x20 != 0 {
        out |= PAD_A;
    }
    if b & 0x40 != 0 {
        out |= PAD_B;
    }
    // The left stick, 0 to 255 with 128 centred and down positive, as the d-pad past half way.
    let (x, y) = (report[stick], report[stick + 1]);
    if x < 64 {
        out |= PAD_LEFT;
    }
    if x > 192 {
        out |= PAD_RIGHT;
    }
    if y < 64 {
        out |= PAD_UP;
    }
    if y > 192 {
        out |= PAD_DOWN;
    }
    Some(out)
}

mod reader {
    use super::{
        parse, wanted, Duration, Instant, Ordering, Sony, CONNECTED, LATEST, REMEMBERED_CONNECTED,
        STOP,
    };
    use windows_sys::core::GUID;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
        SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
        SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
    };
    use windows_sys::Win32::Devices::HumanInterfaceDevice::{
        HidD_GetAttributes, HidD_GetHidGuid, HIDD_ATTRIBUTES,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_IO_PENDING, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, ReadFile, FILE_FLAG_OVERLAPPED, FILE_GENERIC_READ, FILE_SHARE_READ,
        FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

    /// Pads are looked for this often while the panel is open and none is found.
    const SCAN: Duration = Duration::from_secs(2);
    /// The Bluetooth HID service's id, in the device path of a pad paired over Bluetooth.
    const BLUETOOTH_HID: &str = "00001124-0000-1000-8000-00805f9b34fb";

    struct Pad {
        kind: Sony,
        bluetooth: bool,
        handle: HANDLE,
        /// Boxed: the system writes into both while a read is pending.
        overlapped: Box<OVERLAPPED>,
        buffer: Box<[u8; 128]>,
        pending: bool,
        state: u16,
    }

    impl Pad {
        /// Starts a read. False when the pad is gone.
        fn start(&mut self) -> bool {
            // SAFETY: the buffer and the OVERLAPPED are boxed and outlive the read (Drop waits
            // for it after cancelling it); `GetLastError` reads thread-local Win32 error state.
            let (ok, err) = unsafe {
                let ok = ReadFile(
                    self.handle,
                    self.buffer.as_mut_ptr(),
                    self.buffer.len() as u32,
                    std::ptr::null_mut(),
                    std::ptr::from_mut(&mut *self.overlapped),
                );
                (ok, if ok == 0 { GetLastError() } else { 0 })
            };
            if ok == 0 && err != ERROR_IO_PENDING {
                return false;
            }
            self.pending = true;
            true
        }

        /// Takes every report already there, keeping the last; false when the pad is gone.
        fn drain(&mut self) -> bool {
            for _ in 0..64 {
                if !self.pending && !self.start() {
                    return false;
                }
                // SAFETY: `hEvent` is a valid manual-reset Win32 event owned by `self`.
                if unsafe { WaitForSingleObject(self.overlapped.hEvent, 0) } != WAIT_OBJECT_0 {
                    return true;
                }
                let mut read = 0u32;
                self.pending = false;
                // SAFETY: `handle` and boxed `overlapped` remain live for the completed read.
                if unsafe {
                    GetOverlappedResult(
                        self.handle,
                        std::ptr::from_ref(&*self.overlapped),
                        &raw mut read,
                        0,
                    )
                } == 0
                {
                    return false;
                }
                let report = &self.buffer[..(read as usize).min(self.buffer.len())];
                if let Some(state) = parse(self.kind, report, self.bluetooth) {
                    self.state = state;
                }
            }
            true
        }
    }

    impl Drop for Pad {
        fn drop(&mut self) {
            // SAFETY: a pending read is cancelled and waited for before its buffers are freed.
            unsafe {
                if self.pending {
                    CancelIoEx(self.handle, std::ptr::from_ref(&*self.overlapped));
                    let mut read = 0u32;
                    GetOverlappedResult(
                        self.handle,
                        std::ptr::from_ref(&*self.overlapped),
                        &raw mut read,
                        1,
                    );
                }
                CloseHandle(self.handle);
                CloseHandle(self.overlapped.hEvent);
            }
        }
    }

    pub fn run() {
        let mut pads: Vec<Pad> = Vec::new();
        let mut next_scan: Option<Instant> = None;
        let mut logged = false;
        while !STOP.load(Ordering::Acquire) {
            if !wanted() {
                pads.clear();
                CONNECTED.store(false, Ordering::Release);
                LATEST.store(0, Ordering::Release);
                next_scan = None;
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            if pads.is_empty() && next_scan.is_none_or(|at| Instant::now() >= at) {
                pads = scan();
                next_scan = Some(Instant::now() + SCAN);
                REMEMBERED_CONNECTED.store(!pads.is_empty(), Ordering::Release);
                if !pads.is_empty() && !logged {
                    logged = true;
                    let names: Vec<String> = pads
                        .iter()
                        .map(|p| {
                            let link = if p.bluetooth { "Bluetooth" } else { "USB" };
                            format!("{:?} ({link})", p.kind)
                        })
                        .collect();
                    crate::log::line(&format!(
                        "NativeQuit: reading the PlayStation pad from HID: {}",
                        names.join(", ")
                    ));
                }
            }
            pads.retain_mut(Pad::drain);
            let has_pads = !pads.is_empty();
            CONNECTED.store(has_pads, Ordering::Release);
            if has_pads {
                REMEMBERED_CONNECTED.store(true, Ordering::Release);
            }
            LATEST.store(
                pads.iter().fold(0, |all, p| all | p.state),
                Ordering::Release,
            );
            let rest = if pads.is_empty() { 50 } else { 4 };
            std::thread::sleep(Duration::from_millis(rest));
        }
    }

    fn scan() -> Vec<Pad> {
        let mut found = Vec::new();
        // SAFETY: SetupAPI calls with structs sized as the API asks; the detail buffer is u64
        // aligned and as large as SetupDiGetDeviceInterfaceDetailW said.
        unsafe {
            let mut guid: GUID = std::mem::zeroed();
            HidD_GetHidGuid(&raw mut guid);
            let set = SetupDiGetClassDevsW(
                &raw const guid,
                std::ptr::null(),
                std::ptr::null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            );
            if set == INVALID_HANDLE_VALUE as isize {
                return found;
            }
            let start = std::mem::offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath);
            for index in 0.. {
                let mut iface: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
                iface.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
                if SetupDiEnumDeviceInterfaces(
                    set,
                    std::ptr::null(),
                    &raw const guid,
                    index,
                    &raw mut iface,
                ) == 0
                {
                    break;
                }
                let mut size = 0u32;
                SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &raw const iface,
                    std::ptr::null_mut(),
                    0,
                    &raw mut size,
                    std::ptr::null_mut(),
                );
                if (size as usize) <= start {
                    continue;
                }
                let mut storage = vec![0u64; (size as usize).div_ceil(8)];
                let detail = storage
                    .as_mut_ptr()
                    .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
                (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                if SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &raw const iface,
                    detail,
                    size,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ) == 0
                {
                    continue;
                }
                let len = (size as usize - start) / 2;
                let path = std::slice::from_raw_parts((*detail).DevicePath.as_ptr(), len);
                if let Some(pad) = open(path) {
                    found.push(pad);
                }
            }
            SetupDiDestroyDeviceInfoList(set);
        }
        found
    }

    /// `path`: a NUL-terminated device path.
    unsafe fn open(path: &[u16]) -> Option<Pad> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        // SAFETY: caller passes a NUL-terminated UTF-16 device path; all Win32 handles opened here
        // are either closed before returning or transferred into the returned `Pad` (which closes
        // them in `Drop`).
        unsafe {
            // Without access rights first: enough to ask a keyboard or a mouse who it is, which
            // refuse a read.
            let probe = CreateFileW(
                path.as_ptr(),
                0,
                share,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if probe == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut attrs: HIDD_ATTRIBUTES = std::mem::zeroed();
            attrs.Size = size_of::<HIDD_ATTRIBUTES>() as u32;
            let ok = HidD_GetAttributes(probe, &raw mut attrs) != 0;
            CloseHandle(probe);
            let kind = Sony::of(attrs.VendorID, attrs.ProductID).filter(|_| ok)?;
            let handle = CreateFileW(
                path.as_ptr(),
                FILE_GENERIC_READ,
                share,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                std::ptr::null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return None;
            }
            let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            if event.is_null() {
                CloseHandle(handle);
                return None;
            }
            let mut overlapped: Box<OVERLAPPED> = Box::new(std::mem::zeroed());
            overlapped.hEvent = event;
            let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
            let bluetooth = String::from_utf16_lossy(&path[..end])
                .to_ascii_lowercase()
                .contains(BLUETOOTH_HID);
            Some(Pad {
                kind,
                bluetooth,
                handle,
                overlapped,
                buffer: Box::new([0; 128]),
                pending: false,
                state: 0,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dualsense_full_bluetooth_report() {
        // 0x31: left stick at 2, buttons at 9. Sticks centred, hat 8 (none), circle down.
        let mut r = [0u8; 78];
        r[0] = 0x31;
        r[2..6].copy_from_slice(&[128, 128, 128, 128]);
        r[9] = 0x08 | 0x40;
        assert_eq!(parse(Sony::DualSense, &r, true), Some(PAD_B));
        // Hat 6 (left) and cross.
        r[9] = 0x06 | 0x20;
        assert_eq!(parse(Sony::DualSense, &r, true), Some(PAD_LEFT | PAD_A));
        // Stick pushed right, hat none.
        r[9] = 0x08;
        r[2] = 255;
        assert_eq!(parse(Sony::DualSense, &r, true), Some(PAD_RIGHT));
    }

    #[test]
    fn dualsense_usb_and_dualshock_4_reports() {
        let mut r = [0u8; 64];
        r[0] = 0x01;
        r[1..5].copy_from_slice(&[128, 128, 128, 128]);
        r[8] = 0x02;
        assert_eq!(parse(Sony::DualSense, &r, false), Some(PAD_RIGHT));
        // The DualShock 4's 0x01 has the buttons at 5.
        r[8] = 0;
        r[5] = 0x06 | 0x40;
        assert_eq!(parse(Sony::DualShock4, &r, false), Some(PAD_LEFT | PAD_B));
        // A report of another kind.
        r[0] = 0x05;
        assert_eq!(parse(Sony::DualShock4, &r, false), None);
    }

    #[test]
    fn only_sony_pads_are_opened() {
        assert_eq!(Sony::of(0x054C, 0x0CE6), Some(Sony::DualSense));
        assert_eq!(Sony::of(0x054C, 0x09CC), Some(Sony::DualShock4));
        assert_eq!(Sony::of(0x045E, 0x0B13), None);
    }

    #[test]
    fn truncated_reports_and_short_bluetooth_packets_are_handled_safely() {
        assert_eq!(parse(Sony::DualSense, &[], false), None);
        assert_eq!(parse(Sony::DualSense, &[0x01; 8], false), None);
        assert_eq!(parse(Sony::DualSense, &[0x31; 10], true), None);
        assert_eq!(parse(Sony::DualShock4, &[0x11; 8], true), None);

        // DualSense short Bluetooth report (0x01 over BT has buttons at byte 5).
        let mut short_bt = [0u8; 16];
        short_bt[0] = 0x01;
        short_bt[1] = 128;
        short_bt[2] = 128;
        short_bt[5] = 0x08 | 0x20;
        assert_eq!(parse(Sony::DualSense, &short_bt, true), Some(PAD_A));
    }

    #[test]
    fn stop_clears_cached_state_and_allows_clean_restart() {
        LATEST.store(PAD_A, Ordering::Release);
        CONNECTED.store(true, Ordering::Release);
        stop();
        assert!(!is_connected());
        assert_eq!(LATEST.load(Ordering::Acquire), 0);
        assert!(!ACTIVE_SHUTDOWN.load(Ordering::Acquire));
    }
}
