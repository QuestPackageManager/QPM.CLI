use crate::context::QpmContext;
use clap::{Args, ValueEnum};
use color_eyre::{Section, eyre::eyre};
use qpm_package::models::{package::PackageConfig, shared_package::SharedPackageConfig};

use crate::{
    models::{config::get_publish_keyring, package::PackageConfigExtensions},
    repository::qpackages::QPMRepository,
    services::publish::PackagePublisher,
    terminal::colors::QPMColor,
};

use super::{Command, restore::SharedPackageRestoreExtensions};

#[derive(ValueEnum, Debug, Clone)]
enum Backend {
    #[clap(name = "qpackages")]
    QPackages,
}

#[derive(Args, Debug, Clone)]

pub struct PublishCommand {
    /// The url to the qpkg
    pub qpkg_url: String,

    #[clap(long, default_value = "qpackages")]
    backend: Backend,

    /// the authorization header to use for publishing, if present
    #[clap(long = "token")]
    pub publish_auth: Option<String>,
}

impl Command for PublishCommand {
    fn execute(self, ctx: &QpmContext) -> color_eyre::Result<()> {
        let package = PackageConfig::read(".")?;
        let (shared_package, _) = SharedPackageConfig::read_or_restore(ctx, &package)?;
        let qpackages = QPMRepository::new(ctx.online_agent()?.clone());

        let publisher = PackagePublisher::validate(
            ctx.online_agent()?,
            package,
            &shared_package,
            self.qpkg_url.clone(),
            &qpackages,
        )?;

        let auth_token = match &self.publish_auth {
            Some(key) => key.clone(),
            // Empty strings are None, you shouldn't be able to publish with a None
            None => get_publish_keyring()
                .and_then(|p| p.get_password().ok())
                .ok_or_else(|| {
                    eyre!("No publish key given, and none is stored in the system keyring")
                        .suggestion(
                            "Pass --token <key>, or store one with `qpm2 config publish <key>`",
                        )
                })?,
        };

        let published = match self.backend {
            Backend::QPackages => publisher.publish_to_qpackages(&qpackages, &auth_token)?,
        };

        println!(
            "Package {} v{} published!",
            published.config.id.dependency_id_color(),
            published.config.version.version_id_color()
        );

        Ok(())
    }
}
