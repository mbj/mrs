# Changelog

## Unreleased

### Added

- Ruby's `Server#schema_dump` dumps the running server with its container's
  `pg_dump`. It returns SQL and accepts additional `pg_dump` arguments.
- The integration server accepts newline-delimited `schema-dump` requests on
  its control pipe and returns schema or error responses on its result pipe.

### Breaking Changes

- `Definition::run_integration_server` now returns
  `definition::IntegrationServerError` instead of `container::Error`.
- `container::Error` has a new variant `ContainerScriptBuildDir`.
- `container::Error` has a new variant `CleanupError`, returned when removing a
  container after a failure fails too. It carries the original error as
  `cause`.
- `container::Error` has a new variant `SchemaDumpNotUtf8`.
- `container::Error` has new variants `ConnectOptions` and `AvailabilityProbe`.
- `container::Error::Commit` now carries `ociman::container::CommitError` as
  its source instead of `cmd_proc::CommandError`.
- `container::Error` has new variants `ContainerScriptBuild` and
  `ContainerScriptBuildDirCleanup`. The latter is returned when removing the
  build directory fails after a failed build, and carries the build error as
  `cause`.
- `from_static_or_panic` on `InstanceName`, `seed::SeedName` and
  `session::Name` is no longer public: outside a `const` it panicked at runtime
  on an invalid value. Use `consteval::literal!(Type, "text")` instead: it
  validates the text at compile time wherever it is used, so an invalid literal
  fails the build. Runtime strings keep going through `str::parse`. Session
  names keep `session_name!`.

### Changed

- Raised minimum supported Rust version to 1.100.
- `session_name!` always evaluates at compile time, so an invalid session name
  fails the build wherever the macro is used, not only in a `const`.

### Fixed

- Container-script seeds no longer write image build output to stdout, so
  commands like `run-env` keep a clean stdout. The output goes to stderr.
- A failed container-script image build is reported as an error instead of
  panicking.
- Command and script seeds no longer write to stdout, so commands like
  `run-env` keep a clean stdout. Their output goes to stderr.
- `integration-server` no longer leaves its container running when the parent
  process exits before the server reports its connection details. It now stops
  the container and exits with an error.
- Container-script seeds now report failures to create, write or remove their
  temporary build directory as an error instead of panicking.
- A seed that fails while its cache image is being built, such as a CSV file
  whose header does not match the table, no longer leaves the caching container
  behind. The container is removed before the error is returned.
- `psql`, `pgbench` and `shell` no longer panic and leave their container
  running when the tool exits with a non-zero status. The error is reported and
  the container is stopped.
- `schema-dump` no longer panics when `pg_dump` fails or prints output that is
  not valid UTF-8. The error is reported and the container is stopped.
- Waiting for PostgreSQL to become available no longer panics when the
  connection options are invalid or the availability probe fails. The error is
  reported instead.
- Building a cache image no longer prints the committed image ID to stdout, so
  it no longer appears in the output of commands such as `run-env -- psql`.

## 0.7.0

### Breaking Changes

- `container::Error::{InspectImage,Commit}` and `LoadError::InspectCacheImage`
  now carry the image reference as `Box<ociman::Reference>` rather than inline.
  Code that pattern-matches these variants needs to dereference the binding.
  `Display` output is unchanged.
- `wait_available_timeout` now accepts exactly what PostgreSQL accepts for a
  millisecond timeout parameter such as `statement_timeout`, with the same
  meaning: a number, optionally followed by one of the units `us`, `ms`, `s`,
  `min`, `h` or `d`, such as `30s`, `500ms` or `2min`. A number without unit is
  milliseconds. The value is rounded half to even to whole milliseconds, `0`
  disables the timeout, and the maximum is `2147483647ms` (about 24.8 days).
  Spellings PostgreSQL rejects now fail to load, including `1m` (write
  `1min`), compound values such as `1m30s`, ISO 8601 durations such as
  `PT30S`, and units such as `w` or `sec`.
