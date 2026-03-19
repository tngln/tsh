use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Debug, Clone)]
pub struct PolicyConfig {
    pub source_path: Option<PathBuf>,
    pub external_allow: BTreeSet<String>,
    pub external_programs: BTreeMap<String, ExternalProgramPolicy>,
    pub path_rules: PathRules,
    pub limits: LimitsConfig,
}

#[derive(Debug, Clone, Default)]
pub struct ExternalProgramPolicy {
    pub allow: Vec<String>,
    pub deny: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PathRules {
    pub writable: Vec<String>,
    pub read_only: Vec<String>,
    pub deny: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimitsConfig {
    pub max_file_size: Option<u64>,
    pub max_output_lines: Option<usize>,
    pub max_output_bytes: Option<u64>,
    pub run_timeout: Duration,
    pub spawn_timeout: Duration,
    pub max_output_size: u64,
    pub max_concurrent: usize,
    pub max_pipeline_depth: usize,
}

impl Default for LimitsConfig {
    fn default() -> Self {
        Self {
            max_file_size: None,
            max_output_lines: None,
            max_output_bytes: None,
            run_timeout: Duration::from_secs(30),
            spawn_timeout: Duration::from_secs(300),
            max_output_size: 100 * 1024 * 1024,
            max_concurrent: 8,
            max_pipeline_depth: 16,
        }
    }
}

impl PolicyConfig {
    pub fn from_env() -> Self {
        let external_allow = env::var("TSH_ALLOW_EXTERNAL")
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
            source_path: None,
            external_allow,
            external_programs: BTreeMap::new(),
            path_rules: PathRules::default(),
            limits: LimitsConfig::default(),
        }
    }

    pub fn load(workspace_root: &Path) -> Result<Self, String> {
        let policy_path = workspace_root.join(".tsh-policy.toml");
        if !policy_path.exists() {
            return Ok(Self::from_env());
        }

        let bytes = fs::read(&policy_path)
            .map_err(|error| format!("failed to read '{}': {error}", policy_path.display()))?;
        let content = String::from_utf8(bytes).map_err(|error| {
            format!(
                "policy file '{}' is not valid UTF-8: {error}",
                policy_path.display()
            )
        })?;
        let value = content
            .parse::<toml::Value>()
            .map_err(|error| format!("failed to parse '{}': {error}", policy_path.display()))?;

        let mut config = Self::from_env();
        config.source_path = Some(policy_path);
        config.apply_toml(value)?;
        Ok(config)
    }

    fn apply_toml(&mut self, value: toml::Value) -> Result<(), String> {
        let root = value
            .as_table()
            .ok_or_else(|| "policy root must be a TOML table".to_string())?;

        if let Some(external) = root.get("external").and_then(toml::Value::as_table) {
            if let Some(allow) = external.get("allow") {
                self.external_allow = parse_string_list(allow, "[external].allow")?
                    .into_iter()
                    .map(|item| item.to_ascii_lowercase())
                    .collect();
            }

            for (program, section) in external {
                if program == "allow" {
                    continue;
                }
                let table = section.as_table().ok_or_else(|| {
                    format!("[external.{program}] must be a TOML table when present")
                })?;
                let allow = table
                    .get("allow")
                    .map(|value| parse_string_list(value, &format!("[external.{program}].allow")))
                    .transpose()?
                    .unwrap_or_default();
                let deny = table
                    .get("deny")
                    .map(|value| parse_string_list(value, &format!("[external.{program}].deny")))
                    .transpose()?
                    .unwrap_or_default();
                self.external_programs.insert(
                    program.to_ascii_lowercase(),
                    ExternalProgramPolicy { allow, deny },
                );
            }
        }

        if let Some(paths) = root.get("paths").and_then(toml::Value::as_table) {
            self.path_rules = PathRules {
                writable: paths
                    .get("writable")
                    .map(|value| parse_string_list(value, "[paths].writable"))
                    .transpose()?
                    .unwrap_or_default(),
                read_only: paths
                    .get("read_only")
                    .map(|value| parse_string_list(value, "[paths].read_only"))
                    .transpose()?
                    .unwrap_or_default(),
                deny: paths
                    .get("deny")
                    .map(|value| parse_string_list(value, "[paths].deny"))
                    .transpose()?
                    .unwrap_or_default(),
            };
        }

        if let Some(limits) = root.get("limits").and_then(toml::Value::as_table) {
            if let Some(value) = limits.get("max_file_size") {
                self.limits.max_file_size =
                    Some(parse_size_value(value, "[limits].max_file_size")?);
            }
            if let Some(value) = limits.get("max_output_lines") {
                self.limits.max_output_lines =
                    Some(parse_usize_value(value, "[limits].max_output_lines")?);
            }
            if let Some(value) = limits.get("max_output_bytes") {
                self.limits.max_output_bytes =
                    Some(parse_size_value(value, "[limits].max_output_bytes")?);
            }
            if let Some(value) = limits.get("run_timeout") {
                self.limits.run_timeout = parse_duration_value(value, "[limits].run_timeout")?;
            }
            if let Some(value) = limits.get("spawn_timeout") {
                self.limits.spawn_timeout = parse_duration_value(value, "[limits].spawn_timeout")?;
            }
            if let Some(value) = limits.get("max_output_size") {
                self.limits.max_output_size = parse_size_value(value, "[limits].max_output_size")?;
            }
            if let Some(value) = limits.get("max_concurrent") {
                self.limits.max_concurrent = parse_usize_value(value, "[limits].max_concurrent")?;
            }
            if let Some(value) = limits.get("max_pipeline_depth") {
                self.limits.max_pipeline_depth =
                    parse_usize_value(value, "[limits].max_pipeline_depth")?;
            }
        }

        Ok(())
    }
}

fn parse_string_list(value: &toml::Value, field_name: &str) -> Result<Vec<String>, String> {
    let array = value
        .as_array()
        .ok_or_else(|| format!("{field_name} must be an array of strings"))?;
    array
        .iter()
        .map(|entry| {
            entry
                .as_str()
                .map(ToOwned::to_owned)
                .ok_or_else(|| format!("{field_name} must contain only strings"))
        })
        .collect()
}

fn parse_duration_value(value: &toml::Value, field_name: &str) -> Result<Duration, String> {
    let raw = value
        .as_str()
        .ok_or_else(|| format!("{field_name} must be a duration string"))?;
    parse_duration_str(raw).map_err(|error| format!("{field_name}: {error}"))
}

fn parse_size_value(value: &toml::Value, field_name: &str) -> Result<u64, String> {
    let raw = value
        .as_str()
        .ok_or_else(|| format!("{field_name} must be a size string"))?;
    parse_size_str(raw).map_err(|error| format!("{field_name}: {error}"))
}

fn parse_usize_value(value: &toml::Value, field_name: &str) -> Result<usize, String> {
    let int = value
        .as_integer()
        .ok_or_else(|| format!("{field_name} must be an integer"))?;
    usize::try_from(int).map_err(|_| format!("{field_name} must be zero or greater"))
}

pub fn parse_duration_str(raw: &str) -> Result<Duration, String> {
    let trimmed = raw.trim();
    let split_index = trimmed
        .find(|ch: char| !ch.is_ascii_digit())
        .ok_or_else(|| "duration must include a unit suffix such as ms, s, m, or h".to_string())?;
    let (number, unit) = trimmed.split_at(split_index);
    let value = number
        .parse::<u64>()
        .map_err(|_| format!("invalid duration value '{raw}'"))?;
    match unit {
        "ms" => Ok(Duration::from_millis(value)),
        "s" => Ok(Duration::from_secs(value)),
        "m" => Ok(Duration::from_secs(value * 60)),
        "h" => Ok(Duration::from_secs(value * 60 * 60)),
        _ => Err(format!("unsupported duration unit in '{raw}'")),
    }
}

pub fn parse_size_str(raw: &str) -> Result<u64, String> {
    let trimmed = raw.trim();
    let split_index = trimmed
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(trimmed.len());
    let (number, unit) = trimmed.split_at(split_index);
    let value = number
        .parse::<u64>()
        .map_err(|_| format!("invalid size value '{raw}'"))?;
    match unit {
        "" | "B" => Ok(value),
        "K" | "KB" => Ok(value * 1024),
        "M" | "MB" => Ok(value * 1024 * 1024),
        "G" | "GB" => Ok(value * 1024 * 1024 * 1024),
        _ => Err(format!("unsupported size unit in '{raw}'")),
    }
}

#[cfg(test)]
mod tests {
    use super::{PolicyConfig, parse_duration_str, parse_size_str};
    use std::{fs, path::PathBuf, time::SystemTime};

