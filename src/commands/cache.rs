use crate::context::QpmContext;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};

use clap::Subcommand;
use color_eyre::{Result, eyre::Context};
use qpm_package::models::package::{DependencyId, PackageConfig};
use semver::Version;
use walkdir::WalkDir;

use crate::{models::package::PackageConfigExtensions, terminal::colors::QPMColor};

use super::Command;

#[derive(clap::Args, Debug, Clone)]

pub struct CacheCommand {
    /// Clear the cache
    #[clap(subcommand)]
    pub op: CacheOperation,
}

#[derive(Subcommand, Debug, Clone)]
pub enum CacheOperation {
    /// Clear the cache
    Clear(ClearCommand),
    /// Lists versions for each cached package
    List,
    /// Shows you the current cache path
    Path,
    /// Fixes some dependencies that use technically wrong include paths
    LegacyFix,
}

#[derive(clap::Args, Debug, Clone)]

pub struct ClearCommand {
    pub package: Option<String>,
    pub version: Option<String>,
}

impl Command for CacheCommand {
    fn execute(self, ctx: &QpmContext) -> color_eyre::Result<()> {
        match self.op {
            CacheOperation::Clear(c) => clear(ctx, c)?,
            CacheOperation::List => list(ctx.cache_root()?)?,
            CacheOperation::Path => path(ctx.cache_root()?),
            CacheOperation::LegacyFix => legacy_fix(ctx.cache_root()?)?,
        };
        Ok(())
    }
}

fn clear(ctx: &QpmContext, clear_params: ClearCommand) -> Result<()> {
    let dep_id = clear_params.package.map(DependencyId);
    match (dep_id, clear_params.version) {
        (Some(package), None) => {
            let mut file_repo = ctx.file_repository()?;
            file_repo.remove_package_versions(&package)?;
            println!(
                "Sucessfully removed all versions of {}",
                package.dependency_id_color()
            );
            file_repo.write()?;
            Ok(())
        }
        (Some(package), Some(version_str)) => {
            let mut file_repo = ctx.file_repository()?;
            let version = Version::parse(&version_str)
                .with_context(|| format!("Invalid version {version_str:?}, expected e.g. 1.2.3"))?;
            file_repo.remove_package(&package, &version)?;
            println!(
                "Sucessfully removed {}/{}",
                package.dependency_id_color(),
                version.version_id_color()
            );
            file_repo.write()?;
            Ok(())
        }
        // clear all
        _ => {
            // the registry lives inside the cache root, so this clears it too
            let path = ctx.cache_root()?;
            if path.exists() {
                fs::remove_dir_all(path)
                    .with_context(|| format!("Failed to remove cache {path:?}"))?;
            }
            Ok(())
        }
    }
}

fn path(path: &Path) {
    println!("Config path is: {}", path.display().file_path_color());
}

fn list(path: &Path) -> Result<()> {
    if !path.exists() {
        println!("The cache is empty");
        return Ok(());
    }

    for dir in WalkDir::new(path).max_depth(2).min_depth(1) {
        let unwrapped = dir.with_context(|| format!("Unable to list cache {path:?}"))?;
        if unwrapped.depth() == 1 {
            println!(
                "package {}:",
                unwrapped
                    .file_name()
                    .to_string_lossy()
                    .dependency_id_color()
            );
        } else {
            println!(
                " - {}",
                unwrapped.file_name().to_string_lossy().version_id_color()
            );
        }
    }
    Ok(())
}

fn legacy_fix(cache_root: &Path) -> Result<()> {
    for entry in WalkDir::new(cache_root).min_depth(2).max_depth(2) {
        let path = entry
            .with_context(|| format!("Unable to list cache {cache_root:?}"))?
            .into_path()
            .join("src");
        println!("{}", path.display());
        let qpm_path = &path;
        if !qpm_path.exists() {
            continue;
        }
        let shared_path = path.join(PackageConfig::read(qpm_path)?.shared_directory);

        for entry in WalkDir::new(shared_path) {
            let entry_path = entry.unwrap().into_path();
            if entry_path.is_file() {
                let mut file = match File::open(&entry_path) {
                    Ok(o) => o,
                    Err(e) => panic!(
                        "Opening file {} to read failed: {}",
                        entry_path.display().file_path_color(),
                        e
                    ),
                };

                let mut buf: String = "".to_string();
                match file.read_to_string(&mut buf) {
                    Ok(_) => {}
                    Err(e) => {
                        #[cfg(debug_assertions)]
                        println!(
                            "reading file {} to string failed: {}",
                            entry_path.display().file_path_color(),
                            e
                        );
                        continue;
                    }
                };
                fs_extra::file::remove(&entry_path)?;
                let mut file = std::fs::File::create(&entry_path)?;
                file.write_all(
                    buf.replace(
                        "#include \"extern/beatsaber-hook/",
                        "#include \"beatsaber-hook/",
                    )
                    .as_bytes(),
                )?;
            }
        }
    }

    Ok(())
}
