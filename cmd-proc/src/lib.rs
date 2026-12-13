#![doc = include_str!("../README.md")]

use std::borrow::Cow;
use std::ffi::OsStr;
use std::marker::PhantomData;

#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error("command IO failure")]
    Io(#[source] std::io::Error),
    #[error("command exited with {0}")]
    ExitStatus(std::process::ExitStatus),
}

/// Validated environment variable name.
///
/// Ensures the name is non-empty and does not contain `=`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EnvVariableName(Cow<'static, str>);

impl EnvVariableName {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Validated environment variable name for `'static` inputs.
    ///
    /// # Panics
    ///
    /// Panics if the name is empty or contains `=`. Only the
    /// `consteval::Construct` impl calls this, at compile time, so the
    /// panic is always a compile error.
    #[must_use]
    const fn from_static_or_panic(name: &'static str) -> Self {
        match validate_env_variable_name(name) {
            Ok(()) => {}
            Err(EnvVariableNameError::Empty) => {
                panic!("Environment variable name cannot be empty");
            }
            Err(EnvVariableNameError::ContainsEquals) => {
                panic!("Environment variable name cannot contain '='");
            }
        }
        Self(Cow::Borrowed(name))
    }

    /// Reads this variable from the current process environment.
    ///
    /// # Errors
    ///
    /// Returns [`EnvVariableReadError`] when the variable is absent, holds a
    /// non-unicode value, or holds a value that fails [`EnvVariableValue`]
    /// validation.
    pub fn read(&self) -> Result<EnvVariableValue, EnvVariableReadError> {
        match std::env::var(self.as_str()) {
            Ok(value) => EnvVariableValue::try_from(value).map_err(|source| {
                EnvVariableReadError::InvalidValue {
                    name: self.clone(),
                    source,
                }
            }),
            Err(std::env::VarError::NotPresent) => {
                Err(EnvVariableReadError::NotPresent { name: self.clone() })
            }
            Err(std::env::VarError::NotUnicode(_)) => {
                Err(EnvVariableReadError::NotUnicode { name: self.clone() })
            }
        }
    }

    /// Returns whether this variable is set in the current process environment.
    ///
    /// Presence is independent of value validity: a value that would fail
    /// [`EnvVariableValue`] validation (non-unicode, oversized) still counts as
    /// present.
    #[must_use]
    pub fn is_present(&self) -> bool {
        std::env::var_os(self.as_str()).is_some()
    }

    /// Reads this variable and parses its value via [`std::str::FromStr`].
    ///
    /// # Errors
    ///
    /// Returns [`EnvVariableLoadError::Read`] when the variable cannot be read
    /// (see [`EnvVariableName::read`]) or [`EnvVariableLoadError::Convert`] when
    /// parsing the value fails.
    pub fn load_from_str<T>(&self) -> Result<T, EnvVariableLoadError<T::Err>>
    where
        T: std::str::FromStr,
        T::Err: std::error::Error + 'static,
    {
        let value = self.read()?;
        value
            .as_str()
            .parse()
            .map_err(|source| EnvVariableLoadError::Convert {
                name: self.clone(),
                source,
            })
    }

    /// Reads this variable and converts its value via [`TryFrom<String>`].
    ///
    /// # Errors
    ///
    /// Returns [`EnvVariableLoadError::Read`] when the variable cannot be read
    /// (see [`EnvVariableName::read`]) or [`EnvVariableLoadError::Convert`] when
    /// the conversion fails.
    pub fn load_try_from<T>(&self) -> Result<T, EnvVariableLoadError<T::Error>>
    where
        T: TryFrom<String>,
        T::Error: std::error::Error + 'static,
    {
        let value = self.read()?;
        T::try_from(value.as_str().to_owned()).map_err(|source| EnvVariableLoadError::Convert {
            name: self.clone(),
            source,
        })
    }
}

impl ::consteval::FromLiteral for EnvVariableName {
    type Raw = &'static str;
}

/// Validated environment variable name from a literal, usually written as
/// `consteval::literal!(EnvVariableName, "…")`.
///
/// The literal is validated at compile time wherever `literal!` is used: the
/// build fails if the name is empty or contains `=`.
impl<L: ::consteval::Literal<&'static str>> ::consteval::Construct<L> for EnvVariableName {
    const VALUE: Self = Self::from_static_or_panic(L::VALUE);
}

impl AsRef<OsStr> for EnvVariableName {
    fn as_ref(&self) -> &OsStr {
        self.0.as_ref().as_ref()
    }
}

impl std::fmt::Display for EnvVariableName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EnvVariableNameError {
    #[error("Environment variable name cannot be empty")]
    Empty,
    #[error("Environment variable name cannot contain '='")]
    ContainsEquals,
}

impl std::str::FromStr for EnvVariableName {
    type Err = EnvVariableNameError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        validate_env_variable_name(name).map(|()| Self(Cow::Owned(name.to_string())))
    }
}

const fn validate_env_variable_name(s: &str) -> Result<(), EnvVariableNameError> {
    if s.is_empty() {
        return Err(EnvVariableNameError::Empty);
    }
    let bytes = s.as_bytes();
    let mut index = 0;
    // Iterator helpers are not const-stable yet; use a manual loop.
    while index < bytes.len() {
        if bytes[index] == b'=' {
            return Err(EnvVariableNameError::ContainsEquals);
        }
        index += 1;
    }
    Ok(())
}

const _: () = assert!(usize::BITS >= u16::BITS);

