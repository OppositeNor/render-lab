//! Long work as child processes: an experiment or a self-test runs as the same binary's own command, so no
//! package's code is changed for it, its stdout cannot corrupt the RPC stream, and cancelling it is ending the
//! process. Each child's lines become `job.progress` notifications; its exit and the files it wrote become the
//! job's result.

use super::protocol;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// How many of a job's last lines `job.status` keeps.
const LINES: usize = 100;

/// Where a job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    Passed,
    Failed,
    Cancelled,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            State::Running => "running",
            State::Passed => "passed",
            State::Failed => "failed",
            State::Cancelled => "cancelled",
        }
    }
}

/// One job.
pub struct Status {
    pub id: u64,
    pub kind: &'static str,
    pub state: State,
    pub started: Instant,
    /// When the job finished (its duration stops growing then).
    pub finished: Option<Instant>,
    /// A stop was asked for; it is still busy until its child is killed and reaped.
    pub cancelling: bool,
    /// The child has exited (seen before it is reaped): too late to cancel.
    pub exited: bool,
    pub exit: Option<i32>,
    pub lines: VecDeque<String>,
    pub result: Option<Value>,
    pub error: Option<String>,
    pub out: PathBuf,
    pub report: Option<PathBuf>,
}

impl Status {
    fn duration_ms(&self) -> f64 {
        self.finished
            .unwrap_or_else(Instant::now)
            .duration_since(self.started)
            .as_secs_f64()
            * 1000.0
    }

    /// What `job.status` answers.
    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind,
            "state": self.state.name(),
            "cancelling": self.cancelling,
            "durationMs": self.duration_ms(),
            "exitCode": self.exit,
            "out": self.out,
            "report": self.report,
            "progress": self.lines.iter().cloned().collect::<Vec<_>>(),
            "result": self.result,
            "error": self.error,
        })
    }

    fn copy(&self) -> Status {
        Status {
            id: self.id,
            kind: self.kind,
            state: self.state,
            started: self.started,
            finished: self.finished,
            cancelling: self.cancelling,
            exited: self.exited,
            exit: self.exit,
            lines: self.lines.clone(),
            result: self.result.clone(),
            error: self.error.clone(),
            out: self.out.clone(),
            report: self.report.clone(),
        }
    }
}

/// The child's process tree: its group on Unix; on Windows a job object with kill-on-close, so grandchildren end
/// with it too. `attach` after spawn can miss a grandchild started in the first instant; the CLI's jobs start
/// their own work after parsing their arguments.
struct Tree {
    #[cfg(windows)]
    job: Option<windows_sys::Win32::Foundation::HANDLE>,
}

impl Tree {
    fn attach(child: &Child) -> Tree {
        #[cfg(unix)]
        {
            let _ = child;
            Tree {}
        }
        #[cfg(windows)]
        {
            Tree {
                job: attach_job(child),
            }
        }
    }

    /// Ends the child and what it started, and reaps it.
    fn kill(&self, child: &mut Child) {
        #[cfg(unix)]
        {
            let _ = unsafe { libc::killpg(child.id() as i32, libc::SIGKILL) };
        }
        #[cfg(windows)]
        if let Some(job) = self.job {
            let _ = unsafe { windows_sys::Win32::System::JobObjects::TerminateJobObject(job, 1) };
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

// The job object handle is used from the job's own thread (and only there), like the child it ends.
#[cfg(windows)]
unsafe impl Send for Tree {}

#[cfg(windows)]
impl Drop for Tree {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            let _ = unsafe { windows_sys::Win32::Foundation::CloseHandle(job) };
        }
    }
}

/// The child and its tree, owned by the job: dropping it before the job ends it (a worker that could not start)
/// kills and reaps them, so no child outlives a job that cannot report it.
struct Running {
    child: Child,
    tree: Tree,
    ended: bool,
}

impl Running {
    /// Ends the child's tree and reaps the child, once.
    fn end(&mut self) {
        if !self.ended {
            self.tree.kill(&mut self.child);
            self.ended = true;
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(windows)]
fn attach_job(child: &Child) -> Option<windows_sys::Win32::Foundation::HANDLE> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    // SAFETY: an unnamed job, and the structures below are fully initialized for the class asked for.
    unsafe {
        let job: HANDLE = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let set = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            std::ptr::addr_of!(limits).cast(),
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if set == 0 || AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE) == 0 {
            let _ = CloseHandle(job);
            return None;
        }
        Some(job)
    }
}

/// Everything a job's thread and the command loop share.
type Shared = Arc<Mutex<Status>>;
type Notes = Arc<Mutex<Vec<String>>>;

/// The running and finished jobs.
#[derive(Default)]
pub struct Jobs {
    next: u64,
    jobs: BTreeMap<u64, Shared>,
    threads: BTreeMap<u64, std::thread::JoinHandle<()>>,
    notes: Notes,
}

impl Jobs {
    pub fn new() -> Jobs {
        Jobs::default()
    }

