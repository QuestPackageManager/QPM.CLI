use crate::terminal::colors::QPMColor;
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{BufReader, ErrorKind},
    path::Path,
};

use color_eyre::{
    Result, Section,
    eyre::{Context, ContextCompat, Report},
};
use qpm_package::models::{
    package::{DependencyId, PackageConfig, PackageDependency, QPM_JSON, QmodDependencyMode},
    shared_package::{QPM_SHARED_JSON, SharedPackageConfig},
};
use qpm_qmod::models::mod_json::{ModDependency, ModJson};
use semver::VersionReq;

use crate::{
    repository::{Repository, file::FileRepository},
    utils::json,
};

use super::{
    schemas::{SchemaLinks, WithSchema},
    toolchain,
};

pub trait PackageConfigExtensions {
    fn exists<P: AsRef<Path>>(dir: P) -> bool;
    fn read<P: AsRef<Path>>(dir: P) -> Result<Self>
    where
        Self: std::marker::Sized;
    fn write<P: AsRef<Path>>(&self, dir: P) -> Result<()>;
    fn run_if_version(
        &self,
        req: &VersionReq,
        func: impl FnOnce() -> color_eyre::Result<()>,
    ) -> color_eyre::Result<()>;
    fn matches_version(&self, req: &VersionReq) -> bool;

    fn validate(&self) -> color_eyre::Result<()>;
}
/// Package config of QPM v1, only read by `qpm2 migrate`
const LEGACY_QPM_JSON: &str = "qpm.json";

pub trait SharedPackageConfigExtensions: Sized {
    fn to_mod_json(self, repo: &impl Repository) -> Result<ModJson>;

    fn try_write_toolchain(&self, repo: &impl Repository, file_repo: &FileRepository)
    -> Result<()>;

    fn get_env(&self) -> BTreeMap<String, String>;
}

impl PackageConfigExtensions for PackageConfig {
    fn read<P: AsRef<Path>>(dir: P) -> Result<Self> {
        let path = dir.as_ref().join(QPM_JSON);
        let file = File::open(&path).map_err(|err| {
            let not_found = err.kind() == ErrorKind::NotFound;
            let report = Report::new(err).wrap_err(format!("Unable to open {path:?}"));

            // reads from the package cache use other directories, where this advice is no use
            if !not_found || dir.as_ref() != Path::new(".") {
                report
            } else if Path::new(LEGACY_QPM_JSON).exists() {
                report.suggestion(format!(
                    "This looks like a QPM v1 project, convert it with {}",
                    "qpm2 migrate".command_color()
                ))
            } else {
                report.suggestion(format!(
                    "Run this from your project's root, or create a package with {}",
                    "qpm2 package create".command_color()
                ))
            }
        })?;
        let res = json::json_from_reader_fast::<_, Self>(BufReader::new(file))
            .with_context(|| format!("Unable to parse package config {path:?}"))?;
        res.validate()?;

        Ok(res)
    }

    fn write<P: AsRef<Path>>(&self, dir: P) -> Result<()> {
        let path = dir.as_ref().join(QPM_JSON);
        let file = File::create(&path).with_context(|| format!("Unable to create {path:?}"))?;

        serde_json::to_writer_pretty(
            file,
            &WithSchema {
                schema: SchemaLinks::PACKAGE_CONFIG,
                value: self,
            },
        )
        .with_context(|| format!("Unable to write package config {path:?}"))?;
        Ok(())
    }

    fn exists<P: AsRef<Path>>(dir: P) -> bool {
        dir.as_ref().join(QPM_JSON).exists()
    }

    fn run_if_version(
        &self,
        req: &VersionReq,
        func: impl FnOnce() -> color_eyre::Result<()>,
    ) -> color_eyre::Result<()> {
        if req.matches(&self.version) {
            return func();
        }

        Ok(())
    }
    fn matches_version(&self, req: &VersionReq) -> bool {
        req.matches(&self.version)
    }

    fn validate(&self) -> color_eyre::Result<()> {
        let default = Self::default();

        if self.config_version.major != default.config_version.major {
            eprintln!(
                "Warning: qpm2.json uses config version {}, but this qpm2 expects {}",
                self.config_version, default.config_version
            );
        }

        Ok(())
    }
}
impl PackageConfigExtensions for SharedPackageConfig {
    fn read<P: AsRef<Path>>(dir: P) -> Result<Self> {
        let path = dir.as_ref().join(QPM_SHARED_JSON);
        let file = File::open(&path)
            .with_context(|| format!("Unable to open {path:?}"))
            .suggestion(format!("Try running {}", "qpm2 restore".command_color()))?;

        json::json_from_reader_fast(BufReader::new(file))
            .with_context(|| format!("Unable to parse lock file {path:?}"))
    }

