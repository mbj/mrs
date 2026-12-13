# Changelog

## Unreleased

### Breaking Changes

- Output streams are configured per stream: `Command` is now
  `Command<StdoutTarget, StderrTarget>`, where each stream goes to
  `Parent<Stdout>`, `Parent<Stderr>`, `Null` or `Capture`. All combinations
  are supported, with a single `.run()`.
- Remove `CaptureSingle<S>`, `CaptureAll`, `CaptureSingleResult` and
  `CaptureAllResult`. `.run()` returns `Output` with `stdout`, `stderr` and
  `status`; a captured stream is `Vec<u8>`, any other stream is `()`.
  `.stdout_capture()` / `.stderr_capture()` keep their names; `.bytes()` and
  `.string()` keep working when exactly one stream is captured.
- `.stdout_inherit()` / `.stderr_inherit()` renamed to `.stdout_to_stdout()` /
  `.stderr_to_stderr()`.
- Remove `Command::status()` (use `.run()` instead).
- `EnvVariableName::from_static_or_panic` and
  `EnvVariableValue::from_static_or_panic` are no longer public: outside a
  `const` they panicked at runtime on an invalid value. Use
  `consteval::literal!(Type, "text")` instead: it validates the text at
  compile time wherever it is used, so an invalid literal fails the build.
  Runtime strings keep going through `str::parse`.
- Remove `From<&'static str>` for `EnvVariableValue`, which panicked at
  runtime on an invalid value.

### Added

- `.stdout_to_stderr()` / `.stderr_to_stdout()` — send a child's output stream
  to the parent's other stream, e.g. to keep the parent's stdout clean.
- `.accept_nonzero_exit()` works without capturing any stream.
- `Stream` target (`.stdout_stream()` / `.stderr_stream()`) and
  `Command::spawn()`, returning a typed `Child`: read a stream while the
  process runs, combined with any target for the other stream. A `Capture`
  stream is read in the background meanwhile. `.run()` rejects `Stream`
  targets at compile time.
- `Child::handles()` lends the read ends (`ChildStdout` / `ChildStderr` for
  `Stream`, `()` otherwise); `Child::wait()` closes the read ends it still
  holds before waiting, so a child writing to an unread stream gets `EPIPE`
  instead of blocking forever.
- `Child::take_stdout()` / `Child::take_stderr()` hand a read end to its new
  owner, e.g. another process.

### Changed

- Raised minimum supported Rust version to 1.100.

### Fixed

- `.stdin_bytes()` data is written while the child's output is read, so a
  child producing more output than a pipe holds before reading its stdin no
  longer deadlocks.

## 0.6.2

### Added

- `EnvVariableName::read` — read an environment variable from the current
  process, returning a validated `EnvVariableValue`.
- `EnvVariableName::is_present` — check whether a variable is set, independent
  of whether its value is valid.
- `EnvVariableName::load_from_str` — read and parse a value via `FromStr`.
- `EnvVariableName::load_try_from` — read and convert a value via
  `TryFrom<String>`.
- `EnvVariableReadError` — `NotPresent`, `NotUnicode`, and `InvalidValue`
  variants reported by `EnvVariableName::read`.
- `EnvVariableLoadError` — `Read` and `Convert` variants reported by the
  `load_*` methods.

## 0.6.1

### Changed

- Raised minimum supported Rust version to 1.95.

## 0.6.0

### Breaking Changes

- `EnvVariableName` no longer has a lifetime parameter. Public constructors only
  produced `EnvVariableName<'static>` in practice; the `<'a>` was unused. Replace
  `cmd_proc::EnvVariableName<'static>` with `cmd_proc::EnvVariableName` at call
  sites; `from_static_or_panic` and `FromStr` are unchanged.

### Added

- `EnvVariableValue` — validated environment variable value (no NUL bytes; byte
  length capped at `ENV_VARIABLE_VALUE_MAX_LEN` = `u16::MAX`). Mirrors the
  `EnvVariableName` shape: `Cow<'static, str>` internally with
  `from_static_or_panic` for compile-time-validated literals and
  `FromStr` / `TryFrom<String>` for runtime values.