    /// Whether a job still runs (the GPU is held).
    pub fn running(&self) -> bool {
        self.jobs
            .values()
            .any(|job| lock(job).state == State::Running)
    }

    /// The notification lines the jobs produced since the last call.
    pub fn drain_notifications(&mut self) -> Vec<String> {
        std::mem::take(&mut *self.notes.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Starts `kind` as a child process with `args`, writing into `out` and (a self-test) `report`; returns its
    /// id.
    pub fn start(
        &mut self,
        kind: &'static str,
        args: Vec<String>,
        out: PathBuf,
        report: Option<PathBuf>,
    ) -> Result<u64, String> {
        self.prune();
        self.next += 1;
        let id = self.next;
        std::fs::create_dir_all(&out).map_err(|e| format!("create {}: {e}", out.display()))?;
        // The files this job's result is read from are its own: an earlier run's, left in the same place, go first.
        let stale = match &report {
            Some(report) => vec![report.clone()],
            None => vec![out.join("manifest.json"), out.join("results.json")],
        };
        for path in stale {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(format!("remove the earlier {}: {e}", path.display()));
                }
                _ => {}
            }
        }
        let program = std::env::current_exe().map_err(|e| format!("the binary: {e}"))?;
        let mut command = Command::new(&program);
        command
            .arg("--root")
            .arg(crate::resources::root())
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Its own process group (Unix), or windowless (Windows, through a job object below), so cancelling stops
        // what it starts too.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("start {}: {e}", program.display()))?;
        let tree = Tree::attach(&child);
        let stdout = child.stdout.take().expect("a piped stdout");
        let stderr = child.stderr.take().expect("a piped stderr");
        let mut running = Running {
            child,
            tree,
            ended: false,
        };
        let status: Shared = Arc::new(Mutex::new(Status {
            id,
            kind,
            state: State::Running,
            started: Instant::now(),
            finished: None,
            cancelling: false,
            exited: false,
            exit: None,
            lines: VecDeque::new(),
            result: None,
            error: None,
            out,
            report,
        }));
        let job = status.clone();
        let notes = self.notes.clone();
        let thread = std::thread::Builder::new()
            .name(format!("render-lab-rpc-job-{id}"))
            .spawn(move || {
                let mut readers = Vec::new();
                let started = read_lines(stdout, id, kind, "stdout", job.clone(), notes.clone())
                    .map(|reader| readers.push(reader))
                    .and_then(|()| {
                        read_lines(stderr, id, kind, "stderr", job.clone(), notes.clone())
                            .map(|reader| readers.push(reader))
                    });
                match started {
                    Ok(()) => wait(&mut running, &job),
                    Err(e) => {
                        // A pipe has no reader: end the child, so the started reader sees its pipe close.
                        lock(&job).error = Some(format!("start the job's pipe reader: {e}"));
                        running.end();
                    }
                }
                for reader in readers {
                    let _ = reader.join();
                }
                finish(&job, kind, &notes);
            })
            .map_err(|e| format!("start the job's thread: {e}"))?;
        self.jobs.insert(id, status);
        self.threads.insert(id, thread);
        Ok(id)
    }

    /// Keeps the last few finished jobs (their results can be large) and drops the rest with their threads.
    fn prune(&mut self) {
        const KEEP: usize = 32;
        while self.jobs.len() >= KEEP {
            let oldest = self
                .jobs
                .iter()
                .find(|(_, job)| lock(job).state != State::Running)
                .map(|(id, _)| *id);
            let Some(id) = oldest else {
                break;
            };
            self.jobs.remove(&id);
            if let Some(thread) = self.threads.remove(&id) {
                let _ = thread.join();
            }
        }
    }

    /// One job's status.
    pub fn status(&self, id: u64) -> Option<Status> {
        self.jobs.get(&id).map(|job| lock(job).copy())
    }

    /// Asks a running job to stop; `true` if it was running.
    pub fn cancel(&self, id: u64) -> bool {
        let Some(job) = self.jobs.get(&id) else {
            return false;
        };
        let mut status = lock(job);
        if status.state != State::Running || status.exited {
            // Only a job whose child has not already exited can be cancelled; the job's thread may be between
            // seeing the exit and publishing it. It stays busy until the child is killed and reaped.
            return false;
        }
        status.cancelling = true;
        true
    }

