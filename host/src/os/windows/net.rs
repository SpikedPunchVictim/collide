//! `AF_UNIX` stream sockets on Windows, with the names and the behaviour of `std`'s Unix ones as far as the crate uses
//! them. `std` has none on Windows.

use socket2::{Domain, SockAddr, Socket, Type};
use std::io::{self, Read, Write};
use std::mem::MaybeUninit;
use std::net::Shutdown;
use std::os::windows::io::AsRawSocket;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use windows_sys::Win32::Networking::WinSock::{
    POLLRDNORM, SOCKET, SOCKET_ERROR, WSAGetLastError, WSAIoctl, WSAPOLLFD, WSAPoll,
};

/// `SIO_AF_UNIX_GETPEERPID` of `<afunix.h>`: the pid of the process on the other end.
const SIO_AF_UNIX_GETPEERPID: u32 = 0x5800_0100;

/// How many connections wait to be accepted, as `std` asks on Unix.
const BACKLOG: i32 = 128;

fn new_socket() -> io::Result<Socket> {
    Socket::new(Domain::UNIX, Type::STREAM, None)
}

/// A connected stream socket. Its clones share one handle: the handle that Winsock makes for a duplicate is passed on to
/// every process that is started later, whatever flags it is made with, and the other end then never sees the close.
#[derive(Debug)]
pub struct UnixStream {
    socket: Arc<Socket>,
    waits: Arc<Waits>,
}

/// How long a read waits, for the socket and all its clones, as Unix has it. Winsock's own `SO_RCVTIMEO` is not used:
/// after a read that it ended, the socket is in no known state, and the reads after it never end.
#[derive(Debug, Default)]
struct Waits {
    /// In milliseconds; 0 is no limit.
    read_ms: AtomicU32,
    nonblocking: AtomicBool,
}

impl UnixStream {
    fn of(socket: Socket) -> UnixStream {
        UnixStream {
            socket: Arc::new(socket),
            waits: Arc::default(),
        }
    }

    pub fn connect(path: impl AsRef<Path>) -> io::Result<UnixStream> {
        let path = path.as_ref();
        let socket = new_socket()?;
        match socket.connect(&SockAddr::unix(path)?) {
            Ok(()) => Ok(UnixStream::of(socket)),
            // Windows says "refused" for a path that is not there, where Unix says so.
            Err(error) => Err(match std::fs::symlink_metadata(path) {
                Err(missing) if missing.kind() == io::ErrorKind::NotFound => missing,
                _ => error,
            }),
        }
    }

    /// Two sockets joined to each other. Windows has no `socketpair`, so one connects to the other in a private
    /// folder that is removed at once.
    pub fn pair() -> io::Result<(UnixStream, UnixStream)> {
        static PAIRS: AtomicU32 = AtomicU32::new(0);
        let pair = PAIRS.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("collide-{}-{pair}.s", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let joined = UnixListener::bind(&path).and_then(|listener| {
            let one = UnixStream::connect(&path)?;
            Ok((one, listener.accept()?.0))
        });
        let _ = std::fs::remove_file(&path);
        joined
    }

    pub fn try_clone(&self) -> io::Result<UnixStream> {
        Ok(UnixStream {
            socket: Arc::clone(&self.socket),
            waits: Arc::clone(&self.waits),
        })
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        if timeout.is_some_and(|wait| wait.is_zero()) {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        let ms = timeout.map_or(0, |wait| {
            i32::try_from(wait.as_millis())
                .unwrap_or(i32::MAX)
                .max(1)
                .unsigned_abs()
        });
        self.waits.read_ms.store(ms, Ordering::Relaxed);
        Ok(())
    }

    pub fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.socket.set_write_timeout(timeout)
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        self.socket.set_nonblocking(nonblocking)?;
        self.waits.nonblocking.store(nonblocking, Ordering::Relaxed);
        Ok(())
    }

    pub fn shutdown(&self, how: Shutdown) -> io::Result<()> {
        self.socket.shutdown(how)
    }

    /// The pid of the process on the other end, as it was when it connected.
    pub fn peer_pid(&self) -> io::Result<u32> {
        let (mut pid, mut written) = (0u32, 0u32);
        // SAFETY: `pid` and `written` are writable for the call, the size says what `pid` is, and the socket is open.
        let status = unsafe {
            WSAIoctl(
                self.socket.as_raw_socket() as SOCKET,
                SIO_AF_UNIX_GETPEERPID,
                std::ptr::null(),
                0,
                (&raw mut pid).cast(),
                size_of::<u32>() as u32,
                &mut written,
                std::ptr::null_mut(),
                None,
            )
        };
        if status == SOCKET_ERROR {
            // SAFETY: it takes nothing and reads this thread's last error.
            return Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }));
        }
        Ok(pid)
    }
}

