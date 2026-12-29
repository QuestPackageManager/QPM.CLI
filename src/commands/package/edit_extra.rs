use crate::context::QpmContext;
use clap::Args;
use qpm_package::models::package::PackageConfig;

use super::sync_lock_file;
use crate::{commands::Command, models::package::PackageConfigExtensions};

#[derive(Args, Debug, Clone)]

pub struct EditExtraArgs {
    /// Provide a link to the mod
    #[clap(long = "modLink")]
    pub mod_link: Option<String>,

    /// Provide a qmod id to set the extra for
    #[clap(long = "qmodId")]
    pub qmod_id: Option<String>,
}

impl Command for EditExtraArgs {
    fn execute(self, _ctx: &QpmContext) -> color_eyre::Result<()> {
        let mut package = PackageConfig::read(".")?;
        let previous = package.clone();

        let mut any_changed = false;

        if let Some(mod_link) = self.mod_link {
            println!("Setting mod_link: {mod_link:#?}");
            package.qmod.download_url = Some(mod_link);
            any_changed = true;
        }

        if let Some(qmod_id) = self.qmod_id {
            println!("Setting qmod_id: {qmod_id:#?}");
            package.qmod.id = Some(qmod_id);
            any_changed = true;
        }

        if any_changed {
            package.write(".")?;
            sync_lock_file(&previous, package)?;
        }
        Ok(())
    }
}
