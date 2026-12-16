//! What both programs need from Linux and macOS alike.

/// Call `on` for each of these signals instead of ending. Call this before any
/// thread is started, because threads take over what their creator blocks.
pub fn on_signals(signals: &[i32], on: impl Fn(i32) + Send + 'static) {
    // SAFETY: the set is made by sigemptyset before anything reads it.
    let set = unsafe {
        let mut set = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for s in signals {
            libc::sigaddset(&mut set, *s);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    };
    std::thread::spawn(move || loop {
        let mut signal = 0;
        // SAFETY: both outlive the call.
        if unsafe { libc::sigwait(&set, &mut signal) } == 0 {
            on(signal);
        }
    });
}
