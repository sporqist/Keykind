//! Debug output, ported from source/logging.d.
//!
//! - Debug builds print everything to the console.
//! - Builds with the `file-log` feature (the debug version shipped with releases) also write a log file that users
//!   attach to bug reports, so it must be safe to share. Anything that could reveal typed text (keys that produce
//!   text, characters, window titles) goes through [`debug_log_private!`] and only its placeholder is written.
//!   Logging starts after the user agreed in a dialog; lines from before are kept in memory until then. Files are
//!   capped at 20 MB and deleted after the retention period.
//! - Release builds without the feature log nothing: the macros compile to nothing, so the hook doesn't format.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Whether anything is logged at all
pub const ENABLED: bool = cfg!(debug_assertions) || cfg!(feature = "file-log");

/// Logs a line. Must not contain typed text, use [`debug_log_private!`] for that.
macro_rules! debug_log {
    ($($arg:tt)*) => {
        if $crate::logging::ENABLED {
            $crate::logging::write(format_args!($($arg)*));
        }
    };
}

/// Logs a line that may contain typed text. The shareable log of `file-log` builds gets the placeholder instead.
macro_rules! debug_log_private {
    ($redacted:expr, $($arg:tt)*) => {
        if $crate::logging::ENABLED {
            if cfg!(feature = "file-log") {
                $crate::logging::write(format_args!("{}", $redacted));
            } else {
                $crate::logging::write(format_args!($($arg)*));
            }
        }
    };
}

pub const LOG_FILE_PREFIX: &str = "keykind_log_";

#[doc(hidden)]
pub fn write(args: std::fmt::Arguments) {
    // Keep the test output readable
    if cfg!(debug_assertions) && !cfg!(test) {
        eprintln!("{args}");
    }
    #[cfg(feature = "file-log")]
    file::write(args);
}

/// Deletes Keykind log files in `dir` that weren't modified for `retention_days`. Runs in every build, so switching
/// back from the debug version cleans up.
pub fn delete_old_log_files(dir: &Path, retention_days: u32, now: SystemTime) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let retention = Duration::from_secs(u64::from(retention_days) * 24 * 60 * 60);
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(metadata) = entry.metadata() else { continue };
        let age = metadata.modified().ok().and_then(|modified| now.duration_since(modified).ok());
        if metadata.is_file() && name.starts_with(LOG_FILE_PREFIX) && name.ends_with(".txt") && age.is_some_and(|age| age > retention) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(feature = "file-log")]
pub use file::{current_log_path, file_logging_active, start_file_logging};
#[cfg(all(test, feature = "file-log"))]
pub use file::stop_file_logging;

#[cfg(feature = "file-log")]
mod file {
    use std::fs::{self, File};
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, MutexGuard};
    use std::time::SystemTime;

    /// Writing stops at this size, so a log can't fill the disk
    const MAX_LOG_FILE_SIZE: usize = 20 * 1024 * 1024;

    /// Local time as "2026-10-01 14:03:59.123", or with `file_name` as "2026-10-01_140359"
    pub(super) fn timestamp(file_name: bool) -> String {
        // SAFETY: plain FFI call
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        if file_name {
            format!("{:04}-{:02}-{:02}_{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
        } else {
            format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
        }
    }

    struct FileLog {
        /// Until the user decided, lines are kept in memory
        decided: bool,
        pending: Vec<String>,
        file: Option<File>,
        path: Option<PathBuf>,
        size: usize,
    }

    static LOG: Mutex<FileLog> = Mutex::new(FileLog { decided: false, pending: Vec::new(), file: None, path: None, size: 0 });

    fn log() -> MutexGuard<'static, FileLog> {
        LOG.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn write(args: std::fmt::Arguments) {
        let line = format!("{} {args}\n", timestamp(false));
        let mut log = log();
        if !log.decided {
            log.pending.push(line);
        } else if log.size < MAX_LOG_FILE_SIZE {
            if let Some(file) = &mut log.file {
                // Written through immediately, in case Keykind crashes
                if file.write_all(line.as_bytes()).is_ok() {
                    log.size += line.len();
                }
            }
        }
    }

    /// Starts writing the log file (`enabled`) or discards everything that was kept in memory
    pub fn start_file_logging(enabled: bool, dir: &Path, retention_days: u32) {
        super::delete_old_log_files(dir, retention_days, SystemTime::now());
        let mut log = log();
        log.decided = true;
        let pending = std::mem::take(&mut log.pending);
        if !enabled || fs::create_dir_all(dir).is_err() {
            return;
        }
        let path = dir.join(format!("{}{}.txt", super::LOG_FILE_PREFIX, timestamp(true)));
        let Ok(mut file) = File::create(&path) else { return };
        for line in &pending {
            if file.write_all(line.as_bytes()).is_ok() {
                log.size += line.len();
            }
        }
        log.file = Some(file);
        log.path = Some(path);
    }

    pub fn file_logging_active() -> bool {
        log().file.is_some()
    }

    pub fn current_log_path() -> Option<PathBuf> {
        log().path.clone()
    }

    /// Closes the log file, lines are kept in memory again until the next start
    #[cfg(test)]
    pub fn stop_file_logging() {
        let mut log = log();
        log.file = None;
        log.decided = false;
        log.size = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletes_only_old_keykind_logs() {
        let dir = std::env::temp_dir().join(format!("keykind_retention_test_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let old = dir.join("keykind_log_2020-01-01_120000.txt");
        let recent = dir.join("keykind_log_2026-01-01_120000.txt");
        let other = dir.join("notes.txt");
        for file in [&old, &recent, &other] {
            fs::write(file, "x").unwrap();
        }

        // Instead of changing file times, look at the files from the future
        let day = Duration::from_secs(24 * 60 * 60);
        delete_old_log_files(&dir, 7, SystemTime::now() + 6 * day);
        assert!(old.exists() && recent.exists());
        delete_old_log_files(&dir, 7, SystemTime::now() + 8 * day);
        assert!(!old.exists() && !recent.exists());
        assert!(other.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
