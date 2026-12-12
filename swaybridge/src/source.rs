mod capture;
pub mod commands;
pub mod sender;

pub mod assignment;
mod encoder;
pub mod layout;
pub mod sink_info;
mod ssh;
pub mod sway;
mod test_pattern;

pub(crate) use sink_info::SinkInfo;
pub(crate) use ssh::{REMOTE_BIN, REMOTE_BIN_DIR, Ssh, output_with_stderr_inherit};
