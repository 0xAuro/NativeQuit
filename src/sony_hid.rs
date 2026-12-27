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

use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const PAD_UP: u16 = 0x0001;
const PAD_DOWN: u16 = 0x0002;
const PAD_LEFT: u16 = 0x0004;
const PAD_RIGHT: u16 = 0x0008;
const PAD_A: u16 = 0x1000;
const PAD_B: u16 = 0x2000;
const PAD_X: u16 = 0x4000;

/// The pad is read while the panel asked for it this recently.
const IDLE_MS: u64 = 1_000;

static LATEST: AtomicU16 = AtomicU16::new(0);
static CONNECTED: AtomicBool = AtomicBool::new(false);
static REMEMBERED_CONNECTED: AtomicBool = AtomicBool::new(false);
static EPOCH: OnceLock<Instant> = OnceLock::new();
static WANTED_AT_MS: AtomicU64 = AtomicU64::new(0);
static WORKER_IDLE: AtomicBool = AtomicBool::new(true);
static STOP: AtomicBool = AtomicBool::new(false);
static ACTIVE_SHUTDOWN: AtomicBool = AtomicBool::new(false);
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

fn mono_ms() -> u64 {
    (EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64).saturating_add(1)
}

/// The buttons of the `PlayStation` pads as `XInput` bits (d-pad, A, B), the left stick folded into
/// the d-pad; 0 without one. Starts (or restarts after [`stop`]) the reader when needed.
pub fn buttons() -> u16 {
    if ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        return 0;
    }
    WANTED_AT_MS.store(mono_ms(), Ordering::Release);
    if WORKER_IDLE.load(Ordering::Acquire) {
        let mut thread = THREAD
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(handle) = thread.as_ref() {
            if WORKER_IDLE.swap(false, Ordering::AcqRel) {
                handle.thread().unpark();
            }
        } else if !ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
            STOP.store(false, Ordering::Release);
            WORKER_IDLE.store(false, Ordering::Release);
            *thread = std::thread::Builder::new()
                .name("nativequit-sony-hid".into())
                .spawn(reader::run)
                .ok();
            if thread.is_none() {
                WORKER_IDLE.store(true, Ordering::Release);
            }
        }
    }
    LATEST.load(Ordering::Acquire)
}

/// Performs a single non-spawning HID enumeration during startup prewarm so SetupAPI/HID
/// metadata is warmed and `is_connected()` knows about any attached `PlayStation` pad without
/// leaving a background polling thread running during game boot.
pub fn prewarm_scan_once() {
    if ACTIVE_SHUTDOWN.load(Ordering::Acquire) {
        return;
    }
    let found = reader::scan_once();
    REMEMBERED_CONNECTED.store(found, Ordering::Release);
}

/// Whether a `PlayStation` HID pad is currently open (or was seen before going idle).
pub fn is_connected() -> bool {
    CONNECTED.load(Ordering::Acquire) || REMEMBERED_CONNECTED.load(Ordering::Acquire)
}

/// Stops the reader, clears cached state, and optionally joins it (on non-quitting unloads).
pub fn stop(join: bool) {
    ACTIVE_SHUTDOWN.store(true, Ordering::Release);
    STOP.store(true, Ordering::Release);
    let handle = THREAD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if let Some(thread) = handle {
        thread.thread().unpark();
        if join {
            let _ = thread.join();
        }
    }
    CONNECTED.store(false, Ordering::Release);
    REMEMBERED_CONNECTED.store(false, Ordering::Release);
    LATEST.store(0, Ordering::Release);
    WANTED_AT_MS.store(0, Ordering::Release);
    WORKER_IDLE.store(true, Ordering::Release);
    ACTIVE_SHUTDOWN.store(false, Ordering::Release);
}

