use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    RuntimeDir(#[from] crate::xdg::Error),
    #[error("Failed to read runtime directory")]
    ReadRuntimeDir(#[source] std::io::Error),
    #[error("Sway IPC socket not found")]
    NotFound,
    #[error("Multiple Sway IPC sockets found: {}", display_paths(.0))]
    Multiple(Vec<PathBuf>),
    #[error(transparent)]
    Swaymsg(#[from] crate::swaymsg::Error),
}

fn display_paths(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

pub struct SwaySocket(PathBuf);

impl SwaySocket {
    pub async fn find() -> Result<Self, Error> {
        let runtime_dir = crate::xdg::runtime_dir()?;

        let sockets: Vec<PathBuf> = std::fs::read_dir(&runtime_dir)
            .map_err(Error::ReadRuntimeDir)?
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let name = entry.file_name();
                let name = name.to_str()?;

                if name.starts_with("sway-ipc.") && name.ends_with(".sock") {
                    Some(entry.path())
                } else {
                    None
                }
            })
            .collect();

        let mut active_sockets: Vec<PathBuf> = Vec::new();

        for path in sockets {
            if is_active_socket(&path).await {
                active_sockets.push(path);
            }
        }

        match active_sockets.len() {
            0 => Err(Error::NotFound),
            1 => Ok(Self(active_sockets.remove(0))),
            _ => Err(Error::Multiple(active_sockets)),
        }
    }

    #[must_use]
    pub fn swaymsg_command(&self) -> cmd_proc::Command {
        cmd_proc::Command::new("swaymsg")
            .argument("--socket")
            .argument(&self.0)
    }

    pub async fn get_outputs(&self) -> Result<Vec<Output>, Error> {
        let entries: Vec<SwaymsgOutput> = crate::swaymsg::json(
            self.swaymsg_command()
                .argument("--type")
                .argument("get_outputs")
                .argument("--raw"),
        )
        .await?;

        Ok(entries
            .into_iter()
            .map(|entry| Output {
                name: entry.name,
                current_mode: entry.current_mode.map(|mode| Mode {
                    width: mode.width,
                    height: mode.height,
                    refresh: mode.refresh,
                }),
                transform: entry.transform,
            })
            .collect())
    }
}

pub struct Output {
    pub name: crate::OutputName,
    pub current_mode: Option<Mode>,
    pub transform: crate::Transform,
}

#[derive(Clone, Copy)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    /// Refresh rate in millihertz (e.g. 60000 = 60Hz).
    pub refresh: u32,
}

impl Mode {
    #[must_use]
    pub fn refresh_hz(&self) -> f64 {
        f64::from(self.refresh) / 1000.0
    }
}

impl std::fmt::Display for Mode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{}x{}@{:.3}Hz",
            self.width,
            self.height,
            self.refresh_hz(),
        )
    }
}

#[derive(serde::Deserialize)]
struct SwaymsgOutput {
    name: crate::OutputName,
    current_mode: Option<SwaymsgMode>,
    transform: crate::Transform,
}

#[derive(serde::Deserialize)]
struct SwaymsgMode {
    width: u32,
    height: u32,
    refresh: u32,
}

async fn is_active_socket(path: &std::path::Path) -> bool {
    cmd_proc::Command::new("swaymsg")
        .argument("--socket")
        .argument(path)
        .argument("--type")
        .argument("get_version")
        .stdout_null()
        .stderr_null()
        .accept_nonzero_exit()
        .run()
        .await
        .is_ok_and(|output| output.status.success())
}
