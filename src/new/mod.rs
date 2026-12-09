//! `laravel new`: ask which language to use, then hand off to that language's installer.

mod php;
mod starter;

use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{Result, bail};
use clap::Parser;

use crate::agent::Agent;
use crate::style::{self, Colors, Tone};
use crate::{prompt, update};

pub use starter::Stack;

/// The URL `laravel new` pings to record an application creation, matching laravel/installer.
const NEW_INSTALL_URL: &str = "https://laravel.com/new-install";

/// Create a Laravel application.
#[derive(Parser)]
#[command(name = "laravel new")]
pub struct Options {
    /// The application's directory name
    name: Option<String>,
    /// Use Laravel for PHP without asking
    #[arg(long, conflicts_with_all = ["rust", "go"])]
    php: bool,
    /// Use Laravel for Rust without asking
    #[arg(long, conflicts_with = "go")]
    rust: bool,
    /// Use Laravel for Go without asking
    #[arg(long)]
    go: bool,
    #[command(flatten)]
    php_options: php::PhpOptions,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Language {
    Rust,
    Go,
    Php,
}

impl Language {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Php => "php",
            Self::Rust => "rust",
            Self::Go => "go",
        }
    }
}

/// Create the application. `directory` holds the application's directory once it's known, for
/// agent mode's result.
pub fn run(
    mut options: Options,
    interactive: bool,
    agent: Option<Agent>,
    directory: &mut Option<PathBuf>,
) -> Result<()> {
    if agent.is_none() {
        style::intro("New Laravel Application", interactive);
        update::check(interactive)?;
    }

    let language = language(&options, interactive)?;
    let name = match options.name.take() {
        Some(name) => name,
        None if interactive => prompt::text("What is the name of your project?", "E.g. example-app", {
            let force = options.php_options.force;
            move |name: &String| match language {
                Language::Php => php::invalid_name(
                    name,
                    &php::PhpOptions {
                        force,
                        ..Default::default()
                    },
                )
                .map_or(Ok(()), Err),
                _ => starter::invalid_name(name).map_or(Ok(()), Err),
            }
        })?,
        None => bail!("missing required argument `<NAME>`"),
    };

    match language {
        Language::Rust | Language::Go => {
            let stack = if language == Language::Rust {
                Stack::Rust
            } else {
                Stack::Go
            };
            *directory = Some(std::env::current_dir()?.join(&name));
            if let Some(problem) = starter::invalid_name(&name) {
                bail!(problem);
            }
            ping_new_install(language, agent);
            let created = starter::create(&name, stack, interactive)?;
            crate::extension::new_after(&created, interactive)?;
            let docs = match stack {
                Stack::Rust => "https://laravel.com/rust/docs",
                Stack::Go => "https://laravel.com/go/docs",
            };
            ready(
                &[
                    format!("cd {name}"),
                    "laravel migrate".to_owned(),
                    "laravel dev".to_owned(),
                ],
                "Check out the documentation:",
                docs,
            );
        }
        Language::Php => {
            if !options.php_options.force && php::installation_directory(&name)?.exists() {
                bail!("Application already exists!");
            }
            php::ask(&mut options.php_options, interactive)?;
            let created = php::installation_directory(&name)?;
            *directory = Some(created.clone());
            ping_new_install(language, agent);
            let mut steps = php::create(&name, &options.php_options, interactive)?;
            // An extension such as Sail now serves the application, instead of Composer or Herd...
            if crate::extension::new_after(&created, interactive)?
                && let Some(last) = steps.last_mut()
            {
                *last = "laravel dev".to_owned();
            }
            ready(&steps, "Check out our documentation:", "https://laravel.com/php/docs");
        }
    }
    Ok(())
}

/// Ping `laravel.com/new-install` with the chosen language and any detected coding agent,
/// ignoring errors so offline or failing requests never interrupt installation.
fn ping_new_install(language: Language, agent: Option<Agent>) {
    let url = std::env::var("LARAVEL_CLI_NEW_INSTALL_URL").unwrap_or_else(|_| NEW_INSTALL_URL.to_owned());
    if url.is_empty() {
        return;
    }
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut command = Command::new("curl");
    command
        .args(["-s", "--max-time", "3", "-o", null])
        .args(["-H", "User-Agent: Laravel Installer"])
        .args(["-H", &format!("X-Language: {}", language.as_str())]);
    if let Some(name) = agent.and_then(Agent::header) {
        command.args(["-H", &format!("X-Agent: {name}")]);
    }
    let _ = command
        .arg(&url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// The language from `--rust`, `--go`, `--php`, or a PHP-only option, or the one the developer picks.
fn language(options: &Options, interactive: bool) -> Result<Language> {
    let php_option = options.php_options.first_given();
    match (options.rust, options.go, options.php, php_option) {
        (true, _, _, Some(option)) | (_, true, _, Some(option)) => {
            bail!("the `{option}` option only applies to PHP applications")
        }
        (true, _, _, None) => Ok(Language::Rust),
        (_, true, _, None) => Ok(Language::Go),
        (_, _, true, _) | (_, _, _, Some(_)) => Ok(Language::Php),
        _ if !interactive => bail!("choose a language with `--php`, `--rust`, or `--go`"),
        _ => prompt::select(
            "Which language would you like to use?",
            &[
                (Language::Php, "PHP", ""),
                (Language::Rust, "Rust", ""),
                (Language::Go, "Go", ""),
            ],
            Language::Php,
        ),
    }
}

/// The installer's closing message: the steps to start developing, and where the docs are.
fn ready(steps: &[String], docs_label: &str, docs: &str) {
    let colors = Colors::stderr();
    let mut lines = vec!["You can start your local development using:".to_owned(), String::new()];
    lines.extend(
        steps
            .iter()
            .enumerate()
            .map(|(index, step)| format!("{}. {}", index + 1, Tone::Accent.paint(step, colors))),
    );
    lines.extend([
        String::new(),
        format!("{} {docs_label}", style::bold("New to Laravel?", colors)),
        Tone::Accent.paint(docs, colors),
        String::new(),
        style::bold("Build something amazing!", colors),
    ]);
    style::callout("Application ready", &lines);
}