fn wanted() -> bool {
    let at = WANTED_AT_MS.load(Ordering::Acquire);
    at != 0 && mono_ms().saturating_sub(at) <= IDLE_MS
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

/// Returns true when a Sony HID device is paired over Bluetooth based on its device path or
/// HID descriptor input report byte length (> 64 bytes: `DualSense` BT = 78, `DualShock` 4 BT = 547).
pub(crate) fn is_bluetooth_hid(path_key: &str, input_len: usize) -> bool {
    path_key.contains("00001124-0000-1000-8000-00805f9b34fb")
        || path_key.contains("00001812-0000-1000-8000-00805f9b34fb")
        || path_key.contains("bthenum")
        || input_len > 64
}

/// The pad in one input report, `None` for a report of another kind.
pub fn parse(pad: Sony, report: &[u8], bluetooth: bool) -> Option<u16> {
    let report_id = *report.first()?;
    // Self-heal DualSense report 0x01 layout from packet length on newer Windows 11 BT stacks:
    // USB report 0x01 is 64 bytes (buttons at offset 8), BT simple report 0x01 is 10 bytes (offset 5).
    let effective_bt = if pad == Sony::DualSense && report_id == 0x01 {
        if !bluetooth && (10..=16).contains(&report.len()) {
            true
        } else if bluetooth && report.len() >= 64 {
            false
        } else {
            bluetooth
        }
    } else {
        bluetooth
    };
    let (stick, at) = offsets(pad, report_id, effective_bt)?;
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
    // Cross is A (confirm), circle is B (cancel), square is X (quit without saving).
    if b & 0x10 != 0 {
        out |= PAD_X;
    }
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
        is_bluetooth_hid, parse, wanted, Duration, Instant, NonNull, Ordering, Sony, CONNECTED,
        LATEST, REMEMBERED_CONNECTED, STOP, WORKER_IDLE,
    };
    use windows_sys::core::GUID;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
        SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
        SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
    };
    use windows_sys::Win32::Devices::HumanInterfaceDevice::{
        HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData,
        HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS,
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

    /// Pads are looked for this often while the panel is open.
    const SCAN: Duration = Duration::from_secs(2);
    /// HID Generic Desktop page + Joystick / Gamepad usages.
    const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
    const HID_USAGE_JOYSTICK: u16 = 0x04;
    const HID_USAGE_GAMEPAD: u16 = 0x05;

    struct Pad {
        path_key: String,
        kind: Sony,
        bluetooth: bool,
        handle: HANDLE,
        event: HANDLE,
        /// Raw heap allocations: the Windows kernel concurrently writes into both while an
        /// overlapped `ReadFile` is pending, so we never hold `&`/`&mut` `Box` references to them.
        overlapped: NonNull<OVERLAPPED>,
        buffer: NonNull<u8>,
        buffer_len: usize,
        pending: bool,
        state: u16,
    }

    impl Pad {
        /// Starts a read. False when the pad is gone.
        fn start(&mut self) -> bool {
            // SAFETY: `buffer` (of `buffer_len` bytes) and `overlapped` are valid heap allocations
            // owned by `self` and remain live until `Drop` cancels and waits for pending I/O.
            let (ok, err) = unsafe {
                let ok = ReadFile(
                    self.handle,
                    self.buffer.as_ptr(),
                    self.buffer_len as u32,
                    std::ptr::null_mut(),
                    self.overlapped.as_ptr(),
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
                // SAFETY: `event` is a valid manual-reset Win32 event owned directly by `self`.
                if unsafe { WaitForSingleObject(self.event, 0) } != WAIT_OBJECT_0 {
                    return true;
                }
                let mut read = 0u32;
                self.pending = false;
                // SAFETY: `handle` and `overlapped` are valid and the I/O has signaled complete.
                if unsafe {
                    GetOverlappedResult(self.handle, self.overlapped.as_ptr(), &raw mut read, 0)
                } == 0
                {
                    return false;
                }
                // SAFETY: the overlapped `ReadFile` completed above (`pending == false`), so no
                // concurrent kernel write to `buffer` is active while reading `report`.
                let report = unsafe {
                    std::slice::from_raw_parts(
                        self.buffer.as_ptr(),
                        (read as usize).min(self.buffer_len),
                    )
                };
                if let Some(state) = parse(self.kind, report, self.bluetooth) {
                    self.state = state;
                }
            }
            true
        }
    }

    impl Drop for Pad {
        fn drop(&mut self) {
            // SAFETY: any pending overlapped read is cancelled and awaited before releasing
            // Win32 handles and freeing the raw `OVERLAPPED` and boxed byte slice allocations.
            unsafe {
                if self.pending {
                    CancelIoEx(self.handle, self.overlapped.as_ptr());
                    let mut read = 0u32;
                    GetOverlappedResult(self.handle, self.overlapped.as_ptr(), &raw mut read, 1);
                    self.pending = false;
                }
                CloseHandle(self.handle);
                CloseHandle(self.event);
                drop(Box::from_raw(self.overlapped.as_ptr()));
                let slice_ptr =
                    std::ptr::slice_from_raw_parts_mut(self.buffer.as_ptr(), self.buffer_len);
                drop(Box::from_raw(slice_ptr));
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
                WORKER_IDLE.store(true, Ordering::Release);
                if !wanted() && !STOP.load(Ordering::Acquire) {
                    std::thread::park();
                }
                WORKER_IDLE.store(false, Ordering::Release);
                continue;
            }
            if next_scan.is_none_or(|at| Instant::now() >= at) {
                let existing: Vec<String> = pads.iter().map(|p| p.path_key.clone()).collect();
                let new_pads = scan(&existing);
                pads.extend(new_pads);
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
            let rest = if pads.is_empty() {
                let now = Instant::now();
                let until_scan = next_scan.map_or(Duration::from_millis(super::IDLE_MS), |at| {
                    at.saturating_duration_since(now)
                });
                until_scan.min(Duration::from_millis(super::IDLE_MS))
            } else {
                Duration::from_millis(4)
            };
            if !rest.is_zero() {
                std::thread::park_timeout(rest);
            }
        }
        WORKER_IDLE.store(true, Ordering::Release);
    }

    pub fn scan_once() -> bool {
        !scan(&[]).is_empty()
    }

    fn scan(already_open: &[String]) -> Vec<Pad> {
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
                let path_ptr = storage.as_ptr().cast::<u16>().add(start / 2);
                let path = std::slice::from_raw_parts(path_ptr, len);
                let Some(end) = path.iter().position(|&c| c == 0) else {
                    continue;
                };
                let path_key = String::from_utf16_lossy(&path[..end]).to_ascii_lowercase();
                if already_open.iter().any(|k| k == &path_key) {
                    continue;
                }
                if let Some(pad) = open(&path[..=end], path_key) {
                    found.push(pad);
                }
            }
            SetupDiDestroyDeviceInfoList(set);
        }
        found
    }

    /// `path`: a NUL-terminated device path.
    unsafe fn open(path: &[u16], path_key: String) -> Option<Pad> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        // SAFETY: caller passes a NUL-terminated UTF-16 device path; all Win32 handles opened here
        // are either closed before returning or transferred into the returned `Pad` (which closes
        // them in `Drop`).
        unsafe {
            // Without access rights first: enough to ask VID/PID and HID UsagePage/Usage without
            // disturbing keyboards, mice, or Sony USB audio/consumer-control interfaces.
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
            let ok = HidD_GetAttributes(probe, &raw mut attrs);
            let input_len = if ok {
                let mut preparsed = 0isize;
                if HidD_GetPreparsedData(probe, &raw mut preparsed) && preparsed != 0 {
                    let mut caps: HIDP_CAPS = std::mem::zeroed();
                    let got = HidP_GetCaps(preparsed, &raw mut caps) == HIDP_STATUS_SUCCESS;
                    HidD_FreePreparsedData(preparsed);
                    (got && caps.UsagePage == HID_USAGE_PAGE_GENERIC
                        && matches!(caps.Usage, HID_USAGE_GAMEPAD | HID_USAGE_JOYSTICK))
                    .then_some(usize::from(caps.InputReportByteLength))
                } else {
                    None
                }
            } else {
                None
            };
            CloseHandle(probe);
            let input_len = input_len?;
            let kind = Sony::of(attrs.VendorID, attrs.ProductID)?;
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
            let mut overlapped_box: Box<OVERLAPPED> = Box::new(std::mem::zeroed());
            overlapped_box.hEvent = event;
            let overlapped = Box::into_non_null(overlapped_box);
            let buffer_len = input_len.max(128);
            let raw_buf = Box::into_raw(vec![0u8; buffer_len].into_boxed_slice());
            let Some(buffer) = NonNull::new(raw_buf.cast::<u8>()) else {
                CloseHandle(handle);
                CloseHandle(event);
                drop(Box::from_raw(overlapped.as_ptr()));
                drop(Box::from_raw(raw_buf));
                return None;
            };
            let bluetooth = is_bluetooth_hid(&path_key, input_len);
            Some(Pad {
                path_key,
                kind,
                bluetooth,
                handle,
                event,
                overlapped,
                buffer,
                buffer_len,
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
        // Square maps to PAD_X (Quit Without Saving shortcut).
        r[9] = 0x08 | 0x10;
        assert_eq!(parse(Sony::DualSense, &r, true), Some(PAD_X));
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

        // DualSense short Bluetooth report (0x01 over BT has buttons at byte 5),
        // including self-heal when Windows 11 omits classic BT UUIDs from the HID path.
        let mut short_bt = [0u8; 10];
        short_bt[0] = 0x01;
        short_bt[1] = 128;
        short_bt[2] = 128;
        short_bt[5] = 0x08 | 0x20;
        assert_eq!(parse(Sony::DualSense, &short_bt, true), Some(PAD_A));
        assert_eq!(parse(Sony::DualSense, &short_bt, false), Some(PAD_A));

        // DualSense USB 64-byte report 0x01 also self-heals if misclassified as BT.
        let mut usb_64 = [0u8; 64];
        usb_64[0] = 0x01;
        usb_64[1] = 128;
        usb_64[2] = 128;
        usb_64[8] = 0x08 | 0x40;
        assert_eq!(parse(Sony::DualSense, &usb_64, true), Some(PAD_B));
    }

    #[test]
    fn bluetooth_detection_covers_classic_ble_bthenum_and_report_length() {
        assert!(is_bluetooth_hid(
            r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&054c",
            78
        ));
        assert!(is_bluetooth_hid(
            r"\\?\hid#{00001812-0000-1000-8000-00805f9b34fb}_vid&054c",
            64
        ));
        assert!(is_bluetooth_hid(r"\\?\hid#bthenum#dev_054c", 64));
        assert!(is_bluetooth_hid(r"\\?\hid#vid_054c&pid_09cc", 547));
        assert!(!is_bluetooth_hid(r"\\?\hid#vid_054c&pid_0ce6", 64));
    }

    #[test]
    fn stop_clears_cached_state_and_allows_clean_restart() {
        LATEST.store(PAD_A, Ordering::Release);
        CONNECTED.store(true, Ordering::Release);
        stop(true);
        assert!(!is_connected());
        assert_eq!(LATEST.load(Ordering::Acquire), 0);
        assert!(!ACTIVE_SHUTDOWN.load(Ordering::Acquire));
    }
}
