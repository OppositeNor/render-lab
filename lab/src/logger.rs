//! The lab's log: what wgpu, naga, winit, and the other crates report through
//! the `log` facade, written to stderr. Warnings and errors by default;
//! `RENDER_LAB_LOG` (`off`, `error`, `warn`, `info`, `debug`, `trace`) sets
//! the level. A warning or error repeated word for word (a per-frame one) is
//! written once, among the last `SEEN` distinct ones. A line stderr cannot take
//! (a pipe closed early) is dropped, not a panic in the crate that logged it.

use std::collections::HashSet;
use std::io::Write;
use std::sync::Mutex;

/// How many distinct warnings and errors are remembered before the record starts again.
const SEEN: usize = 4096;

struct Stderr {
    seen: Mutex<Option<HashSet<String>>>,
}

static LOGGER: Stderr = Stderr {
    seen: Mutex::new(None),
};

impl log::Log for Stderr {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!("[{} {}] {}", record.level(), record.target(), record.args());
        if record.level() <= log::Level::Warn {
            // Keep the warnings and errors written so far, and skip one already written.
            let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
            let seen = seen.get_or_insert_with(HashSet::new);
            if seen.contains(&line) {
                return;
            }
            if seen.len() >= SEEN {
                // A full record starts again, so lines that differ each time (a frame number) cannot grow it.
                seen.clear();
            }
            seen.insert(line.clone());
        }
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    }

    fn flush(&self) {}
}

/// The level `RENDER_LAB_LOG` names, or warnings when it is unset or unknown.
fn level() -> log::LevelFilter {
    std::env::var("RENDER_LAB_LOG")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(log::LevelFilter::Warn)
}

/// Installs the log, once, before anything else runs (`cli::main`).
pub fn init() {
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(level());
    }
}
