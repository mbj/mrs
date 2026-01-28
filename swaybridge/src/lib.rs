pub mod config;
mod geometry;
mod host;
mod location;
mod mode;
mod output_name;
mod shm;
mod sink_name;
mod swaymsg;
mod timing;
mod transform;
pub mod transport;
mod widen;
mod xdg;

pub mod sink;
pub mod source;

pub use config::{Config, ConfigError};
pub use host::{Host, HostError};
pub use location::{Location, LocationError};
pub use mode::{Mode, ModeError};
pub use output_name::{OutputName, OutputNameError};
pub use sink_name::{SinkName, SinkNameError};
pub use transform::Transform;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Command(#[from] cmd_proc::CommandError),
    #[error(transparent)]
    Sway(#[from] source::sway::Error),
    #[error(transparent)]
    SwaySocket(#[from] sink::sway_socket::Error),
    #[error(transparent)]
    Assignment(#[from] source::assignment::Error),
    #[error(transparent)]
    Layout(#[from] source::layout::Error),
    #[error(transparent)]
    SinkInfo(#[from] source::sink_info::Error),
    #[error(transparent)]
    Display(#[from] sink::display::Error),
    #[error(transparent)]
    Receiver(#[from] sink::receiver::Error),
    #[error(transparent)]
    Sender(#[from] source::sender::Error),
    #[error("Output {0} not found on sink")]
    OutputNotFoundOnSink(OutputName),
    #[error("Placement location {0} matches displays on more than one sink")]
    AmbiguousPlacementLocation(Location),
    #[error("Cannot determine current executable path")]
    CurrentExeNotFound(#[source] std::io::Error),
    #[error("SSH command failed with {0}")]
    SshFailed(std::process::ExitStatus),
    #[error("Remote path is not valid UTF-8")]
    RemotePathNotUtf8(#[source] std::str::Utf8Error),
    #[error("Failed to serialize sink info")]
    SinkInfoSerialize(#[source] serde_json::Error),
    #[error("Cannot create the pipe into the SSH session")]
    Pipe(#[source] std::io::Error),
}
