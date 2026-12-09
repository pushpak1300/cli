//! Sail runs an application and its services in Docker, for PHP, Rust, and Go. Its program,
//! Dockerfiles, and service definitions live in `extensions/sail`; this is what the CLI knows about
//! it. An application that `laravel sail install` set up runs `laravel dev` and its commands in
//! Sail's containers.

use std::ffi::OsString;
use std::path::Path;

use anyhow::Result;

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

/// Offer to run a new application with Sail.
fn new_after(tool: &Tool, directory: &Path, interactive: bool) -> Result<()> {
    if !interactive || installed(directory) {
        return Ok(());
    }
    let Some(project) = Project::find(directory)? else {
        return Ok(());
    };
    if !prompt::confirm("Would you like to run the application in Docker with Sail?", false)? {
        return Ok(());
    }
    style::task("Setting up Sail...", "Sail set up", || {
        let mut install = tool.command_for(&project);
        install.arg("install");
        run::succeed(&mut install, "Sail couldn't set up the application")
    })
}
