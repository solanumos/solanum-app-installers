use std::os::fd::RawFd;
use std::sync::atomic::{AtomicI32, Ordering};

use solanum_common::events;

pub const CODE: i32 = 130;
const NONE: RawFd = -1;

static ONE: u64 = 1;
static ASKED: AtomicI32 = AtomicI32::new(0);
static BELL: AtomicI32 = AtomicI32::new(NONE);

extern "C" fn asked(signal: libc::c_int) {
    ASKED.store(signal, Ordering::SeqCst);
    let bell = BELL.load(Ordering::SeqCst);
    if bell == NONE {
        return;
    }
    unsafe {
        let errno = *libc::__errno_location();
        libc::write(bell, (&raw const ONE).cast(), size_of::<u64>());
        *libc::__errno_location() = errno;
    }
}

pub fn listen() {
    let handler = asked as extern "C" fn(libc::c_int) as libc::sighandler_t;
    for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
        unsafe { libc::signal(signal, handler) };
    }
}

pub fn ring(bell: Option<RawFd>) {
    BELL.store(bell.unwrap_or(NONE), Ordering::SeqCst);
}

pub fn signalled() -> bool {
    ASKED.load(Ordering::SeqCst) != 0
}

pub fn pass_on() {
    let signal = ASKED.load(Ordering::SeqCst);
    if signal != 0 {
        unsafe {
            libc::signal(signal, libc::SIG_DFL);
            libc::raise(signal);
        }
    }
}

pub fn stopped() -> bool {
    signalled() || events::stopped()
}
