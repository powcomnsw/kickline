//! Who goes first when the computer is busy: the lights, then the rest of
//! Kickline, then other programs, and reading the library after them.
//!
//! While Mixxx analysed tracks on the DJ's Windows PC (set of 25 December) the
//! lights stood still 15 times in half a minute, up to 1.9 s, nearly always
//! held up by "the computer": every core was taken, and nothing told
//! Windows that the lights can't wait.

/// The lights' own thread: before anything but the system. (It works for
/// about 3 ms in every 23, so it holds nobody else up.)
///
/// macOS delays ("coalesces") timers of ordinary background threads to save
/// power, which made the engine run at ~20 Hz instead of 44. Marking the
/// thread user-interactive, like audio and UI threads, keeps its timing tight.
pub fn lights_first() {
    #[cfg(target_vendor = "apple")]
    {
        extern "C" {
            fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
        }
        const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
        // SAFETY: libSystem call on the current thread with valid arguments.
        let rc = unsafe { pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0) };
        if rc != 0 {
            crate::log::warn("engine", format!("couldn't raise engine thread priority (error {rc})"));
        }
    }
    #[cfg(windows)]
    if !win::this_thread(win::THREAD_PRIORITY_TIME_CRITICAL) {
        crate::log::warn("engine", format!("couldn't put the lights first ({})", std::io::Error::last_os_error()));
    }
}

/// All of Kickline a step before other programs, and never slowed down for
/// being behind another window, as it is while the DJ looks at Mixxx or
/// rekordbox. The lights wait at times for what the rest of it is holding.
pub fn before_other_programs() {
    #[cfg(windows)]
    if !win::whole_app() {
        crate::log::warn("app", format!("couldn't put Kickline before other programs ({})", std::io::Error::last_os_error()));
    }
}

/// Work that can wait, like reading the library's music files.
pub fn can_wait() {
    #[cfg(windows)]
    let _ = win::this_thread(win::THREAD_PRIORITY_LOWEST);
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub const THREAD_PRIORITY_TIME_CRITICAL: i32 = 15;
    pub const THREAD_PRIORITY_LOWEST: i32 = -2;
    const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x8000;
    const PROCESS_POWER_THROTTLING: i32 = 4;
    /// Slowing the program down, and ignoring how exact a timer it asked for.
    const THROTTLES: u32 = 0x1 | 0x4;

    #[repr(C)]
    struct PowerThrottling {
        version: u32,
        control: u32,
        state: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn GetCurrentProcess() -> *mut c_void;
        fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
        fn SetPriorityClass(process: *mut c_void, class: u32) -> i32;
        fn SetProcessInformation(process: *mut c_void, class: i32, info: *const c_void, size: u32) -> i32;
    }

    pub fn this_thread(priority: i32) -> bool {
        // SAFETY: a handle to the current thread is always valid.
        unsafe { SetThreadPriority(GetCurrentThread(), priority) != 0 }
    }

    pub fn whole_app() -> bool {
        // (Control both throttles, and have neither on. Windows 10 doesn't know the second: no matter.)
        let off = PowerThrottling { version: 1, control: THROTTLES, state: 0 };
        // SAFETY: a handle to the current process is always valid, and `off` outlives the call.
        unsafe {
            SetProcessInformation(GetCurrentProcess(), PROCESS_POWER_THROTTLING, (&raw const off).cast(), size_of::<PowerThrottling>() as u32);
            SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) != 0
        }
    }
}
