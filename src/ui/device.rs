//! Drawing on another terminal device, such as the console `/dev/tty1`, from a shell on a different
//! one (`--tty`, `--dev-colors`).
//!
//! crossterm puts the terminal in raw mode and reads the keys on the standard input when it is a
//! terminal, but always asks the size of the controlling terminal, the shell `satop` was started
//! from. So the device takes the place of the standard output, and of the standard input when it
//! can be read, and [`DeviceBackend`] asks the device for its size. With no terminal at all
//! (`--maxiterations` from cron or a service), [`DeviceBackend::detached`] draws on the standard
//! output at [`DETACHED_SIZE`].

use std::fs::{File, OpenOptions};
use std::io::{self, Stdout};
use std::os::unix::fs::FileTypeExt;
use std::path::Path;

use ratatui::backend::{Backend, ClearType, CrosstermBackend, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};

/// Size used when a terminal does not report one (a serial line reports 0x0).
pub const FALLBACK_SIZE: (u16, u16) = (80, 24);

/// Size drawn with no terminal to ask: the console of a node, 800x600 pixels in a font of 8x16.
pub const DETACHED_SIZE: (u16, u16) = (100, 37);

#[derive(Debug)]
pub struct Tty {
    pub file: File,
    /// Whether it was opened for reading too, so its keyboard can be read.
    pub readable: bool,
}

/// Opens the terminal `path`, for reading and writing or, failing that, for writing only: the `tty`
/// group may write to a console but not read it. Anything but a terminal device is refused before
/// it is opened, so a file is never written.
pub fn open_tty(path: &Path) -> io::Result<Tty> {
    let not_a_terminal = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a terminal device", path.display()),
        )
    };
    let with_path =
        |e: io::Error| io::Error::new(e.kind(), format!("cannot open {}: {e}", path.display()));
    if !std::fs::metadata(path)
        .map_err(with_path)?
        .file_type()
        .is_char_device()
    {
        return Err(not_a_terminal());
    }
    let (file, readable) = match OpenOptions::new().read(true).write(true).open(path) {
        Ok(file) => (file, true),
        Err(_) => (
            OpenOptions::new()
                .write(true)
                .open(path)
                .map_err(with_path)?,
            false,
        ),
    };
    if !rustix::termios::isatty(&file) {
        return Err(not_a_terminal());
    }
    Ok(Tty { file, readable })
}

/// Columns and rows of the terminal `file`, [`FALLBACK_SIZE`] when it does not report them.
pub fn tty_size(file: &File) -> (u16, u16) {
    match rustix::termios::tcgetwinsize(file) {
        Ok(size) if size.ws_col > 0 && size.ws_row > 0 => (size.ws_col, size.ws_row),
        _ => FALLBACK_SIZE,
    }
}

/// Whether `path` is a virtual console of Linux, `/dev/tty1`, `/dev/tty12`: its font lacks some
/// glyphs, as with `TERM=linux`.
pub fn is_virtual_console(path: &Path) -> bool {
    path.to_str()
        .and_then(|p| p.strip_prefix("/dev/tty"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Puts `tty` in the place of the standard output, and of the standard input when it can be read,
/// so that crossterm draws on it, sets it in raw mode and reads its keys. Without reading, the keys
/// come from the standard input as before, such as the remote shell.
pub fn redirect_stdio(tty: &Tty) -> io::Result<()> {
    if tty.readable {
        rustix::stdio::dup2_stdin(&tty.file)?;
    }
    rustix::stdio::dup2_stdout(&tty.file)?;
    Ok(())
}

/// The crossterm backend on the standard output, with the size of the terminal device it was
/// redirected to, or [`DETACHED_SIZE`] without one.
pub struct DeviceBackend {
    inner: CrosstermBackend<Stdout>,
    device: Option<File>,
}

impl DeviceBackend {
    pub fn new(device: File) -> Self {
        Self {
            inner: CrosstermBackend::new(io::stdout()),
            device: Some(device),
        }
    }

    /// On the standard output with no terminal, at [`DETACHED_SIZE`].
    pub fn detached() -> Self {
        Self {
            inner: CrosstermBackend::new(io::stdout()),
            device: None,
        }
    }
}

impl Backend for DeviceBackend {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        self.inner.draw(content)
    }

    fn append_lines(&mut self, n: u16) -> io::Result<()> {
        self.inner.append_lines(n)
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.inner.hide_cursor()
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.inner.show_cursor()
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        self.inner.get_cursor_position()
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        self.inner.set_cursor_position(position)
    }

    fn clear(&mut self) -> io::Result<()> {
        self.inner.clear()
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        self.inner.clear_region(clear_type)
    }

    fn size(&self) -> io::Result<Size> {
        let (width, height) = self.device.as_ref().map_or(DETACHED_SIZE, tty_size);
        Ok(Size { width, height })
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        Ok(WindowSize {
            columns_rows: self.size()?,
            pixels: Size::default(),
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Backend::flush(&mut self.inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_terminal_devices_are_opened() {
        let dir = crate::test_util::TempDir::new("tty");
        let file = dir.file("notes", "keep me");
        let error = open_tty(&file).unwrap_err();
        assert!(
            error.to_string().ends_with("is not a terminal device"),
            "{error}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep me");
        // A device that is not a terminal.
        let error = open_tty(Path::new("/dev/null")).unwrap_err();
        assert!(
            error.to_string().ends_with("is not a terminal device"),
            "{error}"
        );
        let error = open_tty(&dir.path().join("missing")).unwrap_err();
        assert!(error.to_string().starts_with("cannot open "), "{error}");
    }

    #[test]
    fn detached_has_the_size_of_a_console() {
        let size = DeviceBackend::detached().size().unwrap();
        assert_eq!((size.width, size.height), (100, 37));
    }

    #[test]
    fn virtual_consoles() {
        for path in ["/dev/tty0", "/dev/tty1", "/dev/tty12"] {
            assert!(is_virtual_console(Path::new(path)), "{path}");
        }
        for path in [
            "/dev/tty",
            "/dev/ttyS0",
            "/dev/ttyUSB0",
            "/dev/pts/3",
            "tty1",
        ] {
            assert!(!is_virtual_console(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn a_file_has_no_size() {
        let dir = crate::test_util::TempDir::new("tty-size");
        let file = File::open(dir.file("plain", "")).unwrap();
        assert_eq!(tty_size(&file), FALLBACK_SIZE);
    }
}
