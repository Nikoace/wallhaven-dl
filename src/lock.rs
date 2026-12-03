use std::env;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

/// Single-instance guard backed by an advisory `flock` on a per-user lock file.
/// The kernel releases the lock automatically when the process exits (even on
/// SIGKILL), so there are no stale PID files or PID-reuse races.
pub struct InstanceLock {
    // O_CLOEXEC ensures spawned background daemons (e.g. awww-daemon) do not
    // inherit the descriptor and hold the lock after wallhaven-dl exits.
    _file: File,
}

impl InstanceLock {
    pub fn acquire() -> io::Result<Option<Self>> {
        let runtime_dir = env::var("XDG_RUNTIME_DIR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| env::temp_dir().to_string_lossy().into_owned());
        let uid = unsafe { libc::getuid() };
        let lock_path = PathBuf::from(runtime_dir).join(format!("wallhaven-dl-{}.lock", uid));
        Self::acquire_at(&lock_path)
    }

    pub fn acquire_at(lock_path: &Path) -> io::Result<Option<Self>> {
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .mode(0o600)
            .custom_flags(libc::O_CLOEXEC)
            .open(lock_path)?;

        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc != 0 {
            let err = io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EWOULDBLOCK)
                || err.raw_os_error() == Some(libc::EAGAIN)
            {
                return Ok(None);
            }
            return Err(err);
        }
        Ok(Some(Self { _file: file }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process;

    #[test]
    fn instance_lock_is_exclusive_and_released_on_drop() {
        let path = env::temp_dir().join(format!("wallhaven-dl-test-{}.lock", process::id()));
        let first = InstanceLock::acquire_at(&path)
            .expect("first acquire should not fail")
            .expect("first acquire should obtain lock");
        assert!(
            InstanceLock::acquire_at(&path)
                .expect("contended acquire should return Ok(None)")
                .is_none(),
            "a second concurrent lock must be refused"
        );
        drop(first);
        assert!(
            InstanceLock::acquire_at(&path)
                .expect("acquire after drop should succeed")
                .is_some(),
            "the lock must be released when the guard is dropped"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn instance_lock_propagates_io_error_on_invalid_parent() {
        let bad_path = PathBuf::from("/nonexistent-dir-wallhaven-dl-test/app.lock");
        assert!(InstanceLock::acquire_at(&bad_path).is_err());
    }
}
