mod cd;
mod pwd;

use crate::command::CommandRegistry;

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    pwd::register(registry)?;
    cd::register(registry)?;
    Ok(())
}