/// Maximum byte length of a validated environment variable value.
///
/// Keep panic messages in `EnvVariableValue::from_static_or_panic` in sync if this changes.
pub const ENV_VARIABLE_VALUE_MAX_LEN: usize = u16::MAX as usize;

/// Validated environment variable value.
///
/// Ensures the value contains no NUL bytes and does not exceed
/// [`ENV_VARIABLE_VALUE_MAX_LEN`] bytes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EnvVariableValue(Cow<'static, str>);

impl EnvVariableValue {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Validated environment variable value for `'static` inputs.
    ///
    /// # Panics
    ///
    /// Panics if the value contains a NUL byte or exceeds
    /// [`ENV_VARIABLE_VALUE_MAX_LEN`] bytes. Only the
    /// `consteval::Construct` impl calls this, at compile time, so the
    /// panic is always a compile error.
    #[must_use]
    const fn from_static_or_panic(value: &'static str) -> Self {
        match validate_env_variable_value(value) {
            Ok(()) => {}
            Err(EnvVariableValueError::ContainsNul { .. }) => {
                panic!("Environment variable value cannot contain NUL byte");
            }
            Err(EnvVariableValueError::TooLong { .. }) => {
                panic!("Environment variable value exceeds maximum of 65535 bytes");
            }
        }
        Self(Cow::Borrowed(value))
    }
}

impl ::consteval::FromLiteral for EnvVariableValue {
    type Raw = &'static str;
}

/// Validated environment variable value from a literal, usually written as
/// `consteval::literal!(EnvVariableValue, "…")`.
///
/// The literal is validated at compile time wherever `literal!` is used: the
/// build fails if the value contains a NUL byte or exceeds
/// [`ENV_VARIABLE_VALUE_MAX_LEN`] bytes.
impl<L: ::consteval::Literal<&'static str>> ::consteval::Construct<L> for EnvVariableValue {
    const VALUE: Self = Self::from_static_or_panic(L::VALUE);
}

impl AsRef<OsStr> for EnvVariableValue {
    fn as_ref(&self) -> &OsStr {
        self.0.as_ref().as_ref()
    }
}

impl AsRef<str> for EnvVariableValue {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for EnvVariableValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EnvVariableValueError {
    #[error("Environment variable value contains NUL byte at index {index}")]
    ContainsNul { index: usize },
    #[error("Environment variable value length {length} exceeds maximum {max}")]
    TooLong { length: usize, max: usize },
}

/// Failure reading an environment variable via [`EnvVariableName::read`].
#[derive(Debug, thiserror::Error)]
pub enum EnvVariableReadError {
    #[error("environment variable {name} is not present")]
    NotPresent { name: EnvVariableName },
    #[error("environment variable {name} value is not valid unicode")]
    NotUnicode { name: EnvVariableName },
    #[error("environment variable {name} value is invalid")]
    InvalidValue {
        name: EnvVariableName,
        #[source]
        source: EnvVariableValueError,
    },
}

/// Failure loading and converting an environment variable via
/// [`EnvVariableName::load_from_str`] or [`EnvVariableName::load_try_from`].
#[derive(Debug, thiserror::Error)]
pub enum EnvVariableLoadError<E> {
    #[error(transparent)]
    Read(#[from] EnvVariableReadError),
    #[error("environment variable {name} value could not be converted")]
    Convert {
        name: EnvVariableName,
        #[source]
        source: E,
    },
}

impl std::str::FromStr for EnvVariableValue {
    type Err = EnvVariableValueError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        validate_env_variable_value(value).map(|()| Self(Cow::Owned(value.to_string())))
    }
}

impl TryFrom<String> for EnvVariableValue {
    type Error = EnvVariableValueError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        validate_env_variable_value(&value).map(|()| Self(Cow::Owned(value)))
    }
}

const fn validate_env_variable_value(value: &str) -> Result<(), EnvVariableValueError> {
    let bytes = value.as_bytes();
    if bytes.len() > ENV_VARIABLE_VALUE_MAX_LEN {
        return Err(EnvVariableValueError::TooLong {
            length: bytes.len(),
            max: ENV_VARIABLE_VALUE_MAX_LEN,
        });
    }
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == 0 {
            return Err(EnvVariableValueError::ContainsNul { index });
        }
        index += 1;
    }
    Ok(())
}

mod sealed {
    pub trait Sealed {}

    pub trait OutputStream {
        type Pipe: tokio::io::AsyncRead + Send + Unpin + 'static;

        fn stdio() -> std::process::Stdio;

        fn take(child: &mut tokio::process::Child) -> Option<Self::Pipe>;
    }

    pub trait Runnable {}

    pub trait Uncaptured: Runnable {}
}

/// Marker trait for stream type parameters.
pub trait StreamMarker: sealed::Sealed + sealed::OutputStream {}

/// Marker type for stdout stream.
pub struct Stdout;

/// Marker type for stderr stream.
pub struct Stderr;

impl sealed::Sealed for Stdout {}
impl sealed::Sealed for Stderr {}
impl StreamMarker for Stdout {}
impl StreamMarker for Stderr {}

impl sealed::OutputStream for Stdout {
    type Pipe = tokio::process::ChildStdout;

    fn stdio() -> std::process::Stdio {
        std::io::stdout().into()
    }

    fn take(child: &mut tokio::process::Child) -> Option<Self::Pipe> {
        child.stdout.take()
    }
}

impl sealed::OutputStream for Stderr {
    type Pipe = tokio::process::ChildStderr;

