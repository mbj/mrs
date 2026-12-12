/// List this sink's Sway outputs
///
/// Sinks hold no configuration, so this reports only what Sway knows. `--json`
/// is the interface `source setup-displays` reads to mirror these displays.
#[derive(Debug, clap::Parser)]
pub struct App {
    /// Output JSON for machine parsing
    #[clap(long)]
    json: bool,
}

impl App {
    pub async fn run(self) -> Result<(), crate::Error> {
        let outputs = crate::sink::SwaySocket::find().await?.get_outputs().await?;

        if self.json {
            return print_json(&outputs);
        }

        let mut table = comfy_table::Table::new();

        table
            .load_preset(comfy_table::presets::NOTHING)
            .set_content_arrangement(comfy_table::ContentArrangement::Dynamic)
            .set_header(vec!["output", "mode", "transform", "logical"]);

        for output in &outputs {
            let (mode, logical) = match &output.current_mode {
                Some(mode) => {
                    let (width, height) = output.transform.logical_size(mode.width, mode.height);
                    (mode.to_string(), format!("{width}x{height}"))
                }
                None => ("(no mode)".to_string(), String::new()),
            };

            table.add_row(vec![
                output.name.to_string(),
                mode,
                output.transform.to_string(),
                logical,
            ]);
        }

        println!("{table}");

        Ok(())
    }
}

fn print_json(outputs: &[crate::sink::Output]) -> Result<(), crate::Error> {
    let outputs: Vec<JsonOutput> = outputs
        .iter()
        .filter_map(|output| {
            let mode = output.current_mode?;

            Some(JsonOutput {
                name: output.name.clone(),
                width: mode.width,
                height: mode.height,
                refresh: Some(mode.refresh),
                transform: output.transform,
            })
        })
        .collect();

    let json =
        serde_json::to_string(&JsonInfo { outputs }).map_err(crate::Error::SinkInfoSerialize)?;

    println!("{json}");

    Ok(())
}

#[derive(serde::Serialize)]
struct JsonInfo {
    outputs: Vec<JsonOutput>,
}

#[derive(serde::Serialize)]
struct JsonOutput {
    name: crate::OutputName,
    width: u32,
    height: u32,
    refresh: Option<u32>,
    transform: crate::Transform,
}
