//! Windows process trees: the child starts suspended, joins a job object with kill-on-close, then runs, so nothing
//! it starts can escape the job (a wrapper on `PATH`, such as a package manager's shim, starts the real program as
//! its own child).

use std::io;
use std::mem::size_of;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_MORE_DATA, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    WAIT_FAILED, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenProcess, OpenThread, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, ResumeThread, THREAD_SUSPEND_RESUME, WaitForMultipleObjects,
};

/// The most handles one wait takes (Win32's `MAXIMUM_WAIT_OBJECTS`).
const MAX_WAITED: usize = 64;

/// The most process ids one query reads; a tree is a handful, and a larger one is still ended by the job's
/// termination and close.
const MAX_LISTED: usize = 4096;

/// The job that owns the tree, or none when no job could be made (the child is then ended alone).
pub struct Tree {
    job: Option<HANDLE>,
}

// The job's handle is used by whichever thread owns the tree, like the child it ends.
unsafe impl Send for Tree {}

impl Tree {
    /// Windows has no terminal process group to keep: the job ends the tree when the lab exits.
    pub fn spawn_foreground(command: &mut Command) -> io::Result<(Child, Tree)> {
        Tree::spawn(command)
    }

    pub fn spawn_untracked(command: &mut Command) -> io::Result<(Child, Tree)> {
        command.creation_flags(CREATE_NO_WINDOW);
        Ok((command.spawn()?, Tree { job: None }))
    }

    pub fn spawn(command: &mut Command) -> io::Result<(Child, Tree)> {
        command.creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW);
        let mut child = command.spawn()?;
        // The child is still suspended, so nothing it starts has run: its whole tree joins the job now.
        let job = match in_job(&child) {
            Ok(job) => Some(job),
            Err(e) => {
                static WARNED: std::sync::Once = std::sync::Once::new();
                WARNED.call_once(|| {
                    log::warn!("a child has no job ({e}); its own children will not be stopped");
                });
                None
            }
        };
        let tree = Tree { job };
        if let Err(e) = resume(child.id()) {
            tree.terminate();
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        Ok((child, tree))
    }

    /// Ends the tree and waits, up to two seconds, for its processes to exit.
    pub fn kill(&self, _child: &Child) {
        // Opened first: terminating the job empties its process list at once, so a process that starts in the
        // meantime is ended by the termination and the job's close, but has no handle to be waited on.
        let processes = self.open_processes();
        self.terminate();
        self.wait_all(&processes, Duration::from_millis(2000));
        for process in processes {
            // SAFETY: each handle was opened by `open_processes` and is closed once.
            unsafe { CloseHandle(process) };
        }
    }

    /// Ends the tree, leaving the job open (the tests ask it how many processes are left).
    fn terminate(&self) {
        if let Some(job) = self.job {
            // SAFETY: `job` is the live handle `in_job` made and this tree owns.
            unsafe { TerminateJobObject(job, 1) };
        }
    }

    /// The job's processes, each opened to be waited on before the job is terminated: a job's
    /// termination empties its list, and a process id another program has reused is skipped.
    fn open_processes(&self) -> Vec<HANDLE> {
        self.process_ids()
            .into_iter()
            .filter_map(|id| self.open_process(id))
            .collect()
    }

