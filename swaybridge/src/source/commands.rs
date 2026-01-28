mod exec;
mod run_inline;
mod seed;
mod setup_displays;
mod shell;

/// Commands to be run from the source
#[derive(Debug, clap::Parser)]
pub struct App {
    #[clap(subcommand)]
    command: Command,
}

#[derive(Debug, clap::Parser)]
enum Command {
    Exec(exec::App),
    RunInline(run_inline::App),
    Seed(seed::App),
    SetupDisplays(setup_displays::App),
    Shell(shell::App),
}

impl App {
    pub async fn run(self) -> Result<(), crate::Error> {
        match self.command {
            Command::Exec(command) => command.run().await,
            Command::RunInline(command) => command.run().await,
            Command::Seed(command) => command.run().await,
            Command::SetupDisplays(command) => command.run().await,
            Command::Shell(command) => command.run().await,
        }
    }
}
