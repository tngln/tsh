mod cat;
mod ls;
mod read;

use crate::{capability::display_path, command::CommandRegistry};

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    ls::register(registry)?;
    cat::register(registry)?;
    read::register(registry)?;
    Ok(())
}

fn parse_positive_line_number(value: i64, field_name: &str) -> Result<usize, String> {
    if value <= 0 {
        return Err(format!("{field_name} must be a positive integer"));
    }

    usize::try_from(value).map_err(|_| format!("{field_name} is too large"))
}
