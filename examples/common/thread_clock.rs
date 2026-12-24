#[cfg(target_os = "macos")]
pub(super) fn thread_ns() -> u64 {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock: u32) -> u64;
    }
    // SAFETY: Darwin's CLOCK_THREAD_CPUTIME_ID from <time.h>. This
    // reads a supported clock on the calling thread with no pointers.
    unsafe { clock_gettime_nsec_np(16) }
}

#[cfg(target_os = "linux")]
pub(super) fn thread_ns() -> u64 {
    #[repr(C)]
    struct Timespec {
        sec: std::ffi::c_long,
        nsec: std::ffi::c_long,
    }
    unsafe extern "C" {
        fn clock_gettime(clock: std::ffi::c_int, t: *mut Timespec) -> std::ffi::c_int;
    }
    let mut t = Timespec { sec: 0, nsec: 0 };
    // CLOCK_THREAD_CPUTIME_ID is 3 on Linux.
    assert_eq!(unsafe { clock_gettime(3, &mut t) }, 0, "thread CPU clock");
    (t.sec as u64) * 1_000_000_000 + t.nsec as u64
}

#[cfg(target_os = "windows")]
pub(super) fn thread_ns() -> u64 {
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    impl FileTime {
        fn ticks(&self) -> u64 {
            (u64::from(self.high) << 32) | u64::from(self.low)
        }
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut std::ffi::c_void;
        fn GetThreadTimes(
            thread: *mut std::ffi::c_void,
            create: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }
    let (mut create, mut exit, mut kernel, mut user) = (
        FileTime::default(),
        FileTime::default(),
        FileTime::default(),
        FileTime::default(),
    );
    assert_ne!(
        unsafe {
            GetThreadTimes(
                GetCurrentThread(),
                &mut create,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        },
        0,
        "thread CPU clock"
    );
    (kernel.ticks() + user.ticks()) * 100
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub(super) fn thread_ns() -> u64 {
    panic!("--cpu needs a supported desktop platform");
}
