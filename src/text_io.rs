use std::{fs, path::Path};

pub fn read_text_file(path: &Path, path_label: &str) -> Result<String, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("failed to read '{}': {error}", path_label))?;

    String::from_utf8(bytes).map_err(|error| {
        format!(
            "invalid encoding\n  kind:   InvalidEncoding\n  path:   {}\n  offset: {}\n  hint:   re-save the file as UTF-8 outside tsh and try again",
            path_label,
            error.utf8_error().valid_up_to()
        )
    })
}

pub fn read_optional_text_file(path: &Path, path_label: &str) -> Result<Option<String>, String> {
    if !path.exists() {
        return Ok(None);
    }

    read_text_file(path, path_label).map(Some)
}

#[cfg(test)]
mod tests {
    use super::read_text_file;
    use std::{
        fs,
        path::{Path, PathBuf},
        time::{SystemTime, UNIX_EPOCH},
    };

    struct TestDirs {
        base: PathBuf,
        root: PathBuf,
    }

    impl TestDirs {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system time should be after epoch")
                .as_nanos();

            let base = std::env::temp_dir().join(format!("tsh-text-io-{nonce}"));
            let root = base.join("root");
            fs::create_dir_all(&root).expect("root directory should be created");

            Self { base, root }
        }
    }

    impl Drop for TestDirs {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    fn canonical(path: &Path) -> PathBuf {
        path.canonicalize().expect("path should canonicalize")
    }

    #[test]
    fn reads_utf8_text_files() {
        let dirs = TestDirs::new();
        let path = dirs.root.join("utf8.txt");
        fs::write(&path, "hello\nworld\n").expect("utf8 fixture should be written");

        let content = read_text_file(&canonical(&path), "utf8.txt").expect("utf8 file should read");
        assert_eq!(content, "hello\nworld\n");
    }

    #[test]
    fn rejects_non_utf8_text_files_with_offset() {
        let dirs = TestDirs::new();
        let path = dirs.root.join("invalid.txt");
        fs::write(&path, [0x66_u8, 0x6f, 0x80]).expect("invalid fixture should be written");

        let error = read_text_file(&canonical(&path), "invalid.txt")
            .expect_err("non-utf8 file should return invalid encoding");
        assert!(error.contains("InvalidEncoding"));
        assert!(error.contains("offset: 2"));
        assert!(error.contains("invalid.txt"));
    }
}
