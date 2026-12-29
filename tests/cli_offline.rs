#![cfg(feature = "cli")]

//! CLI commands that work entirely offline against a temp cache and workspace

#[path = "support/mod.rs"]
mod support;

use std::{
    fs,
    path::{Path, PathBuf},
};

use qpm_cli::models::{
    config::UserConfig, package::PackageConfigExtensions, package_files::PackageIdPath,
};
use qpm_package::models::{package::PackageConfig, shared_package::SharedPackageConfig};
use semver::Version;
use support::{depend_on, id, package, qpkg_bytes, run_qpm, user_config, workspace};
use tempfile::tempdir;

/// `cache clear <id>` removes the package's files and its index entry, so an offline restore
/// can no longer resolve it
#[test]
fn cache_clear_package_makes_it_unresolvable() {
    let root = tempdir().unwrap();
    let cache = tempdir().unwrap();
    let user = user_config(cache.path());

    let dep = package("cleared", Version::new(1, 0, 0), Some(&["libcleared.so"]));
    let qpkg = root.path().join("cleared.qpkg");
    fs::write(&qpkg, qpkg_bytes(&dep)).unwrap();
    run_qpm(
        &user,
        root.path(),
        &["install", "--path", qpkg.to_str().unwrap()],
    )
    .unwrap();

    let mut consumer = package("consumer", Version::new(1, 0, 0), None);
    depend_on(&mut consumer, "cleared", "^1.0.0");
    let consumer_dir = workspace(root.path(), &consumer);
    run_qpm(&user, &consumer_dir, &["restore", "--offline"])
        .expect("restore should work while the package is cached");

    run_qpm(&user, root.path(), &["cache", "clear", "cleared"]).unwrap();
    assert!(
        !PackageIdPath::new(id("cleared"))
            .versions_path(cache.path())
            .exists()
    );

    // --update so the lock file from the first restore isn't used
    let err = run_qpm(&user, &consumer_dir, &["restore", "--offline", "--update"])
        .expect_err("the cleared package should no longer resolve");
    assert!(format!("{err:?}").contains("cleared"), "{err:?}");
}

#[test]
fn scripts_unknown_name_errors() {
    let root = tempdir().unwrap();
    let cache = tempdir().unwrap();
    let dir = workspace(
        root.path(),
        &package("scripted", Version::new(1, 0, 0), None),
    );

    let err = run_qpm(&user_config(cache.path()), &dir, &["scripts", "missing"])
        .expect_err("an undefined script should fail");
    assert!(
        format!("{err:?}").contains("Could not find script missing"),
        "{err:?}"
    );
}

/// Supplied arguments are substituted into the script's `$N` placeholders
#[cfg(unix)]
#[test]
fn scripts_substitute_supplied_arguments() {
    let root = tempdir().unwrap();
    let cache = tempdir().unwrap();
    let mut config = package("scripted", Version::new(1, 0, 0), None);
    config
        .workspace
        .scripts
        .insert("make".into(), vec!["touch $0 $1".into()]);
    let dir = workspace(root.path(), &config);

    run_qpm(
        &user_config(cache.path()),
        &dir,
        &["scripts", "make", "first.txt", "second.txt"],
    )
    .expect("the script should run");

    assert!(dir.join("first.txt").exists());
    assert!(dir.join("second.txt").exists());
}

/// Regression: `package format` looked for v1's qpm.shared.json, so the lock file was skipped
#[test]
fn package_format_reformats_the_lock_file() {
    let root = tempdir().unwrap();
    let cache = tempdir().unwrap();
    let user = user_config(cache.path());
    let dir = workspace(
        root.path(),
        &package("formatted", Version::new(1, 0, 0), None),
    );
    run_qpm(&user, &dir, &["restore", "--offline"]).unwrap();

    let lock_file = dir.join("qpm2.shared.json");
    let formatted = fs::read_to_string(&lock_file).unwrap();
    let value: serde_json::Value = serde_json::from_str(&formatted).unwrap();
    fs::write(&lock_file, value.to_string()).unwrap();

    run_qpm(&user, &dir, &["package", "format"]).unwrap();
    assert_eq!(fs::read_to_string(&lock_file).unwrap(), formatted);
}