- The `wait_available_timeout` fields of `Definition` and `config::Instance`,
  and the timeout parameters of `Container::wait_available` and
  `Container::set_superuser_password`, are now `definition::Timeout`, whose
  `Disabled` variant waits without limit. The `Definition::wait_available_timeout`
  builder accepts `impl Into<definition::Timeout>`, so existing calls passing a
  `std::time::Duration` compile unchanged.
- `certificate::Bundle::generate` now returns `certificate::GenerateError`
  instead of `rcgen::Error`.
- Track `pg-client` 0.7.0: the `pg_client::Config` values returned by
  `Container::client_config` and `Container::cross_container_client_config`
  use its `config::Endpoint::SocketPath { path, port }` shape, and connection
  URLs are produced by `Config::to_libpq_url()`, following libpq's connection
  URI syntax.

### Added

- Top-level `parameters` config table and repeatable `--parameter NAME=VALUE`
  CLI flag, extending the existing central-declaration mechanism (`image`,
  `cache_registry`, `ssl_config`, `wait_available_timeout`) to PostgreSQL
  server parameters. Previously parameters were per-instance only, so a
  setting shared by every instance had to be repeated in each
  `[instances.<name>.parameters]` table.

  Unlike the scalar fields, which resolve by taking the highest-precedence
  layer whole, parameter tables merge per key: a centrally declared parameter
  still applies to an instance that declares different ones, and an instance
  declaring the same name overrides it for itself. Precedence, highest first:
  `--parameter`, instance table, top-level table.

  Parameters feed the seed cache key, so a top-level parameter invalidates the
  cached images of every instance.
- `time_unit::Value`, parsing PostgreSQL's time-unit parameter syntax as
  PostgreSQL does, and `definition::Timeout`, giving such a value the meaning
  of a PostgreSQL millisecond timeout parameter.

### Changed

- Raised minimum supported Rust version to 1.99.
- Dropped the `dirs` dependency. The cache lock directory is now resolved from
  `$XDG_RUNTIME_DIR`, `$XDG_STATE_HOME` and `$XDG_CACHE_HOME` directly, in that
  order of preference, falling back to `$HOME/.local/state` and `$HOME/.cache`
  where the specification defines a default. The precedence and the Linux paths
  are unchanged. On macOS the lock directory moves out of
  `~/Library/Caches/pg-ephemeral/locks` to `~/.local/state/pg-ephemeral/locks`,
  because the XDG layout now applies on every platform. Locks are host-local
  coordination state only, so a lock left behind in the old location is never
  consulted again and nothing needs migrating.
- Dropped the `x509-parser` dependency. `certificate::Bundle::build` now
  verifies the bundle with `rustls-webpki`, already in the dependency tree via
  `rustls`, and reads the remaining certificate fields with `yasna`. This
  removes the `asn1-rs`, `der-parser`, `oid-registry` and nom 7 parser stack
  from the build. All previous checks are kept, and two are added: the server
  certificate must be valid at the current time, and its extended key usage,
  when present, must permit server authentication.
- Dropped the `rcgen` dependency. The generated SSL certificates are now
  built with `yasna` and signed with `aws-lc-rs`, already in the dependency
  tree via `rustls`, which also removes `pem` from the build. Certificates
  still use P-256 ECDSA keys, but now never expire: `notAfter` is RFC 5280's
  `99991231235959Z` instead of 4096-01-01.

## 0.6.1

### Added

- Explicit OCI image references in the `image` config field and `--image` CLI
  flag, e.g. `ghcr.io/myorg/postgres:18.3-custom` or `myorg/postgres:18`.
  Previously only the official postgres image naming (`17.1`, `18rc1-alpine`,
  …) parsed, so custom-registry images were rejected with a trailing-input
  error despite `Image::Explicit` existing. Any reference containing a path
  separator is parsed as a full OCI reference; references without one keep the
  official naming, so `18.3` still selects the official image rather than a
  bare repository name.

## 0.6.0

### Added

- `session_name!` macro and `session::Name::from_static_or_panic`, for
  constructing a `session::Name` from a string literal in `const` context
  instead of a fallible parse. The macro derives the prefixed OCI container
  name from the literal, so the two cannot drift apart.