/// A peer that ended without closing is a closed connection, as on Unix, where the system closes it.
fn read_from(stream: &UnixStream, buffer: &mut [u8]) -> io::Result<usize> {
    let ms = stream.waits.read_ms.load(Ordering::Relaxed);
    if ms > 0
        && !stream.waits.nonblocking.load(Ordering::Relaxed)
        && !readable(&stream.socket, Duration::from_millis(ms.into()))?
    {
        return Err(io::Error::from(io::ErrorKind::WouldBlock));
    }
    match (&*stream.socket).read(buffer) {
        Err(error) if error.kind() == io::ErrorKind::ConnectionReset => Ok(0),
        read => read,
    }
}

impl Read for UnixStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        read_from(self, buffer)
    }
}

impl Read for &UnixStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        read_from(self, buffer)
    }
}

impl Write for UnixStream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (&*self.socket).write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Write for &UnixStream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (&*self.socket).write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl UnixStream {
    /// Whether bytes wait to be read, without taking them.
    pub fn peek(&self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut seen = vec![MaybeUninit::uninit(); buffer.len()];
        let len = self.socket.peek(&mut seen)?;
        for (to, from) in buffer.iter_mut().zip(&seen[..len]) {
            // SAFETY: the call filled the first `len` bytes.
            *to = unsafe { from.assume_init() };
        }
        Ok(len)
    }
}

/// A socket that listens at a path. Its clones share one handle, as those of [`UnixStream`] do.
#[derive(Debug)]
pub struct UnixListener(Arc<Socket>);

impl UnixListener {
    pub fn bind(path: impl AsRef<Path>) -> io::Result<UnixListener> {
        let socket = new_socket()?;
        socket.bind(&SockAddr::unix(path)?)?;
        socket.listen(BACKLOG)?;
        Ok(UnixListener(Arc::new(socket)))
    }

    pub fn accept(&self) -> io::Result<(UnixStream, SockAddr)> {
        let (socket, address) = self.0.accept()?;
        // An accepted socket takes the listener's mode on Windows. It blocks here, as on Linux.
        socket.set_nonblocking(false)?;
        Ok((UnixStream::of(socket), address))
    }

    pub fn incoming(&self) -> impl Iterator<Item = io::Result<UnixStream>> + '_ {
        std::iter::repeat_with(|| self.accept().map(|(stream, _)| stream))
    }

    pub fn try_clone(&self) -> io::Result<UnixListener> {
        Ok(UnixListener(Arc::clone(&self.0)))
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        self.0.set_nonblocking(nonblocking)
    }
}

/// Waits up to `wait` for a connection on `listener`. `false` when none came.
pub fn wait_for_connection(listener: &UnixListener, wait: Duration) -> bool {
    readable(&listener.0, wait).unwrap_or_else(|_| {
        std::thread::sleep(wait);
        false
    })
}

/// Waits up to `wait` for something to read or accept on `socket`, or for its end. `false` when nothing came.
fn readable(socket: &Socket, wait: Duration) -> io::Result<bool> {
    let mut poll = WSAPOLLFD {
        fd: socket.as_raw_socket() as SOCKET,
        events: POLLRDNORM,
        revents: 0,
    };
    let wait_ms = i32::try_from(wait.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: `poll` is one entry that lives for the call, and the count says so.
    let ready = unsafe { WSAPoll(&mut poll, 1, wait_ms) };
    if ready == SOCKET_ERROR {
        // SAFETY: reads this thread's last error.
        return Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }));
    }
    Ok(ready > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_that_timed_out_leaves_the_socket_as_it_was() {
        let (one, mut two) = UnixStream::pair().unwrap();
        let mut reader = one.try_clone().unwrap();
        one.set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let mut buffer = [0; 8];
        for _ in 0..3 {
            let error = reader.read(&mut buffer).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        }
        two.write_all(b"late").unwrap();
        assert_eq!(reader.read(&mut buffer).unwrap(), 4);
        assert!(reader.read(&mut buffer).is_err(), "nothing more came");
        drop(two);
        assert_eq!(reader.read(&mut buffer).unwrap(), 0, "the end is seen");
    }
    #[test]
    fn a_process_started_later_does_not_keep_a_closed_socket_open() {
        let (one, mut two) = UnixStream::pair().unwrap();
        let clone = one.try_clone().unwrap();
        let mut ping = std::process::Command::new(r"C:\Windows\System32\ping.exe");
        ping.args(["-n", "20", "127.0.0.1"])
            .stdout(std::process::Stdio::null());
        let mut child = crate::os::process::spawn_detached(&mut ping).unwrap();
        drop((one, clone));
        two.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let read = two.read(&mut [0; 8]);
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(read.unwrap(), 0, "the end is seen");
    }
}
