//! Terminal queries: width, colour capability, randomness.

use std::env;
use std::hash::{BuildHasher, Hasher, RandomState};

use crate::ansi::ColorMode;

#[cfg(unix)]
fn ioctl_width() -> Option<usize> {
    use std::ffi::{c_int, c_ulong};

    #[repr(C)]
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

#[cfg(not(unix))]
fn ioctl_width() -> Option<usize> {
    None
}

/// Width of the attached terminal, if any.
pub fn width() -> Option<usize> {
    ioctl_width().or_else(|| env::var("COLUMNS").ok()?.parse().ok().filter(|&w| w > 0))
}

/// Colour mode when the user did not ask for one. Ponies are drawn with
/// colour, so it stays on when piped (`ponysay hi > motd` should work) and
/// is only dropped for `NO_COLOR`.
pub fn auto_color() -> ColorMode {
    if env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        ColorMode::None
    } else if matches!(env::var("COLORTERM").as_deref(), Ok("truecolor" | "24bit")) {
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
