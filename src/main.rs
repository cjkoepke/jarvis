mod agents;
mod ast_grep;
mod check;
mod cli;
mod commands;
mod files;
mod git;
mod origin;
mod paths;
mod process;
mod record;
mod review;
mod settings;
mod standards;
mod ui;

use clap::Parser;
use cli::{Cli, Cmd};
use paths::Env;
use std::process::ExitCode;
use ui::message;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let runs_inside_agent_or_git = cli.command.runs_inside_agent_or_git();

    let env = match Env::new(cli.home) {
        Ok(env) => env,
        Err(error) => {
            message::error(&format!("{error:#}"));
            return if runs_inside_agent_or_git {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    };

    let outcome = match cli.command {
        Cmd::Install(args) => commands::install::run(&env, &args),
        Cmd::Uninstall => commands::uninstall::run(&env),
        Cmd::Update => commands::update::run(&env),
        Cmd::Status { format } => commands::status::run(&env, format),
        Cmd::Clone { pieces } => commands::clone::run(&env, &pieces),
        Cmd::Settings => commands::settings::run(&env),
        Cmd::Repo { command } => commands::repo::run(&env, command),
        Cmd::Hook { agent, event } => Ok(commands::hook::run(&env, &agent, &event)),
        Cmd::PrePush { git_args } => Ok(commands::pre_push::run(&env, &git_args)),
    };
    outcome.unwrap_or_else(|error| {
        message::error(&format!("{error:#}"));
        ExitCode::FAILURE
    })
}
