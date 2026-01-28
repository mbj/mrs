/// Execute a command on a sink over SSH
#[derive(Debug, clap::Parser)]
pub struct App {
    /// Declared sink to act on
    sink: crate::SinkName,

    /// Deploy the swaybridge binary before running
    #[clap(long)]
    seed: bool,

    #[clap(trailing_var_arg = true, required = true)]
    command: Vec<String>,
}

impl App {
    pub async fn run(self) -> Result<(), crate::Error> {
        let config = crate::Config::load_default()?;
        let ssh = crate::source::Ssh::new(config.sink(&self.sink)?);

        if self.seed {
            super::seed::run(&ssh).await?;
        }

        // The remote command's exit status is its own business.
        ssh.command()
            .arguments(&self.command)
            .accept_nonzero_exit()
            .run()
            .await?;

        Ok(())
    }
}