    fn write<P: AsRef<Path>>(&self, dir: P) -> Result<()> {
        let path = dir.as_ref().join(QPM_SHARED_JSON);
        let file = File::create(&path).with_context(|| format!("Unable to create {path:?}"))?;

        serde_json::to_writer_pretty(
            file,
            &WithSchema {
                schema: SchemaLinks::SHARED_PACKAGE_CONFIG,
                value: self,
            },
        )
        .with_context(|| format!("Unable to write lock file {path:?}"))?;
        Ok(())
    }
    fn exists<P: AsRef<Path>>(dir: P) -> bool {
        dir.as_ref().join(QPM_SHARED_JSON).exists()
    }

    fn run_if_version(
        &self,
        req: &VersionReq,
        func: impl FnOnce() -> color_eyre::Result<()>,
    ) -> color_eyre::Result<()> {
        self.config.run_if_version(req, func)
    }

    fn matches_version(&self, req: &VersionReq) -> bool {
        self.config.matches_version(req)
    }

    fn validate(&self) -> color_eyre::Result<()> {
        self.config.validate()
    }
}

/// Stores information about a dependency bundle
/// This includes the package config and triplet settings for the dependency
struct DependencyBundle<'a> {
    /// Package of the dependency, as resolved from the repository
    restored_config: PackageConfig,

    /// The dependency as specified in the root package
    dependency: &'a PackageDependency,
}

impl SharedPackageConfigExtensions for SharedPackageConfig {
    fn to_mod_json(self, repo: &impl Repository) -> Result<ModJson> {
        // Map of directly referenced dependencies (including dev ones)
        let direct_dependencies: HashMap<DependencyId, _> = self
            .config
            .get_dependencies_combined()
            .filter_map(|(dep_id, dependency)| {
                // get the restored dependency info
                let shared_dep = self.restored_dependencies.get(dep_id)?;
                Some((dep_id, dependency, shared_dep))
            })
            .map(
                |(dep_id, dependency, shared_dep)| -> Result<(DependencyId, DependencyBundle)> {
                    // get the package config for the dependency
                    let dep_package = repo
                        .get_package(dep_id, &shared_dep.restored_version)?
                        .with_context(|| { format!(
                                "Package {dep_id}:{} from qpm2.shared.json was not found, run `qpm2 restore`",
                                shared_dep.restored_version) })?;

                    let result = DependencyBundle {
                        dependency,
                        restored_config: dep_package.config,
                    };
                    Ok((dep_id.clone(), result))
                },
            )
            .collect::<Result<_>>()?;

        // downloadable mods links n stuff
        // mods that are header-only but provide qmods can be added as deps
        // Must be directly referenced in qpm2.json (as a dependency or dev dependency)
        let mods: Vec<ModDependency> = direct_dependencies
            .values()
            // only on the qmod dependencies that aren't disabled
            .filter(|t| t.dependency.qmod != Some(QmodDependencyMode::None))
            // Removes any dependency without a qmod link
            .filter(|result| result.restored_config.qmod.download_url.is_some())
            .map(|result| ModDependency {
                version_range: result.dependency.version_range.clone(),
                id: result.restored_config.id.0.clone(),
                mod_link: result.restored_config.qmod.download_url.clone(),
                // required unless the dependency says otherwise
                required: Some(
                    result.dependency.qmod.clone().unwrap_or_default()
                        == QmodDependencyMode::Required,
                ),
            })
            .collect();

        Ok(ModJson {
            name: self.config.id.0.clone(),
            id: self.config.id.0.clone(),
            porter: None,
            version: self.config.version.to_string(),
            package_id: None,
            package_version: None,
            description: None,
            cover_image: None,
            is_library: None,
            dependencies: mods,
            late_mod_files: vec![],
            library_files: vec![],
            ..Default::default()
        })
    }

    fn try_write_toolchain(
        &self,
        repo: &impl Repository,
        file_repo: &FileRepository,
    ) -> Result<()> {
        let Some(toolchain_path) = self.config.workspace.toolchain_out.as_ref() else {
            return Ok(());
        };

        toolchain::write_toolchain_file(self, repo, toolchain_path, file_repo)?;

        Ok(())
    }

    fn get_env(&self) -> BTreeMap<String, String> {
        let mut flattened_map = BTreeMap::new();
        for dep in self.restored_dependencies.values() {
            for (key, value) in &dep.restored_env {
                if flattened_map.contains_key(key) {
                    eprintln!(
                        "Warning: Environment variable {key} is defined multiple times, using the last value."
                    );
                }
                flattened_map.insert(key.clone(), value.clone());
            }
        }

        // we allow local environment variables to override the ones in the shared package
        flattened_map.extend(self.env.clone());

        flattened_map
    }
}