- `cache_registry` config field and `--cache-registry` CLI flag. When set,
  all cache image references are prefixed with the given OCI registry name
  (e.g. `ghcr.io/myorg`), so cache images can be pushed and pulled to share
  warm cache state across machines. The cache key hash is unaffected —
  different registries do not fragment the cache.
- `pg-ephemeral cache pull` subcommand. Walks the seed chain from tip
  backwards and pulls the newest stage that exists in the configured
  registry, then stops. Requires `cache_registry` to be set.
- `pg-ephemeral cache push` subcommand. Pushes every locally-cached
  stage to the configured registry. Requires `cache_registry` to be set.
- Concurrent cache builds for the same instance are now deduplicated. While
  a cache layer is missing, `populate_cache` takes a per-instance, per-user
  advisory lock for the whole build, so parallel processes (e.g. test
  runners) booting the same instance no longer each boot a container and
  re-run the seed chain to produce identical images — the first builds while
  the rest wait and then reuse the result. Fully-warm runs skip the lock. A
  single message is logged when waiting on another process.

### Changed

- CLI errors are now printed using their user-facing `Display` form
  (e.g. "Error: cache_registry must be set …") instead of the internal
  `Debug` form (e.g. "CacheSync(RegistryNotSet)").

### Fixed

- Committing a cache image that fails now returns an error instead of
  panicking.

## 0.5.1

### Added

- Set PostgreSQL server parameters per instance via an
  `[instances.<name>.parameters]` table in `database.toml`, passed to the
  server as `-c <name>=<value>` flags at launch (e.g.
  `shared_preload_libraries`, `work_mem`, `log_statement`). Parameters are
  folded into the seed cache key, so changing one re-runs the affected
  seeds. The Rust API exposes the same via the
  `Definition::parameter(name, value)` builder.
- `pg-ephemeral bin -- <tool> [args…]` runs a tool from the instance image
  against the host working directory without booting PostgreSQL: the current
  working directory is bind-mounted into the container at the same path, the
  tool runs as the container entrypoint, and its stdout/stderr stream to the
  terminal. Intended for running the image's version-pinned tooling
  (`pg_dump`, `pg_verifybackup`, `pg_waldump`, …) on host files. Host stdin is
  forwarded and a PTY is attached when run from a terminal. The host `PG*`
  environment is forwarded, so tools reach the same routable database the shell
  is configured for (path-valued vars like `PGSSLROOTCERT` resolve only for
  files inside the bind-mounted working directory). What `bin` does not yet do
  is reach a host-local (`localhost`) database tunnel — a planned follow-up.
  Select the image with `--instance` / `--image`.

### Changed

- Connecting to the ephemeral database no longer reads process environment
  variables; ambient `PG*` variables can no longer interfere with connection
  setup.
- Raised minimum supported Rust version to 1.95.

## 0.5.0

### Added

- Named long-running sessions: `pg-ephemeral session <subcommand>`. A
  session is a detached pg-ephemeral container kept alive between CLI
  invocations, reusable across many attached `psql` / `shell` /
  `run-env` / script invocations without losing state.
  - Lifecycle: `session start --name X [--instance Y]`,
    `session list`, `session stop --name X`. `session start` bind-mounts
    the start-time cwd into the container so attached commands can
    chdir into it (mounts are immutable post-start).
  - Attached forms mirror the top-level surface — bare
    `session psql/shell/run-env/schema-dump/pgbench --name X` run in
    transparent mode (cwd bind-mount, host-UID, in-container unix
    socket); `session host --name X <sub>` and
    `session container --name X <sub>` give the explicit host-TCP and
    container-exec dispatch styles.
  - `session status [--name X]` reports each session's seed-chain
    status against the current config as `sync` or `diverged` (or
    `unknown-instance` when the session's instance label no longer
    resolves). Diverged sessions still work, but reflect the config at
    start time.
- `pg_ephemeral::session` module:
  - `Session::find` / `list` / `stop` / `metadata` /
    `into_ociman_container` for programmatic session management.
  - `SeedStatus` enum (`Sync` / `Diverged`) and pure
    `compute_seed_status(stored_image, stored_seeds, current_image,
    current_seeds)` for diffing a session's stored chain against the
    current instance config without invoking the CLI.
  - `MetadataError` for label-read / decode failures in
    `Session::metadata`.
