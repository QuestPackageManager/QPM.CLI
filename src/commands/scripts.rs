use crate::context::QpmContext;
use std::process::{Stdio, exit};

use clap::Args;

use color_eyre::{
    Section,
    eyre::{Context, anyhow, eyre},
};
use itertools::Itertools;
use qpm_arg_tokenizer::arg::Expression;
use qpm_package::models::package::PackageConfig;

use crate::{models::package::PackageConfigExtensions, services::ndk};

use super::Command;

#[derive(Args)]
#[command(disable_help_flag = true)]
pub struct ScriptsCommand {
    script: String,

    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<String>,
}

impl Command for ScriptsCommand {
    fn execute(self, ctx: &QpmContext) -> color_eyre::Result<()> {
        let package = PackageConfig::read(".")?;

        let scripts = &package.workspace.scripts;

        let script = scripts.get(&self.script);

        let Some(script) = script else {
            let available = scripts.keys().join(", ");
            return Err(
                eyre!("Could not find script {} in qpm2.json", self.script).note(
                    if available.is_empty() {
                        "No scripts are defined in workspace.scripts".to_string()
                    } else {
                        format!("Available scripts: {available}")
                    },
                ),
            );
        };

        invoke_script(ctx, script, &self.args, &package)?;

        Ok(())
    }
}

pub fn invoke_script(
    ctx: &QpmContext,
    script_commands: &[String],
    supplied_args: &[String],
    package: &PackageConfig,
) -> Result<(), color_eyre::eyre::Error> {
    let android_ndk_home = ndk::resolve_ndk_version(package, ctx.ndk_download_path()?);

    for command_str in script_commands {
        let split = command_str.split_once(' ');

        let exec = match split {
            Some(s) => s.0,
            None => command_str,
        };

        let args: Vec<String> = match split {
            Some(s) => {
                let expression = s.1;
                let tokenized_args = Expression::parse(expression);

                let formatted_args = tokenized_args
                    .replace(
                        supplied_args
                            .iter()
                            .map(|s| s.as_str())
                            .collect_vec()
                            .as_slice(),
                    )
                    .map_err(|e| {
                        anyhow!("Invalid arguments for script command `{command_str}`: {e}")
                    })?;

                formatted_args
                    .split(' ')
                    .map(|s| s.to_string())
                    .filter(|s| s.trim() != "")
                    .collect_vec()
            }
            None => vec![],
        };

        let mut c = std::process::Command::new(exec);
        c.args(args)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());

        // Set the environment variables for the script
        if let Some(env_vars) = &package.workspace.env {
            c.envs(
                env_vars
                    .iter()
                    .map(|(k, v)| (format!("QPM_{k}"), v.as_str())),
            );
        }

        // QPM defined environment variables
        c.env(
            "QPM_QMOD_ID",
            package.qmod.id.as_deref().unwrap_or(package.id.0.as_str()),
        )
        .env("QPM_PACKAGE_ID", package.id.to_string())
        .env("QPM_PACKAGE_VERSION", package.version.to_string());

        // Set the environment variable for Android NDK home if provided
        if let Some(path) = &android_ndk_home {
            c.env("ANDROID_NDK_HOME", path);
        }

        let code = c
            .spawn()
            .with_context(|| {
                format!("Failed to run `{exec}` from script command `{command_str}`. Is it installed and in PATH?")
            })?
            .wait()
            .with_context(|| format!("Failed to wait for script command `{command_str}`"))?
            .code().unwrap_or(1);
        if code != 0 {
            exit(code);
        }
    }
    Ok(())
}
