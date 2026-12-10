//! Non-blocking local IPC transport for `RL_SESSION` (`SPEC.md` v1):
//! - Unix domain sockets on Unix
//! - Windows named pipes (`\\.\pipe\...`, auto-prefixed if omitted) on Windows
//! - Localhost TCP (`tcp:<port>:<key>` on `127.0.0.1`) on all platforms (Android / `fake_launcher.py --tcp`)

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};

/// A non-blocking byte stream to RecompLauncher.
pub trait Pipe: Send {
    /// Attempts to read available bytes without blocking. Returns `ErrorKind::WouldBlock` when empty.
    fn read_nb(&mut self, buf: &mut [u8]) -> io::Result<usize>;
    /// Attempts to write bytes without blocking. Returns `ErrorKind::WouldBlock` when the peer buffer is full.
    fn write_nb(&mut self, data: &[u8]) -> io::Result<usize>;
}

/// Connector factory so tests can inject an in-memory or local-socket pipe.
pub trait Connector: Send {
    /// Opens a fresh non-blocking connection to the target endpoint.
    ///
    /// When `wait_busy` is `true` (initial connect at startup), Windows named pipes briefly wait on
    /// `ERROR_PIPE_BUSY` (`SPEC.md`); reconnects always pass `false` so gameplay never stalls.
    fn connect(&mut self, wait_busy: bool) -> io::Result<Box<dyn Pipe>>;
}

/// System connector using `RL_SESSION` (Unix socket, Windows named pipe, or `tcp:<port>:<key>`).
pub struct SystemConnector {
    endpoint: String,
}

impl SystemConnector {
    /// Creates a connector for the `RL_SESSION` value provided by RecompLauncher.
    #[must_use]
    pub fn new(endpoint: String) -> Self {
        Self { endpoint }
    }
}

impl Connector for SystemConnector {
    fn connect(&mut self, wait_busy: bool) -> io::Result<Box<dyn Pipe>> {
        if let Some(spec) = self.endpoint.strip_prefix("tcp:") {
            return connect_tcp(spec);
        }
        connect_system(&self.endpoint, wait_busy)
    }
}

struct TcpPipe(TcpStream);

impl Pipe for TcpPipe {
    fn read_nb(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }

    fn write_nb(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.write(data)
    }
}

/// Connects to `127.0.0.1:<port>` and writes `<key>\n` as the first line (`SPEC.md` TCP channel).
fn connect_tcp(spec: &str) -> io::Result<Box<dyn Pipe>> {
    let Some((port_str, key)) = spec.split_once(':') else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid tcp RL_SESSION format"));
    };
    let port: u16 = port_str
        .parse()
        .ok()
        .filter(|&p| p > 0)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid tcp RL_SESSION port"))?;
    if key.is_empty() || key.len() > 128 || key.contains(['\n', '\r']) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid tcp RL_SESSION key"));
    }
    let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    let mut stream = TcpStream::connect(addr)?;
    stream.write_all(key.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.set_nonblocking(true)?;
    Ok(Box::new(TcpPipe(stream)))
}