- `pg_ephemeral::Container::attach_session(session, backend)` —
  reconstruct a `Container` view of a running session by reading the
  host TCP port and decoding superuser credentials + SSL bundle from
  container labels. `AttachSessionError` covers the failure modes.

### Breaking Changes

- Backend selection is now a global property of the config / CLI
  invocation rather than a per-instance field. In practice only one
  container runtime exists per machine, so the per-instance backend
  was carrying configuration weight for no real use case while
  forcing every code path that talked to docker/podman to thread an
  instance through purely to look up its backend.
  - `[instances.<name>] backend = "..."` keys in `database.toml` are
    no longer accepted (rejected by `deny_unknown_fields`); use the
    top-level `backend = "..."` key instead, or pass
    `pg-ephemeral --backend <SELECTION>`.
  - `pg-ephemeral meta info` no longer accepts `--instance`; the
    backend is global, so no instance scoping applies.
  - `config::InstanceDefinition.backend` and `config::Instance.backend`
    fields removed.
  - `Instance::new(backend, image)` → `Instance::new(image)`.
  - `Instance::definition(&self, instance_name)` →
    `Instance::definition(&self, backend: ociman::Backend, instance_name)`
    and is no longer `async` (was previously `async` only to drive the
    per-instance `Selection::resolve()`).
  - `Config::load_toml_file(file, overwrites)` →
    `Config::load_toml_file(file, backend_overwrite, overwrites)` and
    returns `config::Resolved { backend_selection, instances }` instead
    of `InstanceMap`. `Config::instance_map(overwrites)` renamed to
    `Config::resolve(backend_overwrite, overwrites)` with the same
    return-type change.
  - `cli::Error::BackendResolve { instance, source }` flattened to
    `cli::Error::BackendResolve(#[source] ociman::backend::resolve::Error)`
    (no `instance` field — failure is no longer instance-scoped).

## 0.4.0

Record pg-ephemeral metadata as labels on every container and committed cache
image, and expose a typed reader so callers can decode that metadata back from
an image without re-deriving it from a `Definition`.

### Added

- `pg_ephemeral::label` module: pg-ephemeral metadata labels for created
  containers and committed cache images.
  - Three namespaces — `pg-ephemeral.*` (`version`, `instance`, `image`,
    `seeds` as a JSON-encoded `Vec<SeedEntry>`), `pg-ephemeral.superuser.*`
    (`user`, `database`, `password`, optional `application`), and
    `pg-ephemeral.ssl.*` (optional `hostname`, `ca-cert-pem`).
  - `SeedEntry { name: SeedName, config: SeedConfig, hash: Option<SeedHash> }`
    serializable record describing one seed as written to the labels.
  - `read_image(&ociman::label::ImageLabels) -> Result<ImageMetadata,
    ReadImageError>` decodes the labels back into typed
    `ImageMetadata` / `ImageSuperuserMetadata` / `ImageSslMetadata` structs.
    `version` decodes to `semver::Version`, `image` to `ociman::image::Reference`,
    and the pg-client / pg-ephemeral newtypes (`InstanceName`, `User`,
    `Database`, `Password`, `ApplicationName`, `HostName`) round-trip via
    `FromStr`. Image-scope only by design — extending to container-scope reads
    is a future addition.
  - `ApplyError` (oversized value, JSON serialization) and `ReadImageError`
    (missing label, value parse failure, JSON decode failure, inconsistent SSL
    label pair) error enums.
- `Container::labels(&self) -> Result<ociman::label::ContainerLabels,
  ociman::label::ContainerError>` reads the labels currently set on a running
  container.
- `seed::SeedHash`: dedicated newtype wrapping `sha2::digest::Output<Sha256>`
  with `Display`/`FromStr`/`serde` round-tripping through 64-character
  lowercase hex. Replaces previous untyped use of the digest. Plus
  `seed::SeedHashError { InvalidLength, InvalidHex }`.
- `container::Error::{ApplyLabels, DecodeImageLabels}` variants surfacing
  failures from `label::apply` and `label::read_image` respectively.
