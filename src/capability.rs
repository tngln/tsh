use crate::policy::{ExternalProgramPolicy, LimitsConfig, PathRules, PolicyConfig};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathAccess {
    Read,
    Write,
}

#[derive(Debug, Clone)]
pub struct CapabilityPolicy {
    workspace_root: PathBuf,
    allowed_external_commands: BTreeSet<String>,
    external_programs: BTreeMap<String, ExternalProgramPolicy>,
    path_rules: PathRules,
    limits: LimitsConfig,
    source_path: Option<PathBuf>,
}

impl CapabilityPolicy {
    pub fn from_env(workspace_root: PathBuf) -> Self {
        let workspace_root = strip_windows_extended_prefix(workspace_root);
        let config = PolicyConfig::from_env();
        Self::from_config(workspace_root, config)
    }

    pub fn load(workspace_root: PathBuf) -> Result<Self, String> {
        let workspace_root = strip_windows_extended_prefix(workspace_root);
        let config = PolicyConfig::load(&workspace_root)?;
        Ok(Self::from_config(workspace_root, config))
    }

    fn from_config(workspace_root: PathBuf, config: PolicyConfig) -> Self {
        Self {
            workspace_root,
            allowed_external_commands: config.external_allow,
            external_programs: config.external_programs,
            path_rules: config.path_rules,
            limits: config.limits,
            source_path: config.source_path,
        }
    }

    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }

    pub fn allowed_external_commands(&self) -> &BTreeSet<String> {
        &self.allowed_external_commands
    }

    pub fn external_programs(&self) -> &BTreeMap<String, ExternalProgramPolicy> {
        &self.external_programs
    }

    pub fn path_rules(&self) -> &PathRules {
        &self.path_rules
    }

    pub fn limits(&self) -> &LimitsConfig {
        &self.limits
    }

    pub fn source_path(&self) -> Option<&Path> {
        self.source_path.as_deref()
    }

    pub fn resolve_existing_path(&self, cwd: &Path, raw: Option<&str>) -> Result<PathBuf, String> {
        self.resolve_existing_path_with_access(cwd, raw, PathAccess::Read)
    }

    pub fn resolve_existing_path_with_access(
        &self,
        cwd: &Path,
        raw: Option<&str>,
        access: PathAccess,
    ) -> Result<PathBuf, String> {
        let candidate = self.resolve_path_with_access(cwd, raw, access)?;

        let resolved = candidate.canonicalize().map_err(|error| {
            format!(
                "failed to resolve path '{}': {error}",
                display_path(&candidate)
            )
        })?;

        let resolved = strip_windows_extended_prefix(resolved);
        self.ensure_in_workspace(&resolved)?;
        self.ensure_path_allowed(&resolved, access)?;
        Ok(resolved)
    }

    pub fn resolve_path(&self, cwd: &Path, raw: Option<&str>) -> Result<PathBuf, String> {
        self.resolve_path_with_access(cwd, raw, PathAccess::Read)
    }

    pub fn resolve_path_for_write(&self, cwd: &Path, raw: Option<&str>) -> Result<PathBuf, String> {
        self.resolve_path_with_access(cwd, raw, PathAccess::Write)
    }

    pub fn resolve_existing_path_for_write(
        &self,
        cwd: &Path,
        raw: Option<&str>,
    ) -> Result<PathBuf, String> {
        self.resolve_existing_path_with_access(cwd, raw, PathAccess::Write)
    }

    pub fn resolve_path_with_access(
        &self,
        cwd: &Path,
        raw: Option<&str>,
        access: PathAccess,
    ) -> Result<PathBuf, String> {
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
        self.ensure_path_allowed(&normalized, access)?;
        Ok(normalized)
    }

    pub fn command_allowed(&self, name: &str) -> bool {
        self.allowed_external_commands
            .contains(&name.to_ascii_lowercase())
    }

    pub fn check_external_command(&self, name: &str, args: &[String]) -> Result<(), String> {
        let normalized = name.to_ascii_lowercase();
        if !self.allowed_external_commands.contains(&normalized) {
            return Err(format!(
                "external command '{}' is blocked by policy; add it to [external].allow in .tsh-policy.toml or TSH_ALLOW_EXTERNAL",
                name
            ));
        }

        if let Some(program) = self.external_programs.get(&normalized) {
            if !program.allow.is_empty() {
                let first = args.first().map(String::as_str).unwrap_or("");
                if !program
                    .allow
                    .iter()
                    .any(|entry| entry == first || entry == "*")
                {
                    return Err(format!(
                        "external command '{} {}' is blocked by policy; allowed subcommands: {}",
                        name,
                        args.join(" "),
                        program.allow.join(", ")
                    ));
                }
            }

            if !program.deny.is_empty() {
                let joined = args.join(" ");
                if program
                    .deny
                    .iter()
                    .any(|pattern| joined == *pattern || joined.starts_with(&format!("{pattern} ")))
                {
                    return Err(format!(
                        "external command '{} {}' is blocked by deny rules in .tsh-policy.toml",
                        name, joined
                    ));
                }
            }
        }

        Ok(())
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

    fn ensure_path_allowed(&self, candidate: &Path, access: PathAccess) -> Result<(), String> {
        let relative = candidate
            .strip_prefix(&self.workspace_root)
            .unwrap_or(candidate)
            .to_string_lossy()
            .replace('\\', "/");

        if self
            .path_rules
            .deny
            .iter()
            .any(|rule| path_matches_rule(&relative, rule))
        {
            return Err(format!("path '/{}' is denied by policy", relative));
        }

        if access == PathAccess::Write {
            if self
                .path_rules
                .read_only
                .iter()
                .any(|rule| path_matches_rule(&relative, rule))
            {
                return Err(format!("path '/{}' is read-only by policy", relative));
            }
            if !self.path_rules.writable.is_empty()
                && !self
                    .path_rules
                    .writable
                    .iter()
                    .any(|rule| path_matches_rule(&relative, rule))
            {
                return Err(format!("path '/{}' is not writable by policy", relative));
            }
        }

        Ok(())
    }
}