    /// Stops every job and waits for its thread (the client closed stdin).
    pub fn shutdown(&mut self) {
        for job in self.jobs.values() {
            let mut status = lock(job);
            if status.state == State::Running {
                status.cancelling = true;
            }
        }
        for thread in std::mem::take(&mut self.threads).into_values() {
            let _ = thread.join();
        }
    }
}

/// A job's state without its poisoned lock stopping the session.
fn lock(job: &Shared) -> std::sync::MutexGuard<'_, Status> {
    job.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reads one pipe's lines, forwarding each as `job.progress` and keeping the last few in the status.
fn read_lines(
    reader: impl std::io::Read + Send + 'static,
    id: u64,
    kind: &'static str,
    stream: &'static str,
    job: Shared,
    notes: Notes,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new().spawn(move || {
        use std::io::BufRead;
        let mut reader = std::io::BufReader::new(reader);
        let mut bytes = Vec::new();
        loop {
            bytes.clear();
            match reader.read_until(b'\n', &mut bytes) {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&bytes)
                        .trim_end_matches(['\r', '\n'])
                        .to_string();
                    let mut status = lock(&job);
                    if status.lines.len() >= LINES {
                        status.lines.pop_front();
                    }
                    status.lines.push_back(line.clone());
                    drop(status);
                    notes.lock().unwrap_or_else(|e| e.into_inner()).push(
                        protocol::notification_line(
                            "job.progress",
                            &json!({"job": id, "kind": kind, "stream": stream, "line": line}),
                        ),
                    );
                }
            }
        }
    })
}

/// Waits for the child, killing it when the job is cancelled; once the child is gone, ends what it left running,
/// which could hold its pipes open.
fn wait(running: &mut Running, job: &Shared) {
    loop {
        match exited(&mut running.child) {
            Ok(true) => {
                // Not reaped yet, so its group's id cannot have been reused: end the group, then reap the child.
                lock(job).exited = true;
                running.end();
                lock(job).exit = running
                    .child
                    .try_wait()
                    .ok()
                    .flatten()
                    .and_then(|s| s.code());
                return;
            }
            Ok(false) => {}
            Err(e) => {
                // The child cannot be waited on: end it, so its pipes close and the job finishes.
                lock(job).error = Some(format!("waiting for the job: {e}"));
                running.end();
                return;
            }
        }
        if lock(job).cancelling {
            running.end();
            lock(job).exit = None;
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Whether the child has exited, leaving it unreaped (Unix), so its pid, and so its process group's id, stays its
/// own until `Running::end` has killed the group.
#[cfg(unix)]
fn exited(child: &mut Child) -> std::io::Result<bool> {
    // SAFETY: a zeroed siginfo_t is valid; waitid fills it, and leaves si_pid 0 while the child still runs.
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        let flags = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
        if libc::waitid(libc::P_PID, child.id() as libc::id_t, &mut info, flags) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(info.si_pid() != 0)
    }
}

/// Whether the child has exited (Windows: the job object, not a pid, names its tree).
#[cfg(windows)]
fn exited(child: &mut Child) -> std::io::Result<bool> {
    child.try_wait().map(|status| status.is_some())
}

/// The child's last words: its state, and the files it wrote (the self-test's report, the experiment's results).
fn finish(job: &Shared, kind: &str, notes: &Notes) {
    let mut status = lock(job);
    status.finished = Some(Instant::now());
    let cancelled = status.cancelling || status.state == State::Cancelled;
    if !cancelled {
        if status.error.is_some() {
            status.state = State::Failed;
        } else {
            status.state = if status.exit == Some(0) {
                State::Passed
            } else {
                State::Failed
            };
        }
        let out = status.out.clone();
        if kind == "selftest" {
            if let Some(path) = status.report.as_ref()
                && let Some(value) = read_json(path)
            {
                if status.exit == Some(0) && value["passed"] != Value::Bool(true) {
                    status.state = State::Failed;
                }
                status.result = Some(value);
            }
        } else {
            status.result = Some(load_experiment(&out));
        }
    } else {
        status.state = State::Cancelled;
    }
    let note = protocol::notification_line(
        "job.finished",
        &json!({
            "job": status.id,
            "kind": status.kind,
            "state": status.state.name(),
            "exitCode": status.exit,
            "durationMs": status.duration_ms(),
        }),
    );
    drop(status);
    notes.lock().unwrap_or_else(|e| e.into_inner()).push(note);
}

/// An experiment's results, as `job.status` reports them: its manifest and summary, when the run wrote them.
fn load_experiment(out: &Path) -> Value {
    json!({
        "out": out,
        "manifest": read_json(&out.join("manifest.json")),
        "results": read_json(&out.join("results.json")),
    })
}

/// A JSON file the job wrote, if it did (`start` removed any earlier one).
fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}
