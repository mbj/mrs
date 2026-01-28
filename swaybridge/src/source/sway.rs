use std::collections::BTreeSet;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Swaymsg(#[from] crate::swaymsg::Error),
    #[error("Virtual output did not appear after create_output")]
    VirtualOutputNotCreated,
}

/// The source talks to Sway over the inherited `$SWAYSOCK`, unlike the sink,
/// which must locate a socket explicitly because the SSH environment has none.
pub(crate) async fn output_names() -> Result<BTreeSet<crate::OutputName>, Error> {
    Ok(outputs()
        .await?
        .into_iter()
        .map(|output| output.name)
        .collect())
}

const HEADLESS_PREFIX: &str = "HEADLESS-";

/// The order is what makes assignment reproducible: Sway's counter only ever
/// increases, so sorting by it gives a stable sequence that `setup-displays` and
/// `run-inline` both derive the same pairing from.
pub(crate) async fn headless_outputs() -> Result<Vec<crate::OutputName>, Error> {
    let mut outputs: Vec<(u64, crate::OutputName)> = output_names()
        .await?
        .into_iter()
        .filter_map(|name| headless_index(&name).map(|index| (index, name)))
        .collect();

    outputs.sort_unstable();

    Ok(outputs.into_iter().map(|(_index, name)| name).collect())
}

#[must_use]
pub(crate) fn headless_index(name: &crate::OutputName) -> Option<u64> {
    name.as_str().strip_prefix(HEADLESS_PREFIX)?.parse().ok()
}

/// The name cannot be requested: wlroots assigns `HEADLESS-<n>` from a counter
/// that never reuses a number, so the new output is identified by diffing.
pub(crate) async fn create_output() -> Result<crate::OutputName, Error> {
    let before = output_names().await?;

    crate::swaymsg::run(cmd_proc::Command::new("swaymsg").argument("create_output")).await?;

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);

    loop {
        let mut created = output_names()
            .await?
            .into_iter()
            .filter(|name| !before.contains(name));

        if let Some(name) = created.next() {
            return Ok(name);
        }

        if std::time::Instant::now() >= deadline {
            return Err(Error::VirtualOutputNotCreated);
        }

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

pub(crate) async fn unplug(name: &crate::OutputName) -> Result<(), Error> {
    crate::swaymsg::run(
        cmd_proc::Command::new("swaymsg").argument(format!("output {name} unplug")),
    )
    .await?;

    Ok(())
}

pub(crate) async fn apply(commands: &[String]) -> Result<(), Error> {
    if commands.is_empty() {
        return Ok(());
    }

    crate::swaymsg::run(cmd_proc::Command::new("swaymsg").argument(commands.join("; "))).await?;

    Ok(())
}

pub(crate) async fn output_rects()
-> Result<std::collections::BTreeMap<crate::OutputName, crate::source::layout::Rect>, Error> {
    Ok(outputs()
        .await?
        .into_iter()
        .map(|output| (output.name, output.rect))
        .collect())
}

async fn outputs() -> Result<Vec<Output>, Error> {
    Ok(crate::swaymsg::json(
        cmd_proc::Command::new("swaymsg")
            .argument("--raw")
            .argument("--type")
            .argument("get_outputs"),
    )
    .await?)
}

#[derive(Debug, serde::Deserialize)]
struct Output {
    name: crate::OutputName,
    rect: crate::source::layout::Rect,
}
