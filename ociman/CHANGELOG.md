# Changelog

## Unreleased

### Breaking Changes

- `Container::commit()` now returns the committed image's ID as
  `Result<image::Id, container::CommitError>` instead of
  `Result<(), CommandError>`. Output from `podman commit` / `docker commit`
  that is not an image ID is reported as `CommitError::Output`.
- `BuildDefinition::build()` now returns `Result<Reference, image::BuildError>`
  instead of `Reference`.
- `BuildDefinition::build_if_absent()` now returns
  `Result<Reference, image::BuildIfAbsentError>` instead of
  `Result<Reference, ImagePresentError>`.
- Upgrade to `cmd-proc` 0.7.0: `to_cmd_proc_command()` returns the new
  `cmd_proc::Command` with per-stream targets, where `.run()` replaces
  `.status()` and the capture builders. See the `cmd-proc` changelog.
- `ExecCommand::status()` renamed to `ExecCommand::run()`, matching
  `cmd_proc::Command::run()`.
- `from_static_or_panic` on `ContainerName`, `label::Key`, `label::Value` and
  `reference::PathComponent` is no longer public: outside a `const` it panicked
  at runtime on an invalid value. Use `consteval::literal!(Type, "text")`
  instead: it validates the text at compile time wherever it is used, so an
  invalid literal fails the build. Runtime strings keep going through
  `str::parse`.

### Changed

- Raised minimum supported Rust version to 1.100.

### Fixed

- `Container::commit()` no longer writes the new image ID to the calling
  process's stdout.
- `BuildDefinition::build()` and `build_if_absent()` no longer write to the
  calling process's stdout. Build output, including the output of `RUN`
  steps, goes to stderr and stays visible.
- `BuildDefinition::build()` and `build_if_absent()` no longer panic when the
  build fails. The error is returned instead.

## 0.9.0

### Breaking Changes

- `PullError::{NotFound,Other,Command}` and `PushError::{Failed,Command}` now
  carry the image reference as `Box<image::Reference>` rather than inline.
  Code that pattern-matches these variants needs to dereference the binding;
  code that constructs them needs `Box::new`. `Display` output is unchanged.
  A `Reference` is 152 bytes, which made every `Result` returning one of these
  errors — and every error aggregating them — exceed the size at which the
  value is worth moving around by value.

### Changed

- Raised minimum supported Rust version to 1.99.
- Dropped the `dirs` dependency. The home directory behind the default
  configuration path now comes from `std::env::home_dir()`, which resolves it
  identically.

## 0.8.0

### Breaking Changes

- `Backend::pull_image()` and `Backend::push_image()` now return
  `Result<(), PullError>` / `Result<(), PushError>` instead of `()`. They
  previously unwrapped internally and aborted the process on any registry or
  subprocess failure; callers must now handle or propagate the error.
- `Backend::pull_image_if_absent()` now returns `Result<(), PullError>`
  instead of `Result<(), ImagePresentError>`. `PullError` wraps the presence
  probe's failure as `PullError::ImagePresent`, so `?`-propagating callers
  with a `From<ImagePresentError>` bound need updating.

### Added

- `PullError` and `PushError`, distinguishing a registry-level failure
  (`NotFound` / `Other` / `Failed`) from an IO-layer one (`Command`, e.g. the
  docker/podman binary missing or an unreachable daemon socket).
- `testing::POSTGRES_IMAGE`, `testing::RUBY_IMAGE`, `testing::NODE_IMAGE` and
  `testing::REGISTRY_IMAGE` image references, plus `testing::test_images()`,
  the shared source of truth for the pre-pull performed before a test run.
  Consumers with crate-specific images append their own.
- `Definition::security_option()` / `Definition::security_options()` builders,
  emitting the runtime `--security-opt` flag(s) (e.g. `seccomp=unconfined`)
  before the image, identical on Docker and Podman. Repeatable; adds the
  `SecurityOption` newtype. Needed to relax the default seccomp profile for
  workloads that use otherwise-blocked syscalls (e.g. `move_pages`).

## 0.7.0

### Breaking Changes

- `ExecCommand::build(self)` renamed to
  `ExecCommand::to_cmd_proc_command(&self)` and now borrows the builder
  instead of consuming it, mirroring how a `Definition` lowers into a
  `cmd_proc::Command`. Update call sites to the new name; the builder may now
  be reused after lowering.