- `cache status --json` reshaped: top-level now carries a `summary` rollup
  (`total`, `hits`, `misses`, `uncacheable`); per-seed entries carry
  `cache_image` (replacing `reference`) and, for uncacheable seeds, a
  `reason` (`cache_strategy_none` or `chain_broken_by_predecessor`) plus
  `broken_by` naming the chain breaker. The verbose per-seed `metadata`
  block was removed — see `cache inspect` for the full manifest.
- `cache inspect <REFERENCE>` subcommand: prints the full pg-ephemeral
  metadata stored on a cached image as JSON (the manifest previously
  embedded in `cache status --json`).
- `cache credentials [--seed-name <SEED>]` subcommand: prints the
  superuser credentials (and SSL CA cert when configured) baked into a
  cached seed image, without booting a container. Defaults to the last
  declared seed in the chain. Fails with distinct error messages when the
  instance has no seeds, the targeted seed is uncacheable, the targeted
  seed is not yet cached, or the named seed does not exist.
- `container run-env <COMMAND> [ARGS...]` subcommand: container-side
  counterpart to `host run-env`, executes a command inside the container
  with PG\* and DATABASE_URL set. Connects via the in-container unix
  socket (`/var/run/postgresql`); PGPORT is not emitted. Allocates a PTY
  (matches `container psql` / `container shell`), so interactive tools
  work. Use `host run-env` instead when piping binary streams in or out
  (`pg_dump --format=custom > host.dump`) — the PTY would corrupt the
  byte stream.
- `Container::exec_run_env(&self, command: &str, arguments: &[String]) ->
  Result<(), cmd_proc::CommandError>`: library entry point backing the
  CLI subcommand.

### Changed

- `CacheStatus::Hit` now carries `labels: ociman::label::ImageLabels` alongside
  the existing `hash` and `reference`. Labels are captured during the same
  `inspect` round-trip that determines presence, so the metadata read path
  costs no additional backend calls per cache layer.
- `cache status --json` and `with_container` collapsed redundant inspect
  round-trips: cache-presence detection now uses `Backend::image_labels` (one
  `inspect`) instead of the previous `is_image_present` + later
  `image_labels` (two probes per cache layer).

### Breaking Changes

- `cache status --json` field renames: top-level `image` → `base_image`
  (the upstream PostgreSQL image, distinguished from per-seed cache layer
  images); per-seed `reference` → `cache_image`. The vocabulary now
  speaks pg-ephemeral, not raw OCI. Tooling that scraped the old field
  names must update.
- `container::Definition` and `Container::run_container_definition` removed.
  Callers now go through `Definition::with_container` /
  `Definition::populate_cache` / the typed builders.
- `Container::run_definition(&Definition)` is now
  `Container::run_definition(&Definition, &[label::SeedEntry])` and is
  `pub(crate)`. The seed-entry slice is recorded as the `pg-ephemeral.seeds`
  label on the resulting container.
- `Definition::populate_cache` now takes `&LoadedSeeds<'_>` instead of
  `&InstanceName`. Callers should `definition.load_seeds(instance_name).await?`
  first and pass the result through. The `pg-ephemeral cache populate` CLI
  subcommand and `Definition::with_container` were updated accordingly.
- `seed::LoadError::CacheImagePresent { reference, source:
  ociman::backend::ImagePresentError }` replaced by
  `seed::LoadError::InspectCacheImage { reference, source:
  ociman::label::ImageError }` to match the single-inspect refactor.
- `container::Error::ReadHostTcpPort` variant wrapping
  `ociman::ReadHostTcpPortError`.
- `Container::pg_env()` is now fallible: returns `Result<BTreeMap<EnvVariableName,
  EnvVariableValue>, cmd_proc::EnvVariableValueError>`. The map's value type
  changes from `String` to the validated `cmd_proc::EnvVariableValue`. The
  fallibility comes from `pg_client::Config::pg_env()` which now validates
  every env value at construction.
- `Container::exec_psql`, `Container::exec_container_shell`, and
  `Container::exec_schema_dump` are now `Result`-returning to propagate the
  env-value validation failure from `pg_env()`. `exec_schema_dump` returns
  `Result<String, container::Error>`; the others `Result<(), container::Error>`.
