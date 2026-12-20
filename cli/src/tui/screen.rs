use std::fs::OpenOptions;
use std::io::{self, Stdout};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crossterm::event::{self, Event, KeyEvent, KeyEventKind};
use crossterm::terminal::{Clear, ClearType};
use crossterm::{cursor, execute};
use ratatui::backend::CrosstermBackend;
use ratatui::{Frame, Terminal};
use software_core::stop;
use solanum_common::tui;

use super::text::{clean, console};

const GONE: libc::c_short = libc::POLLHUP | libc::POLLERR | libc::POLLNVAL;
static ONE: u64 = 1;

#[derive(Clone)]
pub struct Bell(Arc<OwnedFd>);

pub struct Screen {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    bell: Bell,
    _kit: tui::Screen,
}

fn polled(fd: RawFd) -> libc::pollfd {
    libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    }
}

fn gone() -> bool {
    let mut terminal = polled(libc::STDIN_FILENO);
    unsafe { libc::poll(&mut terminal, 1, 0) };
    terminal.revents & GONE != 0
}

fn silence() {
    let null = OpenOptions::new().write(true).open("/dev/null");
    for fd in [libc::STDOUT_FILENO, libc::STDERR_FILENO] {
        if let Ok(null) = &null {
            unsafe { libc::dup2(null.as_raw_fd(), fd) };
        }
    }
}

fn wipe() {
    if console() {
        let _ = execute!(io::stdout(), Clear(ClearType::All), cursor::MoveTo(0, 0));
    }
}

impl Bell {
    pub fn new() -> io::Result<Bell> {
        let bell = unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
        match bell {
            ..0 => Err(io::Error::last_os_error()),
            bell => Ok(Bell(Arc::new(unsafe { OwnedFd::from_raw_fd(bell) }))),
        }
    }

    fn fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }

    pub fn ring(&self) {
        unsafe { libc::write(self.fd(), (&raw const ONE).cast(), size_of::<u64>()) };
    }

    fn hush(&self) {
        let mut rung = 0u64;
        unsafe { libc::read(self.fd(), (&raw mut rung).cast(), size_of::<u64>()) };
    }
}

impl Screen {
    pub fn start(bell: Bell) -> io::Result<Screen> {
        let kit = tui::Screen::start()?;
        stop::listen();
        stop::ring(Some(bell.fd()));
        Ok(Screen {
            terminal: Terminal::new(CrosstermBackend::new(io::stdout()))?,
            bell,
            _kit: kit,
        })
    }

    pub fn draw(&mut self, paint: impl FnOnce(&mut Frame)) -> io::Result<()> {
        self.terminal.draw(|frame| {
            paint(frame);
            clean(frame.buffer_mut());
        })?;
        Ok(())
    }

    pub fn wait(&self, limit: Option<Duration>) -> bool {
        let mut both = [polled(libc::STDIN_FILENO), polled(self.bell.fd())];
        let limit = limit.map_or(-1, |limit| limit.as_millis().min(60_000) as libc::c_int);
        unsafe { libc::poll(both.as_mut_ptr(), 2, limit) };
        self.bell.hush();
        both[0].revents & GONE == 0
    }

    pub fn key(&self) -> io::Result<Option<KeyEvent>> {
        while event::poll(Duration::ZERO)? {
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => return Ok(Some(key)),
                _ => {}
            }
        }
        Ok(None)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        stop::ring(None);
        if gone() {
            return silence();
        }
        if !thread::panicking() {
            wipe();
        }
    }
}
