use crate::context::QpmContext;
use std::{env, fs::File, io::Read, path::Path};

use clap::Args;

use color_eyre::{
    Section,
    eyre::{Context, Result, eyre},
};
use qpm_package::models::{
    package::{PackageConfig, QPM_JSON},
    shared_package::{QPM_SHARED_JSON, SharedPackageConfig},
};
use semver::Version;

use crate::{
    models::package::PackageConfigExtensions,
    services::{restore::PackageRestorer, semver::req_to_range},
    terminal::colors::QPMColor,
};

use super::Command;

#[derive(Args, Default)]
pub struct RestoreCommand {
    #[clap(default_value = "false", long, short)]
    update: bool,
}

#[cfg(feature = "gitoxide")]
pub(crate) fn is_ignored() -> bool {
    gix::open(".").is_ok_and(|r| {
        let Ok(index) = r.index() else { return false };

        let excludes = r.excludes(&index, None, Default::default());

        excludes.is_ok_and(|mut attribute| {
            attribute
                .at_path(QPM_SHARED_JSON, Some(gix::index::entry::Mode::FILE))
                .is_ok_and(|e| e.is_excluded())
        })
    })
}

#[cfg(not(feature = "gitoxide"))]
pub(crate) fn is_ignored() -> bool {
    false
}

impl Command for RestoreCommand {
    fn execute(self, ctx: &QpmContext) -> color_eyre::Result<()> {
        let package = PackageConfig::read(".").context("Unable to restore dependencies")?;
        let shared_package = restore_package(ctx, package, self.update)?;

        validate_ndk(&shared_package.config)?;

        Ok(())
    }
}

/// Restoring lock files on demand. Lives here rather than in `models`, which shouldn't depend on
/// commands.
pub(crate) trait SharedPackageRestoreExtensions: Sized {
    /// Reads qpm2.shared.json for a command that depends on it, first restoring if it's missing
    /// or out of date with qpm2.json (`package`).
    ///
    /// The returned flag is true if a restore was needed. Unlike `qpm2 restore`, this doesn't
    /// validate the NDK, since not every command reading the lock file uses one.
    fn read_or_restore(ctx: &QpmContext, package: &PackageConfig) -> Result<(Self, bool)>;
}

impl SharedPackageRestoreExtensions for SharedPackageConfig {
    fn read_or_restore(ctx: &QpmContext, package: &PackageConfig) -> Result<(Self, bool)> {
        if Self::exists(".") {
            let shared_package = Self::read(".")?;
            if !needs_restore(Some(&shared_package), package) {
                return Ok((shared_package, false));
            }
        }

        println!("{QPM_SHARED_JSON} is missing or out of date with {QPM_JSON}, restoring");
        let shared_package = restore_package(ctx, package.clone(), false)
            .with_context(|| format!("Unable to bring {QPM_SHARED_JSON} up to date"))?;
        Ok((shared_package, true))
    }
}

