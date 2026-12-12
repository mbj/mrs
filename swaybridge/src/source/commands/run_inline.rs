const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(200);

/// Bring up one display, with both ends in the foreground.
///
/// The capture runs here and the receiver runs on the sink, held open by the SSH
/// connection. Nothing survives this command: interrupting it, or either end
/// exiting, takes the whole pair down.
///
/// The stream travels over the SSH session's stdin. Its closing — on exit, or
/// on an interrupt killing this process — is what stops the sink, so no pty is
/// needed to carry a signal across.
#[derive(Debug, clap::Parser)]
pub struct App {
    /// Declared sink to stream to
    sink: crate::SinkName,

    /// Sink display to stream to (e.g. DP-1)
    output: crate::OutputName,

    /// Stream a moving test pattern instead of the captured output
    ///
    /// Tells capture problems apart from everything after it.
    #[clap(long)]
    test_pattern: bool,
}

impl App {
    pub async fn run(self) -> Result<(), crate::Error> {
        let config = crate::Config::load_default()?;
        let sink = config.sink(&self.sink)?;
        let source =
            crate::source::assignment::for_display(&config, &self.sink, &self.output).await?;

        let picture = if self.test_pattern {
            crate::source::sender::Picture::TestPattern
        } else {
            crate::source::sender::Picture::Capture(source.clone())
        };

        let mut command = crate::source::Ssh::new(sink)
            .swaybridge_command()
            .argument("sink")
            .argument("run-inline")
            .argument(self.output.as_str())
            .build();

        // A plain blocking pipe for the sender's plain thread. Both ends are
        // close-on-exec, so SSH inherits only the read end, as its stdin.
        let (stdin, stream) = std::io::pipe().map_err(crate::Error::Pipe)?;

        command.stdin(stdin);

        // PDEATHSIG covers SSH itself, so an interrupt leaves nothing behind.
        //
        // SAFETY: runs in the forked child before exec, where only
        // async-signal-safe calls are allowed; this is a single prctl syscall
        // that allocates nothing and takes no locks.
        unsafe {
            command.pre_exec(|| {
                rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::HUP))
                    .map_err(std::io::Error::from)
            });
        }

        let mut receiver = command.spawn().map_err(command_error)?;

        // Closes this process's copy of the read end, so the stream breaks when
        // SSH exits instead of filling a pipe nobody reads.
        drop(command);

        // A plain thread rather than a blocking task: tokio waits for those at
        // shutdown, and capture can wait for the screen to change forever. The
        // sender only ever ends on error.
        let sender = std::thread::spawn(move || crate::source::sender::run(stream, &picture));

        println!("Capturing {source} to {}:{}", self.sink, self.output);

        println!("Streaming. Interrupt to stop.");

        loop {
            if sender.is_finished() {
                return Ok(sender.join().unwrap()?);
            }

            if let Some(status) = receiver.try_wait().map_err(command_error)? {
                println!("Receiver exited with {status}");
                return Ok(());
            }

            tokio::time::sleep(POLL_INTERVAL).await;
        }
    }
}

fn command_error(error: std::io::Error) -> crate::Error {
    crate::Error::Command(cmd_proc::CommandError::Io(error))
}
