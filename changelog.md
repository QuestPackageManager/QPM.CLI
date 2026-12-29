# QPM 2.0.0

QPM 2 is a major, breaking release. It introduces a new on-disk config format, a new distributable package format (`.qpkg`), and a reworked build → package → publish → restore pipeline. Existing QPM v1 projects need a one-time migration (see [Migrating from QPM v1](#migrating-from-qpm-v1)).

This page is a summary. The [README](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md) covers each feature in detail.

> ⚠️ **Breaking change:** QPM 2 ships as the `qpm2` binary and uses `qpm2.json` instead of v1's `qpm.json`. v1 projects will not work until migrated.

## Before you upgrade

- **New package registry.** QPM 2 uses `new.qpackages.com`. Not every v1 package has been republished there yet, so check that your dependencies are available before migrating.
- **Installs alongside v1.** `qpm2` has its own config, cache and default NDK location, so both versions can be installed at once. If you customized any v1 settings, set them again with `qpm2 config`.
- **v1 won't update itself to v2.** `qpm version update` stays on v1. Download `qpm2` from this release instead.
- **Intel Macs are no longer supported.** macOS builds are Apple Silicon only.

## Highlights

### Packages and publishing

- **New config format.** Your config is now `qpm2.json` and the lock file is `qpm2.shared.json`, with a clearer layout and separate `dependencies` and `devDependencies`. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#package-configuration)
- **New `.qpkg` package format.** A single zip with a package's headers, binaries and manifest. It replaces v1's separate binary links, and the same files always produce an identical archive. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#packaging-and-publishing-a-qpkg)
- **Safer publishing.** Host your `.qpkg` anywhere, such as a GitHub release, and register its URL. QPM checks that it matches your local `qpm2.json` and records its SHA-256 checksum. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#3-publish-it)
- **Local installs.** `qpm2 install --path <file>` or `--url <url>` installs a `.qpkg` into your cache, so you can test it before publishing. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#2-test-it-locally)

### Dependencies

- **Verified restores.** Every download is checked against the registry's checksum. The checksum is also saved in your lock file, so a restore fails if a locked package has changed. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#integrity-checks)
- **Automatic linking.** The binaries of your dependencies' own dependencies are now restored and linked for you. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#dev-dependencies)
- **Automatic restore.** Commands that rely on the lock file, such as `qpm2 build` and `qpm2 qmod zip`, restore first if it's missing or doesn't match `qpm2.json`. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#automatic-restore)
- **Offline mode.** Add `--offline` to any command to use only the packages in your cache. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#working-offline-and-the-cache)

### Building

- **`qpm2 build`.** Runs your build script. `qpm2 qpkg` runs it for you before packaging. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#building)
- **Environment variables.** Define values once in `workspace.env` and use them in your scripts and qmod manifest. Dependencies can provide values too, such as the game version. See [Environment variables](#environment-variables-env).
- **CMake module.** `qpm-toolchain.cmake` applies include paths, flags and libraries from your dependencies to your target. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#toolchain-file-and-cmake)

### Everyday use

- **`qpm2 migrate`.** Converts a v1 project to the new format. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#migrating-from-qpm-v1)
- **Clearer errors.** Many errors now name the file or package involved and suggest what to do next.

## Also in QPM 2

These v1 features are still here, under the `qpm2` command:

- **Dependency resolution** that finds compatible versions and explains conflicts. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#dependencies)
- **Workspace scripts** with `qpm2 scripts`. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#scripts)
- **Qmod packaging** with `qpm2 qmod`. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#packaging-a-qmod)
- **NDK management** with `qpm2 ndk`: download, list, pin and resolve versions. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#ndk-management)
- **Setup help** with `qpm2 doctor` and `qpm2 download`. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#installation)
- **Settings**, with keys and tokens stored in your system's keyring. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#configuring-qpm)
- **Project templates, the emulator and self-updating** with `qpm2 templatr`, `qpm2 emu` and `qpm2 version`. [Details](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#other-tools)

## The new workflow

```bash
qpm2 restore                       # download dependencies and write qpm2.shared.json
qpm2 build                         # run your build script
qpm2 qmod zip                      # package a .qmod for players
qpm2 qpkg                          # package a .qpkg for other mods to depend on
qpm2 publish <url> --token <key>   # register your hosted .qpkg
```

## Other breaking changes

- **`qpm install <binary>` is gone.** Use `qpm2 qpkg`, then `qpm2 install --path <file>`. `qpm2 install --legacy` remains as a stopgap.
- **`qpm2 publish` requires a URL.** It must point to a hosted `.qpkg` that is already downloadable.
- **Removed template variables.** `${mod_name}` and `${binary}` are no longer replaced in `mod.template.json`. Write those values yourself.
- **Your dependencies are passed on.** Packages that depend on yours now get your `dependencies` and their binaries too. Use `devDependencies` for anything your consumers shouldn't inherit.
- **Qmod dependencies are required by default.** Set `"qmod": "optional"` on a dependency your mod can run without.
- **Dev dependencies are included in the qmod manifest** if they provide a qmod download link. To leave one out, set `"qmod": "none"` on that dependency.

## Environment variables (`env`)

QPM 2 adds a `workspace.env` map to `qpm2.json`: a set of string key/value pairs you declare once and reuse, instead of hard-coding values in multiple places. These values are passed transitively from restored packages.

```json
{
  "workspace": {
    "env": {
      "BUILD_FLAVOR": "release"
    }
  }
}
```

- **In scripts:** your own values are available with a `QPM_` prefix, such as `QPM_BUILD_FLAVOR`.
- **In qmods:** `${QPM_BUILD_FLAVOR}` in `mod.template.json` is replaced with the value. This includes values from restored packages, so `bs-cordl` can supply the game id and version for you.

Your own values win over those from restored packages, which are not passed to scripts. See the [README](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#environment-variables) for the full details.

## Migrating from QPM v1

From your project's root folder, run:

```bash
qpm2 migrate
qpm2 restore
```

This writes `qpm2.json` and `qpm2.shared.json` next to your original files, which aren't changed. Review `qpm2.json` and fill in `description`, `author` and `license`, which v1 didn't have.

Some v1 settings can't be converted, including static and debug binary links, sub-folder overrides and branch-name pinning. See the [migration guide](https://github.com/QuestPackageManager/QPM.CLI/blob/v2.0.0/README.md#migrating-from-qpm-v1) for the full list.

## Contributors

Thanks to @Metalit for reproducible `.qpkg` archives (#87) and the transitive and dev dependency improvements (#88), and to @FrozenAlex for improvements to `.qpkg` packaging, migration and `env` inheritance (#81, #82, #83, #86).

### New Contributors

* @FrozenAlex made their first contribution in https://github.com/QuestPackageManager/QPM.CLI/pull/81

**Full Changelog**: https://github.com/QuestPackageManager/QPM.CLI/compare/v1.5.12...v2.0.0
