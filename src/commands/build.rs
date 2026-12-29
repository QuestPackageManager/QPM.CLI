//! Build command: Compiles a mod using the configured build script.
//!
//! Process:
//! 1. Restore dependencies if qpm2.shared.json is missing or out of date with qpm2.json
//! 2. Resolve NDK if --ndk-resolve flag is set
//! 3. Execute build script from workspace.scripts.build
//! 4. Optionally create QMOD package if --qmod flag is set

use crate::context::QpmContext;
use std::path::PathBuf;

use clap::Args;
use color_eyre::eyre::{Context, ContextCompat};
use qpm_package::{
    extensions::workspace::WorkspaceConfigExtensions,
    models::{package::PackageConfig, shared_package::SharedPackageConfig},
};

use crate::{
    commands::{
        ndk::{Ndk, ResolveArgs},
        qmod::zip,
        restore::SharedPackageRestoreExtensions,
        scripts,
    },
    models::package::PackageConfigExtensions,
    repository::file::FileRepository,
    terminal::colors::QPMColor,
};

use super::Command;

/// Builds mod: restores dependencies, runs build script, copies binaries
#[derive(Args, Clone, Debug)]
pub struct BuildCommand {
    pub args: Option<Vec<String>>,

    /// Where to output the build artifacts
    #[clap(short, long)]
    pub out_dir: Option<PathBuf>,

    /// Whether to zip the output as a qmod
    /// This does not set the QMOD url
    #[clap(long, default_value = "false")]
    pub qmod: bool,

    /// The build script to run
    #[clap(long)]
    pub build_script: Option<String>,

    /// If to resolve NDK dependencies
    #[clap(long, default_value = "false")]
    pub ndk_resolve: bool,
}

impl Command for BuildCommand {
    /// Executes the build workflow: restore -> resolve NDK -> build -> qmod (optional)
    fn execute(self, ctx: &QpmContext) -> color_eyre::Result<()> {
        let package = PackageConfig::read(".")?;

        let out_dir = self
            .out_dir
            .unwrap_or_else(|| FileRepository::build_path(&package.dependencies_directory));

        let build_script = match self.build_script {
            Some(script) => Some(package.workspace.scripts.get(&script).with_context(|| {
                format!("Could not find build script {script} in workspace.scripts of qpm2.json")
            })?),
            None => package.workspace.get_build(),
        };

        let args = self.args.unwrap_or_default();

        let (_, restored) = SharedPackageConfig::read_or_restore(ctx, &package)?;
        if restored {
            if self.ndk_resolve {
                let ndk = Ndk {
                    op: crate::commands::ndk::NdkOperation::Resolve(ResolveArgs {
                        download: true,
                        ignore_missing: false,
                    }),
                    quiet: false,
                };

                ndk.execute(ctx)
                    .context("Failed to resolve NDK dependencies")?;
            }
        }

        // run build
        if let Some(build_script) = &build_script {
            println!("Building QPKG for {}", package.id.dependency_id_color());
            scripts::invoke_script(ctx, build_script, &args, &package)?;
        }

        // finally qmod
        if self.qmod {
            zip::execute_qmod_zip_operation(ctx, Default::default(), vec![out_dir.clone()])
                .context("Making qmod")?;
        }

        Ok(())
    }
}