- `ExecCommand::workdir` now takes `impl Into<Workdir>` instead of
  `impl Into<std::path::PathBuf>`, matching `Definition::workdir`. The
  in-container working directory is therefore UTF-8; pass a `&str` / `String`.

### Added

- `Definition::to_cmd_proc_command(&self)` lowers a run definition into a
  runnable `cmd_proc::Command` without executing it, so callers compose the
  stdio disposition themselves (`.status()`, `.stdout_capture().bytes()`, …).
  Symmetric with `ExecCommand::to_cmd_proc_command`.
- `Definition::tty()` and `Definition::interactive()` builders, emitting the
  runtime `--tty` / `--interactive` flags (matching the `ExecCommand`
  equivalents) so a foreground `docker run` / `podman run` can attach a PTY
  and forward host stdin.

### Changed

- Raised minimum supported Rust version to 1.95.

## 0.6.0

### Breaking Changes

- `Container::stop()` now returns `Result<(), cmd_proc::CommandError>`
  instead of panicking on subprocess failure. Callers must handle or
  propagate the error.
- `Container::remove()` now returns `Result<(), cmd_proc::CommandError>`
  instead of panicking on subprocess failure.
- `Definition::with_container()` now returns `Result<R,
  cmd_proc::CommandError>` (propagating the post-action stop failure)
  instead of panicking. The closure's value is wrapped in `Ok(...)` on
  success.
- `Definition::environment_variable` and `Definition::environment_variables` now
  take `impl Into<cmd_proc::EnvVariableValue>` instead of `&str` / `impl
  Into<String>`. Same for `ExecCommand::environment_variable[s]`. Callers
  passing `&'static str` literals continue to work via the `From<&'static str>`
  impl on `EnvVariableValue` (panicking on invalid); runtime strings need
  explicit fallible conversion via `parse()` or `TryFrom<String>`.
- `EnvironmentVariables` now stores `BTreeMap<EnvVariableName, EnvVariableValue>`
  instead of `BTreeMap<EnvVariableName<'static>, String>`. The `<'static>`
  parameter was dropped at the `cmd_proc` level.
- `ExecCommand` now reuses `EnvironmentVariables` internally instead of holding
  its own `Vec<(K, V)>`, so env vars dedupe on key (later insert wins) for
  consistency with `Definition`.

### Added

- `Container::remove_force()` — `docker container rm --force` /
  `podman container rm --force`. SIGKILL + remove in one call; fallible.
  Mirrors the existing `Backend::remove_image_force` pattern.
- `PullPolicy` enum (`Always`, `Missing`, `Never`) and
  `Definition::pull_policy(...)` builder, mapping 1:1 to `docker run --pull=...`
  / `podman run --pull=...`. Omitting the call preserves the runtime default
  (`missing`).
- `serde::Serialize` derive on `backend::Selection` (it already derived
  `Deserialize`); enables config round-tripping through serde.
- `serde::Serialize + Deserialize` derives on `Backend`; enables
  serializing an already-resolved backend over the wire (used by
  `mreaper`).
- `serde::Deserialize` impl for `reference::Name` via `#[serde(try_from =
  "String")]` and a `TryFrom<String>` that delegates to `FromStr`. Lets
  downstream crates use `Name` directly in serde-derived config types without
  a custom deserialize helper.
- `ExecCommand::tty()` builder method emitting just the runtime `--tty`
  flag — split out from the previous combined `interactive()`. Pair with
  `interactive()` for an interactive shell-style session.
- `ExecCommand::user(uid, gid)` builder method emitting the runtime
  `--user UID:GID` flag, where `uid` is `rustix::process::Uid` and `gid`
  is `rustix::process::Gid`. Changes the exec'd process's identity
  inside the container only — the container's main process keeps its
  own user. Typed parameters via the new `rustix` direct dep avoid raw
  `u32` on the API surface.
- `ExecCommand::workdir(path)` builder method emitting the runtime
  `--workdir <path>` flag. Path is resolved against the container's
  filesystem. Useful when the container was launched with a bind mount
  mirroring a host path and the exec'd command should start in the
  mirrored directory.
