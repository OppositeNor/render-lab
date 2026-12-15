//! An exclusive lock on a file, held while its `FileLock` lives, so two processes do not do the same work at once:
//! `flock` on Unix, `LockFileEx` on Windows. The lock is advisory: it only keeps out others that take it too.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// The lock on a file, released when this is dropped (the file is closed).
pub struct FileLock {
    _file: File,
}

impl FileLock {
    /// Locks `path` (made when missing) for this process, waiting while another holds it.
    pub fn exclusive(path: &Path) -> io::Result<FileLock> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)?;
        imp::lock(&file)?;
        Ok(FileLock { _file: file })
    }
}

#[cfg(unix)]
mod imp {
    use std::fs::File;
    use std::io;
    use std::os::fd::AsRawFd;

    pub fn lock(file: &File) -> io::Result<()> {
        // SAFETY: a valid descriptor; the lock is released when the file closes.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use std::fs::File;
    use std::io;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{LOCKFILE_EXCLUSIVE_LOCK, LockFileEx};
    use windows_sys::Win32::System::IO::OVERLAPPED;

    pub fn lock(file: &File) -> io::Result<()> {
        // SAFETY: a zeroed OVERLAPPED is valid and names offset 0; the whole file's range is locked, and the lock is
        // released when the handle closes.
        let locked = unsafe {
            let mut overlapped: OVERLAPPED = std::mem::zeroed();
            LockFileEx(
                file.as_raw_handle(),
                LOCKFILE_EXCLUSIVE_LOCK,
                0,
                u32::MAX,
                u32::MAX,
                &mut overlapped,
            )
        };
        if locked == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_second_lock_waits_for_the_first() {
        let dir = std::env::temp_dir().join(format!("render-lab-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lock");
        let first = FileLock::exclusive(&path).unwrap();
        let (sent, got) = mpsc::channel();
        let waiting = {
            let path = path.clone();
            std::thread::spawn(move || {
                let second = FileLock::exclusive(&path).unwrap();
                sent.send(()).unwrap();
                drop(second);
            })
        };
        assert!(got.recv_timeout(Duration::from_millis(200)).is_err());
        drop(first);
        got.recv_timeout(Duration::from_secs(5)).unwrap();
        waiting.join().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
