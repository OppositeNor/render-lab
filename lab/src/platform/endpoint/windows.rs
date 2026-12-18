//! Named pipes: `\\.\pipe\render-lab-<SID>-<pid>-<nonce>`, a security descriptor that grants this user alone (the
//! pipe's listener refuses remote clients by default), and the peer's user from its process token.

use super::Peer;
use interprocess::local_socket::{ListenerOptions, PeerCreds, Stream};
use interprocess::os::windows::local_socket::ListenerOptionsExt;
use interprocess::os::windows::security_descriptor::SecurityDescriptor;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{
    EqualSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::IO::CancelIoEx;
use windows_sys::Win32::System::Pipes::DisconnectNamedPipe;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

pub fn name_for_pid(pid: u32) -> io::Result<String> {
    // The nonce keeps another local user from guessing the name and binding it first.
    let nonce = RandomState::new().build_hasher().finish();
    Ok(format!(
        r"\\.\pipe\render-lab-{}-{pid}-{nonce:016x}",
        my_sid()?
    ))
}

/// A pipe needs no folder.
pub fn prepare(_name: &super::EndpointName) -> io::Result<()> {
    Ok(())
}

/// Full access for this user and no one else (a protected DACL inherits nothing).
pub fn secure(options: ListenerOptions<'_>) -> io::Result<ListenerOptions<'_>> {
    let sddl = format!("D:P(A;;GA;;;{})", my_sid()?);
    let wide = widestring::U16CString::from_str(&sddl)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    Ok(options.security_descriptor(SecurityDescriptor::deserialize(&wide)?))
}

/// The pipe took its security descriptor when it was made.
pub fn bound(_name: &super::EndpointName) -> io::Result<()> {
    Ok(())
}

/// A pipe has no backlog to set.
pub fn listening(_listener: &interprocess::local_socket::Listener) -> io::Result<()> {
    Ok(())
}

/// The most clients waiting to be accepted: `interprocess` keeps one pipe instance ready, and a client that finds
/// it taken waits on its own side until the next one is created.
pub const MOST_WAITING: usize = 1;

/// A pipe instance the listener accepts is already blocking.
pub fn accepted(_stream: &Stream) -> io::Result<()> {
    Ok(())
}

/// A pipe's server reads what its client wrote before it learns the client closed: it cannot tell sooner.
pub fn peer_gone(_stream: &Stream) -> bool {
    false
}

pub fn peer(creds: &PeerCreds) -> io::Result<Peer> {
    let pid = creds.pid();
    let same_user = match pid {
        Some(pid) => same_user(pid)?,
        None => false,
    };
    Ok(Peer { pid, same_user })
}

/// Waits until the client has received what has been written. `local_socket::Stream`'s own `Write::flush` is a
/// no-op on Windows, and a pipe disconnected with unread data discards it, so a line sent just before `close`
/// would otherwise be lost.
pub fn flush(stream: &Stream) -> io::Result<()> {
    let Stream::NamedPipe(pipe) = stream;
    pipe.inner().flush()
}

pub fn close(stream: &Stream) {
    let Stream::NamedPipe(pipe) = stream;
    let handle = pipe.inner().as_handle().as_raw_handle() as HANDLE;
    // SAFETY: the handle is the stream's and stays open while `stream` lives; cancelling its I/O wakes a blocked
    // read, and disconnecting (the server's end) closes the client's.
    unsafe {
        CancelIoEx(handle, std::ptr::null());
        DisconnectNamedPipe(handle);
    }
}

/// A process's or this process's token, closed when dropped.
struct Token(HANDLE);

impl Token {
    fn of_process(process: HANDLE) -> io::Result<Token> {
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: `process` is a live handle with query rights; `token` receives the opened token.
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Token(token))
    }

    fn mine() -> io::Result<Token> {
        // SAFETY: the pseudo-handle of this process needs no closing.
        Token::of_process(unsafe { GetCurrentProcess() })
    }

    /// The token's `TOKEN_USER`, in a buffer that holds the SID it points into.
    fn user(&self) -> io::Result<Vec<u64>> {
        let mut length = 0u32;
        // SAFETY: a null buffer asks for the length only.
        unsafe { GetTokenInformation(self.0, TokenUser, std::ptr::null_mut(), 0, &mut length) };
        let mut buffer = vec![0u64; (length as usize).div_ceil(8).max(1)];
        // SAFETY: `buffer` holds `length` bytes, aligned for `TOKEN_USER`.
        let got = unsafe {
            GetTokenInformation(
                self.0,
                TokenUser,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 8) as u32,
                &mut length,
            )
        };
        if got == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(buffer)
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: the token opened above, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// The SID inside a `TOKEN_USER` buffer.
fn sid_of(user: &[u64]) -> *mut core::ffi::c_void {
    // SAFETY: the buffer holds a `TOKEN_USER` that `GetTokenInformation` wrote.
    unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid }
}

/// This user's SID as text (`S-1-5-21-…`).
fn my_sid() -> io::Result<String> {
    let user = Token::mine()?.user()?;
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: the SID lives in `user`; `text` receives a string the system allocates, freed below.
    if unsafe { ConvertSidToStringSidW(sid_of(&user), &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `text` is a NUL-terminated wide string.
    let length = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
    let sid = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) });
    // SAFETY: the string `ConvertSidToStringSidW` allocated, freed once.
    unsafe { LocalFree(text as HLOCAL) };
    Ok(sid)
}

/// Whether process `pid` runs as this user.
fn same_user(pid: u32) -> io::Result<bool> {
    // SAFETY: opening a process by id takes no pointers; the handle is closed below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    let theirs = Token::of_process(process).and_then(|token| token.user());
    // SAFETY: the handle opened above, closed once.
    unsafe { CloseHandle(process) };
    let (theirs, mine) = (theirs?, Token::mine()?.user()?);
    // SAFETY: both SIDs live in their buffers.
    Ok(unsafe { EqualSid(sid_of(&theirs), sid_of(&mine)) } != 0)
}
