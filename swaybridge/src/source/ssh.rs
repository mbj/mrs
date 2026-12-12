pub(crate) const REMOTE_BIN_DIR: &str = ".local/bin";

pub(crate) const REMOTE_BIN: &str = ".local/bin/swaybridge";

/// Connection behaviour — multiplexing, persistence, user, port, jump hosts —
/// belongs to `~/.ssh/config`, so nothing is configured here.
pub(crate) struct Ssh {
    host: crate::Host,
}

impl Ssh {
    #[must_use]
    pub(crate) fn new(sink: &crate::config::Sink) -> Self {
        Self {
            host: sink.host.clone(),
        }
    }

    pub(crate) fn host(&self) -> &crate::Host {
        &self.host
    }

    /// sshd runs commands from the user's home directory, so a relative path
    /// addresses the binary without a remote `$HOME` lookup.
    #[must_use]
    pub(crate) fn swaybridge_command(&self) -> cmd_proc::Command {
        self.command().argument(REMOTE_BIN)
    }

    #[must_use]
    pub(crate) fn command(&self) -> cmd_proc::Command {
        cmd_proc::Command::new("ssh").argument(self.host.as_ssh())
    }

    #[must_use]
    pub(crate) fn scp_command(&self) -> cmd_proc::Command {
        cmd_proc::Command::new("scp")
    }
}

pub(crate) async fn output_with_stderr_inherit(
    command: cmd_proc::Command,
) -> Result<cmd_proc::Output<Vec<u8>, ()>, cmd_proc::CommandError> {
    command.stdout_capture().accept_nonzero_exit().run().await
}
