/// Receive, decode and show the stream for one output, in the foreground.
///
/// The stream arrives on stdin, through the SSH session the source starts this
/// in. It ends when the source stops, which ends this too: no pty is needed to
/// carry a signal.
///
/// Sinks hold no configuration; everything comes from the source.
#[derive(Debug, clap::Parser)]
pub struct App {
    /// Sway output on this sink to display on (e.g. DP-1)
    output: crate::OutputName,
}

impl App {
    pub async fn run(self) -> Result<(), crate::Error> {
        println!(
            "Receiving {} on stdin, interrupt or close it to stop",
            self.output
        );

        crate::sink::receiver::run(&self.output)?;

        println!("stream ended, stopping");

        Ok(())
    }
}
