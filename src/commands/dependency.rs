use super::package::format::reserialize_package;
use crate::context::QpmContext;
use clap::{Args, Subcommand};
use color_eyre::{
    Result, Section,
    eyre::{Context, ContextCompat, Report, eyre},
};
use qpm_package::models::package::{DependencyId, PackageConfig, PackageDependency};
use semver::{Version, VersionReq};

use crate::{
    models::package::PackageConfigExtensions, repository::Repository,
    services::restore::PackageRestorer, terminal::colors::QPMColor,
};

use super::Command;

#[derive(Args, Debug, Clone)]
pub struct DependencyCommand {
    #[clap(subcommand)]
    pub op: DependencyOperation,
}

#[derive(Subcommand, Debug, Clone)]
pub enum DependencyOperation {
    /// Add a dependency
    Add(DependencyOperationAddArgs),
    /// Remove a dependency
    Remove(DependencyOperationRemoveArgs),
    /// Download a dependency to the local cache
    Download(DependencyOperationDownloadArgs),
    /// Sort the dependencies alphabetically
    Sort,
}

#[derive(Args, Debug, Clone)]
pub struct DependencyOperationAddArgs {
    /// Id of the dependency as listed on qpackages
    pub id: String,

    /// optional version of the dependency that you want to add
    #[clap(short, long)]
    pub version: Option<VersionReq>,

    /// Additional data for the dependency (as a valid json object)
    #[clap(long)]
    pub additional_data: Option<String>,

    /// If the dependencies should be sorted after removing
    #[clap(long, default_value = "false")]
    pub sort: bool,
}

#[derive(Args, Debug, Clone)]
pub struct DependencyOperationDownloadArgs {
    /// Id of the dependency as listed on qpackages
    pub id: String,

    /// version of the dependency that you want to download
    #[clap(short, long)]
    pub version: Option<Version>,

    /// Resolve all dependencies of the package
    #[clap(long, default_value = "false")]
    pub recursive: bool,
}

#[derive(Args, Debug, Clone)]
pub struct DependencyOperationRemoveArgs {
    /// Id of the dependency as listed on qpackages
    pub id: String,

    /// If the dependencies should be sorted after removing
    #[clap(long, default_value = "false")]
    pub sort: bool,
}

impl Command for DependencyCommand {
    fn execute(self, ctx: &QpmContext) -> color_eyre::Result<()> {
        match self.op {
            DependencyOperation::Add(a) => a.execute(ctx),
            DependencyOperation::Remove(r) => remove_dependency(r),
            DependencyOperation::Download(f) => download_dependency(ctx, f),
            DependencyOperation::Sort => reserialize_package(true),
        }
    }
}

impl Command for DependencyOperationAddArgs {
    fn execute(self, ctx: &QpmContext) -> Result<()> {
        let id = DependencyId(self.id);

        let repo = ctx.repositories()?;

        let versions = repo.get_package_versions(&id).with_context(|| {
            format!(
                "Failed to look up the versions of {}",
                id.dependency_id_color()
            )
        })?;

        let Some(latest) = versions.as_ref().and_then(|v| v.first()) else {
            return Err(package_not_found(ctx, &id));
        };

        let version = match self.version {
            Option::Some(v) => v,
            // if no version given, use ^latest instead, should've specified a version idiot
            Option::None => {
                let req = format!("^{latest}");
                VersionReq::parse(&req)
                    .with_context(|| format!("Invalid version requirement {req}"))?
            }
        };

        let additional_data = match &self.additional_data {
            Option::Some(d) => Some(
                serde_json::from_str(d).context("Additional data is not valid dependency JSON")?,
            ),
            Option::None => None,
        };

        put_dependency(&id, version, additional_data, self.sort)
    }
}

fn package_not_found(ctx: &QpmContext, id: &DependencyId) -> Report {
    if ctx.is_offline() {
        eyre!(
            "Package {} is not in the local cache",
            id.dependency_id_color()
        )
        .suggestion("Run again without --offline to look it up on qpackages")
    } else {
        eyre!(
            "Package {} does not seem to exist on qpackages",
            id.dependency_id_color()
        )
        .suggestion("Check the spelling, or run `qpm2 list packages` to see what is available")
    }
}

fn put_dependency(
    id: &DependencyId,
    version: VersionReq,
    new_dep: Option<PackageDependency>,
    _sort: bool,
) -> Result<()> {
    println!(
        "Adding dependency with id {} and version {}",
        id.dependency_id_color(),
        version.dependency_version_color()
    );

    let mut package = PackageConfig::read(".")?;

    let existing_dep = package.dependencies.get(id);

    if existing_dep.is_some() {
        println!("Dependency already in qpm2.json, updating!");
    }

    let dep = PackageDependency {
        version_range: version,
        ..new_dep.or(existing_dep.cloned()).unwrap_or_default()
    };
    package.dependencies.insert(id.clone(), dep);

    // if sort {
    //     package.dependencies.sort_by(|a, b| a.id.cmp(&b.id));
    // }

    package.write(".")?;
    Ok(())
}

fn remove_dependency(dependency_args: DependencyOperationRemoveArgs) -> Result<()> {
    let mut package = PackageConfig::read(".")?;

    package
        .dependencies
        .retain(|p, _| p.0 != dependency_args.id);

    // if dependency_args.sort {
    //     package.dependencies.sort_by(|a, b| a.id.cmp(&b.id));
    // }

    package.write(".")?;
    Ok(())
}

fn download_dependency(
    ctx: &QpmContext,
    dependency_args: DependencyOperationDownloadArgs,
) -> Result<()> {
    let id = DependencyId(dependency_args.id);

    let mut repository = ctx.repositories()?;
    let version = match dependency_args.version {
        Some(v) => v,
        _ => {
            // use the latest version
            repository
                .get_package_versions(&id)?
                .and_then(|versions| versions.first().cloned())
                .ok_or_else(|| package_not_found(ctx, &id))?
        }
    };

    let artifact = repository.get_package(&id, &version)?.with_context(|| {
        format!(
            "Version {1} of package {0} does not exist",
            id.dependency_id_color(),
            version.dependency_version_color()
        )
    })?;
    let package = artifact.config.clone();

    let version = package.version.clone();

    // if recursive is true, resolve the dependencies of the package
    if dependency_args.recursive
        && let Ok(restorer) = PackageRestorer::resolve(package.clone(), &repository)
    {
        for dep in restorer.take_resolved_deps() {
            println!(
                "Pulling {}:{}",
                dep.config.id.dependency_id_color(),
                dep.config.version.to_string().dependency_version_color()
            );
            repository
                .download_to_cache(ctx.online_agent()?, &dep)
                .with_context(|| {
                    format!(
                        "Failed to download {}:{}",
                        dep.config.id.dependency_id_color(),
                        dep.config.version.version_id_color()
                    )
                })?;
            repository.add_to_db_cache(dep.config, dep.qpkg_checksum, true)?;
        }

        repository.write_repo()?;
    }

    println!(
        "Pulling {}:{}",
        id.dependency_id_color(),
        version.to_string().dependency_version_color()
    );
    repository
        .download_to_cache(ctx.online_agent()?, &artifact)
        .with_context(|| {
            format!(
                "Failed to download {}:{}",
                id.dependency_id_color(),
                version.version_id_color()
            )
        })?;
    repository.add_to_db_cache(package, artifact.qpkg_checksum, true)?;

    repository.write_repo()?;

    Ok(())
}
