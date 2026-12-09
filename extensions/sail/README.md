# Sail for the Laravel CLI

Sail runs a Laravel application for PHP, Rust, or Go and its services in Docker. The host needs only Docker with Compose. The CLI installs this directory with `laravel extension install sail` and runs `laravel-sail` as `laravel sail`.

| Path | What it holds |
| --- | --- |
| `laravel-sail` | The program: `install`, `dev`, `cli`, `shell`, and Docker Compose for anything else |
| `runtimes/` | One image per language, and the scripts every image shares |
| `stubs/` | The application's service per language, and laravel/sail's services |
| `database/` | laravel/sail's scripts that create each database's `testing` database |

`laravel sail install` writes `compose.yaml` from the stubs. Its paths start with `${LARAVEL_SAIL_HOME}`, which `laravel-sail` sets to this directory, so the application doesn't depend on the laravel/sail Composer package. Each image installs the Laravel CLI, and its command runs `laravel dev` after installing missing Composer and npm dependencies. Application commands run as `laravel <command>` in the container, where `LARAVEL_SAIL=1` keeps the CLI from sending them back to Sail.

To try a change without a release, put this directory first on `PATH`; the CLI finds `laravel-sail` there:

```shell
PATH="$PWD/extensions/sail:$PATH" laravel sail install
```