/// Restores `package` into the current directory and writes the lock file. Uses the locked
/// versions if they are up to date, unless `update` is set.
fn restore_package(
    ctx: &QpmContext,
    package: PackageConfig,
    update: bool,
) -> Result<SharedPackageConfig> {
    // optionally does not exist
    let mut shared_package_opt = SharedPackageConfig::exists(".")
        .then(|| SharedPackageConfig::read("."))
        .transpose()?;

    let mut repo = ctx.repositories()?;

    // only update if:
    // manually
    // no qpm2.shared.json
    // dependencies have been updated
    let unlocked = update || needs_restore(shared_package_opt.as_ref(), &package);

    if !unlocked && is_ignored() {
        eprintln!("It seems that the current repository has {QPM_SHARED_JSON} ignored. ");
        eprintln!(
            "Please commit it to avoid inconsistent dependency resolving. git add {QPM_SHARED_JSON} --force"
        );
    }

    if unlocked && env::var("CI") == Ok("true".to_string()) {
        eprintln!("Running in CI and using unlocked resolve, this seems like a bug!");
        eprintln!(
            "Make sure {QPM_SHARED_JSON} is not gitignore'd and is committed in the repository"
        );
    }

    // TODO: sanity check. This used to also require the requested triplet to be
    // present in shared_package.locked_triplet before taking the locked-resolve path;
    // now that there's a single config, `!unlocked` (driven by needs_restore) is the only
    // gate. Confirm this still behaves correctly for a shared package restored under
    // the old multi-triplet format or otherwise missing restored_dependencies.
    let restorer = match &mut shared_package_opt {
        // locked resolve
        // only if shared_package is Some() and locked
        Some(shared_package) if !unlocked => {
            // if the same, restore as usual
            println!("Using lock file for restoring");

            // update config
            shared_package.config = package;

            PackageRestorer::locked_resolve(shared_package, &repo)?
        }
        // Unlocked resolve
        _ => {
            println!("Resolving packages");

            PackageRestorer::resolve(package, &repo)?
        }
    };

    let shared_package = restorer.shared_package();

    let file_repo = ctx.file_repository()?;
    restorer.restore(ctx.agent(), ".", &mut repo, &file_repo, ctx.symlink())?;
    shared_package.write(".")?;

    println!(
        "Restored {} with {} dependencies",
        shared_package.config.id.dependency_id_color(),
        restorer.resolved_deps().len()
    );

    Ok(shared_package.clone())
}

/// Whether the lock file can't be used as is for `package`
fn needs_restore(shared_package: Option<&SharedPackageConfig>, package: &PackageConfig) -> bool {
    let Some(shared_package) = shared_package else {
        return true;
    };

    // we just naively compare the package configs for now,
    // if they are different, we consider it modified.
    if shared_package.config != *package {
        return true;
    }

    // The config is also copied into the lock file without resolving (e.g. `qpm2 package edit`),
    // so matching configs don't prove that what was locked still fits.
    if shared_package.env != package.workspace.env.clone().unwrap_or_default() {
        return true;
    }
    package.get_dependencies_combined().any(|(id, dep)| {
        // same range conversion as the resolver, so a fresh resolve always passes this
        !shared_package
            .restored_dependencies
            .get(id)
            .is_some_and(|locked| {
                req_to_range(dep.version_range.clone())
                    .contains(&locked.restored_version.clone().into())
            })
    })
}

pub fn validate_ndk(package: &PackageConfig) -> Result<()> {
    let Some(ndk_req) = package.workspace.ndk.as_ref() else {
        return Ok(());
    };

    let mut ndk_path_str = String::new();

    // early return, the file doesn't exist nothing to validate
    let ndk_path = Path::new("./ndkpath.txt");
    if ndk_path.exists() {
        let mut ndk_file = File::open(ndk_path)?;

        ndk_file.read_to_string(&mut ndk_path_str)?;
        // validate environment variable if possible
    } else if let Some(ndk_path_env) =
        std::env::var_os("ANDROID_NDK_HOME").or_else(|| std::env::var_os("ANDROID_NDK_LATEST_HOME"))
    {
        ndk_path_str = ndk_path_env.to_string_lossy().into_owned();
    }

    let ndk_path = Path::new(ndk_path_str.trim());
    if ndk_path.as_os_str().is_empty() {
        eprintln!("NDK Path is empty, skipping validate NDK version!");
        return Ok(());
    }

    if !ndk_path.exists() {
        return Err(eyre!(
            "NDK path {} does not exist (set by ndkpath.txt or ANDROID_NDK_HOME)",
            ndk_path.display()
        )
        .suggestion("Run `qpm2 ndk resolve -d` to download and configure a matching NDK"));
    }

    let ndk_version_str = ndk_path.file_name().unwrap_or_default().to_string_lossy();
    let Ok(ndk_version) = Version::parse(&ndk_version_str) else {
        println!("Unable to validate {ndk_version_str} is a valid NDK version, skipping");
        return Ok(());
    };

    if !ndk_req.matches(&ndk_version) {
        return Err(eyre!(
            "NDK version {ndk_version} does not satisfy {ndk_req} required by qpm2.json"
        )
        .suggestion("Run `qpm2 ndk resolve -d` to switch to a matching NDK"));
    }

    Ok(())
}
