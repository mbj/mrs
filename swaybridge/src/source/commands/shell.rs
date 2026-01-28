/// Open an SSH shell on a sink
#[derive(Debug, clap::Parser)]
pub struct App {
    /// Declared sink to act on
    sink: crate::SinkName,

    /// Deploy the swaybridge binary before opening the shell
    #[clap(long)]
    seed: bool,
}

impl App {
    pub async fn run(self) -> Result<(), crate::Error> {
        let config = crate::Config::load_default()?;
        let ssh = crate::source::Ssh::new(config.sink(&self.sink)?);

        if self.seed {
            super::seed::run(&ssh).await?;
        }

        // A shell exits with its last command's status, which is no failure.
        ssh.command().accept_nonzero_exit().run().await?;

        Ok(())
    }
}
