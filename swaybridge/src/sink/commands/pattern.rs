/// Draw a moving bar fullscreen on an output, with no stream involved.
///
/// Isolates the display path: the same window and buffers the receiver
/// uses, filled locally instead of from the network.
#[derive(Debug, clap::Parser)]
pub struct App {
    /// Sway output on this sink to draw on (e.g. DP-1)
    #[clap(long)]
    output: crate::OutputName,

    /// Frames drawn per second
    #[clap(long, default_value_t = 60)]
    frame_rate: u32,
}

impl App {
    pub async fn run(self) -> Result<(), crate::Error> {
        Ok(crate::sink::pattern::run(&self.output, self.frame_rate)?)
    }
}
