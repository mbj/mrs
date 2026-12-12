#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Sway(#[from] crate::source::sway::Error),
    #[error(
        "{existing} headless output(s) exist but {needed} connection(s) are configured; run `swaybridge source setup-displays`"
    )]
    HeadlessOutputMismatch { existing: usize, needed: usize },
    #[error("No connection configured for {sink}:{output}")]
    DisplayNotConfigured {
        sink: crate::SinkName,
        output: crate::OutputName,
    },
}

/// Virtual outputs are unnamed in config, so the pairing is positional: the
/// headless outputs in Sway's assignment order line up with the connections in
/// configuration order. Both `setup-displays` and `run-inline` derive it the
/// same way, which is why no state has to be recorded anywhere.
///
/// Fails unless the counts match, which means `setup-displays` has not been run
/// since the configuration last changed.
pub(crate) async fn assign(
    config: &crate::Config,
) -> Result<Vec<(&crate::config::Connection, crate::OutputName)>, Error> {
    let headless = crate::source::sway::headless_outputs().await?;

    if headless.len() != config.connections.len() {
        return Err(Error::HeadlessOutputMismatch {
            existing: headless.len(),
            needed: config.connections.len(),
        });
    }

    Ok(config.connections.iter().zip(headless).collect())
}

pub(crate) async fn for_display(
    config: &crate::Config,
    sink: &crate::SinkName,
    output: &crate::OutputName,
) -> Result<crate::OutputName, Error> {
    let not_configured = || Error::DisplayNotConfigured {
        sink: sink.clone(),
        output: output.clone(),
    };

    // Checked before assigning, so an unknown display is reported as such even
    // when the virtual outputs are out of date too.
    config
        .position_of_display(sink, output)
        .ok_or_else(not_configured)?;

    assign(config)
        .await?
        .into_iter()
        .find(|(connection, _virtual_output)| {
            &connection.sink.name == sink && &connection.sink.output == output
        })
        .map(|(_connection, virtual_output)| virtual_output)
        .ok_or_else(not_configured)
}