#[cfg(unix)]
fn connect_system(endpoint: &str, _wait_busy: bool) -> io::Result<Box<dyn Pipe>> {
    use std::os::unix::net::UnixStream;

    struct UnixPipe(UnixStream);

    impl Pipe for UnixPipe {
        fn read_nb(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }

        fn write_nb(&mut self, data: &[u8]) -> io::Result<usize> {
            self.0.write(data)
        }
    }

    let stream = UnixStream::connect(endpoint)?;
    stream.set_nonblocking(true)?;
    Ok(Box::new(UnixPipe(stream)))
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn connect_system(endpoint: &str, wait_busy: bool) -> io::Result<Box<dyn Pipe>> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    type Handle = *mut core::ffi::c_void;
    const INVALID_HANDLE_VALUE: Handle = (-1_isize) as Handle;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;
    const PIPE_READMODE_BYTE: u32 = 0x0000_0000;
    const PIPE_NOWAIT: u32 = 0x0000_0001;
    const ERROR_PIPE_BUSY: i32 = 231;
    const ERROR_NO_DATA: i32 = 232;
    const ERROR_PIPE_LISTENING: i32 = 536;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            sec: *const core::ffi::c_void,
            disp: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn WaitNamedPipeW(name: *const u16, timeout_ms: u32) -> i32;
        fn SetNamedPipeHandleState(pipe: Handle, mode: *const u32, max_count: *const u32, timeout: *const u32) -> i32;
        fn PeekNamedPipe(
            pipe: Handle,
            buf: *mut core::ffi::c_void,
            size: u32,
            read: *mut u32,
            avail: *mut u32,
            left: *mut u32,
        ) -> i32;
        fn ReadFile(
            file: Handle,
            buf: *mut u8,
            to_read: u32,
            read: *mut u32,
            overlapped: *mut core::ffi::c_void,
        ) -> i32;
        fn WriteFile(
            file: Handle,
            buf: *const u8,
            to_write: u32,
            written: *mut u32,
            overlapped: *mut core::ffi::c_void,
        ) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    struct WinPipe(Handle);

    // SAFETY: Win32 file/pipe handles are safe to move across threads (single owner, closed on Drop).
    unsafe impl Send for WinPipe {}

    impl Drop for WinPipe {
        fn drop(&mut self) {
            // SAFETY: `self.0` is a valid open handle returned by `CreateFileW`.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    impl Pipe for WinPipe {
        fn read_nb(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let mut avail = 0u32;
            // SAFETY: `self.0` is a valid pipe handle; `avail` points to a local u32.
            let ok = unsafe {
                PeekNamedPipe(
                    self.0,
                    core::ptr::null_mut(),
                    0,
                    core::ptr::null_mut(),
                    &mut avail,
                    core::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            if avail == 0 {
                return Err(io::Error::from(io::ErrorKind::WouldBlock));
            }
            let want = buf.len().min(avail as usize).min(u32::MAX as usize) as u32;
            let mut got = 0u32;
            // SAFETY: `buf` has at least `want` writable bytes and `self.0` is valid.
            let ok = unsafe { ReadFile(self.0, buf.as_mut_ptr(), want, &mut got, core::ptr::null_mut()) };
            if ok == 0 {
                let err = io::Error::last_os_error();
                if matches!(err.raw_os_error(), Some(ERROR_NO_DATA | ERROR_PIPE_LISTENING)) {
                    return Err(io::Error::from(io::ErrorKind::WouldBlock));
                }
                return Err(err);
            }
            Ok(got as usize)
        }

        fn write_nb(&mut self, data: &[u8]) -> io::Result<usize> {
            let len = data.len().min(u32::MAX as usize) as u32;
            let mut written = 0u32;
            // SAFETY: `data` has at least `len` readable bytes and `self.0` is valid.
            let ok = unsafe { WriteFile(self.0, data.as_ptr(), len, &mut written, core::ptr::null_mut()) };
            if ok == 0 {
                let err = io::Error::last_os_error();
                if matches!(err.raw_os_error(), Some(ERROR_NO_DATA | ERROR_PIPE_LISTENING)) {
                    return Err(io::Error::from(io::ErrorKind::WouldBlock));
                }
                return Err(err);
            }
            if written == 0 && !data.is_empty() {
                return Err(io::Error::from(io::ErrorKind::WouldBlock));
            }
            Ok(written as usize)
        }
    }

    let full_name =
        if endpoint.starts_with(r"\\.\pipe\") { endpoint.to_owned() } else { format!(r"\\.\pipe\{endpoint}") };
    let wide: Vec<u16> = OsStr::new(&full_name).encode_wide().chain(core::iter::once(0)).collect();
    let max_tries = if wait_busy { 4 } else { 1 };
    let mut handle = INVALID_HANDLE_VALUE;
    for _ in 0..max_tries {
        // SAFETY: `wide` is NUL-terminated UTF-16.
        handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                core::ptr::null(),
                OPEN_EXISTING,
                0,
                core::ptr::null_mut(),
            )
        };
        if handle != INVALID_HANDLE_VALUE {
            break;
        }
        let err = io::Error::last_os_error();
        if !wait_busy || err.raw_os_error() != Some(ERROR_PIPE_BUSY) {
            return Err(err);
        }
        // SAFETY: `wide` is NUL-terminated UTF-16.
        if unsafe { WaitNamedPipeW(wide.as_ptr(), 1000) } == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let pipe = WinPipe(handle);
    let mode = PIPE_READMODE_BYTE | PIPE_NOWAIT;
    // SAFETY: `pipe.0` is valid and `mode` points to a local u32.
    let _ = unsafe { SetNamedPipeHandleState(pipe.0, &mode, core::ptr::null(), core::ptr::null()) };
    Ok(Box::new(pipe))
}

#[cfg(not(any(unix, windows)))]
fn connect_system(_endpoint: &str, _wait_busy: bool) -> io::Result<Box<dyn Pipe>> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "RecompLauncher IPC is unsupported on this OS"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead as _;
    use std::net::TcpListener;

    #[test]
    fn tcp_connector_authenticates_with_key_line() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = io::BufReader::new(stream);
            let mut key = String::new();
            reader.read_line(&mut key).unwrap();
            let mut hello = String::new();
            reader.read_line(&mut hello).unwrap();
            (key, hello)
        });

        let mut connector = SystemConnector::new(format!("tcp:{port}:secret-session-key"));
        let mut pipe = connector.connect(true).unwrap();
        pipe.write_nb(b"{\"t\":\"hello\"}\n").unwrap();
        drop(pipe);

        let (key, hello) = server.join().unwrap();
        assert_eq!(key, "secret-session-key\n");
        assert_eq!(hello, "{\"t\":\"hello\"}\n");
    }

    #[test]
    fn tcp_connector_rejects_malformed_specs() {
        assert!(connect_tcp("notaport:key").is_err());
        assert!(connect_tcp("0:key").is_err());
        assert!(connect_tcp("12345:").is_err());
        assert!(connect_tcp("12345:bad\nkey").is_err());
    }
}
