//! Helpers shared by unit tests.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Minimal temporary directory, removed on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    /// Creates an empty directory unique to this process and call.
    pub fn new(name: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("satoshitop-test-{}-{n}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Writes `contents` to `name` inside the directory and returns its path.
    pub fn file(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, contents).expect("write temp file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Terminal sizes for the tests that only check that drawing never panics:
/// empty and tiny screens, the smallest one drawn (40x13) and its neighbours,
/// common terminals and the largest tried. Fewer than a full sweep, so those
/// tests stay fast.
pub fn sizes() -> impl Iterator<Item = (u16, u16)> {
    const WIDTHS: [u16; 9] = [0, 1, 3, 39, 40, 41, 80, 100, 200];
    const HEIGHTS: [u16; 8] = [0, 2, 12, 13, 14, 24, 37, 60];
    WIDTHS
        .into_iter()
        .flat_map(|w| HEIGHTS.into_iter().map(move |h| (w, h)))
}