- `EnvVariableValueError` — `ContainsNul { index }` and `TooLong { length, max }`
  variants.
- `ENV_VARIABLE_VALUE_MAX_LEN` public constant.

## 0.5.0

### Breaking Changes

- `CommandError` is now an enum that distinguishes IO failures from non-zero exit
  statuses: the `Io(std::io::Error)` variant covers spawn, wait, and stream read
  failures, while the `ExitStatus(std::process::ExitStatus)` variant covers
  commands that ran but exited non-zero. Previously both failure modes were
  represented by a single struct with two `Option` fields, forcing every caller
  to inspect both to figure out what went wrong.
- `CommandError`'s `Display` no longer prints a debug dump of its fields; each
  variant has its own readable message, and `Io` exposes the underlying
  `std::io::Error` via `source()` so error-chain walkers print a proper cause.

## 0.4.0

### Breaking Changes

- Typestate stream handling API: `Command::capture_stdout()` renamed to `Command::stdout_capture()`,
  `Command::capture_stderr()` renamed to `Command::stderr_capture()`
- Remove `Command::capture_stderr_stdout()` (use `.stdout_capture().stderr_capture()` instead)
- Remove `Command::output()` (use `.stdout_capture().stderr_capture().run()` instead)
- Replace `Capture` with `CaptureSingle<S>` using sealed `StreamMarker` trait (`Stdout`/`Stderr`)
- Replace `CaptureAllStreams` with `CaptureAll`
- Replace `Output` with `CaptureAllResult` (fields: `stdout`, `stderr`, `status`)
- Add `CaptureSingleResult` (fields: `bytes`, `status`)
- Remove `Output::success()`, `Output::into_stdout_string()`, `Output::into_stderr_string()`
- Remove `Spawn` builder, `Stdio` enum, `Child` struct
- Remove `Command::spawn()` (use `.build()` for native `tokio::process` access)

### Added

- `Command::stdout_null()`, `Command::stderr_null()` to redirect streams to /dev/null
- `Command::stdout_inherit()`, `Command::stderr_inherit()` for explicit inherit
- Bidirectional typestate transitions: `CaptureAll` -> `CaptureSingle<S>` -> `Command`
- `CaptureSingle<S>::run()` returning `CaptureSingleResult`
- `CaptureAll::run()` returning `CaptureAllResult`
- `Command::build()` to access the underlying `tokio::process::Command`

## 0.3.0

### Breaking Changes

- Switch from `std::process` to `tokio::process` for async process execution
- `Command::status()`, `Command::output()` are now `async fn`
- `Capture::bytes()`, `Capture::string()` are now `async fn`
- `CaptureAllStreams::output()` is now `async fn`
- `Child::wait()`, `Child::wait_with_output()` are now `async fn`
- `Child` stream accessors now return `tokio::process` types
- `Spawn` doc example uses `tokio::io::AsyncBufReadExt` instead of `std::io::BufRead`

### Added

- `tokio` dependency with `process` and `io-util` features

## 0.2.0

### Breaking Changes

- Rename `Command::stdout()` to `Command::capture_stdout()`
- Rename `Command::stderr()` to `Command::capture_stderr()`
- Rename internal `CaptureStream` to `CaptureSingleStream`

### Added

- `Command::capture_stderr_stdout()` method returning `CaptureAllStreams` for capturing both streams
- `Capture::accept_nonzero_exit()` to allow non-zero exit codes without error
- `CaptureAllStreams::accept_nonzero_exit()` to allow non-zero exit codes without error

### Changed

- `Capture` now only pipes the targeted stream; the other stream inherits to the terminal instead of being silently discarded

## 0.1.0

### Breaking Changes

- Rename `EnvVariableName::from_static` to `from_static_or_panic`

### Added

- `Display` implementation for `EnvVariableName`
- `PartialOrd` and `Ord` derives for `EnvVariableName`

### Fixed

- `env` and `envs` methods now require `EnvVariableName` instead of raw strings, enforcing validation

## 0.0.1

- Initial release
