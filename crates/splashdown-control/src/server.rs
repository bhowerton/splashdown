//! The app's side: accept connections, check who's calling, read one
//! request, pass it to the handler, write the reply.

use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::{Reply, Request, read_line, to_line};

/// Cap on simultaneous control-channel connections so a local client cannot
/// exhaust OS threads or pipe handles.
const MAX_CONNECTIONS: usize = 32;
static ACTIVE_CONNECTIONS: AtomicUsize = AtomicUsize::new(0);

/// Handles one request; may block (for `Listen`, until the user answers).
/// Each connection runs on its own thread.
pub type Handler = Arc<dyn Fn(Request) -> Reply + Send + Sync + 'static>;

/// Reads one request, answers it, and closes.
pub(crate) fn handle_connection<S: Read + Write>(
    mut stream: S,
    handler: &dyn Fn(Request) -> Reply,
) {
    let reply = match read_line(&mut stream) {
        Ok(Some(line)) => match Request::parse(&line) {
            Ok(request) => handler(request),
            Err(e) => Reply::error(e),
        },
        Ok(None) => return,
        Err(e) => Reply::error(format!("bad request: {e}")),
    };
    let _ = stream.write_all(to_line(&reply).as_bytes());
    let _ = stream.flush();
}

struct ConnGuard;

impl Drop for ConnGuard {
    fn drop(&mut self) {
        ACTIVE_CONNECTIONS.fetch_sub(1, Ordering::AcqRel);
    }
}

fn try_acquire_slot() -> Option<ConnGuard> {
    let mut cur = ACTIVE_CONNECTIONS.load(Ordering::Acquire);
    loop {
        if cur >= MAX_CONNECTIONS {
            return None;
        }
        match ACTIVE_CONNECTIONS.compare_exchange_weak(
            cur,
            cur + 1,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return Some(ConnGuard),
            Err(actual) => cur = actual,
        }
    }
}

fn spawn_connection(f: impl FnOnce() + Send + 'static) {
    let Some(guard) = try_acquire_slot() else {
        tracing::warn!("control: too many concurrent connections ({MAX_CONNECTIONS}); dropping");
        return;
    };
    if let Err(e) = std::thread::Builder::new()
        .name("splashdown-control-conn".into())
        .spawn(move || {
            let _guard = guard;
            f();
        })
    {
        tracing::warn!("control: couldn't start a connection thread: {e}");
    }
}

#[cfg(all(unix, test))]
pub(crate) use imp::same_user;
pub use imp::serve;

#[cfg(unix)]
mod imp {
    use std::fs;
    use std::io;
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    use std::os::unix::io::AsRawFd;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;
    use std::time::Duration;

    use super::{Handler, handle_connection, spawn_connection};
    use crate::Reply;

    /// A client gets this long to send its request.
    const READ_TIMEOUT: Duration = Duration::from_secs(5);

    /// Starts listening on the control socket, on a thread of its own.
    /// Fails if the socket can't be created, or another copy of the app
    /// is already listening.
    pub fn serve(handler: Handler) -> io::Result<()> {
        let path = crate::endpoint()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home folder"))?;
        let listener = bind(&path)?;
        std::thread::Builder::new()
            .name("splashdown-control".into())
            .spawn(move || accept_loop(listener, handler))?;
        Ok(())
    }

