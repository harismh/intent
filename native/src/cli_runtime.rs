//! Foreground CLI notifications and signal requests. Libraries do not install handlers.
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
static SIGNAL: AtomicI32 = AtomicI32::new(0);
static PROGRESS: AtomicBool = AtomicBool::new(false);
extern "C" fn interrupted(signal: i32) {
    SIGNAL.store(signal, Ordering::SeqCst);
}
pub fn start(progress: bool) {
    PROGRESS.store(progress, Ordering::SeqCst);
    // The handler only records a request; the owned subprocess loop performs cleanup
    // and retains its observation before main exits. No PID authority comes from disk.
    unsafe {
        libc::signal(libc::SIGINT, interrupted as *const () as libc::sighandler_t);
        libc::signal(
            libc::SIGTERM,
            interrupted as *const () as libc::sighandler_t,
        );
    }
}
pub fn signal() -> i32 {
    SIGNAL.load(Ordering::SeqCst)
}
pub(crate) fn progress(message: &str) {
    if PROGRESS.load(Ordering::SeqCst) {
        eprintln!("{message}");
    }
}