    fn temp_root() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .expect("time should move forward")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("tsh-policy-{nonce}"));
        fs::create_dir_all(&root).expect("temp root should be created");
        root
    }

    #[test]
    fn parses_duration_and_size_units() {
        assert_eq!(
            parse_duration_str("30s").expect("duration"),
            std::time::Duration::from_secs(30)
        );
        assert_eq!(parse_size_str("10MB").expect("size"), 10 * 1024 * 1024);
    }

    #[test]
    fn loads_policy_file_sections() {
        let root = temp_root();
        fs::write(
            root.join(".tsh-policy.toml"),
            r#"
[external]
allow = ["git", "cargo"]

[external.git]
allow = ["status", "log"]
deny = ["push --force"]

[paths]
writable = ["src/"]
read_only = ["Cargo.lock"]
deny = [".env"]

[limits]
run_timeout = "45s"
max_output_size = "20MB"
max_concurrent = 4
"#,
        )
        .expect("policy file should be written");

        let policy = PolicyConfig::load(&root).expect("policy should load");
        assert!(policy.external_allow.contains("git"));
        assert_eq!(policy.external_programs["git"].allow, vec!["status", "log"]);
        assert_eq!(policy.path_rules.writable, vec!["src/"]);
        assert_eq!(policy.limits.max_output_size, 20 * 1024 * 1024);

        let _ = fs::remove_dir_all(root);
    }
}
