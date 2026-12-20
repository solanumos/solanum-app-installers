use std::io::{self, BufRead, IsTerminal, Write};
use std::mem::MaybeUninit;

use software_core::stop;
use solanum_common::status::Status;
use solanum_common::words::t;

const CLEAR: &str = "\r\x1b[2K";
const PAUSE: libc::c_int = 100;

pub struct Echo(Option<libc::termios>);

pub struct Shown {
    live: bool,
    moving: bool,
}

impl Echo {
    pub fn keep() -> Echo {
        let mut kept = MaybeUninit::<libc::termios>::uninit();
        let read = unsafe { libc::tcgetattr(libc::STDIN_FILENO, kept.as_mut_ptr()) } == 0;
        Echo(read.then(|| unsafe { kept.assume_init() }))
    }
}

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

pub fn square(status: Status) -> &'static str {
    match status.square() {
        "▓" => "■",
        square => square,
    }
}

pub fn marked(status: Status, text: &str) -> String {
    format!("{} {:<5} {text}", square(status), status.caps())
}

impl Shown {
    pub fn new() -> Shown {
        Shown {
            live: io::stdout().is_terminal(),
            moving: false,
        }
    }

    pub fn clear(&mut self) {
        if std::mem::take(&mut self.moving) {
            print!("{CLEAR}");
            let _ = io::stdout().flush();
        }
    }

    pub fn line(&mut self, status: Status, text: &str) {
        self.clear();
        match status {
            Status::Fail | Status::Warn => eprintln!("{}", marked(status, text)),
            _ => println!("{}", marked(status, text)),
        }
    }

    pub fn note(&mut self, text: &str) {
        self.clear();
        println!("        {text}");
    }

    pub fn heading(&mut self, text: &str) {
        self.clear();
        println!("{text}");
    }

    pub fn moved(&mut self, text: &str, percent: u64) {
        if !self.live {
            return;
        }
        let text = format!("{percent:>3} %  {text}");
        print!("{CLEAR}{}", marked(Status::Running, &text));
        let _ = io::stdout().flush();
        self.moving = true;
    }
}

fn ready() -> bool {
    let mut input = libc::pollfd {
        fd: libc::STDIN_FILENO,
        events: libc::POLLIN,
        revents: 0,
    };
    unsafe { libc::poll(&mut input, 1, PAUSE) > 0 }
}

pub fn left() -> String {
    let back = match io::stdin().is_terminal() {
        true => "Nothing changed",
        false => "Nothing changed, since there's no one to ask. --yes goes ahead without asking",
    };
    t(back, &[])
}

pub fn agreed(question: &str) -> bool {
    if !io::stdin().is_terminal() {
        return false;
    }
    print!("{question} [y/N] ");
    let _ = io::stdout().flush();
    while !ready() {
        if stop::signalled() {
            println!();
            return false;
        }
    }
    let mut line = String::new();
    let read = io::stdin().lock().read_line(&mut line);
    read.is_ok() && matches!(line.trim().to_lowercase().as_str(), "y" | "yes")
}
