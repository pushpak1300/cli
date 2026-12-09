//! Varlock (https://varlock.dev) validates the environment against `.env.schema` and keeps
//! sensitive values out of logs and AI tools. It's opt-in: the developer installs it with
//! `laravel extension install varlock` and sets up the application with `laravel varlock init`.
//! From then on, the application's commands run through `varlock run`.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use anyhow::Result;

use super::{Extension, Release, Tool, Wrap};
use crate::project::Project;

pub const EXTENSION: Extension = Extension {
    name: "varlock",
    title: "Varlock",
    description: "Validate the environment and keep secrets out of logs and AI tools",
    program: "varlock",
    npm: "varlock",
    release: Release {
        repository: "dmno-dev/varlock",
        tag,
        archive: archive(),
        checksums: "checksums.txt",
    },
    new_after: None,
    wrap: Some(Wrap {
        applies: has_schema,
        prepare,
        reason: "it has `.env.schema`",
    }),
    commands: &[],
};

fn prepare(_: &Tool, _: &Project, _: &mut Command) -> Result<Vec<OsString>> {
    Ok(vec!["run".into(), "--".into()])
}

/// Varlock's repository releases several packages, each tagged with its name.
fn tag(version: &str) -> String {
    format!("varlock@{version}")
}

/// The archive Varlock publishes for the platform the CLI was built for.
const fn archive() -> Option<&'static str> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("varlock-macos-arm64.tar.gz")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("varlock-macos-x64.tar.gz")
    } else if cfg!(all(target_os = "linux", target_env = "musl", target_arch = "aarch64")) {
        Some("varlock-linux-musl-arm64.tar.gz")
    } else if cfg!(all(target_os = "linux", target_env = "musl", target_arch = "x86_64")) {
        Some("varlock-linux-musl-x64.tar.gz")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Some("varlock-linux-arm64.tar.gz")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("varlock-linux-x64.tar.gz")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("varlock-win-x64.zip")
    } else {
        None
    }
}

/// `varlock init` writes `.env.schema`, so its presence means the developer set Varlock up.
fn has_schema(root: &Path) -> bool {
    root.join(".env.schema").is_file()
}
