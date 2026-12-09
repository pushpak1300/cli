//! Rust and Go for new applications: found where their installers put them, even before a new
//! terminal puts them on `PATH`, and installed when they're missing and the developer agrees.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};

use crate::new::Stack;
use crate::run::{self, succeed};
use crate::{prompt, style};

/// Where Go's releases are listed and downloaded.
const GO_DOWNLOADS: &str = "https://go.dev/dl";

/// The language's name, its compiler's program, and where to get it by hand.
const fn about(stack: Stack) -> (&'static str, &'static str, &'static str) {
    match stack {
        Stack::Rust => ("Rust", "cargo", "https://rustup.rs"),
        Stack::Go => ("Go", "go", "https://go.dev/dl"),
    }
}

/// The directory each installer puts its programs in: rustup's `~/.cargo/bin` (or
/// `$CARGO_HOME/bin`), and `~/.laravel/go/bin` for the Go this CLI installs.
fn bin(stack: Stack) -> Option<PathBuf> {
    match stack {
        Stack::Rust => std::env::var_os("CARGO_HOME")
            .filter(|home| !home.is_empty())
            .map(PathBuf::from)
            .or_else(|| Some(std::env::home_dir()?.join(".cargo")))
            .map(|home| home.join("bin")),
        Stack::Go => Some(go_root()?.join("bin")),
    }
}

fn go_root() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join(".laravel").join("go"))
}

/// `PATH` with the installers' directories after everything already on it, so Rust or Go installed
/// moments ago runs before a new terminal picks up the installer's `PATH` change.
pub fn path() -> OsString {
    let current = std::env::var_os("PATH").unwrap_or_default();
    let mut paths: Vec<PathBuf> = std::env::split_paths(&current).collect();
    for bin in [Stack::Rust, Stack::Go].into_iter().filter_map(bin) {
        if bin.is_dir() && !paths.contains(&bin) {
            paths.push(bin);
        }
    }
    std::env::join_paths(paths).unwrap_or(current)
}

/// Make sure the compiler a `stack` application needs runs, offering to install it in a terminal.
pub fn ensure(stack: Stack, interactive: bool) -> Result<()> {
    let (name, program, download) = about(stack);
    if installed(stack) {
        return Ok(());
    }
    if stack == Stack::Rust
        && let Some(problem) = missing_linker()
    {
        bail!(problem);
    }

    let missing = format!("`{program}` isn't installed; install {name} from {download}");
    if !interactive || !prompt::confirm(&format!("{name} isn't installed. Would you like to install it?"), true)? {
        bail!(missing);
    }
    let installed_at = match stack {
        Stack::Rust => style::task("Installing Rust...", "Rust installed", install_rust)?,
        Stack::Go => style::task("Installing Go...", "Go installed", install_go)?,
    };
    ensure!(
        installed(stack),
        "{name} was installed in `{}`, but `{program}` doesn't run",
        installed_at.display()
    );
    style::info(format!(
        "{name} is installed in `{}`. Open a new terminal to run `{program}` yourself.",
        installed_at.display()
    ));
    Ok(())
}

fn installed(stack: Stack) -> bool {
    let (_, program, _) = about(stack);
    let version = if stack == Stack::Go { "version" } else { "--version" };
    run::tool(program)
        .arg(version)
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|output| output.status.success())
}

/// Why Rust can't link applications here, if it can't: Rust needs the platform's C linker, which
/// rustup doesn't install outside Windows.
fn missing_linker() -> Option<&'static str> {
    let runs = |program: &str, argument: &str| {
        Command::new(program)
            .arg(argument)
            .stdin(Stdio::null())
            .output()
            .is_ok_and(|output| output.status.success())
    };
    if cfg!(target_os = "macos") {
        (!runs("xcode-select", "-p"))
            .then_some("Rust needs Apple's command line developer tools; run `xcode-select --install`, then try again")
    } else if cfg!(windows) {
        None
    } else {
        (!runs("cc", "--version")).then_some(
            "Rust needs a C compiler; install your distribution's `build-essential` or `gcc` package, then try again",
        )
    }
}

/// Install Rust with rustup, which also adds `~/.cargo/bin` to the shell's `PATH`.
fn install_rust() -> Result<PathBuf> {
    #[cfg(windows)]
    {
        let arch = if cfg!(target_arch = "aarch64") {
            "aarch64"
        } else {
            "x86_64"
        };
        let installer = std::env::temp_dir().join("rustup-init.exe");
        download(&format!("https://win.rustup.rs/{arch}"), &installer)?;
        let result = succeed(Command::new(&installer).arg("-y"), "rustup couldn't install Rust");
        let _ = fs::remove_file(&installer);
        result?;
    }
    #[cfg(not(windows))]
    succeed(
        Command::new("sh").args([
            "-c",
            "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y",
        ]),
        "rustup couldn't install Rust",
    )?;
    bin(Stack::Rust)
        .and_then(|bin| Some(bin.parent()?.to_path_buf()))
        .context("couldn't find your home directory")
}

