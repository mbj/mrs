/// Deploy the swaybridge binary to a sink
#[derive(Debug, clap::Parser)]
pub struct App {
    /// Declared sink to act on
    sink: crate::SinkName,
}

impl App {
    pub async fn run(self) -> Result<(), crate::Error> {
        let config = crate::Config::load_default()?;

        run(&crate::source::Ssh::new(config.sink(&self.sink)?)).await
    }
}

/// Paths are relative because sshd runs commands from the user's home directory.
pub(in crate::source::commands) async fn run(ssh: &crate::source::Ssh) -> Result<(), crate::Error> {
    let current_exe = std::env::current_exe().map_err(crate::Error::CurrentExeNotFound)?;

    ssh.command()
        .argument("mkdir")
        .argument("--parents")
        .argument(crate::source::REMOTE_BIN_DIR)
        .run()
        .await?;

    let temporary = crate::source::output_with_stderr_inherit(
        ssh.command()
            .argument("mktemp")
            .argument(format!("--tmpdir={}", crate::source::REMOTE_BIN_DIR))
            .argument("swaybridge.tmp.XXXXXX"),
    )
    .await?;

    if !temporary.status.success() {
        return Err(crate::Error::SshFailed(temporary.status));
    }

    let temporary_path = std::str::from_utf8(&temporary.stdout)
        .map_err(crate::Error::RemotePathNotUtf8)?
        .trim()
        .to_string();

    ssh.scp_command()
        .argument(&current_exe)
        .argument(format!("{}:{temporary_path}", ssh.host().as_ssh()))
        .run()
        .await?;

    ssh.command()
        .argument("chmod")
        .argument("--changes")
        .argument("--")
        .argument("u+x")
        .argument(&temporary_path)
        .run()
        .await?;

    ssh.command()
        .argument("mv")
        .argument("--force")
        .argument(&temporary_path)
        .argument(crate::source::REMOTE_BIN)
        .run()
        .await?;

    println!("Deployed swaybridge to {}", ssh.host());

    Ok(())
}