- `Backend` variants now carry `rootless: bool` alongside `version`. The
  rootless state is probed once during backend resolution and held on
  the resolved `Backend` for its lifetime, matching how `version` is
  treated. `Backend::is_rootless(&self) -> bool` is a sync getter
  (`const fn`, no probe, no error). Probe details: podman parses
  `podman info --format '{{.Host.Security.Rootless}}'` (literal
  `true` / `false`); docker scans `docker info --format '{{range
  .SecurityOptions}}{{println .}}{{end}}'` for a `rootless` entry.
- `RootlessProbeError` enum (`Command`, `Subprocess`, `Utf8`,
  `UnexpectedOutput`) covering the rootless probe failure modes,
  surfaced from `resolve` via `resolve::Error::RootlessProbeFailed`.
  Subprocess stderr is decoded strictly (no `from_utf8_lossy`); invalid
  UTF-8 surfaces as `Utf8` rather than being silently sanitized.

### Breaking Changes

- `Backend::Docker` and `Backend::Podman` variants gained a `rootless:
  bool` field. Constructors that match on these variants must update
  their patterns (or use `..` to ignore). Backend autodetection via
  `resolve::auto()` / `resolve::docker()` / `resolve::podman()`
  populates the field by probing the runtime; manual constructors
  (tests, etc.) must supply it explicitly.

### Breaking Changes

- `ExecCommand::interactive()` no longer implies `--tty`. It now maps 1:1
  to the runtime `--interactive` flag (keep stdin open, no PTY). Callers
  that wanted both flags must chain `.tty().interactive()`. The split
  enables binary stdin/stdout pipe-through (e.g. `pg_dump`, `pg_restore`)
  without TTY line-buffering / CRLF translation corrupting the stream.

## 0.5.0

### Breaking Changes

- `Container::inspect()` now returns `Result<serde_json::Value, InspectError>`
  instead of panicking on command or JSON parse failures.
- `Container::inspect_format()` now returns `Result<String, InspectError>`
  instead of panicking on command or UTF-8 decode failures.
- `Container::read_host_tcp_port()` now returns `Result<u16,
  ReadHostTcpPortError>` with typed `NotPublished { container_port }` and
  `InvalidHostPort { value, source }` variants. Previously it returned
  `Option<u16>`, collapsing real inspect failures into the same `None` as a
  legitimately unpublished port.
- `Backend::is_image_present()` now returns `Result<bool, ImagePresentError>`
  and uses each runtime's documented existence probe instead of
  re-purposing `inspect`. Previously any subprocess failure was silently
  collapsed to `false`, making real failures (binary missing, daemon down,
  storage error) indistinguishable from a legitimately absent image.
  - Docker: probes via `docker image ls --filter reference=<ref> --quiet` —
    non-empty stdout = present, empty stdout = absent, non-zero exit = real
    failure.
  - Podman: probes via `podman image exists -- <ref>` — exit 0 = present,
    exit 1 = absent, exit 125 = storage error (mapped to
    `ImagePresentError::Subprocess`).
- `Backend::pull_image_if_absent()` now returns `Result<(),
  ImagePresentError>` so the existence probe's failure modes propagate
  rather than silently re-pulling.
- `BuildDefinition::build_if_absent()` now returns `Result<Reference,
  ImagePresentError>` for the same reason.

### Added

- `InspectError` enum covering the failure modes of the `inspect` code path:
  - `NotFound` — `Container::inspect()` re-probes via
    `Backend::is_container_present` after a non-zero inspect exit; when the
    probe confirms absence the inspect-side error is remapped to this clean
    variant rather than the generic `Subprocess`.
  - `Io(std::io::Error)` — subprocess could not be started.
  - `Subprocess { exit_status, stderr }` — subprocess exited non-zero AND
    the disambiguating presence probe confirmed the target is present, so
    this is a real failure rather than absence. Captured stderr is
    preserved for diagnostics. The `inspect` and `inspect_format` paths
    capture both stdout and stderr so operators see the runtime's actual
    error message instead of a bare exit status.
  - `ContainerPresent(ContainerPresentError)` — subprocess exited non-zero
    AND the disambiguating `is_container_present` probe itself failed; we
    cannot tell whether the target is absent.
  - `Parse(serde_json::Error)`, `Utf8(std::str::Utf8Error)` — output was not
    valid JSON / UTF-8.
