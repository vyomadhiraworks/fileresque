//! Read-only access to a raw device through `/usr/libexec/authopen`
//! (DECISION-022). macOS asks for an administrator password and hands back an
//! open descriptor; this process never gains privileges itself.

use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};

use fileresque_core::error::AppError;

use crate::sector::raw_device_path;

const AUTHOPEN: &str = "/usr/libexec/authopen";

/// Open the raw device of `disk_id` read-only. Blocks while the user answers the
/// password prompt.
///
/// # Errors
///
/// - [`AppError::Internal`] for a malformed identifier
/// - [`AppError::PermissionDenied`] if the prompt is cancelled or refused
/// - [`AppError::Io`] if the helper cannot be run
pub fn open_readonly(disk_id: &str) -> Result<File, AppError> {
    open_with(AUTHOPEN, &raw_device_path(disk_id)?)
}

fn open_with(helper: &str, path: &str) -> Result<File, AppError> {
    let (ours, theirs) = UnixStream::pair()?;
    // The `Command` is a temporary: dropping it closes our copy of `theirs`, so
    // a helper that exits without replying produces end-of-file.
    // `-o 0` is `O_RDONLY`.
    let mut child = Command::new(helper)
        .args(["-stdoutpipe", "-o", "0", path])
        .stdin(Stdio::null())
        .stdout(Stdio::from(OwnedFd::from(theirs)))
        .spawn()?;
    let received = recv_fd(&ours);
    child.wait()?;
    match received? {
        // `try_clone` marks the descriptor close-on-exec.
        Some(fd) => Ok(File::from(fd.try_clone()?)),
        None => Err(AppError::PermissionDenied(path.to_string())),
    }
}

/// Receive one descriptor sent with `SCM_RIGHTS`. `None` if the peer closed the
/// socket or sent something else.
fn recv_fd(socket: &UnixStream) -> io::Result<Option<OwnedFd>> {
    let mut byte = [0u8; 1];
    let mut iov = libc::iovec {
        iov_base: byte.as_mut_ptr().cast(),
        iov_len: byte.len(),
    };
    // u64 elements give the alignment `cmsghdr` requires.
    let mut control = [0u64; 8];
    // SAFETY: `msghdr` is plain data for which all-zero is a valid value.
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &raw mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.as_mut_ptr().cast();
    msg.msg_controllen =
        libc::socklen_t::try_from(std::mem::size_of_val(&control)).map_err(io::Error::other)?;

    loop {
        // SAFETY: `msg` points at `iov` and `control`, both live and writable for
        // the lengths given, and `socket` owns an open descriptor.
        let n = unsafe { libc::recvmsg(socket.as_raw_fd(), &raw mut msg, 0) };
        if n >= 0 {
            break;
        }
        let err = io::Error::last_os_error();
        if err.kind() != io::ErrorKind::Interrupted {
            return Err(err);
        }
    }
    Ok(take_fd(&msg))
}

/// Extract the descriptor from a message filled in by a successful `recvmsg`.
fn take_fd(msg: &libc::msghdr) -> Option<OwnedFd> {
    let fd_size = u32::try_from(std::mem::size_of::<libc::c_int>()).ok()?;
    // SAFETY: `msg` and its control buffer were filled by `recvmsg`; the header
    // is checked for null, type and length before its data is read. The data may
    // be unaligned, hence `read_unaligned`. An `SCM_RIGHTS` descriptor is new
    // and owned by nobody else, so `OwnedFd` may take it.
    unsafe {
        let cmsg = libc::CMSG_FIRSTHDR(msg);
        if cmsg.is_null()
            || (*cmsg).cmsg_level != libc::SOL_SOCKET
            || (*cmsg).cmsg_type != libc::SCM_RIGHTS
            || (*cmsg).cmsg_len < libc::CMSG_LEN(fd_size)
        {
            return None;
        }
        let fd = std::ptr::read_unaligned(libc::CMSG_DATA(cmsg).cast::<libc::c_int>());
        Some(OwnedFd::from_raw_fd(fd))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// Send `fd` over `socket` the way `authopen` does.
    fn send_fd(socket: &UnixStream, fd: libc::c_int) -> io::Result<()> {
        let mut byte = [0u8; 1];
        let mut iov = libc::iovec {
            iov_base: byte.as_mut_ptr().cast(),
            iov_len: 1,
        };
        let mut control = [0u64; 8];
        // SAFETY: all-zero is a valid `msghdr`; the control buffer is large and
        // aligned enough for one header carrying one descriptor.
        let sent = unsafe {
            let mut msg: libc::msghdr = std::mem::zeroed();
            msg.msg_iov = &raw mut iov;
            msg.msg_iovlen = 1;
            msg.msg_control = control.as_mut_ptr().cast();
            msg.msg_controllen = libc::CMSG_SPACE(4);
            let cmsg = libc::CMSG_FIRSTHDR(&raw const msg);
            (*cmsg).cmsg_level = libc::SOL_SOCKET;
            (*cmsg).cmsg_type = libc::SCM_RIGHTS;
            (*cmsg).cmsg_len = libc::CMSG_LEN(4);
            std::ptr::write_unaligned(libc::CMSG_DATA(cmsg).cast::<libc::c_int>(), fd);
            libc::sendmsg(socket.as_raw_fd(), &raw const msg, 0)
        };
        if sent < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[test]
    fn recv_fd_returns_a_usable_descriptor() -> io::Result<()> {
        let path = std::env::temp_dir().join(format!("fr_authopen_{}", std::process::id()));
        std::fs::write(&path, b"payload")?;
        let source = File::open(&path)?;
        let (a, b) = UnixStream::pair()?;
        send_fd(&a, source.as_raw_fd())?;
        let received = recv_fd(&b)?;
        std::fs::remove_file(&path)?;

        let mut text = String::new();
        // JUSTIFIED: test-only; a descriptor was just sent
        File::from(received.expect("descriptor")).read_to_string(&mut text)?;
        assert_eq!(text, "payload");
        Ok(())
    }

    #[test]
    fn recv_fd_ignores_replies_without_a_descriptor() -> io::Result<()> {
        let (mut a, b) = UnixStream::pair()?;
        a.write_all(b"x")?;
        assert!(recv_fd(&b)?.is_none(), "plain data");
        drop(a);
        assert!(recv_fd(&b)?.is_none(), "closed socket");
        Ok(())
    }

    #[test]
    fn refused_helper_is_permission_denied() {
        let result = open_with("/usr/bin/false", "/nonexistent");
        assert!(matches!(result, Err(AppError::PermissionDenied(_))));
        assert!(open_with("/nonexistent/helper", "/nonexistent").is_err());
        assert!(open_readonly("../etc").is_err());
    }
}
