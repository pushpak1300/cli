use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use toml_edit::DocumentMut;

/// A Laravel application and the directory that holds its manifest.
pub enum Project {
    Rust(PathBuf),
    Go(PathBuf),
    Php(PathBuf),
}

impl Project {
    /// The nearest application at or above `start`, if there is one.
    pub fn find(start: &Path) -> Result<Option<Self>> {
        for directory in start.ancestors() {
            if is_rust_app(&directory.join("Cargo.toml"))? {
                return Ok(Some(Self::Rust(directory.to_path_buf())));
            }
            if is_go_app(&directory.join("go.mod"))? {
                return Ok(Some(Self::Go(directory.to_path_buf())));
            }
            if is_php_app(directory)? {
                return Ok(Some(Self::Php(directory.to_path_buf())));
            }
        }
        Ok(None)
    }

    /// The nearest application at or above `start`, which commands for an application need.
    pub fn require(start: &Path) -> Result<Self> {
        match Self::find(start)? {
            Some(project) => Ok(project),
            None => bail!("no Laravel application found; run this command inside a Laravel application"),
        }
    }

    /// The application's language, as `php`, `rust`, or `go`.
    pub const fn language(&self) -> &'static str {
        match self {
            Self::Php(_) => "php",
            Self::Rust(_) => "rust",
            Self::Go(_) => "go",
        }
    }

    pub fn root(&self) -> &Path {
        match self {
            Self::Rust(root) | Self::Go(root) | Self::Php(root) => root,
        }
    }
}

/// A Rust package whose library is `app` and that depends on `laravel-rust`.
pub fn is_rust_app(manifest: &Path) -> Result<bool> {
    if !manifest.is_file() {
        return Ok(false);
    }
    let document = fs::read_to_string(manifest)
        .with_context(|| format!("couldn't read `{}`", manifest.display()))?
        .parse::<DocumentMut>()
        .with_context(|| format!("couldn't parse `{}`", manifest.display()))?;
    Ok(document
        .get("lib")
        .and_then(|lib| lib.get("name"))
        .and_then(|name| name.as_str())
        == Some("app")
        && document
            .get("dependencies")
            .and_then(|deps| deps.get("laravel-rust"))
            .is_some())
}

/// A Go module that requires `go.laravel.com`.
fn is_go_app(manifest: &Path) -> Result<bool> {
    if !manifest.is_file() {
        return Ok(false);
    }
    let contents = fs::read_to_string(manifest).with_context(|| format!("couldn't read `{}`", manifest.display()))?;
    Ok(contents.lines().any(|line| {
        let line = line.trim_start();
        let line = line.strip_prefix("require").map_or(line, str::trim_start);
        line.starts_with("go.laravel.com ")
    }))
}

/// A directory with an `artisan` script and a `composer.json` that requires `laravel/framework`.
fn is_php_app(directory: &Path) -> Result<bool> {
    let manifest = directory.join("composer.json");
    if !directory.join("artisan").is_file() || !manifest.is_file() {
        return Ok(false);
    }
    let contents = fs::read(&manifest).with_context(|| format!("couldn't read `{}`", manifest.display()))?;
    let document = serde_json::from_slice::<serde_json::Value>(&contents)
        .with_context(|| format!("couldn't parse `{}`", manifest.display()))?;
    Ok(document["require"].get("laravel/framework").is_some())
}
