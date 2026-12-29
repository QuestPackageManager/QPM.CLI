use crate::context::QpmContext;
use clap::Args;
use qpm_package::models::package::PackageConfig;
use semver::Version;

use super::sync_lock_file;
use crate::{commands::Command, models::package::PackageConfigExtensions};

#[derive(Args, Debug, Clone)]

pub struct EditArgs {
    ///Edit the version property of the package
    #[clap(long)]
    pub version: Option<Version>,
}

impl Command for EditArgs {
    fn execute(self, _ctx: &QpmContext) -> color_eyre::Result<()> {
        let mut package = PackageConfig::read(".")?;
        let previous = package.clone();
        let mut any_changed = false;
        if let Some(version) = self.version {
            package_set_version(&mut package, version);
            any_changed = true;
        }

        if any_changed {
            package.write(".")?;
            sync_lock_file(&previous, package)?;
        }
        Ok(())
    }
}

fn package_set_version(package: &mut PackageConfig, version: Version) {
    println!("Setting package version: {version}");
    package.version = version;
}
