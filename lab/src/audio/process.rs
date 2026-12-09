//! The player process: one `ffplay` per sound (`src/audio.rs`). Unix starts it as a child and kills it; Windows starts
//! it suspended in a job object with kill-on-close, so a wrapper on `PATH` (a package manager's shim starts the real
//! `ffplay` as its own child) dies with the player, and so does everything the player starts.

#[cfg(unix)]
use std::ffi::OsString;
#[cfg(unix)]
use std::io;
#[cfg(unix)]
use std::path::Path;

#[cfg(unix)]
use std::process::{Child, Command, Stdio};

/// A started player on Unix: its child, killed when the player is dropped.
#[cfg(unix)]
pub(super) struct Player {
    child: Child,
}

#[cfg(unix)]
impl Player {
    /// Starts `program` with `args`, silent.
    pub(super) fn spawn(program: &Path, args: &[OsString]) -> io::Result<Player> {
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Player { child })
    }
}

#[cfg(unix)]
impl Drop for Player {
    /// Ends the child; a shell wrapper's own children are not stopped.
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(windows)]
pub(in crate::audio) use windows::Player;

/// A started player on Windows: the job that owns its whole tree, or a plain child when no job could be made.
#[cfg(windows)]
mod windows {
    use std::ffi::{OsStr, OsString};
    use std::io;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, CreateProcessW, OpenProcess, PROCESS_INFORMATION,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, ResumeThread, STARTUPINFOW,
        TerminateProcess, WaitForMultipleObjects,
    };

    /// The most handles one wait takes (Win32's `MAXIMUM_WAIT_OBJECTS`).
    const MAX_WAITED: usize = 64;

    /// The most process ids one query reads; a player's tree is a handful, and a larger one is
    /// still ended by the job's termination and close.
    const MAX_LISTED: usize = 4096;

    pub(in crate::audio) struct Player {
        job: Option<HANDLE>,
        child: Option<std::process::Child>,
    }

    impl Player {
        /// Starts `program` with `args` windowless and in a job of its own; without a job, as a plain child.
        pub(in crate::audio) fn spawn(program: &Path, args: &[OsString]) -> io::Result<Player> {
            match in_job(program, args) {
                Ok(player) => Ok(player),
                Err(jobbed) => match plain(program, args) {
                    Ok(player) => {
                        // Nothing keeps the wrapper's own children in: the player is stopped alone, as before.
                        static WARNED: std::sync::Once = std::sync::Once::new();
                        WARNED.call_once(|| {
                            log::warn!(
                                "the player has no job ({jobbed}); its own children will not be stopped"
                            );
                        });
                        Ok(player)
                    }
                    Err(e) => Err(e),
                },
            }
        }

        /// Ends the tree, leaving the job open (the tests ask it how many processes are left).
        fn terminate(&self) {
            if let Some(job) = self.job {
                // SAFETY: `job` is the live handle `in_job` made and this player owns.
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
                JOBOBJECT_BASIC_PROCESS_ID_LIST, JobObjectBasicProcessIdList,
                QueryInformationJobObject,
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
            // SAFETY: `process` is live, `job` is this player's handle, and `in_job` receives the answer.
            let known = unsafe { IsProcessInJob(process, job, &mut in_job) };
            if known == 0 || in_job == 0 {
                // The id is another program's now: that process is not the player's to wait for.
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

    impl Drop for Player {
        /// Ends the player and everything it started, as Unix does before it returns: the job is
        /// terminated and its processes' exits waited for, a plain child is killed and waited on.
        fn drop(&mut self) {
            // Opened first: terminating the job empties its process list at once, so a process that
            // starts in the meantime is ended by the termination and the job's close, but has no
            // handle to be waited on.
            let processes = self.open_processes();
            self.terminate();
            self.wait_all(&processes, Duration::from_millis(2000));
            for process in processes {
                // SAFETY: each handle was opened by `open_processes` and is closed once.
                unsafe { CloseHandle(process) };
            }
            if let Some(job) = self.job.take() {
                // SAFETY: the handle is the one `in_job` made and this player owns; kill-on-close
                // ends a process that started while the handles above were opened.
                unsafe { CloseHandle(job) };
            }
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    /// Starts `program` suspended in a job with kill-on-close; the job, once returned, owns the whole tree.
    fn in_job(program: &Path, args: &[OsString]) -> io::Result<Player> {
        // Resolved first: `CreateProcessW` searches the current directory before `PATH`, which `Command` never did,
        // and a planted `ffplay.exe` there must not run.
        let program = resolve_program(program)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "the player was not found"))?;
        if is_batch(&program) {
            // A batch launcher runs through cmd.exe, which splits its arguments by cmd's rules, not the C runtime's:
            // `Command` knows them, so the player is started by the fallback; a job here would need the same rules.
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a batch launcher",
            ));
        }
        let program_wide: Vec<u16> = program.as_os_str().encode_wide().chain([0]).collect();
        // The job comes first: the child is assigned while suspended, so nothing it starts can escape it.
        // SAFETY: no attributes are wanted, and an unnamed job takes no name.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `job` is live and `limits` is a fully initialized structure of the class asked for.
        let set = unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::addr_of!(limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            let e = io::Error::last_os_error();
            // SAFETY: `job` is the handle made above, and nothing else uses it.
            unsafe { CloseHandle(job) };
            return Err(e);
        }
        let mut line = command_line(&program, args);
        let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
        startup.cb = size_of::<STARTUPINFOW>() as u32;
        let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: `program_wide` is the NUL-terminated path, `line` a NUL-terminated command line, both outliving the
        // call, and the other pointers are null or live structures, as `CreateProcessW` takes them.
        let started = unsafe {
            CreateProcessW(
                program_wide.as_ptr(),
                line.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                CREATE_SUSPENDED | CREATE_NO_WINDOW,
                std::ptr::null(),
                std::ptr::null(),
                &startup,
                &mut process,
            )
        };
        if started == 0 {
            let e = io::Error::last_os_error();
            // SAFETY: `job` is the handle made above, and nothing else uses it.
            unsafe { CloseHandle(job) };
            return Err(e);
        }
        // SAFETY: the process is still suspended, so nothing it starts has run: its whole tree joins the job now.
        let assigned = unsafe { AssignProcessToJobObject(job, process.hProcess) };
        if assigned == 0 {
            let e = io::Error::last_os_error();
            // SAFETY: the handles are the ones `CreateProcessW` made and the job above; each is closed once.
            unsafe {
                TerminateProcess(process.hProcess, 1);
                CloseHandle(process.hThread);
                CloseHandle(process.hProcess);
                CloseHandle(job);
            }
            return Err(e);
        }
        // SAFETY: the thread handle is the one `CreateProcessW` made and is live until closed below.
        if unsafe { ResumeThread(process.hThread) } == u32::MAX {
            let e = io::Error::last_os_error();
            // SAFETY: as above; the job ends the process the resume left suspended.
            unsafe {
                TerminateJobObject(job, 1);
                CloseHandle(process.hThread);
                CloseHandle(process.hProcess);
                CloseHandle(job);
            }
            return Err(e);
        }
        // SAFETY: the job owns the process now; the handles `CreateProcessW` made are no longer needed.
        unsafe {
            CloseHandle(process.hThread);
            CloseHandle(process.hProcess);
        }
        Ok(Player {
            job: Some(job),
            child: None,
        })
    }

    /// Starts `program` as a plain child without a console window, for when a job cannot be made.
    fn plain(program: &Path, args: &[OsString]) -> io::Result<Player> {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        Ok(Player {
            job: None,
            child: Some(child),
        })
    }

    /// `program` as `std::process::Command` would start it: a path with a directory is used as given (with `.exe`
    /// tried first when it has no extension), and a bare name is looked up in the executable's directory, the system
    /// directories, and `PATH` — never the current directory, which `CreateProcessW` searches before `PATH`.
    fn resolve_program(program: &Path) -> Option<PathBuf> {
        let name = program.file_name()?;
        let has_dot = name.to_string_lossy().contains('.');
        if !program.parent().is_none_or(|p| p.as_os_str().is_empty()) {
            if has_dot {
                return Some(program.to_path_buf());
            }
            let exe = program.with_extension("exe");
            return Some(if exe.is_file() {
                exe
            } else {
                program.to_path_buf()
            });
        }
        let mut name = program.to_path_buf();
        if !has_dot {
            name.set_extension("exe");
        }
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            dirs.push(dir.to_path_buf());
        }
        if let Some(root) = std::env::var_os("SystemRoot") {
            dirs.push(Path::new(&root).join("System32"));
            dirs.push(PathBuf::from(&root));
        }
        if let Some(path) = std::env::var_os("PATH") {
            dirs.extend(std::env::split_paths(&path).filter(|p| !p.as_os_str().is_empty()));
        }
        dirs.into_iter().find_map(|dir| {
            let found = dir.join(&name);
            found.is_file().then_some(found)
        })
    }

    /// Whether `program` is a batch launcher, which `CreateProcessW` cannot start directly.
    fn is_batch(program: &Path) -> bool {
        program
            .extension()
            .and_then(OsStr::to_str)
            .is_some_and(|e| e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd"))
    }

    /// The command line `CreateProcessW` takes: the resolved program first, then its arguments.
    fn command_line(program: &Path, args: &[OsString]) -> Vec<u16> {
        let mut line = Vec::new();
        push_quoted(&mut line, program.as_os_str());
        for arg in args {
            line.push(b' ' as u16);
            push_quoted(&mut line, arg);
        }
        line.push(0);
        line
    }

    /// Appends `arg` to a command line, quoted and escaped as the C runtime splits it again.
    fn push_quoted(line: &mut Vec<u16>, arg: &OsStr) {
        let wide: Vec<u16> = arg.encode_wide().collect();
        let quote = wide.is_empty()
            || wide
                .iter()
                .any(|&c| c == b' ' as u16 || c == b'\t' as u16 || c == b'"' as u16);
        if quote {
            line.push(b'"' as u16);
        }
        let mut slashes = 0;
        for &c in &wide {
            // Backslashes wait for the character after them: before a quote they double and escape it, else stay.
            if c == b'\\' as u16 {
                slashes += 1;
                continue;
            }
            if c == b'"' as u16 {
                line.extend(std::iter::repeat_n(b'\\' as u16, slashes * 2 + 1));
            } else {
                line.extend(std::iter::repeat_n(b'\\' as u16, slashes));
            }
            line.push(c);
            slashes = 0;
        }
        if quote {
            // The closing quote takes the trailing backslashes doubled, so it is not escaped.
            line.extend(std::iter::repeat_n(b'\\' as u16, slashes * 2));
            line.push(b'"' as u16);
        } else {
            line.extend(std::iter::repeat_n(b'\\' as u16, slashes));
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::time::{Duration, Instant};

        #[test]
        fn a_program_with_a_path_is_taken_as_it_is() {
            let exe = std::env::current_exe().expect("the test executable");
            assert_eq!(resolve_program(&exe), Some(exe));
        }

        #[test]
        fn a_batch_launcher_is_told_from_an_executable() {
            assert!(is_batch(Path::new("ffplay.cmd")));
            assert!(is_batch(Path::new(r"C:\tools\ffplay.BAT")));
            assert!(!is_batch(Path::new("ffplay.exe")));
        }

        #[test]
        fn a_command_line_quotes_what_create_process_splits() {
            let line = |program: &str, args: &[&str]| {
                let args: Vec<OsString> = args.iter().map(OsString::from).collect();
                let wide = command_line(Path::new(program), &args);
                String::from_utf16(&wide[..wide.len() - 1]).expect("UTF-16")
            };
            assert_eq!(line("ffplay", &["-nodisp"]), "ffplay -nodisp");
            assert_eq!(
                line(r"C:\Program Files\ffmpeg\ffplay.exe", &[]),
                r#""C:\Program Files\ffmpeg\ffplay.exe""#
            );
            assert_eq!(
                line("ffplay", &[r"C:\a b\c.ogg"]),
                r#"ffplay "C:\a b\c.ogg""#
            );
            assert_eq!(line("ffplay", &[r#""quoted""#]), r#"ffplay "\"quoted\"""#);
            assert_eq!(line("ffplay", &["C:\\a b\\"]), r#"ffplay "C:\a b\\""#);
            assert_eq!(line("ffplay", &[r#"a\"b"#]), r#"ffplay "a\\\"b""#);
            assert_eq!(line("ffplay", &[r"a\\b"]), r"ffplay a\\b");
        }

        /// A jobbed player whose tree has grown past its first process: cmd waiting for ping.
        fn a_player_with_a_tree() -> Player {
            let comspec = std::env::var_os("ComSpec").expect("ComSpec names cmd.exe");
            let args: Vec<OsString> = ["/c", "ping", "-n", "60", "127.0.0.1"]
                .into_iter()
                .map(OsString::from)
                .collect();
            let player = Player::spawn(Path::new(&comspec), &args).expect("a player");
            assert!(player.job.is_some(), "a job, not the fallback");
            // cmd waits for ping: the job comes to hold the two of them, and the console host besides.
            let started = Instant::now();
            while player.active_processes() <= 1 && started.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(50));
            }
            assert!(player.active_processes() > 1, "the job holds the tree");
            player
        }

        #[test]
        fn the_job_ends_the_players_whole_tree() {
            let player = a_player_with_a_tree();
            player.terminate();
            let started = Instant::now();
            while player.active_processes() > 0 && started.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(50));
            }
            assert_eq!(
                player.active_processes(),
                0,
                "stopping the player ends its whole tree"
            );
        }

        #[test]
        fn dropping_the_player_returns_once_its_tree_has_exited() {
            use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
            use windows_sys::Win32::System::Threading::WaitForSingleObject;
            let player = a_player_with_a_tree();
            let processes = player.open_processes();
            assert!(processes.len() > 1, "the tree's processes are opened");
            drop(player);
            for process in processes {
                // SAFETY: each handle was opened by `open_processes` and is closed once.
                let exited = unsafe { WaitForSingleObject(process, 0) } == WAIT_OBJECT_0;
                unsafe { CloseHandle(process) };
                assert!(exited, "every process has exited when the drop returns");
            }
        }

        /// A jobbed player whose tree is larger than one wait takes: cmd starting pings in the background.
        fn a_player_with_a_large_tree() -> Player {
            let comspec = std::env::var_os("ComSpec").expect("ComSpec names cmd.exe");
            let command = format!(
                "for /L %i in (1,1,{}) do @start /b ping -n 60 127.0.0.1",
                MAX_WAITED + 1
            );
            let args: Vec<OsString> = ["/c", command.as_str()]
                .into_iter()
                .map(OsString::from)
                .collect();
            let player = Player::spawn(Path::new(&comspec), &args).expect("a player");
            assert!(player.job.is_some(), "a job, not the fallback");
            let started = Instant::now();
            // The job comes to hold more processes while cmd starts the pings.
            while player.active_processes() <= MAX_WAITED as u32
                && started.elapsed() < Duration::from_secs(15)
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            assert!(
                player.active_processes() > MAX_WAITED as u32,
                "the job holds more processes than one wait takes"
            );
            player
        }

        #[test]
        fn a_tree_past_one_wait_has_every_process_exited_when_the_drop_returns() {
            use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
            use windows_sys::Win32::System::Threading::WaitForSingleObject;
            let player = a_player_with_a_large_tree();
            let processes = player.open_processes();
            assert!(
                processes.len() > MAX_WAITED,
                "every process is opened, not one wait's worth"
            );
            drop(player);
            for process in processes {
                // SAFETY: each handle was opened by `open_processes` and is closed once.
                let exited = unsafe { WaitForSingleObject(process, 0) } == WAIT_OBJECT_0;
                unsafe { CloseHandle(process) };
                assert!(
                    exited,
                    "the whole tree, past one wait, has exited when the drop returns"
                );
            }
        }
    }
}
