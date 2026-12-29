use crate::context::QpmContext;
use std::{fs::File, io::BufReader, path::PathBuf};

use clap::Args;
use color_eyre::eyre::{Context, bail};
use qpm_package::models::{package::PackageConfig, shared_package::SharedPackageConfig};

use crate::{models::package::PackageConfigExtensions, terminal::colors::QPMColor};

use super::{Command, restore::SharedPackageRestoreExtensions};

#[derive(Args, Debug, Clone)]
pub struct InstallCommand {
    /// Path to the qpkg file to install
    #[clap(short = 'p', long = "path")]
    qpkg_path: Option<PathBuf>,

    /// URL of the qpkg to install
    #[clap(short = 'u', long = "url")]
    qpkg_url: Option<String>,

    /// Override the version of the qpkg to install
    #[clap(long = "version")]
    pub version_override: Option<String>,

    /// Whether to skip validation of the binaries
    #[clap(long, default_value = "false")]
    pub no_validate: bool,

    /// Whether to install the qpkg as a legacy package
    #[clap(long, default_value = "false")]
    pub legacy: bool,
}

impl Command for InstallCommand {
    fn execute(self, ctx: &QpmContext) -> color_eyre::Result<()> {
        if self.legacy {
            return self.local_install(ctx);
        }
        self.qpkg_install(ctx)?;
        Ok(())
    }
}

impl InstallCommand {
    fn qpkg_install(self, ctx: &QpmContext) -> Result<(), color_eyre::eyre::Error> {
        let version = self
            .version_override
            .map(|v| {
                v.parse::<semver::Version>()
                    .with_context(|| format!("Invalid --version {v:?}, expected e.g. 1.2.3"))
            })
            .transpose()?;

        let mut file_repo = ctx.file_repository()?;

        let package = if let Some(qpkg_path) = &self.qpkg_path {
            println!("Installing qpkg from path: {}", qpkg_path.display());

            let qpkg_file = File::open(qpkg_path)
                .with_context(|| format!("Failed to open qpkg file {qpkg_path:?}"))?;
            let qpkg_file = BufReader::new(qpkg_file);

            file_repo
                .install_qpkg(qpkg_file, true, version)
                .with_context(|| format!("Installing qpkg {qpkg_path:?} failed"))?
        } else if let Some(qpkg_url) = &self.qpkg_url {
            println!("Installing qpkg from URL: {qpkg_url}");

            file_repo
                .install_qpkg_from_url(ctx.online_agent()?, qpkg_url, None, true, version)
                .with_context(|| format!("Installing qpkg from {qpkg_url} failed"))?
        } else {
            bail!(
                "Nothing to install, pass either --path <file> or --url <url>. To create a qpkg from this project, run `qpm2 qpkg`"
            );
        };

        println!(
            "Successfully installed qpkg: {}:{}",
            package.config.id.dependency_id_color(),
            package.config.version.version_id_color()
        );

        Ok(())
    }

    fn local_install(&self, ctx: &QpmContext) -> Result<(), color_eyre::eyre::Error> {
        println!("Publishing package to local file repository");
        let (shared_package, _) =
            SharedPackageConfig::read_or_restore(ctx, &PackageConfig::read(".")?)?;
        let project_folder = PathBuf::from(".").canonicalize()?;
        let binaries = shared_package
            .config
            .workspace
            .out_binaries
            .clone()
            .unwrap_or_default();
        if !self.no_validate {
            println!("Skipping validation of binaries");
        } else {
            for binary in &binaries {
                if !binary.exists() {
                    bail!(
                        "Binary file {} does not exist, build the project first",
                        binary.display()
                    );
                }
            }
        }
        let mut file_repo = ctx.file_repository()?;
        file_repo.copy_to_cache(&shared_package.config, project_folder, binaries, false)?;
        // legacy install copies already-built binaries directly, there's no qpkg archive to checksum
        file_repo.add_artifact_to_map(shared_package.config, None, true)?;
        file_repo.write()?;
        Ok(())
    }
}