- `ImagePresentError` enum carrying typed `Command`, `Subprocess { exit_status,
  stderr }`, and `Utf8` variants for `Backend::is_image_present()` and its
  callers.
- `Backend::is_container_present(&ContainerId) -> Result<bool,
  ContainerPresentError>`, mirroring the image probe with the documented
  signals: Docker `docker ps --all --quiet --filter id=<id>`, Podman
  `podman container exists -- <id>` (exit 0/1/125).
- `ContainerPresentError` enum (`Command`, `Subprocess { exit_status, stderr
  }`, `Utf8`) for `Backend::is_container_present()`.
- `Container::id() -> &ContainerId` accessor so callers can pass the runtime
  ID into `Backend::is_container_present()` and other ID-aware APIs.
- `ReadHostTcpPortError` enum for `Container::read_host_tcp_port()`.
- `label::ReadLabels::new()` is now `pub` (was `pub(crate)`) so callers in
  other crates can construct empty label sets — useful for tests and for
  building scope-tagged values without going through `decode_labels`. The
  derived `Default` impl is replaced with a manual one independent of
  `S: Default`, since the scope marker types (`label::scope::Container`,
  `label::scope::Image`) deliberately do not implement `Default`.

## 0.4.0

### Breaking Changes

- Update to `cmd-proc` 0.5.0. `cmd_proc::CommandError` is re-exposed through
  `Backend::Error::CommandFailed` and through `Command::run()` / `Command::status()`
  return types, so the struct-to-enum shape change in `cmd-proc` 0.5.0 is a
  breaking change for ociman consumers as well.

### Added

- Configuration file support (`~/.config/ociman.toml`) to set preferred backend
  via `default_backend = "docker"` or `default_backend = "podman"`

### Changed

- Default auto-detection order changed from Podman-first to Docker-first

## 0.3.1

### Added

- `Backend::bridge_subnets()` method to inspect the default bridge network subnets
- `Domain::is_registry()` method following distribution/reference convention
- Improved `Name` parsing: single-component segments before `/` are now treated as path
  components (not domains) unless they contain dots, ports, or are `localhost`

### Changed

- Update to `cmd-proc` 0.4.0

### Fixed

- Resolve flaky Docker image build tests with unique isolation layers
- Fix stale doctest for async `resolve` example

## 0.3.0

### Breaking Changes

- Switch to async `cmd-proc` 0.3.0: all container execution methods are now `async fn`
- `Definition::run_detached()` is now `async fn`
- `Definition::with_container()` now takes `AsyncFnMut` and is `async fn`
- `Container::stop()`, `Container::remove()`, `Container::commit()` are now `async fn`
- `Container::exec()` returns builder whose terminal methods are now async
- `Container::read_host_tcp_port()` is now `async fn`
- All `Backend` methods are now `async fn`
- Image building and pulling methods are now `async fn`

## 0.2.0

### Removed

- Remove unsound `Drop` implementation for `Container`. The Drop impl performed
  blocking I/O (shelling out to `docker`/`podman`) and called `unwrap()`, which
  aborts the process when panicking during unwind. Container cleanup is now the
  caller's responsibility via explicit `stop()`/`remove()` calls or the `--rm` flag.
- Remove `stop_on_drop()` and `remove_on_drop()` builder methods from `Definition`
- Remove `stopped` and `removed` fields from `Container`

### Changed

- `Definition::with_container` now stops the container explicitly after the closure
  instead of relying on Drop

## 0.1.0

### Changed

- Migrate to `cmd-proc` for command execution with consistent stream handling
- Change to consistent formatting of the stability warning

### Fixed

- Fix environment variable handling to enforce validation via `cmd-proc`

## 0.0.1

Initial release.

### Added

- Unified API for OCI container runtimes (Docker, Podman)
- Backend autodetection with `Backend::autodetect()`
- Container lifecycle management (run, stop, remove, commit)
- Container exec with composable builder API
- Image building from Dockerfile, directory, or instructions
- Image tagging and pulling
- Content-addressed image builds with hash-based tags
- Port publishing configuration
- Environment variables and mounts
- Explicit container stop and remove methods
- OCI reference parsing (domain, path, tag, digest)
- Container hostname resolution for inter-container networking
- Platform support detection (amd64, arm64)

### Backend Support

- Docker (with version detection for API differences)
- Podman (rootless supported)