- `definition::Definition::schema_dump` is now `Result<String,
  cmd_proc::EnvVariableValueError>`. `Definition::execute_command` and
  `execute_script` now return `Result<(), SeedApplyError>` (was
  `Result<(), cmd_proc::CommandError>`).
- `container::Error` and `definition::SeedApplyError` gained a
  `EnvVariableValue(#[from] cmd_proc::EnvVariableValueError)` variant covering
  env-value validation failures.
- CLI restructured around a symmetric `host` / `container` grouping. Every
  instance operation now exists in both contexts and shares its CLI
  parser (`cli::instance::Command` — `psql`, `run-env`, `schema-dump`,
  `shell`); the parent (`host` or `container`) decides execution context
  (host process + TCP vs `podman exec` + unix socket).
  - Flat `psql` and `run-env` top-level subcommands move under `host`:
    `pg-ephemeral psql` → `pg-ephemeral host psql`,
    `pg-ephemeral run-env -- <cmd>` → `pg-ephemeral host run-env -- <cmd>`.
  - Flat `container-psql` / `container-schema-dump` / `container-shell`
    collapse into the `container` parent: → `container psql` /
    `container schema-dump` / `container shell`.
  - `--instance` moves to the parent in both groupings
    (`pg-ephemeral container --instance foo psql`).
  - The bare `pg-ephemeral` invocation still defaults to host psql
    (`host psql` semantics) — no migration needed for the default flow.
  - New leaves filling out the host column: `host shell` (drops into
    `$SHELL` with PG\* and DATABASE_URL set) and `host schema-dump` (host
    `pg_dump --schema-only` over the published TCP port).
- `cli::host::Command` and `cli::container::Command` newtype wrappers around
  `cli::instance::Command` carry the execution context for dispatch; each
  has its own `run` impl. Replaces the per-side enum types.
- `pg-ephemeral meta info` subcommand prints the resolved backend
  (docker / podman + version) and rootless status for the targeted
  instance. Reads from `ociman::Backend::is_rootless()`, populated
  once during backend resolution. `--instance <NAME>` selects which
  instance's backend to probe (defaults to `main`); per-instance
  backend overrides in `database.toml` are respected.
- Bare top-level `psql` / `run-env` / `schema-dump` / `shell`
  subcommands implementing "transparent" mode: the current working
  directory is bind-mounted into the container at the same path, the
  exec'd process runs with file-ownership semantics matching the host
  user (see below), and PG\* / DATABASE_URL point at the in-container
  unix socket. The effect is that container-side tooling (`psql`,
  `pg_dump`, etc.) behaves as if locally installed but uses the
  container's binaries and connects to the ephemeral instance.
  `pg-ephemeral` with no subcommand defaults to bare `psql`
  (transparent mode). Backed by `cli::transparent::Command`,
  `Definition::transparent_workdir(...)`, and four new
  `Container::exec_transparent_*` methods.
- `Container::transparent_user` picks the `--user UID:GID` value per
  backend rootlessness so bind-mount writes come back owned by the
  host user on all platforms: `0:0` on rootless backends (where
  container uid 0 maps to the host user via the default user
  namespace), or the host's `getuid()` / `getgid()` on rootful
  backends (no userns; in-container uid == host uid directly). Reads
  from the new `Backend::is_rootless()` accessor populated during
  backend resolution.
- `TransparentWorkdir` / `TransparentWorkdirError` exported newtype
  validating the bind-mount path is absolute and UTF-8 at construction
  (via `TryFrom<PathBuf>`). Downstream code (mount string formatting,
  `--workdir` flag emission) relies on the invariant without
  re-checking.
- `cli::Error::CurrentDir(io::Error)` variant for current-directory
  read failures encountered when entering transparent mode.

## 0.3.2

### Fixed

- `bundle exec pg-ephemeral` now invokes the binary shipped with the Ruby gem
  instead of falling through to whatever `pg-ephemeral` happens to be on the
  host `PATH` (or failing if none is installed). The gemspec now declares the
  executable so Bundler resolves it correctly.

