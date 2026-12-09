//! Extensions: tools that run as `laravel <name>`, add commands of their own, and hook into
//! `laravel new` and application commands. Only the tools in `REGISTRY` are extensions, so a
//! package or a program on `PATH` can't add a command.
//!
//! The CLI runs an extension's program with `LARAVEL_CLI`, the running CLI, which the program calls
//! as `$LARAVEL_CLI extension ui <info|success|warn|error> <message>` to print in the CLI's style,
//! and inside an application with `LARAVEL_PROJECT_ROOT` and `LARAVEL_PROJECT_LANGUAGE` (`php`,
//! `rust`, or `go`), from the application's root.
// Sail doesn't use every part yet, such as wraps, version checks, and extension commands.
#![allow(dead_code)]

mod manage;
mod sail;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context, Result, bail};

use crate::project::Project;
use crate::{prompt, style, update};

pub use manage::manage;

/// Every extension, in the order hooks run.
pub static REGISTRY: &[Extension] = &[sail::EXTENSION];

pub struct Extension {
    /// The command, as in `laravel sail`.
    pub name: &'static str,
    /// The tool's name in messages.
    pub title: &'static str,
    pub description: &'static str,
    /// The tool's program, without `.exe`.
    pub program: &'static str,
    /// The npm package that ships the tool, if one does. An application's copy from it wins over
    /// the CLI's, and its latest version names the latest release, which is otherwise the
    /// repository's.
    pub npm: Option<&'static str>,
    pub release: Release,
    pub new_after: Option<NewAfter>,
    /// Run the application's commands, including `laravel dev`, through the tool.
    pub wrap: Option<Wrap>,
    /// Run the application's commands, including `laravel dev`, in the tool's place.
    pub takeover: Option<Takeover>,
    /// Commands the extension adds, such as `laravel secret`. The CLI reserves their names, so
    /// `laravel -- <name>` reaches an application command with the same name.
    pub commands: &'static [ExtensionCommand],
}

/// Called after `laravel new` creates an application, before the closing message, with the
/// application's directory and whether the developer is there to answer questions.
pub type NewAfter = fn(&Tool, &Path, bool) -> Result<()>;

/// Where the CLI downloads an extension from: a GitHub release with an archive per platform and a
/// file of SHA-256 checksums in `sha256sum`'s format.
pub struct Release {
    pub repository: &'static str,
    /// The release's tag for a version.
    pub tag: fn(&str) -> String,
    /// This platform's archive, or `None` when the tool isn't built for it.
    pub archive: Option<&'static str>,
    pub checksums: &'static str,
}

pub struct Wrap {
    /// Whether the application at this root runs through the tool.
    pub applies: fn(&Path) -> bool,
    /// Get the application's command ready to run through the tool, such as by setting its
    /// environment, and return the tool's arguments before it.
    pub prepare: fn(&Tool, &Project, &mut Command) -> Result<Vec<OsString>>,
    /// Why the application runs through the tool, for the error when the tool is missing.
    pub reason: &'static str,
}

/// An extension that runs the application's commands in the CLI's place, such as inside a container,
/// so the CLI doesn't build or run them on this machine.
pub struct Takeover {
    /// Whether the application at this root runs its commands through the tool.
    pub applies: fn(&Path) -> bool,
    /// The tool's arguments for an application command's arguments, or for `laravel dev` when `None`.
    pub args: fn(Option<&[OsString]>) -> Vec<OsString>,
}

/// A command an extension adds to the CLI, which the CLI runs itself, using the tool.
pub struct ExtensionCommand {
    pub name: &'static str,
    /// The command's syntax in help, such as `secret <NAME>`.
    pub usage: &'static str,
    pub description: &'static str,
    pub run: fn(&Tool, Vec<OsString>) -> Result<ExitCode>,
}

/// An extension's program, found where the CLI looks for it.
pub struct Tool {
    pub extension: &'static Extension,
    pub path: PathBuf,
    pub source: Source,
}

pub enum Source {
    /// The application's own copy, from the extension's npm package.
    Application { version: String },
    /// Installed by `laravel extension install`.
    Installed(manage::Installed),
    /// Found on `PATH`, such as from Homebrew.
    Path,
    /// In `extensions/<name>` of the checkout this CLI was built from, so a CLI built from
    /// source runs the extensions beside it before a release ships them.
    Checkout,
}

