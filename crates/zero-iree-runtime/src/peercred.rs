use std::io;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::ffi::c_void;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnixPeerCredentials {
    pub pid: i32,
    pub uid: u32,
    pub gid: u32,
}

#[repr(C)]
struct UCred {
    pid: i32,
    uid: u32,
    gid: u32,
}

extern "C" {
    fn getsockopt(
        socket: i32,
        level: i32,
        option: i32,
        value: *mut c_void,
        length: *mut u32,
    ) -> i32;
    fn getuid() -> u32;
    fn getppid() -> i32;
}

pub fn unix_peer_credentials(stream: &UnixStream) -> Result<UnixPeerCredentials, String> {
    let mut credentials = std::mem::MaybeUninit::<UCred>::uninit();
    let mut length = std::mem::size_of::<UCred>() as u32;
    let status = unsafe {
        getsockopt(
            stream.as_raw_fd(),
            1,  // SOL_SOCKET
            17, // SO_PEERCRED on Linux
            credentials.as_mut_ptr().cast(),
            &mut length,
        )
    };
    if status != 0 {
        return Err(format!(
            "SO_PEERCRED failed: {}",
            io::Error::last_os_error()
        ));
    }
    if length as usize != std::mem::size_of::<UCred>() {
        return Err("SO_PEERCRED returned an unexpected structure size".into());
    }
    let credentials = unsafe { credentials.assume_init() };
    Ok(UnixPeerCredentials {
        pid: credentials.pid,
        uid: credentials.uid,
        gid: credentials.gid,
    })
}

pub fn unix_current_uid() -> u32 {
    unsafe { getuid() }
}

pub fn unix_parent_pid() -> i32 {
    unsafe { getppid() }
}
