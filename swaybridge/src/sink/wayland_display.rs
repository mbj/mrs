#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    RuntimeDir(#[from] crate::xdg::Error),
    #[error("Failed to read runtime directory")]
    ReadRuntimeDir(#[source] std::io::Error),
    #[error("Wayland display not found")]
    NotFound,
    #[error("Multiple Wayland displays found: {}", .0.join(", "))]
    Multiple(Vec<String>),
}

pub struct WaylandDisplay(String);

impl WaylandDisplay {
    pub fn from_runtime_dir() -> Result<Self, Error> {
        let runtime_dir = crate::xdg::runtime_dir()?;

        let mut sockets: Vec<String> = std::fs::read_dir(&runtime_dir)
            .map_err(Error::ReadRuntimeDir)?
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let name = entry.file_name();
                let name = name.to_str()?;

                if name.starts_with("wayland-") && !name.ends_with(".lock") {
                    Some(name.to_string())
                } else {
                    None
                }
            })
            .collect();

        match sockets.len() {
            0 => Err(Error::NotFound),
            1 => Ok(Self(sockets.remove(0))),
            _ => Err(Error::Multiple(sockets)),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for WaylandDisplay {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}
