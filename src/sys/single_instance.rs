//! Single-instance process guard and existing-window wakeup via named Win32 kernel objects.
//!
//! Uses a session-local named mutex (`Local\QuasarGovernorSingleInstanceMutex`) for existence
//! checks (`ERROR_ALREADY_EXISTS`) and an auto-reset event (`Local\QuasarGovernorWakeEvent`)
//! so launching a second `quasar.exe` restores and focuses the running instance instead of
//! spawning a duplicate process.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
    INFINITE,
};

use super::wide;

const MUTEX_NAME: &str = r"Local\QuasarGovernorSingleInstanceMutex";
const WAKE_EVENT_NAME: &str = r"Local\QuasarGovernorWakeEvent";
const HANDOFF_RETRY_INTERVAL: Duration = Duration::from_millis(50);
const HANDOFF_MAX_ATTEMPTS: usize = 160; // 8 seconds for updater / UAC relaunch handoff

/// Send+Sync RAII wrapper around a Win32 kernel `HANDLE`.
struct KernelHandle(usize);

impl KernelHandle {
    fn from_handle(h: HANDLE) -> Option<Self> {
        let raw = h.0 as usize;
        if h.is_invalid() || raw == 0 {
            None
        } else {
            Some(Self(raw))
        }
    }

    #[inline]
    fn raw(&self) -> HANDLE {
        HANDLE(self.0 as *mut c_void)
    }
}

impl Drop for KernelHandle {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: exclusively owned valid Win32 kernel handle.
            unsafe {
                let _ = CloseHandle(self.raw());
            }
            self.0 = 0;
        }
    }
}

/// Holds the session-wide single-instance mutex and wake event until Quasar exits.
pub struct SingleInstanceGuard {
    mutex: Option<KernelHandle>,
    wake_event: Option<Arc<KernelHandle>>,
    stop: Arc<AtomicBool>,
}

impl SingleInstanceGuard {
    /// Start a background listener that invokes `on_wake` whenever a second launch signals
    /// this primary instance to restore and focus its window.
    pub fn start_wake_listener(&self, on_wake: impl Fn() + Send + 'static) {
        let Some(ev) = self.wake_event.as_ref().map(Arc::clone) else {
            return;
        };
        let stop = Arc::clone(&self.stop);
        let _ = std::thread::Builder::new()
            .name("quasar-wake".into())
            .spawn(move || loop {
                // SAFETY: `ev` stays alive via `Arc` for the full wait duration.
                let rc = unsafe { WaitForSingleObject(ev.raw(), INFINITE) };
                if stop.load(Ordering::Acquire) {
                    break;
                }
                if rc == WAIT_OBJECT_0 {
                    on_wake();
                } else {
                    break;
                }
            });
    }

    /// Release the mutex immediately and unblock any waiting listener thread.
    pub fn release(&mut self) {
        // Drop the mutex first so an updater/elevation handoff can claim it immediately.
        self.mutex.take();
        self.stop.store(true, Ordering::Release);
        if let Some(ev) = self.wake_event.take() {
            // SAFETY: valid event handle kept alive by `Arc`.
            unsafe {
                let _ = SetEvent(ev.raw());
            }
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.release();
    }
}

fn signal_wake_event(event_name: &str) -> bool {
    let ev_w = wide(event_name);
    // SAFETY: valid NUL-terminated UTF-16 name; handle closed via KernelHandle on drop.
    let Ok(h) = (unsafe { OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(ev_w.as_ptr())) }) else {
        return false;
    };
    let Some(ev) = KernelHandle::from_handle(h) else {
        return false;
    };
    // SAFETY: valid event handle with EVENT_MODIFY_STATE access.
    unsafe { SetEvent(ev.raw()) }.is_ok()
}

fn acquire_named(
    mutex_name: &str,
    event_name: &str,
    wait_for_handoff: bool,
    wake_existing: bool,
) -> Option<SingleInstanceGuard> {
    let mutex_w = wide(mutex_name);
    let event_w = wide(event_name);
    let attempts = if wait_for_handoff { HANDOFF_MAX_ATTEMPTS } else { 1 };

    for attempt in 0..attempts {
        // SAFETY: valid NUL-terminated UTF-16 name; `bInitialOwner = false` avoids thread affinity.
        let res = unsafe { CreateMutexW(None, false, PCWSTR(mutex_w.as_ptr())) };
        let last_err = unsafe { GetLastError() };

        match res {
            Ok(h) => {
                let handle = KernelHandle::from_handle(h);
                if last_err == ERROR_ALREADY_EXISTS {
                    // Drop our duplicate handle before retrying or exiting.
                    drop(handle);
                    if attempt + 1 < attempts {
                        std::thread::sleep(HANDOFF_RETRY_INTERVAL);
                        continue;
                    }
                    if wake_existing {
                        let _ = signal_wake_event(event_name);
                    }
                    return None;
                }

                // We are the primary instance; create the auto-reset wake event.
                // SAFETY: valid NUL-terminated UTF-16 event name.
                let wake_event = unsafe { CreateEventW(None, false, false, PCWSTR(event_w.as_ptr())) }
                    .ok()
                    .and_then(KernelHandle::from_handle)
                    .map(Arc::new);

                return Some(SingleInstanceGuard {
                    mutex: handle,
                    wake_event,
                    stop: Arc::new(AtomicBool::new(false)),
                });
            }
            Err(_) => {
                // Typically ERROR_ACCESS_DENIED when an elevated instance already owns the mutex.
                if attempt + 1 < attempts {
                    std::thread::sleep(HANDOFF_RETRY_INTERVAL);
                    continue;
                }
                if wake_existing {
                    let _ = signal_wake_event(event_name);
                }
                return None;
            }
        }
    }
    None
}

/// Acquire the global Quasar single-instance lock.
///
/// Returns `Some(guard)` if this process is the primary instance, or `None` if another Quasar
/// instance is already active (signaling it to restore its window when `wake_existing` is true).
pub fn acquire_single_instance(
    wait_for_handoff: bool,
    wake_existing: bool,
) -> Option<SingleInstanceGuard> {
    acquire_named(MUTEX_NAME, WAKE_EVENT_NAME, wait_for_handoff, wake_existing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn single_instance_blocks_duplicate_signals_wake_and_releases_cleanly() {
        let pid = std::process::id();
        let mutex = format!(r"Local\QuasarTestSingleInstanceMutex_{pid}");
        let event = format!(r"Local\QuasarTestSingleInstanceWake_{pid}");

        let primary = acquire_named(&mutex, &event, false, true)
            .expect("first acquisition must succeed");

        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_cb = Arc::clone(&wakes);
        primary.start_wake_listener(move || {
            wakes_cb.fetch_add(1, Ordering::SeqCst);
        });

        // Second launch with wake_existing=true must fail and wake the primary listener.
        assert!(acquire_named(&mutex, &event, false, true).is_none());
        for _ in 0..20 {
            if wakes.load(Ordering::SeqCst) >= 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(wakes.load(Ordering::SeqCst), 1);

        // Silent duplicate launch (--minimized) must fail without waking the window.
        assert!(acquire_named(&mutex, &event, false, false).is_none());
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(wakes.load(Ordering::SeqCst), 1);

        // Dropping primary releases the mutex so a handoff or fresh launch immediately succeeds.
        drop(primary);
        let replacement = acquire_named(&mutex, &event, false, true)
            .expect("acquisition after primary drop must succeed");
        drop(replacement);
    }
}
