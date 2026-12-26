use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

const MAX_BUFFERED_LINES: usize = 128;

static LOG_FILE: Mutex<Option<File>> = Mutex::new(None);
static LOG_RING: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static HAS_BUFFERED: AtomicBool = AtomicBool::new(false);

pub fn init_beside_module(module: usize) {
    let path = crate::plugin_dir_for_module(module).map_or_else(
        || PathBuf::from("NativeQuit.log"),
        |dir| dir.join("NativeQuit.log"),
    );
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)
        .ok();
    *LOG_FILE.lock().unwrap_or_else(PoisonError::into_inner) = file;
}

pub fn line(msg: &str) {
    flush_buffered();
    let mut guard = LOG_FILE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(f) = guard.as_mut() {
        let _ = writeln!(f, "{msg}");
    }
}

/// Queues a log line into an in-memory ring without touching disk or blocking on mutex
/// contention. Drained off-frame by [`flush_buffered`] on `on_tick` and plugin shutdown.
pub fn line_nonblocking(msg: &str) {
    if let Ok(mut ring) = LOG_RING.try_lock() {
        if ring.len() >= MAX_BUFFERED_LINES {
            let _ = ring.pop_front();
        }
        ring.push_back(msg.to_owned());
        HAS_BUFFERED.store(true, Ordering::Release);
    }
}

/// Drains any lines queued via [`line_nonblocking`] to the persistent log file handle.
pub fn flush_buffered() {
    if !HAS_BUFFERED.swap(false, Ordering::AcqRel) {
        return;
    }
    let drained = {
        let mut ring = LOG_RING.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *ring)
    };
    if drained.is_empty() {
        return;
    }
    let mut guard = LOG_FILE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(f) = guard.as_mut() {
        for msg in drained {
            let _ = writeln!(f, "{msg}");
        }
    }
}

/// Flushes buffered log lines and optionally releases the open file handle on hot-reload unload.
pub fn shutdown(close_handle: bool) {
    flush_buffered();
    if close_handle {
        *LOG_FILE.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}
