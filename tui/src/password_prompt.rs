//! Ask for a password on the terminal without showing what is typed
//! (`abstractcode login --account`).
//!
//! POSIX: the prompt and the answer go through `/dev/tty`, with the
//! terminal's echo turned off for the one line and restored after, so a
//! redirected stdin or stdout never carries the password. Windows: the
//! console input handle, with its echo mode turned off for the one line.
//! No terminal: an error saying to pass `--password` instead.

/// Ask `prompt` and read one line with echo off. The line ending is
/// removed; nothing else is.
pub fn ask(prompt: &str) -> Result<String, String> {
    imp::ask(prompt)
}

#[cfg(unix)]
mod imp {
    use std::io::{BufRead, BufReader, Write};

    pub fn ask(prompt: &str) -> Result<String, String> {
        let tty = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/tty")
            .map_err(|_| no_terminal())?;
        let fd = std::os::unix::io::AsRawFd::as_raw_fd(&tty);
        // SAFETY: `termios` is a plain C struct that tcgetattr fills in.
        let mut saved: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: `fd` is an open terminal descriptor owned by `tty`.
        if unsafe { libc::tcgetattr(fd, &mut saved) } != 0 {
            return Err(no_terminal());
        }
        let mut quiet = saved;
        quiet.c_lflag &= !libc::ECHO;
        quiet.c_lflag |= libc::ECHONL;
        let mut out = &tty;
        let _ = write!(out, "{prompt}");
        let _ = out.flush();
        // SAFETY: as above; `quiet` is a copy of the terminal's own settings.
        if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &quiet) } != 0 {
            return Err(no_terminal());
        }
        let mut line = String::new();
        let read = BufReader::new(&tty).read_line(&mut line);
        // SAFETY: restores the settings read above, whatever the read did.
        unsafe { libc::tcsetattr(fd, libc::TCSANOW, &saved) };
        read.map_err(|e| format!("could not read the password: {e}"))?;
        Ok(line.trim_end_matches(['\n', '\r']).to_string())
    }

    fn no_terminal() -> String {
        "there is no terminal to ask the password on: pass --password <value>".into()
    }
}

#[cfg(windows)]
mod imp {
    use std::io::{BufRead, Write};
    use windows_sys::Win32::System::Console::{
        GetConsoleMode, GetStdHandle, SetConsoleMode, ENABLE_ECHO_INPUT, STD_INPUT_HANDLE,
    };

    pub fn ask(prompt: &str) -> Result<String, String> {
        // SAFETY: GetStdHandle has no preconditions.
        let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        let mut saved = 0u32;
        // SAFETY: `handle` is this process's input handle; `saved` is a valid out pointer.
        if unsafe { GetConsoleMode(handle, &mut saved) } == 0 {
            return Err(
                "there is no console to ask the password on: pass --password <value>".into(),
            );
        }
        eprint!("{prompt}");
        let _ = std::io::stderr().flush();
        // SAFETY: as above; clears the echo bit of the console's own mode.
        unsafe { SetConsoleMode(handle, saved & !ENABLE_ECHO_INPUT) };
        let mut line = String::new();
        let read = std::io::stdin().lock().read_line(&mut line);
        // SAFETY: restores the mode read above, whatever the read did.
        unsafe { SetConsoleMode(handle, saved) };
        eprintln!();
        read.map_err(|e| format!("could not read the password: {e}"))?;
        Ok(line.trim_end_matches(['\n', '\r']).to_string())
    }
}

#[cfg(not(any(unix, windows)))]
mod imp {
    pub fn ask(_prompt: &str) -> Result<String, String> {
        Err("this system cannot hide a typed password: pass --password <value>".into())
    }
}
