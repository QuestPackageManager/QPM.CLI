use crate::context::QpmContext;
use std::path::{Path, PathBuf};

use clap::Args;
use qpm_package::models::shared_package::SharedPackageConfig;

use qpm_qmod::models::mod_json::ModJson;

use crate::commands::restore::SharedPackageRestoreExtensions;
use crate::models::mod_json::{ModJsonExtensions, PreProcessingData};
use crate::models::package::{PackageConfigExtensions, SharedPackageConfigExtensions};

use qpm_package::models::package::{PackageConfig, QPM_ENV_GAME_ID, QPM_ENV_GAME_VERSION};

use color_eyre::eyre::ensure;

use color_eyre::Result;

#[derive(Args, Debug, Clone)]
pub struct ManifestQmodOperationArgs {
    ///
    /// Tells QPM to exclude mods from being listed as copied mod or libs dependencies
    ///
    #[clap(long = "exclude_libs")]
    pub exclude_libs: Option<Vec<String>>,

    ///
    /// Tells QPM to include mods from being listed as copied mod or libs dependencies
    /// Does not work with `exclude_libs` combined
    ///
    #[clap(long = "include_libs")]
    pub include_libs: Option<Vec<String>>,
}

// This will parse the `qmod.template.json` and process it, then finally export a `qmod.json` for packaging and deploying.
pub(crate) fn execute_qmod_manifest_operation(
    ctx: &QpmContext,
    build_parameters: ManifestQmodOperationArgs,
) -> Result<()> {
    let package = PackageConfig::read(".")?;
    let (shared_package, _) = SharedPackageConfig::read_or_restore(ctx, &package)?;

    let new_json = generate_qmod_manifest(ctx, &package, shared_package, build_parameters)?;
    // Write mod.json
    new_json.write(&PathBuf::from(ModJson::get_result_name()))?;
    Ok(())
}

