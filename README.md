# Laravel CLI

The `laravel` CLI creates new Laravel applications for PHP, Rust, and Go, and runs their console commands from a single binary. Instead of switching between separate installers and build commands as you move across projects, you can use `laravel` to scaffold an application, start its development processes, and run its commands.

## Installing the CLI

Before you create a new application, install the `laravel` binary on your machine. On macOS and Linux, run the shell installer:

```shell
curl -fsSL https://laravel.com/install.sh | sh
```

On Windows, run the PowerShell installer instead:

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://laravel.com/install.ps1 | iex"
```

The installer downloads the binary for your operating system and architecture, places it in `~/.laravel/bin` (`%USERPROFILE%\.laravel\bin` on Windows), and puts that directory first on your `PATH`. Open a new terminal afterward so the `PATH` change takes effect. To update the CLI manually at any time, run the installer again.

### Using the CLI alongside Laravel Herd

[Laravel Herd](https://herd.laravel.com) also ships a `laravel` command, and so does the older Composer-installed Laravel installer. Because this installer puts `~/.laravel/bin` first on your `PATH`, running `laravel` uses this CLI by default.

To confirm that your shell finds the right binary, check its version in a new terminal:

```shell
laravel --version
```

The output should start with `Laravel CLI`. If you install Herd after the CLI, Herd's directory may appear ahead of `~/.laravel/bin` on your `PATH`. You can check the order of every `laravel` binary on your `PATH` by running `which -a laravel` on macOS and Linux, or `Get-Command laravel -All` in PowerShell on Windows.

If Herd's `laravel` appears first, move the line the installer added to your shell profile, such as `~/.zshrc`, below Herd's lines. On Windows, move `%USERPROFILE%\.laravel\bin` above Herd's directory in your user `Path` environment variable. Then open a new terminal. Herd's `php`, `composer`, and `herd` commands continue to work without any changes.

## Creating an application

When you are ready to start a new project, run `laravel new` followed by the directory name you want to create:

```shell
laravel new example-app
```

The CLI asks whether you want to create a PHP, Rust, or Go application, and selects PHP by default. If you want to skip that prompt, such as in a script, you may pass `--php`, `--rust`, or `--go`:

```shell
laravel new example-app --php
laravel new example-app --rust
laravel new example-app --go
```

Once the installation finishes, the CLI prints the commands to start your local development environment along with a link to the documentation for the language you chose:

- [Laravel for PHP documentation](https://laravel.com/php/docs)
- [Laravel for Rust documentation](https://laravel.com/rust/docs)
- [Laravel for Go documentation](https://laravel.com/go/docs)

### PHP applications

Creating a PHP application requires PHP with its standard extensions, Composer, and Node.js (unless you pass `--no-node`).

When you choose PHP, the CLI asks the classic Laravel installer's questions about starter kits, your frontend stack (Blade, React, Svelte, Vue, or Livewire), authentication (Laravel's built-in authentication or WorkOS), and teams support. You may also pass options directly to skip the prompts, such as `--react`, `--livewire`, `--database`, `--phpunit`, `--workos`, `--teams`, or `--no-boost`. Passing any PHP-only option selects PHP automatically without asking which language you want. Run `laravel new --help` to see every available option.

### Rust and Go applications

Creating a Rust or Go application requires Node.js, along with [Rust](https://rustup.rs) for Laravel for Rust or [Go](https://go.dev/dl) for Laravel for Go.

If Rust or Go isn't installed, the CLI offers to install it for you. Rust is installed with [rustup](https://rustup.rs), and Go's latest stable release is installed in `~/.laravel/go`, checked against the checksum go.dev publishes. Both add themselves to your shell's `PATH`, and `laravel` finds them right away, so the next steps work in the same terminal. Rust also needs a C compiler: Xcode's command line tools on macOS (`xcode-select --install`), your distribution's `build-essential` or `gcc` on Linux, or the Visual Studio C++ build tools on Windows. Without a terminal, such as in agent mode, a missing toolchain fails with a message saying where to get it.

For either language, the CLI downloads the latest stable release of the starter application from GitHub, creates `.env` with a new application key, installs npm dependencies, and compiles the application. A new Go application also gets the newest release of the framework that's compatible with the starter's, such as `v0.1.3` for a starter that requires `v0.1.0`, so it includes framework fixes released after the starter.

### Coding agents and automatic updates

Both agent mode and update notices work across PHP, Rust, and Go.

When a coding agent runs `laravel new`, the CLI detects the agent's environment, skips all interactive prompts, writes installation progress to a log file, and prints a single line of JSON reporting whether the installation succeeded and where the application was created. If the installation fails, that JSON includes the error message, the log file path, and the tail of the log. Because agent mode asks no questions, pass `--php`, `--rust`, or `--go` alongside the application name.

When you run `laravel new`, the CLI checks once a day whether a newer release is available on GitHub. If one exists, the CLI prints a notice and, in an interactive terminal, offers to update itself before creating your application.

## Running application commands

After creating an application, you can run its console commands through `laravel` from the application's root directory or any directory inside it:

```shell
laravel route:list
laravel route:list --json
laravel help route:list
laravel list
```

The CLI locates the nearest PHP, Rust, or Go Laravel application and runs the command there:

- In a PHP application, `laravel <command>` runs `php artisan <command>`.
- In a Rust or Go application, the CLI builds the application quietly before running the command. Compiler output appears only when the build fails, and a spinner appears only when the build takes longer than a second.

Commands preserve their standard input, standard output, and exit status.

### Starting the development server

To start your application's local development processes, run `laravel dev` from inside the application:

```shell
cd example-app
laravel dev
```

In a PHP application, `laravel dev` runs `composer run dev`. In a Rust or Go application, it runs `npm run dev`.

Because the CLI reserves `new` and `dev`, along with `--help` and `--version`, prefix an application command with `--` if it shares one of those names:

```shell
laravel -- dev
laravel -- --help
```

## Development and releases

If you are contributing to the CLI itself, run the test suite and Clippy before pushing changes:

```shell
cargo test
cargo clippy --all-targets -- -D warnings
```

Releases are built with [dist](https://opensource.axo.dev/cargo-dist/). To publish a new release, bump `version` in `Cargo.toml`, run `cargo build` to update `Cargo.lock`, commit both files, push `main`, and push a matching version tag such as `v0.3.0`. Pushing the tag triggers `.github/workflows/release.yml`, which builds binaries for macOS, Linux, and Windows and publishes them with checksums and the shell and PowerShell installers to a GitHub release in the public [laravel/cli-releases](https://github.com/laravel/cli-releases) repository. The workflow needs a `GH_RELEASES_TOKEN` secret that can create releases there. You may run `dist plan` to preview a release locally.

To learn more about the repository layout, module responsibilities, and test setup, read [AGENTS.md](AGENTS.md).

## Extensions

Extensions are Laravel-supported tools that run as `laravel <name>`. Install one with `laravel extension install <name>`, and see each extension and its version with `laravel extension list`. `laravel extension upgrade` updates installed extensions, and `laravel extension remove <name>` removes one.

### Sail

Sail runs your application and its services, such as PostgreSQL and Redis, in Docker. It works for PHP, Rust, and Go applications, and your machine needs only Docker: not PHP, Composer, Rust, or Go, and not the laravel/sail Composer package.

```shell
laravel extension install sail
laravel sail install --with=pgsql,redis
laravel dev
```

`laravel sail install` writes `compose.yaml` and points `.env` at the services. After that, `laravel dev` starts the containers, and every other `laravel` command, such as `laravel migrate`, runs in the application's container. `laravel sail` also manages the containers, such as `laravel sail down` and `laravel sail shell`; run `laravel sail help` for the full list.