    fn accept_loop(listener: UnixListener, handler: Handler) {
        for stream in listener.incoming() {
            let stream = match stream {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!("control: accept failed: {e}");
                    // Out of file descriptors, say: don't spin.
                    std::thread::sleep(Duration::from_millis(200));
                    continue;
                }
            };
            if !same_user(&stream) {
                tracing::warn!("control: refused a connection from another user");
                let _ = handle_refused(stream);
                continue;
            }
            let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
            let handler = handler.clone();
            spawn_connection(move || handle_connection(stream, &*handler));
        }
    }

    fn handle_refused(mut stream: UnixStream) -> io::Result<()> {
        use std::io::Write;
        // Never let a stalled peer freeze the accept loop.
        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
        stream.write_all(crate::to_line(&Reply::error("permission denied")).as_bytes())
    }

    /// Creates the socket, readable and writable by this user only. A
    /// socket left by a copy that quit is replaced; a live one isn't.
    fn bind(path: &Path) -> io::Result<UnixListener> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        match fs::symlink_metadata(path) {
            Ok(meta) => {
                if UnixStream::connect(path).is_ok() {
                    return Err(io::Error::new(
                        io::ErrorKind::AddrInUse,
                        "another copy of Splashdown is already listening",
                    ));
                }
                if !meta.file_type().is_socket() {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        format!("{} exists and isn't a socket", path.display()),
                    ));
                }
                fs::remove_file(path)?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        // Bind under a temporary name and restrict it before renaming, so
        // the real name never has looser permissions. (The peer check
        // covers the temporary name.)
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let _ = fs::remove_file(&tmp);
        let listener = UnixListener::bind(&tmp)?;
        let placed = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))
            .and_then(|()| fs::rename(&tmp, path));
        if let Err(e) = placed {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(listener)
    }

    /// Whether the process at the other end runs as the same user as us.
    pub(crate) fn same_user(stream: &UnixStream) -> bool {
        // SAFETY: `geteuid` has no preconditions and can't fail.
        let me = unsafe { libc::geteuid() };
        peer_uid(stream).is_ok_and(|uid| uid == me)
    }

    #[cfg(not(target_os = "linux"))]
    fn peer_uid(stream: &UnixStream) -> io::Result<libc::uid_t> {
        let mut uid: libc::uid_t = 0;
        let mut gid: libc::gid_t = 0;
        // SAFETY: the descriptor is a connected Unix socket owned by
        // `stream`, which outlives the call; `uid` and `gid` are valid,
        // writable out-parameters.
        let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
        if rc == 0 {
            Ok(uid)
        } else {
            Err(io::Error::last_os_error())
        }
    }

    #[cfg(target_os = "linux")]
    fn peer_uid(stream: &UnixStream) -> io::Result<libc::uid_t> {
        let mut cred = libc::ucred {
            pid: 0,
            uid: 0,
            gid: 0,
        };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        // SAFETY: the descriptor is a connected Unix socket owned by
        // `stream`; `cred` and `len` are valid out-parameters, and `len`
        // holds the size of `cred`.
        let rc = unsafe {
            libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&raw mut cred).cast(),
                &mut len,
            )
        };
        if rc == 0 {
            Ok(cred.uid)
        } else {
            Err(io::Error::last_os_error())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn socket_is_private_and_replaces_only_stale_ones() {
            let dir = std::env::temp_dir().join(format!("sd-ctl-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            let path = dir.join("control.sock");

            let listener = bind(&path).unwrap();
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
            assert!(
                bind(&path).is_err(),
                "a live socket belongs to another copy"
            );

            // A socket left by a copy that quit is replaced.
            drop(listener);
            let listener = bind(&path).unwrap();
            let client = UnixStream::connect(&path).unwrap();
            let (server, _) = listener.accept().unwrap();
            assert!(same_user(&server) && same_user(&client));
            drop(listener);

            // Anything else at that path is left alone.
            fs::remove_file(&path).unwrap();
            fs::write(&path, "not a socket").unwrap();
            assert!(bind(&path).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "not a socket");
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::fs::File;
    use std::io::{self, Read, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
    use std::ptr;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE,
        HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::{
        ACL, ACL_REVISION, AddAccessAllowedAce, GetLengthSid, GetTokenInformation, InitializeAcl,
        InitializeSecurityDescriptor, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR,
        SetSecurityDescriptorDacl, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, PeekNamedPipe,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    use super::{Handler, MAX_CONNECTIONS, handle_connection, spawn_connection};
    use crate::pipe_name;

    /// A client gets this long to send its request (matching Unix).
    const READ_TIMEOUT: Duration = Duration::from_secs(5);

    /// Wraps a connected pipe handle so `Read` fails with `TimedOut` if the
    /// client stalls without sending its request line.
    struct TimedPipe<'a> {
        file: &'a File,
        deadline: Instant,
    }

    impl Read for TimedPipe<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let raw = self.file.as_raw_handle() as HANDLE;
            loop {
                let mut avail: u32 = 0;
                // SAFETY: `raw` is a valid connected pipe handle owned by
                // `self.file`; `avail` is a valid writable out-parameter.
                let ok = unsafe {
                    PeekNamedPipe(
                        raw,
                        ptr::null_mut(),
                        0,
                        ptr::null_mut(),
                        &mut avail,
                        ptr::null_mut(),
                    )
                };
                if ok == 0 {
                    return Err(io::Error::last_os_error());
                }
                if avail > 0 {
                    return (&*self.file).read(buf);
                }
                if Instant::now() >= self.deadline {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "client timed out sending request",
                    ));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    impl Write for TimedPipe<'_> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            (&*self.file).write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            (&*self.file).flush()
        }
    }

    /// Starts listening on the named pipe, on a thread of its own. Fails
    /// if another copy of the app already owns the pipe (`AddrInUse`, as
    /// on macOS).
    pub fn serve(handler: Handler) -> io::Result<()> {
        let first = create_instance(true).map_err(|e| {
            if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
                io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "another copy of Splashdown is already listening",
                )
            } else {
                e
            }
        })?;
        std::thread::Builder::new()
            .name("splashdown-control".into())
            .spawn(move || accept_loop(first, handler))?;
        Ok(())
    }

    fn accept_loop(first: File, handler: Handler) {
        let mut next = Some(first);
        loop {
            let pipe = match next.take().map_or_else(|| create_instance(false), Ok) {
                Ok(p) => p,
                Err(e) => {
                    tracing::warn!("control: couldn't create a pipe instance: {e}");
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    continue;
                }
            };
            // SAFETY: `pipe` owns a valid pipe handle for the whole call; a
            // null OVERLAPPED makes this a plain blocking wait.
            let connected =
                unsafe { ConnectNamedPipe(pipe.as_raw_handle() as HANDLE, ptr::null_mut()) };
            if connected == 0
                && io::Error::last_os_error().raw_os_error() != Some(ERROR_PIPE_CONNECTED as i32)
            {
                continue;
            }
            let handler = handler.clone();
            spawn_connection(move || {
                let timed = TimedPipe {
                    file: &pipe,
                    deadline: Instant::now() + READ_TIMEOUT,
                };
                handle_connection(timed, &*handler);
                let raw = pipe.as_raw_handle() as HANDLE;
                // SAFETY: `pipe` still owns the handle; flushing lets the
                // client read the reply before we disconnect it.
                unsafe {
                    FlushFileBuffers(raw);
                    DisconnectNamedPipe(raw);
                }
            });
        }
    }

    /// Builds a `SECURITY_DESCRIPTOR` with a DACL granting access only to the
    /// current process's user SID (no `Everyone` read access).
    struct OwnerOnlyDacl {
        sd: SECURITY_DESCRIPTOR,
        _acl: Vec<u8>,
        _token_buf: Vec<u8>,
    }

    impl OwnerOnlyDacl {
        fn new() -> io::Result<Self> {
            let mut token: HANDLE = ptr::null_mut();
            // SAFETY: `GetCurrentProcess()` is a pseudo-handle; `token` is a
            // valid out-parameter closed before returning.
            if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut needed: u32 = 0;
            // SAFETY: querying required buffer length for `TokenUser`.
            unsafe {
                GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut needed);
            }
            let mut token_buf = vec![0u8; needed as usize];
            // SAFETY: `token_buf` has `needed` writable bytes.
            let ok = unsafe {
                GetTokenInformation(
                    token,
                    TokenUser,
                    token_buf.as_mut_ptr().cast(),
                    needed,
                    &mut needed,
                )
            };
            // SAFETY: `token` is a valid handle from `OpenProcessToken`.
            unsafe {
                CloseHandle(token);
            }
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: `GetTokenInformation(TokenUser)` filled `token_buf` with
            // a `TOKEN_USER` struct whose `User.Sid` points inside `token_buf`.
            let sid = unsafe { (*token_buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
            // SAFETY: `sid` is a valid SID returned by `GetTokenInformation`.
            let sid_len = unsafe { GetLengthSid(sid) };
            // ACL header + ACCESS_ALLOWED_ACE header (8 bytes) + SID length.
            let acl_len = (std::mem::size_of::<ACL>() + 8 + sid_len as usize + 3) & !3;
            let mut acl = vec![0u8; acl_len];
            // SAFETY: `acl` is 4-byte aligned in size and valid writable memory.
            if unsafe { InitializeAcl(acl.as_mut_ptr().cast(), acl_len as u32, ACL_REVISION) } == 0
            {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: `acl` is initialized; `sid` is valid for `_token_buf`'s life.
            if unsafe {
                AddAccessAllowedAce(
                    acl.as_mut_ptr().cast(),
                    ACL_REVISION,
                    GENERIC_READ | GENERIC_WRITE,
                    sid,
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: `SECURITY_DESCRIPTOR` is a plain C struct initialized
            // immediately below by `InitializeSecurityDescriptor`.
            let mut sd: SECURITY_DESCRIPTOR = unsafe { std::mem::zeroed() };
            const SECURITY_DESCRIPTOR_REVISION: u32 = 1;
            // SAFETY: `sd` is valid writable memory for a security descriptor.
            if unsafe {
                InitializeSecurityDescriptor((&raw mut sd).cast(), SECURITY_DESCRIPTOR_REVISION)
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: `sd` is initialized and `acl` stays owned by `Self`.
            if unsafe { SetSecurityDescriptorDacl((&raw mut sd).cast(), 1, acl.as_ptr().cast(), 0) }
                == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self {
                sd,
                _acl: acl,
                _token_buf: token_buf,
            })
        }
    }

    fn create_instance(first: bool) -> io::Result<File> {
        let name: Vec<u16> = pipe_name().encode_utf16().chain(Some(0)).collect();
        let mut open_mode = PIPE_ACCESS_DUPLEX;
        if first {
            // Fail if someone else already created the pipe.
            open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        let mut dacl = OwnerOnlyDacl::new()?;
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: (&raw mut dacl.sd).cast(),
            bInheritHandle: 0,
        };
        // SAFETY: `name` is NUL-terminated UTF-16 and `sa`/`dacl` outlive the
        // call. The explicit DACL allows only the current user SID, and remote
        // clients are refused by `PIPE_REJECT_REMOTE_CLIENTS`.
        let handle = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                open_mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                MAX_CONNECTIONS as u32,
                4096,
                4096,
                0,
                &sa,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `handle` is a valid pipe handle that nothing else owns;
        // the `File` closes it when dropped.
        Ok(unsafe { File::from_raw_handle(handle as RawHandle) })
    }
}
