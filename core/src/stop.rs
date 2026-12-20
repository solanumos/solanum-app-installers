use std::sync::atomic::{AtomicBool, Ordering};

use solanum_common::events;

pub const CODE: i32 = 130;

static ASKED: AtomicBool = AtomicBool::new(false);

extern "C" fn asked(_: libc::c_int) {
    ASKED.store(true, Ordering::SeqCst);
}

pub fn listen() {
    let handler = asked as extern "C" fn(libc::c_int) as libc::sighandler_t;
    for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
        unsafe { libc::signal(signal, handler) };
    }
}

pub fn signalled() -> bool {
    ASKED.load(Ordering::SeqCst)
}

pub fn stopped() -> bool {
    signalled() || events::stopped()
}