    /// The process ids the job still holds: one query with a buffer that grows to fit the list.
    fn process_ids(&self) -> Vec<u32> {
        use windows_sys::Win32::System::JobObjects::{
            JOBOBJECT_BASIC_PROCESS_ID_LIST, JobObjectBasicProcessIdList, QueryInformationJobObject,
        };
        let Some(job) = self.job else {
            return Vec::new();
        };
        // The structure's two counts come first; its ids follow at the structure's alignment.
        let ids_at = std::mem::offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList);
        let mut capacity = MAX_WAITED;
        loop {
            let length = ids_at + capacity * size_of::<usize>();
            let mut buffer = vec![0usize; length.div_ceil(size_of::<usize>())];
            // SAFETY: `job` is live, and `buffer` holds the class's header and room for `capacity` ids.
            let queried = unsafe {
                QueryInformationJobObject(
                    job,
                    JobObjectBasicProcessIdList,
                    buffer.as_mut_ptr().cast(),
                    (buffer.len() * size_of::<usize>()) as u32,
                    std::ptr::null_mut(),
                )
            };
            // SAFETY: the query wrote the class's header at the buffer's start.
            let (assigned, count) = unsafe {
                let header = buffer.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>();
                (
                    (*header).NumberOfAssignedProcesses,
                    (*header).NumberOfProcessIdsInList,
                )
            };
            let count = (count as usize).min(capacity);
            // SAFETY: the query wrote `count` ids after the header, aligned as `usize`s.
            let ids = || {
                (0..count)
                    .map(|i| unsafe {
                        buffer
                            .as_ptr()
                            .cast::<u8>()
                            .add(ids_at + i * size_of::<usize>())
                            .cast::<usize>()
                            .read() as u32
                    })
                    .collect::<Vec<_>>()
            };
            if queried != 0 {
                return ids();
            }
            if io::Error::last_os_error().raw_os_error() != Some(ERROR_MORE_DATA as i32) {
                return Vec::new();
            }
            // Too small: the header counts what the job assigns, so the next buffer holds them all.
            let wanted = (assigned as usize).max(capacity * 2).min(MAX_LISTED);
            if wanted <= capacity {
                // Past what one query reads; the job's termination and close end the rest.
                return ids();
            }
            capacity = wanted;
        }
    }

    /// `id` opened for a wait, unless it has gone or the id is another program's now; one that
    /// cannot be opened is still ended by the job's termination.
    fn open_process(&self, id: u32) -> Option<HANDLE> {
        let job = self.job?;
        // SAFETY: opening a process by id takes no pointers; a process gone already gives null.
        let process = unsafe {
            OpenProcess(
                PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                0,
                id,
            )
        };
        if process.is_null() {
            return None;
        }
        let mut in_job = 0;
        // SAFETY: `process` is live, `job` is this tree's handle, and `in_job` receives the answer.
        let known = unsafe { IsProcessInJob(process, job, &mut in_job) };
        if known == 0 || in_job == 0 {
            // The id is another program's now: that process is not the tree's to wait for.
            // SAFETY: `process` was opened just above and is closed once.
            unsafe { CloseHandle(process) };
            return None;
        }
        Some(process)
    }

    /// Waits, up to `timeout`, for each process to exit: a wait's handles at a time.
    fn wait_all(&self, processes: &[HANDLE], timeout: Duration) {
        let deadline = Instant::now() + timeout;
        for batch in processes.chunks(MAX_WAITED) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            // SAFETY: `batch` holds live handles, no more than one wait takes.
            unsafe {
                WaitForMultipleObjects(
                    batch.len() as u32,
                    batch.as_ptr(),
                    1,
                    left.as_millis().min(u32::MAX as u128) as u32,
                )
            };
        }
    }

    /// The processes the job holds, for the tests.
    #[cfg(test)]
    fn active_processes(&self) -> u32 {
        use windows_sys::Win32::System::JobObjects::{
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JobObjectBasicAccountingInformation,
            QueryInformationJobObject,
        };
        let Some(job) = self.job else {
            return 0;
        };
        let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: `job` is a live handle and `info` is the structure of the class asked for.
        let queried = unsafe {
            QueryInformationJobObject(
                job,
                JobObjectBasicAccountingInformation,
                std::ptr::addr_of_mut!(info).cast(),
                size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                std::ptr::null_mut(),
            )
        };
        if queried == 0 {
            0
        } else {
            info.ActiveProcesses
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            // SAFETY: the handle is the one `in_job` made and this tree owns; kill-on-close ends what is left.
            unsafe { CloseHandle(job) };
        }
    }
}

/// A job with kill-on-close holding `child`.
fn in_job(child: &Child) -> io::Result<HANDLE> {
    // SAFETY: no attributes are wanted, and an unnamed job takes no name.
    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: `job` is live, `limits` is a fully initialized structure of the class asked for, and the child's
    // handle is live while `child` is.
    let joined = unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            std::ptr::addr_of!(limits).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) != 0
            && AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE) != 0
    };
    if !joined {
        let e = io::Error::last_os_error();
        // SAFETY: `job` is the handle made above, and nothing else uses it.
        unsafe { CloseHandle(job) };
        return Err(e);
    }
    Ok(job)
}

/// Resumes the threads of process `pid` (a process started suspended has one).
fn resume(pid: u32) -> io::Result<()> {
    // SAFETY: a snapshot of the system's threads takes no pointers, and is closed below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<THREADENTRY32>() as u32;
    let mut resumed = 0;
    let mut failed = None;
    // SAFETY: `snapshot` is live and `entry` is a structure of the size it says.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        // Each of the child's threads is opened by its id and resumed.
        if entry.th32OwnerProcessID == pid {
            // SAFETY: opening a thread by id takes no pointers; the handle is closed once below.
            let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
            if thread.is_null() || unsafe { ResumeThread(thread) } == u32::MAX {
                failed = Some(io::Error::last_os_error());
            } else {
                resumed += 1;
            }
            if !thread.is_null() {
                unsafe { CloseHandle(thread) };
            }
        }
        // SAFETY: as for `Thread32First`.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: the snapshot made above, closed once.
    unsafe { CloseHandle(snapshot) };
    match (resumed, failed) {
        (0, Some(e)) => Err(e),
        (0, None) => Err(io::Error::new(
            io::ErrorKind::NotFound,
            "the started process has no thread",
        )),
        _ => Ok(()),
    }
}

