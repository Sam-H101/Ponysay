//! Terminal queries: width, colour capability, randomness.

use std::env;
use std::hash::{BuildHasher, Hasher, RandomState};

use crate::ansi::ColorMode;

#[cfg(unix)]
fn ioctl_width() -> Option<usize> {
    use std::ffi::{c_int, c_ulong};

    #[repr(C)]
    #[allow(dead_code)] // Filled in by the kernel; only `cols` is read.
    #[derive(Default)]
    struct WinSize {
        rows: u16,
        cols: u16,
        xpixel: u16,
        ypixel: u16,
    }
    unsafe extern "C" {
        fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    const TIOCGWINSZ: c_ulong = 0x5413;
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    const TIOCGWINSZ: c_ulong = 0x4008_7468;

    [1, 2, 0].into_iter().find_map(|fd| {
        let mut size = WinSize::default();
        // SAFETY: TIOCGWINSZ writes one `winsize` struct to the pointer we pass.
        let ok = unsafe { ioctl(fd, TIOCGWINSZ, &mut size as *mut WinSize) } == 0;
        (ok && size.cols > 0).then_some(size.cols as usize)
    })
}

#[cfg(windows)]
mod console {
    use std::ffi::c_void;

    type Handle = *mut c_void;

    #[repr(C)]
    #[allow(dead_code)] // Filled in by Windows; only some fields are read.
    #[derive(Default)]
    struct Coord {
        x: i16,
        y: i16,
    }

    #[repr(C)]
    #[allow(dead_code)] // Filled in by Windows; only some fields are read.
    #[derive(Default)]
    struct SmallRect {
        left: i16,
        top: i16,
        right: i16,
        bottom: i16,
    }

    #[repr(C)]
    #[allow(dead_code)] // Filled in by Windows; only some fields are read.
    #[derive(Default)]
    struct ScreenBufferInfo {
        size: Coord,
        cursor: Coord,
        attributes: u16,
        window: SmallRect,
        max_window: Coord,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> Handle;
        fn GetConsoleScreenBufferInfo(console: Handle, info: *mut ScreenBufferInfo) -> i32;
        fn GetConsoleMode(console: Handle, mode: *mut u32) -> i32;
        fn SetConsoleMode(console: Handle, mode: u32) -> i32;
    }

    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

    pub fn width() -> Option<usize> {
        [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].into_iter().find_map(|which| {
            let mut info = ScreenBufferInfo::default();
            // SAFETY: GetStdHandle takes no pointers; GetConsoleScreenBufferInfo
            // writes one CONSOLE_SCREEN_BUFFER_INFO to the pointer we pass and
            // fails cleanly on a null, invalid or non-console handle.
            let ok = unsafe { GetConsoleScreenBufferInfo(GetStdHandle(which), &mut info) } != 0;
            let cols = i32::from(info.window.right) - i32::from(info.window.left) + 1;
            (ok && cols > 0).then_some(cols as usize)
        })
    }

    /// Ask the console to interpret ANSI escapes on stdout. Returns false
    /// only when stdout is a console that cannot (Windows before 10).
    pub fn enable_ansi() -> bool {
        // SAFETY: as above; GetConsoleMode writes one u32 to the pointer we pass.
        unsafe {
            let out = GetStdHandle(STD_OUTPUT_HANDLE);
            let mut mode = 0;
            if GetConsoleMode(out, &mut mode) == 0 {
                return true; // Not a console (a pipe or file): escapes pass through.
            }
            mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0
                || SetConsoleMode(out, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
        }
    }
}

#[cfg(not(unix))]
fn ioctl_width() -> Option<usize> {
    #[cfg(windows)]
    return console::width();
    #[cfg(not(windows))]
    None
}

/// Width of the attached terminal, if any.
pub fn width() -> Option<usize> {
    ioctl_width().or_else(|| env::var("COLUMNS").ok()?.parse().ok().filter(|&w| w > 0))
}

/// Get the terminal ready for escape sequences. False means it cannot show
/// them (a pre-Windows 10 console), so colour should default to off.
pub fn prepare() -> bool {
    #[cfg(windows)]
    return console::enable_ansi();
    #[cfg(not(windows))]
    true
}

/// Colour mode when the user did not ask for one. Ponies are drawn with
/// colour, so it stays on when piped (`ponysay hi > motd` should work) and
/// is only dropped for `NO_COLOR`.
pub fn auto_color() -> ColorMode {
    if env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        ColorMode::None
    } else if matches!(env::var("COLORTERM").as_deref(), Ok("truecolor" | "24bit"))
        // Windows Terminal supports 24-bit colour but does not set COLORTERM.
        || env::var_os("WT_SESSION").is_some()
    {
        ColorMode::TrueColor
    } else {
        ColorMode::Indexed
    }
}

/// Small xorshift generator seeded from the OS-randomised hasher keys.
pub struct Rng(u64);

impl Rng {
    pub fn new() -> Rng {
        let mut h = RandomState::new().build_hasher();
        h.write_u32(std::process::id());
        Rng(h.finish() | 1)
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % n as u64) as usize
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        (!items.is_empty()).then(|| &items[self.below(items.len())])
    }
}