## 0.3.1

### Added

- New `sql-statement` seed type for embedding SQL directly in `database.toml`,
  without needing a separate file on disk.

## 0.3.0

### Fixed

- `key-script` and `key-command` cache strategies now correctly invalidate when
  the seed's own command or script body changes. Previously the key script's
  output replaced the command hash entirely, so edits to the command being run
  were silently ignored by the cache.
- `key-script` and `key-command` caching can now be attached to `type =
  "script"` seeds. Previously the `cache = { ... }` field on a script seed
  was silently dropped during config parsing and had no effect at all.
- `cache` field on seed types that don't support it (`sql-file`, `csv-file`,
  `container-script`, ...) is now a loud config error instead of being silently
  ignored.
- CLI errors now print the full thiserror-formatted cause chain instead of a
  raw `Debug` dump of nested enum variants.
- Suppress spurious `PID N is not a PostgreSQL backend process` warnings when
  committing a container. Connection termination now targets only client
  backends instead of every entry in `pg_stat_activity`, which also included
  background workers and auxiliary processes.

### Breaking Changes

- `CommandCacheConfig` renamed to `SeedCacheConfig` since it now applies to
  both `command` and `script` seeds.
- `Definition::apply_script` now takes an explicit `SeedCacheConfig` argument
  to match `apply_command`.
- `Seed::Script` variant gained a `cache: SeedCacheConfig` field.
- `LoadError::KeyCommand` and `LoadError::KeyScript` now carry the underlying
  `cmd_proc::CommandError` via `#[source]` instead of a stringified `message`,
  so walkers can drill into the real cause.

## 0.2.3

### Breaking Changes

- npm package now requires Node.js >= 22.15.0 (was >= 20). The CLI wrapper
  relies on `process.execve`, which was backported to Node 22.15.0 and added in
  Node 23.11.0.

### Added

- Restore `csv-file` seed type for importing CSV data into PostgreSQL tables
  using the native COPY protocol. The first row must be column headers
  matching the target table; columns may appear in any order and omitted
  columns use their table defaults. The column delimiter defaults to `,` and
  can be overridden with `delimiter`. Also restores `Definition::apply_csv_file`
  and `Container::apply_csv`.

### Fixed

- Seeds defined in `database.toml` now run in the order they appear in the
  file. The `toml` crate deserialized tables through a sorted map, so seeds
  were silently executed in alphabetic order even though the README promised
  declaration order. The builder API (`apply_file`, `apply_script`, ...) was
  unaffected.
- Ship the CLI wrapper with the published npm package so `npx pg-ephemeral`
  works out of the box (previously the `bin` entry pointed to a file that was
  never included in the tarball)
- Ship README with the published npm package so it renders on npmjs.com
- Ship README with the published Ruby gem platform packages so it renders on
  rubygems.org

## 0.2.2

### Breaking Changes

- Track `pg-client` 0.2.0: session parameters now live in
  `pg_client::config::Session`, and connection types (`Endpoint`, `Host`,
  `HostName`, `HostAddr`, `Port`, `Password`, `ApplicationName`, `SslMode`,
  `SslRootCert`) have moved into the `pg_client::config` module. Public
  `Instance`, `Definition`, and `container::Definition` fields holding these
  types have been re-typed accordingly.

### Fixed

- Checkpoint PostgreSQL after terminating seed connections so cached images
  always commit from a deterministic on-disk state
- Fail seeding hard when terminate-connections or checkpoint errors, instead of
  silently committing a potentially broken cache image

## 0.2.1

### Added

- README for Ruby gem integration
- README for npm package integration

### Fixed

- Terminate stale database connections before stopping containers

### Changed

- Lower config file resolution log messages from info to debug level

## 0.2.0

### Breaking Changes

- `InstanceName` field is now private. Use `from_static_or_panic`, `FromStr`,
  `TryFrom<String>`, or the `MAIN` constant to construct values.
- `InstanceName` now validates: lowercase ASCII alphanumeric and dashes only,
  no leading or trailing dashes.