    fn stdio() -> std::process::Stdio {
        std::io::stderr().into()
    }

    fn take(child: &mut tokio::process::Child) -> Option<Self::Pipe> {
        child.stderr.take()
    }
}

pub trait Target: sealed::Sealed {
    type Captured;

    type Handle<Position: StreamMarker>;

    type Pending: Send + 'static;

    fn stdio() -> std::process::Stdio;

    fn attach<Position: StreamMarker>(
        child: &mut tokio::process::Child,
    ) -> Result<(Self::Handle<Position>, Self::Pending), CommandError>;

    fn finish(
        pending: Self::Pending,
    ) -> impl Future<Output = Result<Self::Captured, CommandError>> + Send;
}

pub struct Null;

pub struct Capture;

pub struct Stream;

pub struct Parent<Destination: StreamMarker>(PhantomData<Destination>);

impl sealed::Sealed for Null {}
impl sealed::Sealed for Capture {}
impl sealed::Sealed for Stream {}
impl<Destination: StreamMarker> sealed::Sealed for Parent<Destination> {}

impl sealed::Runnable for Null {}
impl sealed::Runnable for Capture {}
impl<Destination: StreamMarker> sealed::Runnable for Parent<Destination> {}

impl sealed::Uncaptured for Null {}
impl<Destination: StreamMarker> sealed::Uncaptured for Parent<Destination> {}

impl Target for Null {
    type Captured = ();

    type Handle<Position: StreamMarker> = ();

    type Pending = ();

    fn stdio() -> std::process::Stdio {
        std::process::Stdio::null()
    }

    fn attach<Position: StreamMarker>(
        _child: &mut tokio::process::Child,
    ) -> Result<(Self::Handle<Position>, Self::Pending), CommandError> {
        Ok(((), ()))
    }

    async fn finish(_pending: Self::Pending) -> Result<Self::Captured, CommandError> {
        Ok(())
    }
}

impl Target for Capture {
    type Captured = Vec<u8>;

    type Handle<Position: StreamMarker> = ();

    type Pending = tokio::task::JoinHandle<std::io::Result<Vec<u8>>>;

    fn stdio() -> std::process::Stdio {
        std::process::Stdio::piped()
    }

    fn attach<Position: StreamMarker>(
        child: &mut tokio::process::Child,
    ) -> Result<(Self::Handle<Position>, Self::Pending), CommandError> {
        use tokio::io::AsyncReadExt;

        let mut pipe = Position::take(child).ok_or_else(missing_pipe)?;

        let pending = tokio::spawn(async move {
            let mut bytes = Vec::new();
            pipe.read_to_end(&mut bytes).await?;
            Ok(bytes)
        });

        Ok(((), pending))
    }

    async fn finish(pending: Self::Pending) -> Result<Self::Captured, CommandError> {
        join(pending).await
    }
}

impl Target for Stream {
    type Captured = ();

    type Handle<Position: StreamMarker> = <Position as sealed::OutputStream>::Pipe;

    type Pending = ();

    fn stdio() -> std::process::Stdio {
        std::process::Stdio::piped()
    }

    fn attach<Position: StreamMarker>(
        child: &mut tokio::process::Child,
    ) -> Result<(Self::Handle<Position>, Self::Pending), CommandError> {
        let pipe = Position::take(child).ok_or_else(missing_pipe)?;

        Ok((pipe, ()))
    }

    async fn finish(_pending: Self::Pending) -> Result<Self::Captured, CommandError> {
        Ok(())
    }
}

impl<Destination: StreamMarker> Target for Parent<Destination> {
    type Captured = ();

    type Handle<Position: StreamMarker> = ();

    type Pending = ();

    fn stdio() -> std::process::Stdio {
        <Destination as sealed::OutputStream>::stdio()
    }

    fn attach<Position: StreamMarker>(
        _child: &mut tokio::process::Child,
    ) -> Result<(Self::Handle<Position>, Self::Pending), CommandError> {
        Ok(((), ()))
    }

    async fn finish(_pending: Self::Pending) -> Result<Self::Captured, CommandError> {
        Ok(())
    }
}

pub struct Transferred;

impl sealed::Sealed for Transferred {}

impl Target for Transferred {
    type Captured = ();

    type Handle<Position: StreamMarker> = ();

    type Pending = ();

    fn stdio() -> std::process::Stdio {
        std::process::Stdio::null()
    }

    fn attach<Position: StreamMarker>(
        _child: &mut tokio::process::Child,
    ) -> Result<(Self::Handle<Position>, Self::Pending), CommandError> {
        Ok(((), ()))
    }

    async fn finish(_pending: Self::Pending) -> Result<Self::Captured, CommandError> {
        Ok(())
    }
}

fn missing_pipe() -> CommandError {
    CommandError::Io(std::io::Error::other(
        "spawned child is missing a piped stream",
    ))
}

async fn join<T>(handle: tokio::task::JoinHandle<std::io::Result<T>>) -> Result<T, CommandError> {
    match handle.await {
        Ok(result) => result.map_err(CommandError::Io),
        Err(join_error) => match join_error.try_into_panic() {
            Ok(payload) => std::panic::resume_unwind(payload),
            Err(join_error) => Err(CommandError::Io(std::io::Error::other(join_error))),
        },
    }
}

#[derive(Debug)]
pub struct Output<StdoutCaptured, StderrCaptured> {
    pub stdout: StdoutCaptured,
    pub stderr: StderrCaptured,
    pub status: std::process::ExitStatus,
}

