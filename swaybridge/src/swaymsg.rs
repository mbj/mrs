#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Command(#[from] cmd_proc::CommandError),
    #[error("swaymsg exited with {0}")]
    Exit(std::process::ExitStatus),
    #[error("Failed to parse swaymsg output")]
    Parse(#[source] serde_json::Error),
}

pub(crate) async fn run(command: cmd_proc::Command) -> Result<Vec<u8>, Error> {
    let output = command
        .stdout_capture()
        .stderr_capture()
        .accept_nonzero_exit()
        .run()
        .await?;

    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(Error::Exit(output.status))
    }
}

pub(crate) async fn json<T: serde::de::DeserializeOwned>(
    command: cmd_proc::Command,
) -> Result<T, Error> {
    serde_json::from_slice(&run(command).await?).map_err(Error::Parse)
}