- `InstanceName::FromStr::Err` changed from `Infallible` to `InstanceNameError`.
- `SeedNameError` changed from unit struct to enum with `Empty`, `TooLong`,
  `InvalidCharacter`, `StartsWithDash`, and `EndsWithDash` variants.
- `SeedName` now validates: lowercase ASCII alphanumeric and dashes only,
  no leading or trailing dashes, maximum 63 bytes.

### Added

- `InstanceName::from_static_or_panic` const constructor.
- `InstanceName::MAIN` constant for the default `"main"` instance name.
- `InstanceName::as_str` and `AsRef<str>` for `InstanceName`.
- `InstanceNameError` enum for `InstanceName` validation errors.
- `SeedName::from_static_or_panic` const constructor.
- `SeedName::AsRef<str>` implementation.
- `SEED_NAME_MAX_LENGTH` constant (63).

## 0.1.3

### Changed

- CSV seeds now use the header line to generate an explicit column list in the
  COPY statement, allowing columns in any order and omitted columns to use
  their table defaults.
- Added configurable column `delimiter` for CSV seeds (defaults to `,`).

## 0.1.2

### Added

- `csv-file` seed type for importing CSV data into PostgreSQL tables using the
  native COPY protocol via sqlx.
- `Definition::apply_csv_file` builder method
- `Container::apply_csv` method

## 0.1.1

### Changed

- Lower config file resolution log messages from info to debug level

## 0.1.0

- Bump version to 0.1.0
- Remove pre-1.0 stability warning from README

## 0.0.8

### Added (Ruby gem)

- `PgEphemeral.start` method that returns a `Server` directly without
  requiring a block, enabling use in frameworks that cannot wrap their
  lifecycle in a block.

### Changed (Ruby gem)

- Refactored `PgEphemeral.with_server` to delegate to `start`

## 0.0.7

### Added

- `container-script` seed type for running scripts inside the container without
  starting PostgreSQL. Useful for installing extensions (`apt-get install`) or
  other image customizations. Cached via `docker build` with a generated Dockerfile.
- `Definition::apply_container_script` builder method
- `SeedApplyError` error type for seed application failures

## 0.0.6

### Changed

- Make `Container::exec_schema_dump` public

## 0.0.5

- Bump pg-client dependency to 0.1.0

## 0.0.4

### Breaking Changes

- `Definition::schema_dump` now accepts `&PgSchemaDump` builder instead of `&[String]`
  for configurable `pg_dump` arguments

### Changed

- `Container::exec_schema_dump` now accepts `&PgSchemaDump` parameter

## 0.0.3

### Changed

- Switch integration protocol from stdin/stdout to inherited pipe FDs.
  Seeds can now freely print to stdout/stderr without corrupting the protocol.

## 0.0.2

### Changed

- Resolve `sql-file` paths and relative-path `command` executables relative to the
  config file's directory instead of the process working directory

## 0.0.1

### Breaking Changes

- Switch to async `cmd-proc` 0.4.0 and `git-proc` 0.2.1: all command execution is now async
- Switch `sqlx` dependency to `msqlx` fork
- Remove `Drop` implementations that used blocking IO
- Change to composable container exec API via `ociman`
- Change to composable command builder API
- Change to `ociman::backend::Selection` based config
- Change to `instance-list` subcommand (renamed)
- Change to toplevel instance commands
- Remove `--flavor` option (use explicit backend autodetection)

### Added

- Boot from snapshot support
- Configurable `wait_available_timeout`
- Seed caching: populate and boot from cached container images (`populate_cache`, `cache status`)
- Cache seed infrastructure
- Config file support for git seeds
- Config file support for command and script seeds
- GCP Cloud SQL URL support
- Ruby gem integration with cross-platform builds
- Optional SSL/TLS support
- Container password reset API
- `run-env` subcommand
- `--no-config-file` option
- Platform support APIs (amd64, arm64)
- Explicit image support with digest verification

### Changed

- Change to `PGDATA` outside of volume
- Change to minimal backtrace support builds
- Upgrade to `nom` 8
- Upgrade to `rcgen` 0.14
- Change to consolidated ruby build
- Change to consistent instance name type use

### Fixed

- Fix local test concurrency on ociman dependencies
- Fix hostname resolution
