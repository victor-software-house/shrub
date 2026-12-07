# shrub development guide

shrub is a Bash-compatible shell in Rust, built as crates that other programs embed.
It is a hard fork of brush; the README holds the attribution.

## Architecture

[docs/explanation/architecture.md](docs/explanation/architecture.md) defines the crates, how they depend on each other, and which crate owns which code.
Read it before adding a crate, moving code between crates, or changing the shape of a public API, and keep it current.

```text
shrub-shell → shrub-interactive → shrub-core → shrub-parser
            ↘ shrub-builtins ↗      ↘ shrub-process
```

- `shrub-core/src/shell.rs` holds the `Shell` struct; shells are created with `Shell::builder()`.
- `shrub-core/src/lib.rs` holds the public exports.
- `shrub/src/main.rs` is the only binary; it calls the CLI entry point, `shrub_shell::entry::run`.
- Platform-specific code in `shrub-core` lives under its `sys` module; `lint:patterns` flags target cfgs elsewhere via `.ast-grep/rules/platform-cfg-outside-sys.yml`, and a deliberate exception carries `// ast-grep-ignore: platform-cfg-outside-sys`.

## Tasks

mise pins every tool, and the tasks are the only supported commands.

| Task | What it runs |
|:--|:--|
| `mise run verify` | Every offline check locally (`verify:static`, `verify:lint`, `verify:test`, `verify:doc`, `verify:features`, `check:versions`) |
| `mise run format` | rustfmt check on the pinned nightly |
| `mise run test` | Unit, integration and compatibility tests with the default features |
| `mise run check:repo` | TOML lint and format, Markdown, spelling, workflow lint, mise layout, and `check:workflows` |
| `mise run lint:patterns` | Rust ast-grep practice rules and the `shrub-core` sys-boundary rule |

The shared tasks live in `.config/mise/conf.d/` and `.config/mise/scripts/`; `mise-tasks/verify.toml` defines the CI shards (`verify:static`, `verify:lint`, `verify:test`, `verify:doc`, `verify:features`), `mise-tasks/check.toml` adds `check:workflows` (zizmor) to `check:repo`, and `mise-tasks/check/features.sh` defines `check:features`.
`ci.yml` and `template.yml` call the actions repository's shared workflows, reported as `verify / Verify` and `template / Template`; the drift check fails only a pull request that changes `.copier-answers.yml` without reaching the newest tag, and the daily run keeps a "Template update available" issue open while a newer tag would change a file.
Verify's 30-minute limit comes from the `verify_timeout` answer, because a cold build takes 15 to 21 minutes.
`test` and `verify:test` extend `rust:nextest` with `shrub`'s default features and listing/read-window builtins, because `experimental` bundles uutils coreutils and `shrub-parser`'s stub `winnow-parser` feature fails by design.
CI runs `verify:static` in `Static checks` and fans out `Lint`, `Tests 1/2`, `Tests 2/2`, `Docs`, and `Features` in parallel on x86_64 Linux, while `.github/workflows/test.yml` runs `test` on macOS and arm64 Linux.
lefthook runs `format` before a commit, and lints the pushed commits and scans for credentials before a push; the pull request's CI runs the full gate.
`cargo xtask` stays for the test runner and generated docs; see [docs/how-to/run-tests.md](docs/how-to/run-tests.md).

## Tests

- Unit tests live in `src/` under `#[cfg(test)]`; integration tests in `tests/`.
- Compatibility cases are YAML files under `shrub/tests/fixtures/cases/`, run against Bash.
  A compatibility fix adds a case there.
- Examples in `examples/` must run with `cargo run --package <crate> --example <name>`.
- `schemas/config.schema.json` is generated from `shrub-shell`'s `Config`; a unit test under the `schema` feature fails when it is stale, and `cargo xtask gen schema config --out schemas/config.schema.json` regenerates it.

## Public API

Every crate is published, so everything a crate exports is public API.
A breaking change is allowed but called out in its changeset.
A new field on a public struct is fine when the struct implements `Default` with a sensible value.
When `shrub-core`'s API changes, check the construction sites in `shrub-shell` and `shrub-interactive`.

Exported items carry rustdoc; internal docs are best effort.

## Code conventions

- Errors use `thiserror`; `anyhow` only in tests.
- Debug logging uses `tracing` with the targets in each crate's `trace_categories.rs`, for example `tracing::debug!(target: trace_categories::JOBS, "...")`.
- Avoid clones unless async ownership needs a separate copy.
- Unsafe code is written only where safe code cannot do the job, and justified as the [Google Rust style guide](https://google.github.io/styleguide/rustguide.html) asks:
  1. A module with unsafe code opens with a "Why this module is unsafe" section: why safe code cannot do it, naming the safe APIs checked; whether speed is the reason, with the benchmark if so; and which operations are unsafe.
  2. Each `unsafe` block holds one operation, under a `// SAFETY:` comment that names each precondition of the callee's contract and the fact in this code that meets it.
  3. Each `unsafe fn` and `unsafe trait`, private ones included, has a `# Safety` section listing what the caller must ensure.
  4. Code that runs in a child between the fork and `exec`, such as a `pre_exec` closure, names each call it makes and whether POSIX lists it as async-signal-safe, and allocates nothing, error paths included: its errors come from an errno, never `io::Error::new` or `io::Error::other`.

## Releases

A change to a published crate adds a `.changeset/<slug>.md` fragment naming `shrub`; [docs/how-to/release.md](docs/how-to/release.md) describes the verctl flow. Only the operator merges the Version PR.
Commits follow Conventional Commits, checked by `committed`.