/// A file listed in the manifest but missing on disk is an error, not a panic
#[test]
fn qmod_zip_missing_file_errors() {
    let root = tempdir().unwrap();
    let cache = tempdir().unwrap();
    let user = user_config(cache.path());
    let config = package("zipped", Version::new(1, 0, 0), Some(&["libzipped.so"]));
    let dir = workspace(root.path(), &config);
    run_qpm(&user, &dir, &["restore", "--offline"]).unwrap();
    fs::write(
        dir.join("mod.json"),
        r#"{"_QPVersion":"1.0.0","name":"zipped","id":"zipped","author":"a","version":"1.0.0",
            "dependencies":[],"modFiles":["libzipped.so"],"lateModFiles":[],"libraryFiles":[],
            "fileCopies":[],"copyExtensions":[]}"#,
    )
    .unwrap();

    let err = run_qpm(
        &user,
        &dir,
        &["qmod", "zip", "--offline", "--import", "mod.json"],
    )
    .expect_err("a missing mod file should fail");
    assert!(format!("{err:?}").contains("libzipped.so"), "{err:?}");
}

/// The command and its shell completions are named after the installed binary
#[test]
fn command_is_named_qpm2() {
    use clap::CommandFactory;
    assert_eq!(qpm_cli::commands::Opt::command().get_name(), "qpm2");
}

/// A workspace restored before `libdep` (installed in the cache, with a qmod link) was added to
/// its qpm2.json, so the lock file is out of date
fn outdated_workspace(root: &Path, cache: &Path) -> (UserConfig, PathBuf) {
    let user = user_config(cache);
    let mut dep = package("libdep", Version::new(1, 0, 0), Some(&["liblibdep.so"]));
    dep.qmod.download_url = Some("https://example.invalid/libdep.qmod".into());
    let qpkg = root.join("libdep.qpkg");
    fs::write(&qpkg, qpkg_bytes(&dep)).unwrap();
    run_qpm(&user, root, &["install", "--path", qpkg.to_str().unwrap()]).unwrap();

    let mut config = package("app", Version::new(1, 0, 0), None);
    let dir = workspace(root, &config);
    run_qpm(&user, &dir, &["restore", "--offline"]).unwrap();
    depend_on(&mut config, "libdep", "^1.0.0");
    config.write(&dir).unwrap();
    (user, dir)
}

fn assert_restored(dir: &Path) {
    let shared = SharedPackageConfig::read(dir).unwrap();
    assert!(shared.restored_dependencies.contains_key(&id("libdep")));
    assert_eq!(shared.config, PackageConfig::read(dir).unwrap());
    assert!(dir.join("extern/libs/liblibdep.so").exists());
}

/// Regression: `build` locked the new config without resolving the added dependency
#[test]
fn build_restores_added_dependency() {
    let (root, cache) = (tempdir().unwrap(), tempdir().unwrap());
    let (user, dir) = outdated_workspace(root.path(), cache.path());
    run_qpm(&user, &dir, &["build", "--offline"]).unwrap();
    assert_restored(&dir);
}

/// A lock file whose config matches but which lacks a dependency, as older builds wrote
#[test]
fn restore_repairs_lock_file_missing_a_dependency() {
    let (root, cache) = (tempdir().unwrap(), tempdir().unwrap());
    let (user, dir) = outdated_workspace(root.path(), cache.path());
    let mut shared = SharedPackageConfig::read(&dir).unwrap();
    shared.config = PackageConfig::read(&dir).unwrap();
    shared.write(&dir).unwrap();

    run_qpm(&user, &dir, &["restore", "--offline"]).unwrap();
    assert_restored(&dir);
}

/// Editing the version must not mark an out of date lock file as current
#[test]
fn package_edit_keeps_outdated_lock_file_outdated() {
    let (root, cache) = (tempdir().unwrap(), tempdir().unwrap());
    let (user, dir) = outdated_workspace(root.path(), cache.path());
    run_qpm(&user, &dir, &["package", "edit", "--version", "2.0.0"]).unwrap();
    assert_ne!(
        SharedPackageConfig::read(&dir).unwrap().config,
        PackageConfig::read(&dir).unwrap()
    );
}

/// `qmod create` writes a template `qmod manifest` can fill in completely, and the manifest
/// restores the outdated workspace and lists its dependency as required
#[test]
fn created_qmod_template_produces_a_complete_manifest() {
    let (root, cache) = (tempdir().unwrap(), tempdir().unwrap());
    let (user, dir) = outdated_workspace(root.path(), cache.path());
    run_qpm(&user, &dir, &["qmod", "create"]).unwrap();
    run_qpm(&user, &dir, &["qmod", "manifest", "--offline"]).unwrap();
    assert_restored(&dir);

    let manifest = fs::read_to_string(dir.join("mod.json")).unwrap();
    assert!(!manifest.contains("${"), "{manifest}");
    let manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(manifest["name"], "app");
    assert_eq!(manifest["dependencies"][0]["id"], "libdep");
    assert_eq!(manifest["dependencies"][0]["required"], true);
}
