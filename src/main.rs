use std::io;

use clap::{CommandFactory, Parser};
use clap_complete::{Generator, Shell, generate};
use color_eyre::Result;
// The binary is a thin wrapper over the library, so the crate is only compiled once
use qpm_cli::{
    commands::{self, Command},
    context,
};

fn print_completions<G: Generator>(generator: G, cmd: &mut clap::Command) {
    generate(
        generator,
        cmd,
        cmd.get_name().to_string(),
        &mut io::stdout(),
    );
}

/// Suggests the location where to pipe the auto-generated completion script
/// based on the shell type.
fn suggest_completion_location(shell: Shell) {
    eprintln!("To add this to your shell, you may use the following command:");

    let file_name = shell.file_name("qpm2");

    // powershell is unique so
    // we make it its own suggestion
    if shell == Shell::PowerShell {
        eprintln!("\tqpm2 --generate {shell} | Set-Content \"$HOME\\qpm2_autocomplete.ps1\"");
        eprintln!(
            "\t'if (Test-Path \"$HOME\\qpm2_autocomplete.ps1\") {{ . \"$HOME\\qpm2_autocomplete.ps1\" }}' | Add-Content -Path $PROFILE"
        );
    } else {
        let loc = match shell {
            Shell::Bash => format!("/etc/bash_completion.d/{file_name}"),
            Shell::Elvish => format!("~/.elvish/lib/completions/{file_name}"),
            Shell::Fish => format!("~/.config/fish/completions/{file_name}"),
            Shell::Zsh => format!("~/.zsh/completions/{file_name}"),
            _ => todo!(),
        };

        eprintln!("\tqpm2 --generate {shell} > {loc}")
    }
}

fn main() -> Result<()> {
    color_eyre::config::HookBuilder::default()
        .panic_section(concat!(
            "version ",
            env!("CARGO_PKG_VERSION"),
            " consider reporting the bug on github ",
            env!("CARGO_PKG_REPOSITORY"),
            "/issues/new"
        ))
        .install()?;

    let command_result = commands::Opt::parse();

    if let Some(generator) = command_result.generator {
        let mut cmd = commands::Opt::command();
        eprintln!("Generating completion file for {generator:?}...");
        print_completions(generator, &mut cmd);
        suggest_completion_location(generator);
    }
    if let Some(command) = command_result.command {
        let ctx = context::QpmContext::load(command_result.offline)?;
        command.execute(&ctx)?;
    }

    Ok(())
}