impl Tool {
    /// A command running the tool, which finds Rust and Go where their installers put them.
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.path);
        command.env("PATH", crate::toolchain::path());
        if let Ok(cli) = std::env::current_exe() {
            command.env("LARAVEL_CLI", cli);
        }
        command
    }

    /// A command running the tool for `project`, from its root.
    pub fn command_for(&self, project: &Project) -> Command {
        let mut command = self.command();
        command
            .env("LARAVEL_PROJECT_ROOT", project.root())
            .env("LARAVEL_PROJECT_LANGUAGE", project.language())
            .current_dir(project.root());
        command
    }

    /// The tool's version: from its npm package or `installed.toml`, or asked of the program.
    pub fn version(&self) -> Result<String> {
        match &self.source {
            Source::Application { version } => Ok(version.clone()),
            Source::Installed(installed) => Ok(installed.version.clone()),
            Source::Path | Source::Checkout => {
                let output = self
                    .command()
                    .arg("--version")
                    .output()
                    .with_context(|| format!("couldn't run `{}`", self.path.display()))?;
                String::from_utf8_lossy(&output.stdout)
                    .split_whitespace()
                    .last()
                    .map(|version| version.trim_start_matches('v').to_owned())
                    .with_context(|| format!("couldn't find the version of `{}`", self.path.display()))
            }
        }
    }

    /// Fail unless the tool is at least `minimum`, which `purpose` needs.
    pub fn require_version(&self, minimum: &str, purpose: &str) -> Result<()> {
        let version = self.version()?;
        if update::version(&version) >= update::version(minimum) {
            return Ok(());
        }
        let Extension { title, name, npm, .. } = self.extension;
        let fix = match self.source {
            Source::Application { .. } => format!("update the application's `{}` npm package", npm.unwrap_or(name)),
            Source::Installed(_) | Source::Path => format!("run `laravel extension install {name}`"),
            Source::Checkout => "update the CLI's source".to_owned(),
        };
        bail!(
            "{purpose} needs {title} {minimum} or later, but `{}` is {version}; {fix}",
            self.path.display()
        )
    }
}

/// What `laravel <name>` runs, when it isn't the application's command.
pub enum Entry {
    /// The extension's own program.
    Tool(&'static Extension),
    /// A command an extension adds.
    Command(&'static Extension, &'static ExtensionCommand),
}

pub fn find(name: &str) -> Option<&'static Extension> {
    REGISTRY.iter().find(|extension| extension.name == name)
}

/// The extension or extension command named `name`, if there is one.
pub fn entry(name: &str) -> Option<Entry> {
    find(name).map(Entry::Tool).or_else(|| {
        REGISTRY.iter().find_map(|extension| {
            let command = extension.commands.iter().find(|command| command.name == name)?;
            Some(Entry::Command(extension, command))
        })
    })
}

impl Extension {
    /// The tool: the application's copy, then the one `laravel extension install` put in
    /// `~/.laravel/extensions`, then one on `PATH`, then the CLI's checkout's.
    fn locate(&'static self, root: Option<&Path>) -> Result<Option<Tool>> {
        let tool = |path, source| {
            Some(Tool {
                extension: self,
                path,
                source,
            })
        };
        if let Some((path, version)) = root.and_then(|root| self.application_copy(root)) {
            return Ok(tool(path, Source::Application { version }));
        }
        let program = format!("{}{}", self.program, std::env::consts::EXE_SUFFIX);
        if let Some(installed) = manage::installed(self)? {
            let path = manage::directory(self)?.join(&program);
            if path.is_file() {
                return Ok(tool(path, Source::Installed(installed)));
            }
        }
        let on_path = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|directory| directory.join(&program))
            .find(|path| path.is_file());
        if let Some(path) = on_path {
            return Ok(tool(path, Source::Path));
        }
        Ok(self.checkout_copy().and_then(|path| tool(path, Source::Checkout)))
    }

    /// The program in `extensions/<name>` of the checkout this CLI was built from, when that
    /// checkout is still here. A released CLI was built elsewhere, so it never has one. Releases
    /// from a mirror in `LARAVEL_CLI_REPOSITORIES` take its place, as they do in tests.
    fn checkout_copy(&self) -> Option<PathBuf> {
        if std::env::var_os("LARAVEL_CLI_REPOSITORIES").is_some() {
            return None;
        }
        let program = format!("{}{}", self.program, std::env::consts::EXE_SUFFIX);
        Some(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("extensions")
                .join(self.name)
                .join(program),
        )
        .filter(|path| path.is_file())
    }

    /// `node_modules/.bin/<program>` and its version, when the extension's npm package installed it.
    fn application_copy(&self, root: &Path) -> Option<(PathBuf, String)> {
        let modules = root.join("node_modules");
        let npm = self.npm?;
        let manifest = std::fs::read(modules.join(npm).join("package.json")).ok()?;
        let manifest = serde_json::from_slice::<serde_json::Value>(&manifest).ok()?;
        let provides = match &manifest["bin"] {
            serde_json::Value::String(_) => npm == self.program,
            bin => bin.get(self.program).is_some(),
        };
        if manifest["name"] != npm || !provides {
            return None;
        }
        let shim = if cfg!(windows) { ".cmd" } else { "" };
        let path = Some(modules.join(".bin").join(format!("{}{shim}", self.program))).filter(|path| path.is_file())?;
        Some((path, manifest["version"].as_str().unwrap_or_default().to_owned()))
    }

    /// The tool. Extensions are opt-in, so a missing one fails with how to install it.
    fn require(&'static self, root: Option<&Path>) -> Result<Tool> {
        match self.locate(root)? {
            Some(tool) => Ok(tool),
            None => bail!(
                "{} isn't installed; run `laravel extension install {}`",
                self.title,
                self.name
            ),
        }
    }
}