pub struct Child<StdoutTarget: Target, StderrTarget: Target> {
    child: tokio::process::Child,
    stdin: Option<tokio::task::JoinHandle<std::io::Result<()>>>,
    stdout: StdoutTarget::Handle<Stdout>,
    stderr: StderrTarget::Handle<Stderr>,
    stdout_pending: StdoutTarget::Pending,
    stderr_pending: StderrTarget::Pending,
    accept_nonzero_exit: bool,
    start: std::time::Instant,
}

impl<StdoutTarget: Target, StderrTarget: Target> Child<StdoutTarget, StderrTarget> {
    pub fn handles(
        &mut self,
    ) -> (
        &mut StdoutTarget::Handle<Stdout>,
        &mut StderrTarget::Handle<Stderr>,
    ) {
        (&mut self.stdout, &mut self.stderr)
    }

    pub async fn wait(
        self,
    ) -> Result<Output<StdoutTarget::Captured, StderrTarget::Captured>, CommandError> {
        let Self {
            mut child,
            stdin,
            stdout,
            stderr,
            stdout_pending,
            stderr_pending,
            accept_nonzero_exit,
            start,
        } = self;

        // Close our read ends first: a child still writing to a streamed pipe
        // then gets EPIPE instead of blocking on a full pipe forever.
        drop(stdout);
        drop(stderr);

        if let Some(stdin) = stdin {
            join(stdin).await?;
        }

        let status = child.wait().await.map_err(CommandError::Io)?;

        log::debug!("exit_status={:?} runtime={:?}", status, start.elapsed());

        let stdout = StdoutTarget::finish(stdout_pending).await?;
        let stderr = StderrTarget::finish(stderr_pending).await?;

        if accept_nonzero_exit || status.success() {
            Ok(Output {
                stdout,
                stderr,
                status,
            })
        } else {
            Err(CommandError::ExitStatus(status))
        }
    }
}

impl<StderrTarget: Target> Child<Stream, StderrTarget> {
    pub fn take_stdout(
        self,
    ) -> (
        tokio::process::ChildStdout,
        Child<Transferred, StderrTarget>,
    ) {
        (
            self.stdout,
            Child {
                child: self.child,
                stdin: self.stdin,
                stdout: (),
                stderr: self.stderr,
                stdout_pending: (),
                stderr_pending: self.stderr_pending,
                accept_nonzero_exit: self.accept_nonzero_exit,
                start: self.start,
            },
        )
    }
}

impl<StdoutTarget: Target> Child<StdoutTarget, Stream> {
    pub fn take_stderr(
        self,
    ) -> (
        tokio::process::ChildStderr,
        Child<StdoutTarget, Transferred>,
    ) {
        (
            self.stderr,
            Child {
                child: self.child,
                stdin: self.stdin,
                stdout: self.stdout,
                stderr: (),
                stdout_pending: self.stdout_pending,
                stderr_pending: (),
                accept_nonzero_exit: self.accept_nonzero_exit,
                start: self.start,
            },
        )
    }
}

pub struct Command<StdoutTarget: Target = Parent<Stdout>, StderrTarget: Target = Parent<Stderr>> {
    inner: tokio::process::Command,
    stdin_data: Option<Vec<u8>>,
    accept_nonzero_exit: bool,
    _marker: PhantomData<(StdoutTarget, StderrTarget)>,
}

impl Command {
    pub fn new(value: impl AsRef<OsStr>) -> Self {
        Command {
            inner: tokio::process::Command::new(value),
            stdin_data: None,
            accept_nonzero_exit: false,
            _marker: PhantomData,
        }
    }
}

impl<StdoutTarget: Target, StderrTarget: Target> Command<StdoutTarget, StderrTarget> {
    fn retarget<NewStdoutTarget: Target, NewStderrTarget: Target>(
        self,
    ) -> Command<NewStdoutTarget, NewStderrTarget> {
        Command {
            inner: self.inner,
            stdin_data: self.stdin_data,
            accept_nonzero_exit: self.accept_nonzero_exit,
            _marker: PhantomData,
        }
    }

    /// Asserts that two commands are equal by comparing their `Debug` representations.
    ///
    /// This is useful for testing that a command builder produces the expected command
    /// without actually executing it.
    ///
    /// # Panics
    ///
    /// Panics if the `Debug` output of the two commands' inner `tokio::process::Command` differ.
    #[cfg(feature = "test-utils")]
    pub fn test_eq(&self, other: &Self) {
        assert_eq!(format!("{:?}", self.inner), format!("{:?}", other.inner));
    }

    pub fn argument(mut self, value: impl AsRef<OsStr>) -> Self {
        self.inner.arg(value);
        self
    }

    pub fn optional_argument(mut self, optional: Option<impl AsRef<OsStr>>) -> Self {
        if let Some(value) = optional {
            self.inner.arg(value);
        }
        self
    }

    /// Adds a flag argument only if the condition is `true`.
    ///
    /// ```rust
    /// let verbose = true;
    /// cmd_proc::Command::new("echo")
    ///     .optional_flag(verbose, "--verbose");
    /// ```
    pub fn optional_flag(mut self, condition: bool, flag: impl AsRef<OsStr>) -> Self {
        if condition {
            self.inner.arg(flag);
        }
        self
    }

