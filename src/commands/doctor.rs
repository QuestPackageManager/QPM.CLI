use crate::context::QpmContext;
use std::{env, fs::File};

use crate::models::package::PackageConfigExtensions;
use crate::terminal::colors::QPMColor;
use clap::Args;
use color_eyre::{
    Help, Result,
    eyre::{anyhow, bail},
};

use qpm_package::models::package::PackageConfig;

use super::Command;

// look_path returns a boolean indicating if the binary can be found in $PATH.
#[cfg(unix)]
fn look_path(path: &str) -> Result<bool, std::env::VarError> {
    use std::path::Path;

    std::env::var("PATH").map(|paths| {
        paths
            .split(':')
            .map(|p| format!("{p}/{path}"))
            .any(|p| Path::new(&p).exists())
    })
}

#[cfg(windows)]
fn look_path(path: &str) -> Result<bool, std::env::VarError> {
    use std::path::Path;

    std::env::var("PATH").map(|paths| {
        paths
            .split(';')
            .map(|p| format!("{p}/{path}"))
            .any(|p| Path::new(&p).with_extension("exe").exists())
    })
}

#[derive(Args)]
pub struct DoctorCommand {}
impl Command for DoctorCommand {
    fn execute(self, _ctx: &QpmContext) -> Result<()> {
        let cmake = look_path("cmake")?;
        let ninja = look_path("ninja")?;
        let adb = look_path("adb")?;

        let qpm = look_path("qpm2")?;

        if !cmake {
            eprintln!(
                "CMake is not installed in path! Use winget or your OS package manager to install CMake."
            )
        } else {
            println!("Cmake found!");
        }

        if !ninja {
            eprintln!(
                "Ninja is not installed in path! Use {} to download ninja",
                "qpm2 download ninja".command_color()
            )
        } else {
            println!("Ninja found!");
        }

        if !qpm {
            eprintln!("qpm2 not found in path!")
        } else {
            println!("qpm2 found!");
        }

        if !adb {
            eprintln!(
                "ADB not installed in path. Use {} to download ADB",
                "qpm2 download adb".command_color()
            )
        } else {
            println!("ADB found!");
        }

        if PackageConfig::exists(".") {
            let ndk_path = env::var("ANDROID_NDK_HOME");

            match ndk_path {
                Ok(ndk) => {
                    println!("NDK {ndk} found in path!");
                }
                Err(err) => {
                    if File::open("./ndkpath.txt").is_err() {
                        return Err(anyhow!(
                            "No ndkpath.txt or ANDROID_NDK_HOME environment variable found!"
                        )
                        .error(err)
                        .suggestion("Run `qpm2 ndk resolve -d` to download and configure an NDK"));
                    }
                }
            }
        };

        if cmake && adb && qpm && ninja {
            println!("{}", "Everything looks good!".success_color());
        } else {
            let missing = [
                ("cmake", cmake),
                ("ninja", ninja),
                ("adb", adb),
                ("qpm2", qpm),
            ]
            .into_iter()
            .filter_map(|(name, found)| (!found).then_some(name))
            .collect::<Vec<_>>()
            .join(", ");
            bail!("Some functionality is missing, not found in PATH: {missing}");
        }
        Ok(())
    }
}
