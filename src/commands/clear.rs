use crate::context::QpmContext;
use std::{fs, path::Path};

use crate::terminal::colors::QPMColor;
use clap::Args;
use color_eyre::{
    Result,
    eyre::{Context, bail},
};
use qpm_package::models::{package::PackageConfig, shared_package::QPM_SHARED_JSON};
use walkdir::WalkDir;

use crate::models::package::PackageConfigExtensions;

use super::Command;

#[derive(Args)]
pub struct ClearCommand {}

impl Command for ClearCommand {
    fn execute(self, _ctx: &QpmContext) -> color_eyre::Result<()> {
        remove_dependencies_dir()?;
        remove(QPM_SHARED_JSON)?;
        Ok(())
    }
}

fn remove(p: &str) -> Result<()> {
    if !Path::new(p).exists() {
        return Ok(());
    }

    fs::remove_file(p).with_context(|| format!("Unable to delete {p}"))?;
    Ok(())
}

fn remove_dependencies_dir() -> Result<()> {
    let package = PackageConfig::read(".")?;
    let extern_path = Path::new(&package.dependencies_directory);

    if !extern_path.exists() {
        return Ok(());
    }

    let current_path = Path::new(".");

    let extern_path_canonical = extern_path.canonicalize()?;

    // If extern is "" or ".." etc. or is a path that is an
    // ancestor of the current directory, fail fast
    if current_path.canonicalize()? == extern_path_canonical
        || current_path.ancestors().any(|path| {
            path.exists()
                && path
                    .canonicalize()
                    .is_ok_and(|p| p == extern_path_canonical)
        })
    {
        bail!(
            "Refusing to clear: current path {} would be deleted since the dependencies directory {} is empty, the current directory or one of its ancestors",
            current_path.display().file_path_color(),
            extern_path.display().file_path_color()
        );
    }

    for entry in WalkDir::new(extern_path_canonical).min_depth(1) {
        let path = entry?.into_path();
        #[cfg(debug_assertions)]
        println!("Path: {}", path.display().file_path_color());
        if path.is_symlink() {
            if path.is_dir() {
                #[cfg(debug_assertions)]
                println!("Was symlink dir!");
                if let Err(e) = crate::utils::symlink::remove_symlink_dir(&path) {
                    println!(
                        "Failed to remove symlink for directory {}: {}",
                        path.display().file_path_color(),
                        e
                    );
                }
            } else if path.is_file() {
                #[cfg(debug_assertions)]
                println!("Was symlink file!");
                if let Err(e) = crate::utils::symlink::remove_symlink_file(&path) {
                    println!(
                        "Failed to remove symlink for file {}: {}",
                        path.display().file_path_color(),
                        e
                    );
                }
            } else {
                #[cfg(debug_assertions)]
                println!("Was broken symlink!");
                if let Err(ed) = std::fs::remove_dir(&path)
                    && let Err(ef) = std::fs::remove_file(&path)
                {
                    println!(
                        "Failed to remove broken symlink for {}:\nAttempt 1 (dir):{}\nAttempt 2 (file):{}",
                        path.display().file_path_color(),
                        ed,
                        ef
                    );
                }
            }
        }
    }

    fs::remove_dir_all(extern_path).with_context(|| format!("Unable to delete {extern_path:?}"))?;
    Ok(())
}
