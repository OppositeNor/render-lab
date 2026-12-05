//! The lab's log: what wgpu, naga, winit, and the other crates report through
//! the `log` facade, written to stderr. Warnings and errors by default;
//! `RENDER_LAB_LOG` (`off`, `error`, `warn`, `info`, `debug`, `trace`) sets
//! the level. A warning or error repeated word for word (a per-frame one) is
//! written once.

use std::collections::HashSet;
use std::sync::Mutex;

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
            if !seen.get_or_insert_with(HashSet::new).insert(line.clone()) {
                return;
            }
        }
        eprintln!("{line}");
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
