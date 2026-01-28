use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Cannot determine runtime directory: XDG_RUNTIME_DIR is not an absolute path")]
    RuntimeDirNotFound,
    #[error(
        "Cannot determine config directory: neither XDG_CONFIG_HOME nor HOME is an absolute path"
    )]
    ConfigDirNotFound,
    #[error("Failed to read the environment")]
    Environment(#[source] cmd_proc::EnvVariableReadError),
}

const XDG_RUNTIME_DIR: cmd_proc::EnvVariableName =
    cmd_proc::EnvVariableName::from_static_or_panic("XDG_RUNTIME_DIR");

const XDG_CONFIG_HOME: cmd_proc::EnvVariableName =
    cmd_proc::EnvVariableName::from_static_or_panic("XDG_CONFIG_HOME");

const HOME: cmd_proc::EnvVariableName = cmd_proc::EnvVariableName::from_static_or_panic("HOME");

/// No default, unlike `config_dir`: the specification defines none, and without
/// it there is no session to find.
pub(crate) fn runtime_dir() -> Result<PathBuf, Error> {
    absolute(&XDG_RUNTIME_DIR)?.ok_or(Error::RuntimeDirNotFound)
}

pub(crate) fn config_dir() -> Result<PathBuf, Error> {
    if let Some(path) = absolute(&XDG_CONFIG_HOME)? {
        return Ok(path);
    }

    absolute(&HOME)?
        .map(|home| home.join(".config"))
        .ok_or(Error::ConfigDirNotFound)
}

/// The specification declares relative values invalid, to be ignored as if
/// unset. A value that is not Unicode is an error rather than ignored.
fn absolute(name: &cmd_proc::EnvVariableName) -> Result<Option<PathBuf>, Error> {
    match name.read() {
        Ok(value) => {
            let path = PathBuf::from(value.as_str());
            Ok(path.is_absolute().then_some(path))
        }
        Err(cmd_proc::EnvVariableReadError::NotPresent { .. }) => Ok(None),
        Err(error) => Err(Error::Environment(error)),
    }
}