/// Whether the child has exited (the job object, not a pid, names its tree).
pub fn exited(child: &mut Child) -> io::Result<bool> {
    child.try_wait().map(|status| status.is_some())
}

pub fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::System::Threading::WaitForSingleObject;
    // SAFETY: opening a process by id takes no pointers; the handle is closed below.
    let process = unsafe {
        OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        )
    };
    if process.is_null() {
        // A process we may not open is still there; the kernel only hides it.
        return unsafe { GetLastError() } == ERROR_ACCESS_DENIED;
    }
    // SAFETY: `process` was opened with SYNCHRONIZE and is live until closed below.
    let waited = unsafe { WaitForSingleObject(process, 0) };
    unsafe { CloseHandle(process) };
    // Only a signalled process is known to have ended; a failed wait is treated as alive.
    waited == WAIT_TIMEOUT || waited == WAIT_FAILED
}

pub fn no_console(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::process::Stdio;

    /// `cmd /c <line>`, silent, started in a tree.
    fn a_tree(line: &str) -> (Child, Tree) {
        let comspec = std::env::var_os("ComSpec").expect("ComSpec names cmd.exe");
        let mut command = Command::new(comspec);
        command
            .args([OsString::from("/c"), OsString::from(line)])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let (child, tree) = Tree::spawn(&mut command).expect("a child");
        assert!(tree.job.is_some(), "a job, not the fallback");
        (child, tree)
    }

    /// A tree that has grown past its first process: cmd waiting for ping.
    fn a_small_tree() -> (Child, Tree) {
        let (child, tree) = a_tree("ping -n 60 127.0.0.1");
        // cmd waits for ping: the job comes to hold the two of them, and the console host besides.
        let started = Instant::now();
        while tree.active_processes() <= 1 && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(tree.active_processes() > 1, "the job holds the tree");
        (child, tree)
    }

    /// A tree larger than one wait takes: cmd starting pings in the background.
    fn a_large_tree() -> (Child, Tree) {
        let line = format!(
            "for /L %i in (1,1,{}) do @start /b ping -n 60 127.0.0.1",
            MAX_WAITED + 1
        );
        let (child, tree) = a_tree(&line);
        let started = Instant::now();
        // The job comes to hold more processes while cmd starts the pings.
        while tree.active_processes() <= MAX_WAITED as u32
            && started.elapsed() < Duration::from_secs(15)
        {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            tree.active_processes() > MAX_WAITED as u32,
            "the job holds more processes than one wait takes"
        );
        (child, tree)
    }

    /// Whether every process in `processes` has exited; each handle is closed.
    fn all_exited(processes: Vec<HANDLE>) -> bool {
        use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        let mut all = true;
        for process in processes {
            // SAFETY: each handle was opened by `open_processes` and is closed once.
            all &= unsafe { WaitForSingleObject(process, 0) } == WAIT_OBJECT_0;
            unsafe { CloseHandle(process) };
        }
        all
    }

    #[test]
    fn the_job_ends_the_whole_tree() {
        let (_child, tree) = a_small_tree();
        tree.terminate();
        let started = Instant::now();
        while tree.active_processes() > 0 && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            tree.active_processes(),
            0,
            "ending the job ends its whole tree"
        );
    }

    #[test]
    fn killing_returns_once_the_tree_has_exited() {
        let (mut child, tree) = a_small_tree();
        let processes = tree.open_processes();
        assert!(processes.len() > 1, "the tree's processes are opened");
        super::super::Tree { imp: tree }.kill(&mut child);
        assert!(
            all_exited(processes),
            "every process has exited when the kill returns"
        );
    }

    #[test]
    fn a_tree_past_one_wait_has_every_process_exited_when_the_kill_returns() {
        let (mut child, tree) = a_large_tree();
        let processes = tree.open_processes();
        assert!(
            processes.len() > MAX_WAITED,
            "every process is opened, not one wait's worth"
        );
        tree.kill(&child);
        let _ = child.wait();
        assert!(
            all_exited(processes),
            "the whole tree, past one wait, has exited when the kill returns"
        );
    }

    #[test]
    fn an_exit_code_of_still_active_is_not_a_running_process() {
        let (mut child, tree) = a_tree("exit 259");
        let pid = child.id();
        child.wait().expect("the child exits");
        drop(tree);
        assert!(
            !process_alive(pid),
            "exit code 259 is not a running process"
        );
    }
}
