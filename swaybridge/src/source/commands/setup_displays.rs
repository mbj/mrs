use std::collections::BTreeMap;

/// Reconcile the source's virtual outputs with the configured connections.
///
/// Creates missing headless outputs, destroys excess ones, then queries each
/// sink for the exact size its displays present and configures the matching
/// source outputs to mirror them, positioning the whole layout in one Sway
/// round trip.
///
/// This is deliberately not selective: the configuration is the desired state,
/// so the whole layout is applied at once rather than output by output.
#[derive(Debug, clap::Parser)]
pub struct App {
    /// Report what would change without applying it
    #[clap(long)]
    dry_run: bool,
}

impl App {
    pub async fn run(self) -> Result<(), crate::Error> {
        let config = crate::Config::load_default()?;

        reconcile_count(&config, self.dry_run).await?;

        if self.dry_run
            && crate::source::sway::headless_outputs().await?.len() != config.connections.len()
        {
            println!("Dry run: skipping configuration until the outputs exist.");
            return Ok(());
        }

        let assignment = crate::source::assignment::assign(&config).await?;
        let mut sinks: BTreeMap<&crate::SinkName, crate::source::SinkInfo> = BTreeMap::new();
        let mut placements = Vec::new();
        let mut modes = Vec::new();

        for (connection, virtual_output) in &assignment {
            let sink_name = &connection.sink.name;

            let info = match sinks.entry(sink_name) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    println!("Querying {sink_name}...");

                    let ssh = crate::source::Ssh::new(config.sink(sink_name)?);

                    entry.insert(crate::source::SinkInfo::query(&ssh).await?)
                }
            };

            let mode = info
                .find_output(&connection.sink.output)?
                .mirrored_mode(connection.refresh);

            println!(
                "{virtual_output} <- {sink_name}:{} {mode}",
                connection.sink.output
            );

            placements.push(crate::source::layout::Placement {
                output: virtual_output.clone(),
                width: mode.width,
                height: mode.height,
                relative: resolve_placement(connection, &assignment)?,
            });

            modes.push((virtual_output.clone(), mode, connection));
        }

        let positions = crate::source::layout::resolve(
            &crate::source::sway::output_rects().await?,
            &placements,
        )?;

        let mut commands = Vec::new();

        for ((output, mode, connection), (_output, rect)) in modes.iter().zip(&positions) {
            commands.push(format!("output {output} enable"));
            commands.push(format!("output {output} mode {mode}"));
            commands.push(format!("output {output} position {} {}", rect.x, rect.y));

            if let Some(scale) = connection.scale {
                commands.push(format!("output {output} scale {scale}"));
            }

            if let Some(transform) = connection.transform {
                commands.push(format!("output {output} transform {transform}"));
            }
        }

        if self.dry_run {
            for command in &commands {
                println!("Would run: swaymsg {command:?}");
            }

            return Ok(());
        }

        crate::source::sway::apply(&commands).await?;

        println!("Configured {} output(s).", placements.len());

        Ok(())
    }
}

/// Excess outputs are removed highest-number first, which leaves the lower ones
/// — and therefore the existing pairings — undisturbed.
async fn reconcile_count(config: &crate::Config, dry_run: bool) -> Result<(), crate::Error> {
    let existing = crate::source::sway::headless_outputs().await?;
    let needed = config.connections.len();

    for name in existing.iter().skip(needed).rev() {
        if dry_run {
            println!("Would unplug excess {name}");
        } else {
            println!("Unplugging excess {name}");
            crate::source::sway::unplug(name).await?;
        }
    }

    for _ in existing.len()..needed {
        if dry_run {
            println!("Would create a virtual output");
        } else {
            println!("Created {}", crate::source::sway::create_output().await?);
        }
    }

    Ok(())
}

/// A `Source` location names a local output and is used verbatim; a `Sink`
/// location names a display and resolves to whichever virtual output the current
/// assignment gave it, which is why this runs after assignment rather than at
/// load time.
fn resolve_placement(
    connection: &crate::config::Connection,
    assignment: &[(&crate::config::Connection, crate::OutputName)],
) -> Result<Option<(crate::config::Edge, crate::OutputName)>, crate::Error> {
    let Some(relative) = &connection.relative else {
        return Ok(None);
    };

    let (edge, location) = relative.placement()?;

    let output = match location {
        crate::Location::Source(output) => output.clone(),
        crate::Location::Sink(output) => {
            let mut matches = assignment
                .iter()
                .filter(|(candidate, _virtual_output)| &candidate.sink.output == output)
                .map(|(_candidate, virtual_output)| virtual_output.clone());

            let resolved = matches
                .next()
                .ok_or_else(|| crate::Error::OutputNotFoundOnSink(output.clone()))?;

            if matches.next().is_some() {
                return Err(crate::Error::AmbiguousPlacementLocation(location.clone()));
            }

            resolved
        }
    };

    Ok(Some((edge, output)))
}
