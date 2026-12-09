//! Sail runs an application and its services in Docker, for PHP, Rust, and Go. Its program,
//! Dockerfiles, and service definitions live in `extensions/sail`; this is what the CLI knows about
//! it. An application that `laravel sail install` set up runs `laravel dev` and its commands in
//! Sail's containers.

use std::ffi::OsString;
use std::path::Path;

use anyhow::{Context, Result, ensure};

use super::{Extension, Release, Takeover, Tool};
use crate::project::Project;
use crate::{prompt, run, style};

pub const EXTENSION: Extension = Extension {
    name: "sail",
    title: "Sail",
    description: "Run the application and its services in Docker",
    program: "laravel-sail",
    npm: None,
    release: Release {
        // Sail ships with each CLI release.
        repository: "laravel/cli-releases",
        tag,
        archive: archive(),
        checksums: "laravel-sail.tar.gz.sha256",
    },
    new_after: Some(new_after),
    wrap: None,
    takeover: Some(Takeover {
        applies: installed,
        args: takeover_args,
    }),
    commands: &[],
};

fn tag(version: &str) -> String {
    format!("v{version}")
}

/// Sail is a shell script, and Docker runs it through WSL on Windows.
const fn archive() -> Option<&'static str> {
    if cfg!(windows) {
        None
    } else {
        Some("laravel-sail.tar.gz")
    }
}

/// The compose files Docker Compose looks for, in its order.
const COMPOSE_FILES: [&str; 4] = [
    "compose.yaml",
    "compose.yml",
    "docker-compose.yaml",
    "docker-compose.yml",
];

/// Whether `laravel sail install` set up the application, outside Sail's own containers. Its compose
/// file builds from `LARAVEL_SAIL_HOME`, so an application that uses the laravel/sail package keeps
/// running its commands as before.
fn installed(root: &Path) -> bool {
    std::env::var_os("LARAVEL_SAIL").is_none()
        && COMPOSE_FILES.iter().any(|name| {
            std::fs::read_to_string(root.join(name)).is_ok_and(|compose| compose.contains("LARAVEL_SAIL_HOME"))
        })
}

/// `laravel dev` starts the containers, and other commands run in the application's container.
fn takeover_args(args: Option<&[OsString]>) -> Vec<OsString> {
    match args {
        Some(args) => std::iter::once("cli".into()).chain(args.iter().cloned()).collect(),
        None => vec!["dev".into()],
    }
}

/// Offer to run a new application with Sail, then ask which services it needs, the way laravel/sail's
/// `sail:install` does.
fn new_after(tool: &Tool, directory: &Path, interactive: bool) -> Result<()> {
    if !interactive || installed(directory) {
        return Ok(());
    }
    let Some(project) = Project::find(directory)? else {
        return Ok(());
    };
    if !prompt::confirm(
        "Would you like to run the application in Docker with Laravel Sail?",
        false,
    )? {
        return Ok(());
    }

    // Sail knows its services, one per line, marked ` default` when picked at first...
    let mut list = tool.command_for(&project);
    list.arg("services");
    let output = list.output().context("couldn't run Sail")?;
    ensure!(output.status.success(), "Sail couldn't list its services");
    let listed = String::from_utf8_lossy(&output.stdout).into_owned();
    let services: Vec<(&str, bool)> = listed
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some((words.next()?, words.next() == Some("default")))
        })
        .collect();
    let options: Vec<_> = services.iter().map(|&(service, _)| (service, service)).collect();
    let defaults: Vec<_> = services
        .iter()
        .filter(|(_, default)| *default)
        .map(|&(service, _)| service)
        .collect();
    let picked = prompt::multiselect("Which services would you like to install?", &options, &defaults)?;

    let with = if picked.is_empty() {
        "none".to_owned()
    } else {
        picked.join(",")
    };
    let done = if picked.is_empty() {
        "Sail set up".to_owned()
    } else {
        format!("Sail set up with `{}`", picked.join("`, `"))
    };
    style::task("Setting up Sail...", &done, || {
        let mut install = tool.command_for(&project);
        install.arg("install").arg(format!("--with={with}"));
        run::succeed(&mut install, "Sail couldn't set up the application")
    })
}
