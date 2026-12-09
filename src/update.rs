//! The update notice `laravel new` shows when a newer CLI is released, ported from laravel/installer.

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};

use crate::{prompt, run, style};

/// The public repository the CLI's releases are published to.
const REPOSITORY: &str = "https://github.com/laravel/cli-releases";

/// Set while `laravel new` reruns itself after updating, so a failed update doesn't loop.
const ATTEMPTED: &str = "LARAVEL_CLI_UPDATE_ATTEMPTED";

/// Warn when a newer CLI is available and, in a terminal, offer to update and rerun the command.
pub fn check(interactive: bool) -> Result<()> {
    let current = env!("CARGO_PKG_VERSION");
    let Some(latest) = latest_version() else {
        return Ok(());
    };
    if version(&latest) <= version(current) {
        return Ok(());
    }

    if std::env::var_os(ATTEMPTED).is_some() {
        style::warn(format!(
            "The Laravel CLI couldn't be updated to version {latest}. You may need to update manually. \
             Continuing with the current version..."
        ));
        return Ok(());
    }
    style::warn(format!(
        "A new version of the Laravel CLI is available. You have version {current} installed, the latest version \
         is {latest}."
    ));
    if !interactive || !prompt::confirm("Would you like to update now?", true)? {
        return Ok(());
    }

    style::task("Updating the Laravel CLI...", "CLI updated", install)?;
    // The installer puts the new CLI in `~/.laravel/bin`, which may not be first on `PATH`...
    let installed = std::env::home_dir()
        .context("couldn't find your home directory")?
        .join(".laravel/bin")
        .join(if cfg!(windows) { "laravel.exe" } else { "laravel" });
    let mut command = Command::new(installed);
    command.args(std::env::args_os().skip(1)).env(ATTEMPTED, "1");
    style::hand_over(&mut command);
    run::replace(command).map(drop)
}

/// Run the one-line installer, which replaces this binary.
fn install() -> Result<()> {
    #[cfg(windows)]
    let (mut command, moved) = {
        // Windows can't overwrite a running program, but it can rename one...
        let current = std::env::current_exe()?;
        let moved = current.with_extension("old.exe");
        let _ = std::fs::remove_file(&moved);
        std::fs::rename(&current, &moved).context("couldn't move the current CLI aside")?;
        let mut command = Command::new("powershell");
        command.args([
            "-ExecutionPolicy",
            "Bypass",
            "-c",
            "irm https://laravel.com/install.ps1 | iex",
        ]);
        (command, (moved, current))
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut command = Command::new("sh");
        command.args(["-c", "curl -fsSL https://laravel.com/install.sh | sh"]);
        command
    };

    let output = command.output().context("couldn't run the installer")?;
    if !output.status.success() {
        #[cfg(windows)]
        let _ = std::fs::rename(&moved.0, &moved.1);
        anyhow::bail!(
            "couldn't update the Laravel CLI\n{}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

/// The latest release's version, checked at most once a day. `None` when GitHub can't be reached
/// and no earlier answer is cached.
fn latest_version() -> Option<String> {
    let cache = cache_path()?;
    let cached = std::fs::read_to_string(&cache)
        .ok()
        .map(|version| version.trim().to_owned());
    let fresh = std::fs::metadata(&cache)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| {
            SystemTime::now().duration_since(modified).unwrap_or_default() < Duration::from_secs(24 * 60 * 60)
        });
    if fresh {
        return cached;
    }

    let fetched = latest_release(REPOSITORY, 3)
        .ok()
        .flatten()
        .map(|tag| tag.trim_start_matches('v').to_owned())
        .filter(|version| !version.is_empty());
    match fetched {
        Some(version) => {
            if let Some(parent) = cache.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&cache, &version);
            Some(version)
        }
        None => cached,
    }
}

/// The GitHub `repository`'s URL under `LARAVEL_CLI_REPOSITORIES`, which defaults to `https://github.com`.
pub fn github(repository: &str) -> String {
    let base = std::env::var("LARAVEL_CLI_REPOSITORIES").unwrap_or_else(|_| "https://github.com".to_owned());
    format!("{}/{repository}", base.trim_end_matches('/'))
}

/// The tag of the GitHub `repository`'s latest release, which skips drafts and prereleases, or
/// `None` when it has no release. `max_time` limits the request in seconds.
pub fn latest_release(repository: &str, max_time: u32) -> Result<Option<String>> {
    // GitHub redirects the latest release to its tag, such as `.../releases/tag/v0.1.1`, and to
    // `.../releases` when there's none...
    let url = format!("{repository}/releases/latest");
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let output = Command::new("curl")
        .args(["-sS", "--max-time", &max_time.to_string(), "-o", null])
        .args(["-w", "%{http_code} %{redirect_url}", &url])
        .output()
        .context("couldn't run `curl`")?;
    if !output.status.success() {
        anyhow::bail!(
            "couldn't reach `{url}`\n{}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }

    let written = String::from_utf8_lossy(&output.stdout);
    let (status, location) = written.split_once(' ').unwrap_or((&written, ""));
    if let Some((_, tag)) = location
        .trim()
        .rsplit_once("/releases/tag/")
        .filter(|(_, tag)| !tag.is_empty())
    {
        return Ok(Some(tag.to_owned()));
    }
    if status.starts_with('3') {
        return Ok(None);
    }
    anyhow::bail!("couldn't find `{repository}` (HTTP {status})")
}

fn cache_path() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join(".laravel/latest-version"))
}

/// A version's numbers for comparison, ignoring any prerelease suffix.
pub fn version(version: &str) -> Vec<u64> {
    version
        .split(['-', '+'])
        .next()
        .unwrap_or_default()
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}
