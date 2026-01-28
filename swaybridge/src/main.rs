use clap::Parser;

#[derive(Debug, clap::Parser)]
struct App {
    #[clap(subcommand)]
    command: Command,
}

#[derive(Debug, clap::Parser)]
enum Command {
    Sink(swaybridge::sink::commands::App),
    Source(swaybridge::source::commands::App),
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    match run().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            // Returning Result from main would render this with Debug, hiding
            // every message the error types define.
            eprintln!("error: {error}");

            let mut source = std::error::Error::source(&error);

            while let Some(error) = source {
                eprintln!("  caused by: {error}");
                source = error.source();
            }

            std::process::ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), swaybridge::Error> {
    match App::parse().command {
        Command::Sink(command) => command.run().await,
        Command::Source(command) => command.run().await,
    }
}