pub(crate) fn generate_qmod_manifest(
    ctx: &QpmContext,
    package: &PackageConfig,
    shared_package: SharedPackageConfig,
    build_parameters: ManifestQmodOperationArgs,
) -> Result<ModJson> {
    let mod_template = package
        .qmod
        .template
        .as_deref()
        .unwrap_or_else(|| Path::new("mod.template.json"));

    ensure!(
        mod_template.exists(),
        "QMod template file {} does not exist. Hint: create it with `qpm2 qmod create`",
        mod_template.display()
    );

    println!(
        "Generating mod.json file from template {} using qpm2.shared.json...",
        mod_template.display()
    );

    let env = shared_package.get_env();

    let game_version = env.get(QPM_ENV_GAME_VERSION).cloned();
    let game_id = env.get(QPM_ENV_GAME_ID).cloned();

    let binaries = package
        .workspace
        .out_binaries
        .iter()
        .flatten()
        .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
        .collect();

    let mod_id = package
        .qmod
        .id
        .as_ref()
        .unwrap_or(&shared_package.config.id.0);

    let preprocess_data = PreProcessingData {
        version: shared_package.config.version.to_string(),
        mod_id: mod_id.clone(),

        game_id,
        game_version,

        binaries,

        additional_env: env,
    };
    let mut existing_json = ModJson::read_and_preprocess(preprocess_data, mod_template)?;

    let repo = ctx.repositories()?;
    let template_mod_json: ModJson = shared_package.to_mod_json(&repo)?;

    // Merge the existing json with the template mod json
    existing_json = ModJson::merge_modjson(existing_json, template_mod_json);

    if let Some(excluded) = build_parameters.exclude_libs {
        let exclude_filter = |lib_name: &String| -> bool {
            // returning false means don't include
            // don't include anything that is excluded
            !excluded.iter().any(|s| lib_name == s)
        };

        existing_json.mod_files.retain(exclude_filter);
        existing_json.library_files.retain(exclude_filter);
        existing_json.late_mod_files.retain(exclude_filter);
        existing_json.mod_files.retain(exclude_filter);
        // whitelist libraries
    } else if let Some(included) = build_parameters.include_libs {
        let include_filter = |lib_name: &String| -> bool {
            // returning false means don't include
            // only include anything that is specified included
            included.iter().any(|s| lib_name == s)
        };

        existing_json.mod_files.retain(include_filter);
        existing_json.library_files.retain(include_filter);
        existing_json.mod_files.retain(include_filter);
        existing_json.late_mod_files.retain(include_filter);
    }
    Ok(existing_json)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use qpm_package::models::{
        package::{DependencyId, PackageConfig, QPM_ENV_GAME_ID, QPM_ENV_GAME_VERSION, QmodConfig},
        shared_package::{SharedDependencyInfo, SharedPackageConfig},
    };
    use semver::Version;

    use crate::models::config::UserConfig;

    use super::*;

    fn write_template(dir: &Path) -> PathBuf {
        let path = dir.join("mod.template.json");
        std::fs::write(
            &path,
            r#"{
  "_QPVersion": "0.1.1",
  "name": "Env Consumer",
  "id": "${mod_id}",
  "author": "test",
  "version": "${version}",
  "packageId": "${game_id}",
  "packageVersion": "${game_version}",
  "description": "Custom=${QPM_CUSTOM_VAR}",
  "modFiles": [],
  "lateModFiles": [],
  "libraryFiles": [],
  "fileCopies": []
}"#,
        )
        .unwrap();
        path
    }

    #[test]
    fn generate_qmod_manifest_inherits_dependency_env_and_allows_local_override() {
        let tmp = tempfile::tempdir().unwrap();
        let template_path = write_template(tmp.path());

        let package = PackageConfig {
            id: DependencyId("my-mod".to_string()),
            version: Version::new(1, 2, 3),
            qmod: QmodConfig {
                template: Some(template_path),
                ..Default::default()
            },
            ..Default::default()
        };

        let dep_env = BTreeMap::from([
            (
                QPM_ENV_GAME_ID.to_string(),
                "com.beatgames.beatsaber".to_string(),
            ),
            (QPM_ENV_GAME_VERSION.to_string(), "1.47.0_38915".to_string()),
            ("CUSTOM_VAR".to_string(), "from-dep".to_string()),
        ]);

        let shared_inherited = SharedPackageConfig {
            config: package.clone(),
            restored_dependencies: BTreeMap::from([(
                DependencyId("bs-cordl".to_string()),
                SharedDependencyInfo {
                    restored_version: Version::new(0, 1, 0),
                    qpkg_checksum: None,
                    qpkg_url: None,
                    restored_binaries: vec![],
                    restored_env: dep_env.clone(),
                },
            )]),
            env: BTreeMap::new(),
        };

        let ctx = QpmContext::new(UserConfig::default(), true);
        let mod_json = generate_qmod_manifest(
            &ctx,
            &package,
            shared_inherited,
            ManifestQmodOperationArgs {
                exclude_libs: None,
                include_libs: None,
            },
        )
        .unwrap();

        assert_eq!(
            mod_json.package_id.as_deref(),
            Some("com.beatgames.beatsaber")
        );
        assert_eq!(mod_json.package_version.as_deref(), Some("1.47.0_38915"));
        assert_eq!(mod_json.description.as_deref(), Some("Custom=from-dep"));

        // Local workspace env overrides dependency env while preserving non-overridden keys.
        let shared_overridden = SharedPackageConfig {
            config: package.clone(),
            restored_dependencies: BTreeMap::from([(
                DependencyId("bs-cordl".to_string()),
                SharedDependencyInfo {
                    restored_version: Version::new(0, 1, 0),
                    qpkg_checksum: None,
                    qpkg_url: None,
                    restored_binaries: vec![],
                    restored_env: dep_env,
                },
            )]),
            env: BTreeMap::from([(
                QPM_ENV_GAME_VERSION.to_string(),
                "1.48.0_override".to_string(),
            )]),
        };

        let overridden = generate_qmod_manifest(
            &ctx,
            &package,
            shared_overridden,
            ManifestQmodOperationArgs {
                exclude_libs: None,
                include_libs: None,
            },
        )
        .unwrap();

        assert_eq!(
            overridden.package_id.as_deref(),
            Some("com.beatgames.beatsaber")
        );
        assert_eq!(
            overridden.package_version.as_deref(),
            Some("1.48.0_override")
        );
        assert_eq!(overridden.description.as_deref(), Some("Custom=from-dep"));
    }
}
