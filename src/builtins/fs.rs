mod cat;
mod cp;
mod ls;
mod mkdir;
mod mv;
mod read;
mod rm;
mod touch;

use crate::{capability::display_path, command::CommandRegistry};
use std::{fs, path::Path};

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    ls::register(registry)?;
    cat::register(registry)?;
    read::register(registry)?;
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
