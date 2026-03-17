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
        let workspace_root = strip_windows_extended_prefix(workspace_root);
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
        let candidate = self.resolve_path(cwd, raw)?;

        let resolved = candidate.canonicalize().map_err(|error| {
            format!(
                "failed to resolve path '{}': {error}",
                display_path(&candidate)
            )
        })?;

        let resolved = strip_windows_extended_prefix(resolved);
        self.ensure_in_workspace(&resolved)?;
        Ok(resolved)
    }

    pub fn resolve_path(&self, cwd: &Path, raw: Option<&str>) -> Result<PathBuf, String> {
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

        let normalized = normalize_path(&candidate);
        let normalized = strip_windows_extended_prefix(normalized);
        self.ensure_in_workspace(&normalized)?;
        Ok(normalized)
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

fn normalize_path(path: &Path) -> PathBuf {
    use std::path::Component;

    let mut normalized = PathBuf::new();

    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push(component.as_os_str());
                }
            }
            Component::Normal(part) => normalized.push(part),
        }
    }

    normalized
}

#[cfg(windows)]
fn strip_windows_extended_prefix(path: PathBuf) -> PathBuf {
    let rendered = path.display().to_string();
    if let Some(stripped) = rendered.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path
    }
}

#[cfg(not(windows))]
fn strip_windows_extended_prefix(path: PathBuf) -> PathBuf {
    path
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

    #[test]
    fn resolves_non_existing_paths_inside_workspace() {
        let dirs = TestDirs::new();
        let policy = CapabilityPolicy::from_env(canonical(&dirs.root));
        let cwd = canonical(&dirs.root);

        let resolved = policy
            .resolve_path(&cwd, Some("nested/new.txt"))
            .expect("new path inside workspace should resolve");

        assert_eq!(resolved, dirs.root.join("nested").join("new.txt"));
    }
}
