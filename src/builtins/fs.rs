mod cat;
mod checksum;
mod cp;
mod head;
mod ls;
mod mkdir;
mod mv;
mod path;
mod read;
mod rm;
mod stat;
mod tail;
mod touch;
mod wc;

use crate::{capability::display_path, command::CommandRegistry};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    ls::register(registry)?;
    cat::register(registry)?;
    read::register(registry)?;
    head::register(registry)?;
    tail::register(registry)?;
    wc::register(registry)?;
    stat::register(registry)?;
    checksum::register(registry)?;
    path::register(registry)?;
    mkdir::register(registry)?;
    touch::register(registry)?;
    cp::register(registry)?;
    mv::register(registry)?;
    rm::register(registry)?;
    Ok(())
}

fn parse_positive_line_number(value: i64, field_name: &str) -> Result<usize, String> {
    if value <= 0 {
        return Err(format!("{field_name} must be a positive integer"));
    }

    usize::try_from(value).map_err(|_| format!("{field_name} is too large"))
}

fn ensure_parent_directory(path: &Path, display_path: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!("failed to create parent directory for '{display_path}': {error}")
        })?;
    }
    Ok(())
}

fn parse_non_negative_int(value: i64, field_name: &str) -> Result<usize, String> {
    if value < 0 {
        return Err(format!("{field_name} must be zero or greater"));
    }

    usize::try_from(value).map_err(|_| format!("{field_name} is too large"))
}

fn read_text_input(
    ctx: &crate::command::CommandContext<'_>,
    path_name: &str,
) -> Result<(Option<String>, String), String> {
    match ctx.args.string(path_name) {
        Some(target) => {
            let path = ctx
                .policy
                .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
            let display_path = ctx.display_path(&path);
            let content = crate::text_io::read_text_file(&path, &display_path)?;
            Ok((Some(display_path), content))
        }
        None => {
            let content = ctx
                .stdin
                .ok_or_else(|| format!("{path_name} is required unless stdin is provided"))?;
            Ok((None, content.to_string()))
        }
    }
}

fn split_text_lines(content: &str) -> Vec<String> {
    if content.is_empty() {
        return Vec::new();
    }

    let mut lines = content
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
        .collect::<Vec<_>>();
    if content.ends_with('\n') {
        let _ = lines.pop();
    }
    lines
}

fn display_relative_path(path: &Path) -> String {
    let rendered = display_path(path).replace('\\', "/");
    if rendered.starts_with('/') {
        rendered
    } else {
        format!("/{rendered}")
    }
}

fn normalize_relative_path(path: &Path) -> String {
    let mut normalized = PathBuf::new();

    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => {}
        }
    }

    if normalized.as_os_str().is_empty() {
        "/".to_string()
    } else {
        display_relative_path(&normalized)
    }
}

fn format_system_time(time: std::time::SystemTime) -> Result<String, String> {
    let datetime = OffsetDateTime::from(time);
    datetime
        .format(&Rfc3339)
        .map_err(|error| format!("failed to format timestamp: {error}"))
}

#[derive(Clone, Copy)]
struct FsCount {
    files: usize,
    dirs: usize,
}

fn copy_path(src: &Path, dst: &Path, display_dst: &str) -> Result<FsCount, String> {
    let metadata = fs::metadata(src)
        .map_err(|error| format!("failed to inspect '{}': {error}", display_path(src)))?;

    if metadata.is_dir() {
        fs::create_dir_all(dst)
            .map_err(|error| format!("failed to create '{display_dst}': {error}"))?;
        let mut total = FsCount { files: 0, dirs: 1 };
        for entry in fs::read_dir(src)
            .map_err(|error| format!("failed to list '{}': {error}", display_path(src)))?
        {
            let entry = entry
                .map_err(|error| format!("failed to enumerate '{}': {error}", display_path(src)))?;
            let child_src = entry.path();
            let child_dst = dst.join(entry.file_name());
            let child_display = display_path(&child_dst);
            let child = copy_path(&child_src, &child_dst, &child_display)?;
            total.files += child.files;
            total.dirs += child.dirs;
        }
        Ok(total)
    } else {
        ensure_parent_directory(dst, display_dst)?;
        fs::copy(src, dst).map_err(|error| {
            format!(
                "failed to copy '{}' -> '{}': {error}",
                display_path(src),
                display_dst
            )
        })?;
        Ok(FsCount { files: 1, dirs: 0 })
    }
}

fn count_path(path: &Path) -> Result<FsCount, String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("failed to inspect '{}': {error}", display_path(path)))?;
    if metadata.is_dir() {
        let mut total = FsCount { files: 0, dirs: 1 };
        for entry in fs::read_dir(path)
            .map_err(|error| format!("failed to list '{}': {error}", display_path(path)))?
        {
            let entry = entry.map_err(|error| {
                format!("failed to enumerate '{}': {error}", display_path(path))
            })?;
            let child = count_path(&entry.path())?;
            total.files += child.files;
            total.dirs += child.dirs;
        }
        Ok(total)
    } else {
        Ok(FsCount { files: 1, dirs: 0 })
    }
}
