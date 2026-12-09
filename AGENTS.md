# Laravel CLI

This repository builds `laravel`, a single compiled binary that creates Laravel applications and runs their console commands. It supports three languages: Laravel for PHP, Laravel for Rust, and Laravel for Go. It replaces the classic `laravel/installer` Composer package. Users install it with `curl -fsSL https://laravel.com/install.sh | sh` (or `install.ps1` on Windows). laravel.com redirects those URLs to the installers attached to the latest GitHub release, and the installers put the binary in `~/.laravel/bin`.

The crate is `laravel-cli`, the binary is `laravel`, and it's written in Rust. It isn't published to crates.io.

## What it does

- **`laravel new <name>`** asks which language to use (PHP, Rust, then Go), unless the user passes `--php`, `--rust`, or `--go`. Passing any PHP-only option, such as `--react` or `--database`, picks PHP.
    - **PHP** ([src/new/php.rs](src/new/php.rs)) is a port of laravel/installer's `NewCommand`. It asks the same questions, in the same order and under the same conditions, and runs the same installation steps through Composer, npm, Herd, and Valet. The Git and GitHub options, `--branch`, `--dev`, and pnpm/Bun/Yarn were left out on purpose; don't add them back. Only PHP asks about a database. When you change it, check the classic installer's source rather than writing from memory.
    - **Rust and Go** ([src/new/starter.rs](src/new/starter.rs)) download the latest stable release of the starter app (`laravel/rust` or `laravel/go`) over HTTPS, without Git credentials or a GitHub token. GitHub's `releases/latest` redirect names the tag, skipping drafts and prereleases, and the CLI extracts `archive/refs/tags/<tag>.tar.gz` with `curl` and `tar`. The starter's manifest already depends on the published framework (`laravel-rust` on crates.io, `go.laravel.com` on the Go module proxy), so the CLI only renames the Rust package. It then writes `.env` with a new key, runs `npm install`, and compiles the app. When Rust or Go is missing, [src/toolchain.rs](src/toolchain.rs) offers in a terminal to install it (rustup for Rust, go.dev's checksummed archive into `~/.laravel/go` for Go), and every `cargo`, `go`, and `npm` the CLI runs also searches `~/.cargo/bin` and `~/.laravel/go/bin`, so a toolchain installed moments ago works before a new terminal. It never initializes a Git repository, for any language. A starter without a stable release fails with an error saying so.
    - Every language finishes with a boxed "Application ready" callout listing the next steps and a docs link (`https://laravel.com/{php,rust,go}/docs`). The box is a deliberate exception to the console style used everywhere else.
- **`laravel <command>`** inside an application ([src/project.rs](src/project.rs), [src/run.rs](src/run.rs)) finds the nearest application at or above the working directory and runs the command there:
    - In a Rust app (lib named `app` that depends on `laravel-rust`), it runs `cargo build` with Cargo's output captured, then execs the built binary. Compiler output appears only when the build fails, and a spinner appears only when the build takes longer than a second.
    - In a Go app (`go.mod` requires `go.laravel.com`), it does the same with `go build -o app`.
    - In a PHP app (`artisan` file plus `composer.json` requiring `laravel/framework`), it execs `php artisan <command>`.
    - `laravel dev` runs `npm run dev`, or `composer run dev` for PHP. The CLI reserves `new` and `dev`, and `laravel -- <command>` reaches an application command with one of those names.
- **Agent mode** ([src/agent.rs](src/agent.rs)): when laravel/agent-detector's environment variables say a coding agent is running `laravel new`, the CLI asks no questions, logs progress to a file, and prints one JSON line with the result.
- **Install ping** ([src/new/mod.rs](src/new/mod.rs)): once `laravel new` has chosen a language and finished prompting, it sends a best-effort `GET` request to `https://laravel.com/new-install` (overridable via `LARAVEL_CLI_NEW_INSTALL_URL`) with `User-Agent: Laravel Installer`, `X-Language` (`php`, `rust`, or `go`), and `X-Agent` when a known coding agent is detected.
- **Extensions** ([src/extension/](src/extension/mod.rs)): first-party tools that run as `laravel <name>`. Only tools listed in `REGISTRY` are extensions; there's no way to add one without changing the CLI. `laravel extension install|list|upgrade|remove` downloads a tool's GitHub release archive, checks it against the release's SHA-256 checksums, and keeps it in `~/.laravel/extensions/<name>`. The CLI uses an application's own copy from the registered npm package first, then the installed one, then one on `PATH`, then, in a CLI built from source, the checkout's `extensions/<name>` (unless `LARAVEL_CLI_REPOSITORIES` points at a mirror). An extension may wrap every application command, including `laravel dev`, through `run::command` and `run::dev`, and may hook into `laravel new` after the application is created. A wrap gets the tool, the application, and the command, so it may pick the tool's arguments per run and set the command's environment. An extension may also add commands the CLI runs itself, whose names the CLI reserves like `new` and `dev`, and may require a minimum version of its tool with `Tool::require_version`. An extension may instead take over the application's commands (`Takeover`), so they run in its place. The CLI runs an extension's program with `LARAVEL_CLI`, `LARAVEL_PROJECT_ROOT`, and `LARAVEL_PROJECT_LANGUAGE`, and a program prints in the CLI's style with the hidden `laravel extension ui <kind> <message>...`. An extension that isn't a single binary lives in `extensions/<name>`, and the release workflow archives it as a release asset.
- **Sail** ([extensions/sail/](extensions/sail/README.md), [src/extension/sail.rs](src/extension/sail.rs)): the first extension. It runs PHP, Rust, and Go applications and their services in Docker, with only Docker on the host, without the laravel/sail Composer package. `laravel sail install` writes `compose.yaml` and points `.env` at the services; from then on, `laravel dev` runs `docker compose up` and other commands run in the application's container, whose own Laravel CLI runs them. A compose file that mentions `LARAVEL_SAIL_HOME` marks an application Sail set up, and `LARAVEL_SAIL=1` inside the container keeps the CLI there from handing commands back to Sail. Sail ships in each CLI release as `laravel-sail.tar.gz`; a CLI built from this checkout runs `extensions/sail` directly, so changes need no release.
- **Update notice** ([src/update.rs](src/update.rs)): `laravel new` checks the same `releases/latest` redirect for laravel/cli-releases (cached in `~/.laravel/latest-version`) and offers to reinstall through laravel.com/install.sh.

The other modules are [src/main.rs](src/main.rs) (argument dispatch, help, and clap error rewording), [src/prompt.rs](src/prompt.rs) (cliclack prompts and cancellation), and [src/style.rs](src/style.rs) (output that matches Laravel Rust's console palette, since the CLI doesn't depend on the framework).

`laravel new` opens with an animated banner ([src/style/banner.rs](src/style/banner.rs)). It plays the frames in `src/style/banner.bin`, picking the drawing made for the terminal's cell shape, skips to the last frame on a keypress (Unix only), and swaps the running version into the "Laravel CLI" text. To change the artwork, run `python3 scripts/encode-banner.py <preview.sh>` on the designer's shell preview to rebuild `banner.bin`.

## Output style

Match the framework's console conventions. Messages are sentence-case status lines, errors have no `error:` prefix and put names in backticks, parser errors drop clap's tips, and colors follow `NO_COLOR`. Use the helpers in `style.rs` (`info`, `success`, `warn`, `error`, `task`) rather than printing directly.

## Developing

```shell
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt
```

`rust-toolchain.toml` pins the toolchain that release builds use. `rustfmt.toml` sets `max_width = 120`.

The tests in [tests/commands.rs](tests/commands.rs) run the real binary. Tests that create applications serve starter releases and tag archives from a local HTTP server and point `LARAVEL_CLI_REPOSITORIES` at it instead of `https://github.com`. They also put a fake `npm` on `PATH` and use a temporary `HOME`. Go and PHP tests need `go` and `php` installed.

If you run the tests or the CLI from inside a coding agent, unset the agent's environment variables first (such as `env -u AI_AGENT -u CLAUDECODE cargo test`). Otherwise the CLI switches to agent mode and the tests that expect prompts or normal output fail.

## Releasing

Releases are built with [dist](https://opensource.axo.dev/cargo-dist/) (configured in `dist-workspace.toml`) for seven targets: macOS, Linux (gnu and musl), and Windows, on x86_64 and aarch64. To release:

1. Bump `version` in `Cargo.toml`, run `cargo build` to update `Cargo.lock`, and commit both as `Release X.Y.Z`.
2. Push `main`, then tag `vX.Y.Z` and push the tag.

`.github/workflows/release.yml` builds the binaries and creates the GitHub release with the binaries, checksums, and shell and PowerShell installers (styled to match the CLI's spinner and status markers by [scripts/style-installers.py](scripts/style-installers.py)). Don't create the release by hand. Run `dist plan` to preview it.