/// Install Go's latest stable release into `~/.laravel/go`, checking the download against the
/// checksum go.dev publishes, and add its `bin` to the shell's `PATH`.
fn install_go() -> Result<PathBuf> {
    let releases = Command::new("curl")
        .args([
            "-fsSL",
            "--connect-timeout",
            "30",
            &format!("{GO_DOWNLOADS}/?mode=json"),
        ])
        .output()
        .context("couldn't run `curl`")?;
    ensure!(
        releases.status.success(),
        "couldn't list Go's releases\n{}",
        String::from_utf8_lossy(&releases.stderr).trim()
    );
    let releases: serde_json::Value =
        serde_json::from_slice(&releases.stdout).context("couldn't read Go's list of releases")?;
    let (os, arch) = platform()?;
    let file = releases
        .as_array()
        .and_then(|releases| releases.iter().find(|release| release["stable"] == true))
        .and_then(|release| release["files"].as_array())
        .and_then(|files| {
            files
                .iter()
                .find(|file| file["os"] == os && file["arch"] == arch && file["kind"] == "archive")
        })
        .with_context(|| format!("Go has no release for `{os}-{arch}`"))?;
    let (Some(filename), Some(checksum)) = (file["filename"].as_str(), file["sha256"].as_str()) else {
        bail!("couldn't read Go's list of releases");
    };

    let root = go_root().context("couldn't find your home directory")?;
    let staging = root.with_file_name("go-install");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).with_context(|| format!("couldn't create `{}`", staging.display()))?;
    let result = (|| {
        let archive = staging.join(filename);
        download(&format!("{GO_DOWNLOADS}/{filename}"), &archive)?;
        ensure!(
            sha256(&archive)? == checksum,
            "the Go download doesn't match its published checksum"
        );
        succeed(
            Command::new("tar").arg("-xf").arg(&archive).arg("-C").arg(&staging),
            &format!("couldn't extract `{filename}`"),
        )?;
        // Only a Go that doesn't run is replaced, since `ensure` found none that does...
        if root.exists() {
            fs::remove_dir_all(&root).with_context(|| format!("couldn't replace `{}`", root.display()))?;
        }
        fs::rename(staging.join("go"), &root).with_context(|| format!("couldn't create `{}`", root.display()))?;
        Ok(())
    })();
    let _ = fs::remove_dir_all(&staging);
    result?;

    add_to_path(&root.join("bin"))?;
    Ok(root)
}

/// This machine's operating system and architecture, as Go's downloads name them.
fn platform() -> Result<(&'static str, &'static str)> {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "linux" => "linux",
        "windows" => "windows",
        os => bail!("Go can't be installed automatically on `{os}`; install it from https://go.dev/dl"),
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        arch => bail!("Go can't be installed automatically on `{arch}`; install it from https://go.dev/dl"),
    };
    Ok((os, arch))
}

/// Download `url` to `destination`.
pub fn download(url: &str, destination: &Path) -> Result<()> {
    succeed(
        Command::new("curl")
            .args(["-fsSL", "--connect-timeout", "30", "-o"])
            .arg(destination)
            .arg(url),
        &format!("couldn't download `{url}`"),
    )
}

/// The file's SHA-256 digest in lowercase hex.
pub fn sha256(path: &Path) -> Result<String> {
    let digest = Sha256::digest(fs::read(path)?);
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Append `bin` to `PATH` in the profiles of the shells the developer uses, the way rustup does.
#[cfg(not(windows))]
fn add_to_path(bin: &Path) -> Result<()> {
    let home = std::env::home_dir().context("couldn't find your home directory")?;
    let shown = bin.strip_prefix(&home).map_or_else(
        |_| bin.display().to_string(),
        |relative| format!("$HOME/{}", relative.display()),
    );
    let posix = format!("\n# Added by the Laravel CLI\nexport PATH=\"$PATH:{shown}\"\n");
    let shell = std::env::var("SHELL").unwrap_or_default();

    let mut profiles = vec![(home.join(".profile"), posix.clone())];
    for name in [".bashrc", ".bash_profile"] {
        if home.join(name).exists() {
            profiles.push((home.join(name), posix.clone()));
        }
    }
    if shell.ends_with("zsh") || home.join(".zshrc").exists() {
        profiles.push((home.join(".zshenv"), posix.clone()));
    }
    if shell.ends_with("fish") || home.join(".config/fish").is_dir() {
        profiles.push((
            home.join(".config/fish/conf.d/laravel-go.fish"),
            format!("fish_add_path --append --path \"{shown}\"\n"),
        ));
    }

    for (profile, line) in profiles {
        let existing = fs::read_to_string(&profile).unwrap_or_default();
        if existing.contains(&shown) {
            continue;
        }
        if let Some(parent) = profile.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&profile, format!("{existing}{line}"))
            .with_context(|| format!("couldn't add Go to `{}`", profile.display()))?;
    }
    Ok(())
}

/// Append `bin` to the user's `Path`, keeping its unexpanded entries, then tell running programs.
#[cfg(windows)]
fn add_to_path(bin: &Path) -> Result<()> {
    let script = format!(
        "$bin = '{}'; \
         $path = (Get-Item -LiteralPath 'HKCU:\\Environment').GetValue('Path', '', 'DoNotExpandEnvironmentNames'); \
         if (-not (($path -split ';') -contains $bin)) {{ \
             $path = (@($path, $bin) | Where-Object {{ $_ }}) -join ';'; \
             Set-ItemProperty -LiteralPath 'HKCU:\\Environment' -Name Path -Value $path -Type ExpandString; \
             [Environment]::SetEnvironmentVariable('LaravelCliRefresh', '1', 'User'); \
             [Environment]::SetEnvironmentVariable('LaravelCliRefresh', $null, 'User') \
         }}",
        bin.display().to_string().replace('\'', "''")
    );
    succeed(
        Command::new("powershell").args(["-NoProfile", "-Command", &script]),
        "couldn't add Go to your `Path`",
    )
}
