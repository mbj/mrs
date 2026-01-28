mod info;
mod pattern;
mod run_inline;

/// Commands to be run from the sink
#[derive(Debug, clap::Parser)]
pub struct App {
    #[clap(subcommand)]
    command: Command,
}

#[derive(Debug, clap::Parser)]
enum Command {
    Info(info::App),
    Pattern(pattern::App),
    RunInline(run_inline::App),
}

impl App {
    pub async fn run(self) -> Result<(), crate::Error> {
        match self.command {
            Command::Info(command) => command.run().await,
            Command::Pattern(command) => command.run().await,
            Command::RunInline(command) => command.run().await,
        }
    }
}