fn path_matches_rule(path: &str, rule: &str) -> bool {
    let normalized_rule = rule.trim().trim_start_matches('/').replace('\\', "/");
    if normalized_rule.is_empty() {
        return false;
    }
    if let Some(prefix) = normalized_rule.strip_suffix('/') {
        path == prefix || path.starts_with(&format!("{prefix}/"))
    } else {
        path == normalized_rule || path.starts_with(&format!("{normalized_rule}/"))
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
    use super::{CapabilityPolicy, PathAccess};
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

    #[test]
    fn loads_read_only_and_allow_rules_from_policy_file() {
        let dirs = TestDirs::new();
        fs::write(
            dirs.root.join(".tsh-policy.toml"),
            r#"
[external]
allow = ["git", "cargo"]

[external.git]
allow = ["status"]
deny = ["push --force"]

[paths]
writable = ["src/"]
read_only = ["Cargo.lock"]
deny = [".env"]
"#,
        )
        .expect("policy file should be written");
        fs::create_dir_all(dirs.root.join("src")).expect("src dir should exist");

        let policy = CapabilityPolicy::load(canonical(&dirs.root)).expect("policy should load");
        let cwd = canonical(&dirs.root);

        assert!(
            policy
                .check_external_command("git", &["status".to_string()])
                .is_ok()
        );
        assert!(
            policy
                .check_external_command("git", &["push".to_string(), "--force".to_string()])
                .is_err()
        );
        assert!(
            policy
                .resolve_path_with_access(&cwd, Some(".env"), PathAccess::Read)
                .is_err()
        );
        assert!(
            policy
                .resolve_path_with_access(&cwd, Some("Cargo.lock"), PathAccess::Write)
                .is_err()
        );
        assert!(
            policy
                .resolve_path_with_access(&cwd, Some("src/main.rs"), PathAccess::Write)
                .is_ok()
        );
        assert!(
            policy
                .resolve_path_with_access(&cwd, Some("docs/readme.md"), PathAccess::Write)
                .is_err()
        );
    }
}