    /// Adds a CLI option (name + value).
    ///
    /// ```rust
    /// cmd_proc::Command::new("git")
    ///     .option("--message", "hello");
    /// // equivalent to: .argument("--message").argument("hello")
    /// ```
    pub fn option(mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.inner.arg(name);
        self.inner.arg(value);
        self
    }

    /// Adds a CLI option (name + value) only if the value is `Some`.
    ///
    /// ```rust
    /// cmd_proc::Command::new("git")
    ///     .optional_option("--author", Some("Alice"));
    /// // adds "--author Alice" only if Some
    /// ```
    pub fn optional_option(
        mut self,
        name: impl AsRef<OsStr>,
        value: Option<impl AsRef<OsStr>>,
    ) -> Self {
        if let Some(value) = value {
            self.inner.arg(name);
            self.inner.arg(value);
        }
        self
    }

    pub fn arguments<T: AsRef<OsStr>>(mut self, value: impl IntoIterator<Item = T>) -> Self {
        self.inner.args(value);
        self
    }

    pub fn working_directory(mut self, dir: impl AsRef<std::path::Path>) -> Self {
        self.inner.current_dir(dir);
        self
    }

    pub fn env(mut self, key: &EnvVariableName, val: impl AsRef<OsStr>) -> Self {
        self.inner.env(key, val);
        self
    }

    pub fn envs<I, V>(mut self, vars: I) -> Self
    where
        I: IntoIterator<Item = (EnvVariableName, V)>,
        V: AsRef<OsStr>,
    {
        for (key, val) in vars {
            self.inner.env(key, val);
        }
        self
    }

    /// Remove an environment variable from the child process.
    #[must_use]
    pub fn env_remove(mut self, key: &EnvVariableName) -> Self {
        self.inner.env_remove(key);
        self
    }

    #[must_use]
    pub fn stdin_bytes(mut self, data: impl Into<Vec<u8>>) -> Self {
        self.stdin_data = Some(data.into());
        self
    }

    #[must_use]
    pub fn accept_nonzero_exit(mut self) -> Self {
        self.accept_nonzero_exit = true;
        self
    }

    #[must_use]
    pub fn stdout_null(self) -> Command<Null, StderrTarget> {
        self.stdout()
    }

    #[must_use]
    pub fn stdout_capture(self) -> Command<Capture, StderrTarget> {
        self.stdout()
    }

    #[must_use]
    pub fn stdout_stream(self) -> Command<Stream, StderrTarget> {
        self.stdout()
    }

    #[must_use]
    pub fn stdout_to_stdout(self) -> Command<Parent<Stdout>, StderrTarget> {
        self.stdout()
    }

    #[must_use]
    pub fn stdout_to_stderr(self) -> Command<Parent<Stderr>, StderrTarget> {
        self.stdout()
    }

    #[must_use]
    pub fn stderr_null(self) -> Command<StdoutTarget, Null> {
        self.stderr()
    }

    #[must_use]
    pub fn stderr_capture(self) -> Command<StdoutTarget, Capture> {
        self.stderr()
    }

    #[must_use]
    pub fn stderr_stream(self) -> Command<StdoutTarget, Stream> {
        self.stderr()
    }

    #[must_use]
    pub fn stderr_to_stdout(self) -> Command<StdoutTarget, Parent<Stdout>> {
        self.stderr()
    }

    #[must_use]
    pub fn stderr_to_stderr(self) -> Command<StdoutTarget, Parent<Stderr>> {
        self.stderr()
    }

    fn stdout<NewStdoutTarget: Target>(mut self) -> Command<NewStdoutTarget, StderrTarget> {
        self.inner.stdout(NewStdoutTarget::stdio());
        self.retarget()
    }

    fn stderr<NewStderrTarget: Target>(mut self) -> Command<StdoutTarget, NewStderrTarget> {
        self.inner.stderr(NewStderrTarget::stdio());
        self.retarget()
    }

    /// Consume the builder and return the underlying `tokio::process::Command`.
    ///
    /// Use this when you need full control over the child process (e.g.
    /// interactive stdin/stdout piping) beyond what the capture API provides.
    #[must_use]
    pub fn build(self) -> tokio::process::Command {
        self.inner
    }

    pub fn spawn(mut self) -> Result<Child<StdoutTarget, StderrTarget>, CommandError> {
        log::debug!("{:#?}", self.inner);

        if self.stdin_data.is_some() {
            self.inner.stdin(std::process::Stdio::piped());
        }

        let start = std::time::Instant::now();

        let mut child = self.inner.spawn().map_err(CommandError::Io)?;

        let stdin = match self.stdin_data {
            Some(data) => {
                use tokio::io::AsyncWriteExt;

                let mut pipe = child.stdin.take().ok_or_else(missing_pipe)?;

                Some(tokio::spawn(async move { pipe.write_all(&data).await }))
            }
            None => None,
        };

        let (stdout, stdout_pending) = StdoutTarget::attach::<Stdout>(&mut child)?;
        let (stderr, stderr_pending) = StderrTarget::attach::<Stderr>(&mut child)?;

        Ok(Child {
            child,
            stdin,
            stdout,
            stderr,
            stdout_pending,
            stderr_pending,
            accept_nonzero_exit: self.accept_nonzero_exit,
            start,
        })
    }
}

impl<StdoutTarget: Target + sealed::Runnable, StderrTarget: Target + sealed::Runnable>
    Command<StdoutTarget, StderrTarget>
{
    pub async fn run(
        self,
    ) -> Result<Output<StdoutTarget::Captured, StderrTarget::Captured>, CommandError> {
        self.spawn()?.wait().await
    }
}

