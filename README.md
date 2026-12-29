# QPM (Quest Package Manager)

QPM is a package manager for Quest/Beat Saber C++ mod development. It resolves and downloads your mod's dependencies, runs your build, and packages the result for players and for other modders.

QPM 2 ships as the `qpm2` binary. Coming from v1? Start with [Migrating from QPM v1](#migrating-from-qpm-v1), and see the [changelog](./changelog.md) for what changed.

## Contents

- [Installation](#installation)
- [Quick start](#quick-start)
- [Migrating from QPM v1](#migrating-from-qpm-v1)
- [Package configuration](#package-configuration)
- [Dependencies](#dependencies)
- [Building](#building)
- [Environment variables](#environment-variables)
- [Packaging a `.qmod`](#packaging-a-qmod)
- [Packaging and publishing a `.qpkg`](#packaging-and-publishing-a-qpkg)
- [NDK management](#ndk-management)
- [Toolchain file and CMake](#toolchain-file-and-cmake)
- [Working offline and the cache](#working-offline-and-the-cache)
- [Configuring QPM](#configuring-qpm)
- [Other tools](#other-tools)
- [Using QPM in CI](#using-qpm-in-ci)

## Installation

Download the build for your platform from the [releases page](https://github.com/QuestPackageManager/QPM.CLI/releases) and put `qpm2` in your `PATH`. Builds are available for Linux (x64), Windows (x64 and ARM64) and macOS (Apple Silicon only).

Then check that your machine has everything needed to build mods:

```bash
qpm2 doctor
```

`doctor` looks for CMake, Ninja, ADB and `qpm2` in your `PATH`. Inside a project it also checks that an NDK is configured. QPM can fetch some of these for you:

```bash
qpm2 download ninja
qpm2 download adb
```

To enable tab completion, run `qpm2 --generate <shell>` with `bash`, `zsh`, `fish`, `elvish` or `powershell`. It prints the completion script, along with the command to install it.

## Quick start

```bash
# Create qpm2.json in an empty folder
qpm2 package create "My Mod" 0.1.0 --id my-mod

# Find and add dependencies
qpm2 list packages
qpm2 add beatsaber-hook

# Download the dependencies and write the lock file
qpm2 restore

# Set the NDK version your project needs, then download it
qpm2 ndk pin 26 --online
qpm2 ndk resolve -d

# Run your build script (add one first, see "Building")
qpm2 build
```

From there you can [package a `.qmod`](#packaging-a-qmod) for players, [publish a `.qpkg`](#packaging-and-publishing-a-qpkg) so other mods can depend on yours, or both.

## Migrating from QPM v1

These steps work for you or an AI coding agent. Every project is set up differently, so how you do each one is up to you. For examples, see the [beatsaber-hook](https://github.com/QuestPackageManager/beatsaber-hook/pull/75) and [SongCore](https://github.com/raineaeternal/Quest-SongCore/pull/94) migrations.

1. **Convert the config.** Run `qpm2 migrate` to create `qpm2.json` from `qpm.json`, and review the result.
   - `migrate` assumes your library is built to `build/`. If it isn't, change `workspace.outBinaries`.
   - These settings aren't converted: release, debug and static binary links, sub-folder overrides, branch names, `cppFeatures`, and the per-dependency `libType`, `localPath` and `extraFiles`.
2. **Restore your dependencies.** Packages come from a new registry, where available versions may differ.
   - Dependencies with `"private": true` go in `devDependencies`. `migrate` moves them for you.
   - Packages that depend on yours now get everything in `dependencies` too, so move anything else they don't need to `devDependencies`.
   - Dependencies with a `.qmod` are required by your mod unless you say otherwise, and dev dependencies are included. See [Qmod dependencies](#qmod-dependencies).
3. **Update the mod template.** `${mod_name}` and `${binary}` are no longer replaced in `mod.template.json`.
   - Set `packageId` to `${game_id}` and `packageVersion` to `${game_version}`. `bs-cordl` provides both, so they always match the game version you build for.
4. **Update CMake.** `qpm_defines.cmake` and `extern.cmake` are no longer generated. QPM writes a [toolchain file](#toolchain-file-and-cmake) instead.
   - The old files also set up the NDK and defined `COMPILE_ID`, `MOD_ID`, `MOD_VERSION` and `recurse_files()`. Your project now needs its own.
   - Keep the same `MOD_ID` value. v1 took it from the mod's name without spaces, not from the package id, and `qpm2.json` has no name field.
5. **Update C++ includes.** Dependency headers no longer have `shared/` in their path.
   - Projects that use your headers need the same change.
6. **Update scripts.** The command is now `qpm2`.
   - Scripts that use files from a dependency, such as `mod-scripts`, also need `shared/` removed from their paths.
7. **Update GitHub Actions.** QPM 2 needs [`qpm-action@v2`](https://github.com/Fernthedev/qpm-action/tree/v2).
   - **Removed inputs:** `qpm_release_bin`, `qpm_debug_bin`, `qpm_qmod` and `cache_lockfile`.
   - **Changed input:** `publish` only accepts `late` or `now`. `publish: false` is now an error, so remove it if you don't want to publish.
   - **New inputs:** `upload_release`, `upload_qmod` and `upload_binaries` control what goes on the GitHub release. The defaults suit most projects.
   - **Simpler setup:** `version` and `tag` come from the Git tag, and `workflow_token` is optional. The NDK is set up for you, so you don't need to create `ndkpath.txt`.
   - **Publishing:** the action builds the `.qpkg`, uploads it with your `.qmod` and `outBinaries`, then publishes. It needs the `contents: write` permission. Upload debug binaries yourself.
   - Don't change `qpm2.json` after the action runs, or publishing will fail.
8. **Remove the v1 files.** `qpm2.json` and `qpm2.shared.json` replace `qpm.json` and `qpm.shared.json`.
   - If you ignore `*.cmake` in Git, make an exception for `qpm-toolchain.cmake`.
9. **Test.** Check that `qpm2 qmod zip` and `qpm2 qpkg` succeed, and that your mod works in game.
   - `qpm2` keeps its own config and cache, so you can have v1 and v2 installed at the same time.

## Package configuration

A project is described by two files. Commit both.

| File | Purpose |
|---|---|
| `qpm2.json` | Your package's config, which you edit |
| `qpm2.shared.json` | The lock file: the exact dependency versions and checksums, written by `qpm2 restore` |

## Dependencies

```bash
qpm2 list packages                       # every package in the registry
qpm2 list versions beatsaber-hook        # versions of one package
qpm2 add beatsaber-hook                  # add the latest version
qpm2 add beatsaber-hook -v "^6.0.0"      # add a version range
qpm2 dependency remove beatsaber-hook
qpm2 restore                             # download and apply
```

`qpm2 add` is short for `qpm2 dependency add`. It only edits `qpm2.json`. Run `qpm2 restore` afterwards to download the package, or let the next command that needs it do so (see [Automatic restore](#automatic-restore)).

### Restoring

`qpm2 restore` picks the newest versions that satisfy every requirement, including those of your dependencies' own dependencies. If there's no valid combination, it explains the conflict. It then puts everything in your project:

- Headers in `extern/includes/<id>/`
- Binaries in `extern/libs/`

If `qpm2.json` hasn't changed since the last restore, the versions in the lock file are used again, so everyone working on the project gets the same ones. To move to newer versions within your ranges, run:

```bash
qpm2 restore --update
```

To see what your project resolves to, run `qpm2 collapse`. Add `--env` to include the [environment variables](#environment-variables) each package provides.

### Integrity checks

The registry stores a SHA-256 checksum for every published `.qpkg`, and QPM checks it on each download. The checksum is also saved in your lock file, so a restore fails if a package's contents have changed since you locked it.

### Dev dependencies

Use `devDependencies` for packages you need to build your mod but that packages depending on yours shouldn't inherit. They use the same format as `dependencies`.

Regular dependencies are passed on: your project gets its dependencies' dependencies automatically, including the binaries to link against.

### Qmod dependencies

If a direct dependency provides a qmod download link, it's added to your generated `mod.json` so that the mod loader can install it. Set `qmod` on the dependency to control this:

```json
{
  "dependencies": {
    "custom-types": { "versionRange": "^0.18.0", "qmod": "optional" }
  }
}
```

| Value | Result |
|---|---|
| `"required"` (default) | Listed as a required dependency |
| `"optional"` | Listed, but not required |
| `"none"` | Left out of `mod.json` |

Dev dependencies follow the same rules.

## Building

### Scripts

Scripts are named lists of commands in `qpm2.json`:

```json
{
  "workspace": {
    "scripts": {
      "build": ["cmake -G Ninja -B build", "cmake --build build"],
      "copy": ["adb push $0 /sdcard/Download/"]
    }
  }
}
```

```bash
qpm2 scripts build
qpm2 s copy build/libmy-mod.so     # "s" is short for "scripts"
```

- Commands run in order, and stop at the first one that fails.
- `$0`, `$1` and so on are replaced with the arguments you pass.
- Commands run directly rather than through a shell, so pipes, `&&` and variables like `$HOME` don't work. For those, call a script file, such as `bash ./build.sh`.

### `qpm2 build`

`qpm2 build` runs your `build` script. If the lock file is missing or out of date, it [restores your dependencies](#automatic-restore) first.

| Option | Effect |
|---|---|
| `--build-script <name>` | Run a different script |
| `--ndk-resolve` | Also download and configure the NDK, when a restore was needed |
| `--qmod` | Create a `.qmod` afterwards |

## Environment variables

`workspace.env` is a set of string key/value pairs you declare once and reuse, instead of hard-coding values in multiple places. These values are passed transitively from restored packages. You can use them in your scripts and your qmod manifest:

```json
{
  "workspace": {
    "env": {
      "BUILD_FLAVOR": "release"
    },
    "scripts": {
      "build": ["bash ./build.sh"]
    }
  }
}
```

### In scripts

Each entry is available to your scripts with a `QPM_` prefix. For example, `build.sh` can use `BUILD_FLAVOR` like this:

```bash
cmake --preset "$QPM_BUILD_FLAVOR"
```

`$QPM_BUILD_FLAVOR` is not expanded inside `qpm2.json` itself. Read it from a script file or your build system.

QPM also sets:

| Variable | Value |
|---|---|
| `QPM_PACKAGE_ID` | Your package id |
| `QPM_PACKAGE_VERSION` | Your package version |
| `QPM_QMOD_ID` | Your qmod id, or the package id if you haven't set one |
| `ANDROID_NDK_HOME` | The installed NDK that matches `workspace.ndk`, if there is one |

### In the qmod manifest

`${QPM_KEY}` in `mod.template.json` is replaced with the value of `KEY`, so `${QPM_BUILD_FLAVOR}` becomes `release`. Two keys describe the game your mod is for, and have a shorter form:

| Key | Short form |
|---|---|
| `QMOD_GAME_ID` | `${game_id}` |
| `QMOD_GAME_VERSION` | `${game_version}` |

### From dependencies

Every restored package passes its `env` values on to your project, including your dependencies' own dependencies. For example, `bs-cordl` can supply the game id and version, so you don't have to set them yourself.

- Your own values win over those from dependencies.
- QPM warns you if two dependencies define the same key.
- Values from dependencies are only used in the qmod manifest, not in scripts.

## Packaging a `.qmod`

A `.qmod` is what players install.

```bash
qpm2 qmod create     # once: creates mod.template.json
qpm2 qmod zip        # builds, then creates the .qmod
```

`mod.template.json` is a `mod.json` with placeholders. QPM fills in `${mod_id}`, `${version}` and your [environment variables](#in-the-qmod-manifest), and adds your [qmod dependencies](#qmod-dependencies). `${mod_name}` and `${binary}` from v1 are no longer replaced, so write those values yourself. The template uses your qmod id as the mod's name, so change `name` if you want something more readable.

List your mod's binaries in the template's `modFiles`, `lateModFiles` or `libraryFiles`. QPM looks for them in the folders in `qmod.searchDirs`, and stops with an error if one is missing.

| `qmod zip` option | Effect |
|---|---|
| `--skip_build` | Don't run the build script |
| `--clean` | Run your `clean` script first |
| `-i`, `--include_dirs <dir>` | Look for files here instead of in `searchDirs` |
| `-f`, `--include_files <file>` | Add this extra file instead of those in `includeFiles` |
| `--exclude_libs`, `--include_libs` | Leave out, or only keep, the named libraries |
| `--import <file>` | Use an existing manifest instead of generating one |

To write `mod.json` without packaging it, run `qpm2 qmod manifest`. `qpm2 qmod edit` changes the template from the command line, which is handy in CI.

## Packaging and publishing a `.qpkg`

A `.qpkg` is what other mods depend on. It's a zip file with your headers, your binaries and a manifest:

```
my-mod.qpkg
├── shared/              # everything in your sharedDirectory
│   └── my-mod/api.h
├── bin/                 # the files in workspace.outBinaries
│   └── libmy-mod.so
└── qpm2.qpkg.json       # your package config and the file list
```

Building the same files always gives an identical archive, whatever platform you're on.

Everything inside `sharedDirectory` ends up in `extern/includes/<id>/` for the projects that use your package. With the layout above, they write `#include "my-mod/api.h"`.

### 1. Create it

```bash
qpm2 qpkg                 # build, then create <id>.qpkg
qpm2 qpkg --no-build      # package binaries you've already built
```

Paths in `outBinaries` are relative to `qpm2.json`. Use `--input-bins <dir>` to look somewhere else.

### 2. Test it locally

Install the package into your local cache to use it from another project before publishing:

```bash
qpm2 install --path ./my-mod.qpkg
qpm2 install --url https://example.com/my-mod.qpkg
```

Add `--version <version>` to install it under a different version number.

### 3. Publish it

QPM doesn't host your files. Upload the `.qpkg` somewhere public, such as a GitHub release, then register its URL:

```bash
qpm2 publish <url> --token <key>
```

To avoid passing the key each time, save it in your system's keyring with `qpm2 config publish <key>`.

Before registering the package, QPM checks that:

- Every dependency in your lock file is available in the registry, and matches the range in `qpm2.json`
- The file at the URL can be downloaded
- The config inside it exactly matches your local `qpm2.json`

So if you change `qpm2.json`, create and upload the `.qpkg` again before publishing.

If your mod also has a `.qmod`, set `qmod.downloadUrl` to its download link before creating the `.qpkg`. That's the link other mods' manifests will use.

## NDK management

Building for Quest requires the Android NDK. Set the version range your project needs in `qpm2.json`:

```json
{
  "workspace": {
    "ndk": "^26.0.0"
  }
}
```

| Range | Matches |
|---|---|
| `^26.0.0` | Any 26.x version (recommended) |
| `~26.1.0` | Any 26.1.x version |
| `=26.1.10909125` | That exact version |

Then download and configure it:

```bash
qpm2 ndk resolve -d
```

This finds the newest installed NDK that matches, downloads one if needed, and writes its location to `ndkpath.txt` for your build system to read. `ndkpath.txt` is specific to your machine, so don't commit it.

| Command | Effect |
|---|---|
| `qpm2 ndk available 0` | List downloadable versions, newest first. The number is the page |
| `qpm2 ndk list` | List installed versions |
| `qpm2 ndk download 26` | Download a version |
| `qpm2 ndk path 26` | Print where a version is installed |
| `qpm2 ndk pin 26` | Set `workspace.ndk` to the newest matching installed version. Use `--online` to allow versions you haven't installed, and `--strict` to require that exact version |

After each restore, QPM checks your NDK against `workspace.ndk`. It uses the path in `ndkpath.txt`, or else `ANDROID_NDK_HOME` or `ANDROID_NDK_LATEST_HOME`.

If you already have NDKs installed, for example through Android Studio, point QPM at the folder that contains them:

```bash
qpm2 config ndk-path ~/Android/Sdk/ndk
```

## Toolchain file and CMake

When `workspace.toolchainOut` is set, `qpm2 restore` writes a JSON file that your build system can read. It contains:

- Your package id and version
- The include, library, shared and build directories
- The compile options of all your dependencies
- The binaries to link against, for each dependency

For CMake, copy [cmake/qpm-toolchain.cmake](./cmake/qpm-toolchain.cmake) into your project. It applies all of this to your target:

```cmake
add_library(my-mod SHARED ${SOURCES})

include(cmake/qpm-toolchain.cmake)
qpm_apply_toolchain(my-mod)
```

It reads `toolchain.json` from your project root. If yours is somewhere else, set `QPM_TOOLCHAIN_DATA_FILE` before calling the function.

## Working offline and the cache

Downloaded packages are kept in a cache shared by all your projects. Add `--offline` to any command to use only what's in it:

```bash
qpm2 restore --offline
```

Commands that need the network, such as `publish`, fail with `--offline`.

| Command | Effect |
|---|---|
| `qpm2 cache path` | Show where the cache is |
| `qpm2 cache list` | List cached packages and versions |
| `qpm2 cache clear` | Delete everything, or one package with `qpm2 cache clear <id> [version]` |
| `qpm2 dependency download <id>` | Add a package to the cache. Use `--recursive` to include its dependencies |
| `qpm2 clear` | Delete this project's `extern` folder and lock file. The cache is kept |

## Configuring QPM

| Command | Setting |
|---|---|
| `qpm2 config cache path <path>` | Where the cache is stored |
| `qpm2 config ndk-path <path>` | Where NDKs are stored |
| `qpm2 config symlink enable` / `disable` | Whether restored files are links to the cache (default) or copies |
| `qpm2 config timeout <ms>` | Connection timeout, in milliseconds |
| `qpm2 config publish <key>` | Your publish key |
| `qpm2 config token <token>` | Your GitHub token |

Run a command without a value to see the current setting. Keys and tokens are stored in your system's keyring, not in a file. Add `--delete` to remove one.

Settings are saved in a global file, which `qpm2 config location` shows. A `qpm.settings.json` in your project overrides the global settings. Once that file exists, you can edit it with `qpm2 config --local`.

## Other tools

- **Updating:** `qpm2 version update` installs the latest development build. Add `--branch <name>` for a specific branch. `qpm2 version check` shows whether your build is behind, and `qpm2 version current` shows what you're running.
- **Project templates:** `qpm2 templatr --git <url> <folder>` creates a project from a template repository. It overwrites existing files in that folder.
- **Emulator and debugging:** `qpm2 emu` sets up and runs an Android emulator for testing mods, and includes debugging and APK patching tools. See the [quest_emu guide](https://github.com/QuestPackageManager/quest_emu_setup#example-debugging-a-qpm-mod).

## Using QPM in CI

On GitHub Actions, use [`qpm-action`](https://github.com/Fernthedev/qpm-action/tree/v2). It installs QPM, restores and caches your dependencies, and sets up the NDK:

```yaml
steps:
  - uses: actions/checkout@v4
  - uses: Fernthedev/qpm-action@v2
  - run: qpm2 qmod zip
```

It can also publish your package when you push a version tag. See its README for the options.

Commit `qpm2.shared.json` so that CI uses the same versions as you. QPM prints a warning if it has to resolve versions again in CI.
