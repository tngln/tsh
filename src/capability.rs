use std::{
    collections::BTreeSet,
    env,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct CapabilityPolicy {
    workspace_root: PathBuf,
    allowed_external_commands: BTreeSet<String>,
}

impl CapabilityPolicy {
    pub fn from_env(workspace_root: PathBuf) -> Self {
        let allowed_external_commands = env::var("TSH_ALLOW_EXTERNAL")
            .ok()
            .into_iter()
            .flat_map(|value| {
                value
                    .split(',')
                    .map(str::trim)
                    .filter(|entry| !entry.is_empty())
                    .map(|entry| entry.to_ascii_lowercase())
                    .collect::<Vec<_>>()
            })
            .collect();

        Self {
            workspace_root,
            allowed_external_commands,
        }
    }

    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }

    pub fn allowed_external_commands(&self) -> &BTreeSet<String> {
        &self.allowed_external_commands
    }

    pub fn resolve_existing_path(&self, cwd: &Path, raw: Option<&str>) -> Result<PathBuf, String> {
        let candidate = match raw {
            Some(value) => {
                let path = Path::new(value);
                if path.is_absolute() {
                    path.to_path_buf()
                } else {
                    cwd.join(path)
                }
            }
            None => cwd.to_path_buf(),
        };

        let resolved = candidate.canonicalize().map_err(|error| {
            format!(
                "failed to resolve path '{}': {error}",
                display_path(&candidate)
            )
        })?;

        self.ensure_in_workspace(&resolved)?;
        Ok(resolved)
    }

    pub fn command_allowed(&self, name: &str) -> bool {
        self.allowed_external_commands
            .contains(&name.to_ascii_lowercase())
    }

    pub fn ensure_in_workspace(&self, candidate: &Path) -> Result<(), String> {
        if candidate.starts_with(&self.workspace_root) {
            Ok(())
        } else {
            Err(format!(
                "path '{}' escapes the workspace root '{}'",
                display_path(candidate),
                display_path(&self.workspace_root)
            ))
        }
    }
}

pub fn display_path(path: &Path) -> String {
    let rendered = path.display().to_string();

    #[cfg(windows)]
    {
        rendered
            .strip_prefix(r"\\?\")
            .unwrap_or(rendered.as_str())
            .to_string()
    }

    #[cfg(not(windows))]
    {
        rendered
    }
}

#[cfg(test)]
mod tests {
    use super::CapabilityPolicy;
    use std::{
        fs,
        path::{Path, PathBuf},
        time::{SystemTime, UNIX_EPOCH},
    };

    struct TestDirs {
        base: PathBuf,
        root: PathBuf,
        outside: PathBuf,
    }

    impl TestDirs {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system time should be after epoch")
                .as_nanos();

            let base = std::env::temp_dir().join(format!("tsh-capability-{nonce}"));
            let root = base.join("root");
            let outside = base.join("outside");

            fs::create_dir_all(&root).expect("root directory should be created");
            fs::create_dir_all(&outside).expect("outside directory should be created");

            Self {
                base,
                root,
                outside,
            }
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
    fn rejects_paths_outside_the_workspace() {
        let dirs = TestDirs::new();
        let policy = CapabilityPolicy::from_env(canonical(&dirs.root));
        let cwd = canonical(&dirs.root);

        let attempted = dirs.root.join("..").join("outside");
        let error = policy
            .resolve_existing_path(&cwd, attempted.to_str())
            .expect_err("outside paths should be rejected");

        assert!(error.contains("escapes the workspace root"));
        assert!(
            policy
                .ensure_in_workspace(&canonical(&dirs.outside))
                .is_err()
        );
    }
}