impl<StderrTarget: Target + sealed::Uncaptured> Command<Capture, StderrTarget> {
    pub async fn bytes(self) -> Result<Vec<u8>, CommandError> {
        Ok(self.run().await?.stdout)
    }

    pub async fn string(self) -> Result<String, CommandError> {
        decode_utf8(self.bytes().await?)
    }
}

impl<StdoutTarget: Target + sealed::Uncaptured> Command<StdoutTarget, Capture> {
    pub async fn bytes(self) -> Result<Vec<u8>, CommandError> {
        Ok(self.run().await?.stderr)
    }

    pub async fn string(self) -> Result<String, CommandError> {
        decode_utf8(self.bytes().await?)
    }
}

fn decode_utf8(bytes: Vec<u8>) -> Result<String, CommandError> {
    String::from_utf8(bytes).map_err(|utf8_error| {
        CommandError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            utf8_error,
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_stdout_bytes_success() {
        assert_eq!(
            Command::new("echo")
                .argument("hello")
                .stdout_capture()
                .bytes()
                .await
                .unwrap(),
            b"hello\n"
        );
    }

    #[tokio::test]
    async fn test_stdout_bytes_nonzero_exit() {
        let error = Command::new("sh")
            .arguments(["-c", "exit 42"])
            .stdout_capture()
            .bytes()
            .await
            .unwrap_err();
        let CommandError::ExitStatus(status) = error else {
            panic!("expected ExitStatus, got {error:?}");
        };
        assert_eq!(status.code(), Some(42));
    }

    #[tokio::test]
    async fn test_stdout_bytes_io_error() {
        let error = Command::new("./nonexistent")
            .stdout_capture()
            .bytes()
            .await
            .unwrap_err();
        let CommandError::Io(io_error) = error else {
            panic!("expected Io, got {error:?}");
        };
        assert_eq!(io_error.kind(), std::io::ErrorKind::NotFound);
    }

    #[tokio::test]
    async fn test_stdout_string_success() {
        assert_eq!(
            Command::new("echo")
                .argument("hello")
                .stdout_capture()
                .string()
                .await
                .unwrap(),
            "hello\n"
        );
    }

    #[tokio::test]
    async fn test_stderr_bytes_success() {
        assert_eq!(
            Command::new("sh")
                .arguments(["-c", "echo error >&2"])
                .stderr_capture()
                .bytes()
                .await
                .unwrap(),
            b"error\n"
        );
    }

    #[tokio::test]
    async fn test_stderr_string_success() {
        assert_eq!(
            Command::new("sh")
                .arguments(["-c", "echo error >&2"])
                .stderr_capture()
                .string()
                .await
                .unwrap(),
            "error\n"
        );
    }

    #[tokio::test]
    async fn test_status_success() {
        assert!(Command::new("true").run().await.is_ok());
    }

    #[tokio::test]
    async fn test_status_nonzero_exit() {
        let error = Command::new("sh")
            .arguments(["-c", "exit 42"])
            .run()
            .await
            .unwrap_err();
        let CommandError::ExitStatus(status) = error else {
            panic!("expected ExitStatus, got {error:?}");
        };
        assert_eq!(status.code(), Some(42));
    }

    #[tokio::test]
    async fn test_status_io_error() {
        let error = Command::new("./nonexistent").run().await.unwrap_err();
        let CommandError::Io(io_error) = error else {
            panic!("expected Io, got {error:?}");
        };
        assert_eq!(io_error.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn test_env_variable_name_from_static_or_panic() {
        const NAME: EnvVariableName = consteval::literal!(EnvVariableName, "PATH");
        assert_eq!(NAME.as_str(), "PATH");
    }

    #[test]
    fn test_env_variable_name_read_not_present() {
        const NAME: EnvVariableName =
            consteval::literal!(EnvVariableName, "CMD_PROC_TEST_ABSENT_VARIABLE");
        let error = NAME.read().unwrap_err();
        let EnvVariableReadError::NotPresent { name } = error else {
            panic!("expected NotPresent, got {error:?}");
        };
        assert_eq!(name.as_str(), "CMD_PROC_TEST_ABSENT_VARIABLE");
    }

    #[test]
    fn test_env_variable_name_read_present() {
        const NAME: EnvVariableName =
            consteval::literal!(EnvVariableName, "CMD_PROC_TEST_PRESENT_VARIABLE");
        unsafe { std::env::set_var(NAME.as_str(), "present-value") };
        assert_eq!(NAME.read().unwrap().as_str(), "present-value");
    }

    #[test]
    fn test_env_variable_name_read_invalid_value() {
        const NAME: EnvVariableName =
            consteval::literal!(EnvVariableName, "CMD_PROC_TEST_TOO_LONG_VARIABLE");
        let value = "a".repeat(ENV_VARIABLE_VALUE_MAX_LEN + 1);
        unsafe { std::env::set_var(NAME.as_str(), &value) };
        let error = NAME.read().unwrap_err();
        let EnvVariableReadError::InvalidValue { name, source } = error else {
            panic!("expected InvalidValue, got {error:?}");
        };
        assert_eq!(name.as_str(), "CMD_PROC_TEST_TOO_LONG_VARIABLE");
        let EnvVariableValueError::TooLong { length, max } = source else {
            panic!("expected TooLong, got {source:?}");
        };
        assert_eq!(length, ENV_VARIABLE_VALUE_MAX_LEN + 1);
        assert_eq!(max, ENV_VARIABLE_VALUE_MAX_LEN);
    }

    #[cfg(unix)]
    #[test]
    fn test_env_variable_name_read_not_unicode() {
        use std::os::unix::ffi::OsStrExt;
        const NAME: EnvVariableName =
            consteval::literal!(EnvVariableName, "CMD_PROC_TEST_NOT_UNICODE_VARIABLE");
        let value = std::ffi::OsStr::from_bytes(&[0xff, 0xfe]);
        unsafe { std::env::set_var(NAME.as_str(), value) };
        let error = NAME.read().unwrap_err();
        let EnvVariableReadError::NotUnicode { name } = error else {
            panic!("expected NotUnicode, got {error:?}");
        };
        assert_eq!(name.as_str(), "CMD_PROC_TEST_NOT_UNICODE_VARIABLE");
    }

    #[test]
    fn test_env_variable_name_is_present() {
        const NAME: EnvVariableName =
            consteval::literal!(EnvVariableName, "CMD_PROC_TEST_PRESENT_FLAG");
        assert!(!NAME.is_present());
        unsafe { std::env::set_var(NAME.as_str(), "anything") };
        assert!(NAME.is_present());
    }

    #[test]
    fn test_env_variable_name_load_from_str_success() {
        const NAME: EnvVariableName =
            consteval::literal!(EnvVariableName, "CMD_PROC_TEST_PORT_VARIABLE");
        unsafe { std::env::set_var(NAME.as_str(), "8080") };
        assert_eq!(NAME.load_from_str::<u16>().unwrap(), 8080);
    }

    #[test]
    fn test_env_variable_name_load_from_str_convert_error() {
        const NAME: EnvVariableName =
            consteval::literal!(EnvVariableName, "CMD_PROC_TEST_BAD_PORT_VARIABLE");
        unsafe { std::env::set_var(NAME.as_str(), "not-a-number") };
        let error = NAME.load_from_str::<u16>().unwrap_err();
        let EnvVariableLoadError::Convert { name, .. } = error else {
            panic!("expected Convert, got {error:?}");
        };
        assert_eq!(name.as_str(), "CMD_PROC_TEST_BAD_PORT_VARIABLE");
    }

    #[test]
    fn test_env_variable_name_load_from_str_read_error() {
        const NAME: EnvVariableName =
            consteval::literal!(EnvVariableName, "CMD_PROC_TEST_LOAD_ABSENT_VARIABLE");
        let error = NAME.load_from_str::<u16>().unwrap_err();
        let EnvVariableLoadError::Read(EnvVariableReadError::NotPresent { name }) = error else {
            panic!("expected Read(NotPresent), got {error:?}");
        };
        assert_eq!(name.as_str(), "CMD_PROC_TEST_LOAD_ABSENT_VARIABLE");
    }

    #[test]
    fn test_env_variable_name_load_try_from_success() {
        const NAME: EnvVariableName =
            consteval::literal!(EnvVariableName, "CMD_PROC_TEST_TRY_FROM_VARIABLE");
        unsafe { std::env::set_var(NAME.as_str(), "value") };
        let value: EnvVariableValue = NAME.load_try_from().unwrap();
        assert_eq!(value.as_str(), "value");
    }

    #[derive(Debug)]
    struct OnlyFoo;

    #[derive(Debug, thiserror::Error)]
    #[error("value was not foo")]
    struct NotFoo;

    impl TryFrom<String> for OnlyFoo {
        type Error = NotFoo;

        fn try_from(value: String) -> Result<Self, Self::Error> {
            if value == "foo" {
                Ok(Self)
            } else {
                Err(NotFoo)
            }
        }
    }

    #[test]
    fn test_env_variable_name_load_try_from_convert_error() {
        const NAME: EnvVariableName =
            consteval::literal!(EnvVariableName, "CMD_PROC_TEST_TRY_FROM_BAD_VARIABLE");
        unsafe { std::env::set_var(NAME.as_str(), "bar") };
        let error = NAME.load_try_from::<OnlyFoo>().unwrap_err();
        let EnvVariableLoadError::Convert { name, .. } = error else {
            panic!("expected Convert, got {error:?}");
        };
        assert_eq!(name.as_str(), "CMD_PROC_TEST_TRY_FROM_BAD_VARIABLE");
    }

    #[test]
    fn test_env_variable_name_parse() {
        let name: EnvVariableName = "HOME".parse().unwrap();
        assert_eq!(name.as_str(), "HOME");
    }

    #[test]
    fn test_env_variable_name_empty() {
        let result: Result<EnvVariableName, _> = "".parse();
        assert!(matches!(result, Err(EnvVariableNameError::Empty)));
    }

    #[test]
    fn test_env_variable_name_contains_equals() {
        let result: Result<EnvVariableName, _> = "FOO=BAR".parse();
        assert!(matches!(result, Err(EnvVariableNameError::ContainsEquals)));
    }

    #[tokio::test]
    async fn test_env_with_variable() {
        let name: EnvVariableName = "MY_VAR".parse().unwrap();
        let output = Command::new("sh")
            .arguments(["-c", "echo $MY_VAR"])
            .env(&name, "hello")
            .stdout_capture()
            .string()
            .await
            .unwrap();
        assert_eq!(output, "hello\n");
    }

    #[tokio::test]
    async fn test_stdin_bytes() {
        let output = Command::new("cat")
            .stdin_bytes(b"hello world".as_slice())
            .stdout_capture()
            .string()
            .await
            .unwrap();
        assert_eq!(output, "hello world");
    }

    #[tokio::test]
    async fn test_stdin_bytes_vec() {
        let output = Command::new("cat")
            .stdin_bytes(vec![104, 105])
            .stdout_capture()
            .string()
            .await
            .unwrap();
        assert_eq!(output, "hi");
    }

    #[tokio::test]
    async fn test_capture_all_success() {
        let result = Command::new("echo")
            .argument("hello")
            .stdout_capture()
            .stderr_capture()
            .run()
            .await
            .unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, b"hello\n");
        assert!(result.stderr.is_empty());
    }

    #[tokio::test]
    async fn test_capture_all_failure_with_stderr() {
        let result = Command::new("sh")
            .arguments(["-c", "echo error >&2; exit 1"])
            .stdout_capture()
            .stderr_capture()
            .accept_nonzero_exit()
            .run()
            .await
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(String::from_utf8(result.stderr).unwrap(), "error\n");
    }

    #[tokio::test]
    async fn test_capture_all_io_error() {
        let error = Command::new("./nonexistent")
            .stdout_capture()
            .stderr_capture()
            .run()
            .await
            .unwrap_err();
        let CommandError::Io(io_error) = error else {
            panic!("expected Io, got {error:?}");
        };
        assert_eq!(io_error.kind(), std::io::ErrorKind::NotFound);
    }

    #[tokio::test]
    async fn test_build() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let mut child = Command::new("cat")
            .build()
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();

        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(b"hello")
            .await
            .unwrap();
        drop(child.stdin.take());

        let mut output = String::new();
        child
            .stdout
            .as_mut()
            .unwrap()
            .read_to_string(&mut output)
            .await
            .unwrap();
        assert_eq!(output, "hello");

        let status = child.wait().await.unwrap();
        assert!(status.success());
    }

    #[tokio::test]
    async fn test_option() {
        let output = Command::new("echo")
            .option("-n", "hello")
            .stdout_capture()
            .string()
            .await
            .unwrap();
        assert_eq!(output, "hello");
    }

    #[tokio::test]
    async fn test_optional_option_some() {
        let output = Command::new("echo")
            .optional_option("-n", Some("hello"))
            .stdout_capture()
            .string()
            .await
            .unwrap();
        assert_eq!(output, "hello");
    }

    #[tokio::test]
    async fn test_optional_option_none() {
        let output = Command::new("echo")
            .optional_option("-n", None::<&str>)
            .argument("hello")
            .stdout_capture()
            .string()
            .await
            .unwrap();
        assert_eq!(output, "hello\n");
    }

    #[tokio::test]
    async fn test_optional_flag_true() {
        let output = Command::new("echo")
            .optional_flag(true, "-n")
            .argument("hello")
            .stdout_capture()
            .string()
            .await
            .unwrap();
        assert_eq!(output, "hello");
    }

    #[tokio::test]
    async fn test_optional_flag_false() {
        let output = Command::new("echo")
            .optional_flag(false, "-n")
            .argument("hello")
            .stdout_capture()
            .string()
            .await
            .unwrap();
        assert_eq!(output, "hello\n");
    }

    #[tokio::test]
    async fn test_stdout_null() {
        // stdout_null should discard output; command should still succeed
        Command::new("echo")
            .argument("hello")
            .stdout_null()
            .run()
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn test_stderr_null() {
        // stderr_null should discard stderr; command should still succeed
        Command::new("sh")
            .arguments(["-c", "echo error >&2"])
            .stderr_null()
            .run()
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn test_stdout_capture_stderr_null() {
        let output = Command::new("sh")
            .arguments(["-c", "echo out; echo err >&2"])
            .stdout_capture()
            .stderr_null()
            .string()
            .await
            .unwrap();
        assert_eq!(output, "out\n");
    }

    #[tokio::test]
    async fn test_accept_nonzero_exit_stdout() {
        let result = Command::new("sh")
            .arguments(["-c", "echo out; exit 42"])
            .stdout_capture()
            .accept_nonzero_exit()
            .run()
            .await
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"out\n");
    }

    #[tokio::test]
    async fn test_accept_nonzero_exit_capture_all() {
        let result = Command::new("sh")
            .arguments(["-c", "echo out; echo err >&2; exit 42"])
            .stdout_capture()
            .stderr_capture()
            .accept_nonzero_exit()
            .run()
            .await
            .unwrap();
        assert!(!result.status.success());
        assert_eq!(result.stdout, b"out\n");
        assert_eq!(result.stderr, b"err\n");
    }

    #[tokio::test]
    async fn test_stream_wait_without_reading() {
        let child = Command::new("yes").stdout_stream().spawn().unwrap();

        let error = child.wait().await.unwrap_err();
        let CommandError::ExitStatus(status) = error else {
            panic!("expected ExitStatus, got {error:?}");
        };
        assert_eq!(
            std::os::unix::process::ExitStatusExt::signal(&status),
            Some(13)
        );
    }

    #[tokio::test]
    async fn test_take_stdout_outlives_wait() {
        use tokio::io::AsyncReadExt;

        let child = Command::new("echo")
            .argument("hello")
            .stdout_stream()
            .spawn()
            .unwrap();

        let (mut stdout, child) = child.take_stdout();
        let output = child.wait().await.unwrap();
        let () = output.stdout;
        let () = output.stderr;

        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).await.unwrap();
        assert_eq!(bytes, b"hello\n");
    }
}
