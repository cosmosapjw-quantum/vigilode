//! Scoped output for test-generated evidence; frozen research fixtures are never defaults.
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_OUTPUT: AtomicU64 = AtomicU64::new(0);

pub struct TempOutput {
    path: PathBuf,
}

impl TempOutput {
    pub fn new(label: &str) -> io::Result<Self> {
        let root = std::env::temp_dir();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        for _ in 0..128 {
            let serial = NEXT_OUTPUT.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!(
                "vigilode-test-{label}-{}-{stamp}-{serial}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not reserve a unique test output directory",
        ))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempOutput {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("Preserved failed test output at {}", self.path.display());
        } else if let Err(error) = fs::remove_dir_all(&self.path) {
            eprintln!(
                "Could not remove test output {}: {error}",
                self.path.display()
            );
        }
    }
}