/// Run `laravel <name> [args]`: the extension's program from the application's root when there's
/// an application, or a command the extension adds.
pub fn run(entry: Entry, args: Vec<OsString>) -> Result<ExitCode> {
    let project = Project::find(&std::env::current_dir()?)?;
    let root = project.as_ref().map(Project::root);
    match entry {
        Entry::Tool(extension) => {
            let tool = extension.require(root)?;
            let mut command = match &project {
                Some(project) => tool.command_for(project),
                None => tool.command(),
            };
            command.args(args);
            crate::run::replace(command)
        }
        Entry::Command(extension, command) => (command.run)(&extension.require(root)?, args),
    }
}

/// The command that runs the application's command with `args`, or `laravel dev` when `None`, in the
/// CLI's place, when an extension takes over the application's commands.
pub fn takeover(project: &Project, args: Option<&[OsString]>) -> Result<Option<Command>> {
    let root = project.root();
    let Some((extension, takeover)) = taken_over_by(root) else {
        return Ok(None);
    };
    let tool = extension
        .require(Some(root))
        .with_context(|| format!("this application's commands run through {}", extension.title))?;
    let mut command = tool.command_for(project);
    command.args((takeover.args)(args));
    Ok(Some(command))
}

/// `command`, an application command or `laravel dev`, run through the extension that wraps the
/// application's commands, if one does. A missing tool fails rather than run the command without it.
pub fn wrap(project: &Project, mut command: Command) -> Result<Command> {
    let root = project.root();
    let Some((extension, wrap)) = REGISTRY
        .iter()
        .find_map(|extension| Some((extension, extension.wrap.as_ref()?)).filter(|(_, wrap)| (wrap.applies)(root)))
    else {
        return Ok(command);
    };
    let tool = extension.require(Some(root)).with_context(|| {
        format!(
            "this application's commands run through {} because {}",
            extension.title, wrap.reason
        )
    })?;
    let args = (wrap.prepare)(&tool, project, &mut command)?;
    let mut wrapped = tool.command();
    wrapped.args(args).arg(command.get_program()).args(command.get_args());
    wrapped.current_dir(command.get_current_dir().unwrap_or(root));
    for (key, value) in command.get_envs() {
        match value {
            Some(value) => wrapped.env(key, value),
            None => wrapped.env_remove(key),
        };
    }
    Ok(wrapped)
}

/// Run each installed extension's `new_after` hook for the application `laravel new` created, and
/// return whether an extension now runs its commands. A hook that fails only warns, since the
/// application is ready without it.
pub fn new_after(directory: &Path, interactive: bool) -> Result<bool> {
    for extension in REGISTRY {
        let Some(hook) = extension.new_after else {
            continue;
        };
        let Ok(Some(tool)) = extension.locate(None) else {
            continue;
        };
        match hook(&tool, directory, interactive) {
            Err(error) if error.is::<prompt::Cancelled>() => return Err(error),
            Err(error) => style::warn(format!(
                "{} couldn't set up the application: {error:#}",
                extension.title
            )),
            Ok(()) => {}
        }
    }
    Ok(taken_over(directory))
}

/// The extension that runs the application's commands at `root`, if one does.
fn taken_over_by(root: &Path) -> Option<(&'static Extension, &'static Takeover)> {
    REGISTRY.iter().find_map(|extension| {
        Some((extension, extension.takeover.as_ref()?)).filter(|(_, takeover)| (takeover.applies)(root))
    })
}

fn taken_over(root: &Path) -> bool {
    taken_over_by(root).is_some()
}
