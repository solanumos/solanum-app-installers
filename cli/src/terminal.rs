pub struct Echo(Option<libc::termios>);

impl Echo {}

impl Drop for Echo {
    fn drop(&mut self) {
        if let Some(kept) = &self.0 {
            unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, kept) };
        }
    }
}

pub fn end_with_pipe(ends: bool) {
    let way = match ends {
        true => libc::SIG_DFL,
        false => libc::SIG_IGN,
    };
    unsafe { libc::signal(libc::SIGPIPE, way) };
}
