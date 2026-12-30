//! Ein eigener Ordner für einen Test. Er verschwindet mit ihm, auch wenn der Test scheitert.
use std::ops::Deref;
use std::path::{Path, PathBuf};

pub struct TestFolder(PathBuf);

impl TestFolder {
    pub fn new(name: &str) -> Self {
        let folder = Self::path(name);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    /// Bleibt in einem Lauf gleich, zwei Läufe zugleich stören sich nicht.
    pub fn path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sofaswitch-{name}-{}", std::process::id()))
    }
}

impl Deref for TestFolder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_failed_test_leaves_nothing_behind() {
    let failed = std::thread::spawn(|| {
        let folder = TestFolder::new("failed");
        std::fs::write(folder.join("settings.json"), "").unwrap();
        std::panic::resume_unwind(Box::new(folder.to_path_buf()));
    });
    let folder = failed.join().unwrap_err().downcast::<PathBuf>().unwrap();
    assert!(!folder.exists());
}
