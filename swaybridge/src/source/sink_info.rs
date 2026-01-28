#[derive(Debug, serde::Deserialize)]
pub(crate) struct SinkInfo {
    pub(crate) outputs: Vec<SinkOutput>,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub(crate) struct SinkOutput {
    pub(crate) name: crate::OutputName,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Refresh rate in millihertz, absent when the output has no current mode.
    pub(crate) refresh: Option<u32>,
    pub(crate) transform: crate::Transform,
}

impl SinkOutput {
    /// Rotation is resolved here: a `270`-transformed 1920x1080 panel presents a
    /// 1080x1920 surface, so that is what the source must produce.
    ///
    /// `refresh` overrides the sink's rate. The size must match to fill the
    /// screen, but the rate need not: a slower source output simply produces
    /// fewer frames for the sink to repeat.
    #[must_use]
    pub(crate) fn mirrored_mode(&self, refresh: Option<f64>) -> crate::Mode {
        let (width, height) = self.transform.logical_size(self.width, self.height);

        crate::Mode {
            width,
            height,
            refresh: refresh
                .map(|hertz| (hertz * 1000.0).round() as u32)
                .or(self.refresh),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Command(#[from] cmd_proc::CommandError),
    #[error("SSH command failed with {0}")]
    SshFailed(std::process::ExitStatus),
    #[error("Failed to parse sink info")]
    Parse(#[source] serde_json::Error),
    #[error("Output {0} not found on sink")]
    OutputNotFound(crate::OutputName),
}

impl SinkInfo {
    pub(crate) async fn query(ssh: &crate::source::Ssh) -> Result<Self, Error> {
        let output = crate::source::output_with_stderr_inherit(
            ssh.swaybridge_command()
                .argument("sink")
                .argument("info")
                .argument("--json"),
        )
        .await?;

        if !output.status.success() {
            return Err(Error::SshFailed(output.status));
        }

        serde_json::from_slice(&output.stdout).map_err(Error::Parse)
    }

    pub(crate) fn find_output(&self, name: &crate::OutputName) -> Result<&SinkOutput, Error> {
        self.outputs
            .iter()
            .find(|output| &output.name == name)
            .ok_or_else(|| Error::OutputNotFound(name.clone()))
    }
}

#[cfg(test)]
mod tests {
    fn info(json: &str) -> super::SinkInfo {
        serde_json::from_str(json).unwrap()
    }

    const OUTPUTS: &str = r#"{"outputs":[
        {"name":"DP-1","width":1920,"height":1080,"refresh":60000,"transform":"normal"},
        {"name":"DP-3","width":1920,"height":1080,"refresh":60000,"transform":"270"}
    ]}"#;

    #[test]
    fn test_mirrors_landscape_display() {
        let mode = info(OUTPUTS)
            .find_output(&"DP-1".parse().unwrap())
            .unwrap()
            .mirrored_mode(None);

        assert_eq!(mode.to_string(), "1920x1080@60Hz");
    }

    #[test]
    fn test_mirrors_rotated_display_as_portrait() {
        let mode = info(OUTPUTS)
            .find_output(&"DP-3".parse().unwrap())
            .unwrap()
            .mirrored_mode(None);

        assert_eq!(mode.to_string(), "1080x1920@60Hz");
    }

    #[test]
    fn test_refresh_override_keeps_the_size() {
        let mode = info(OUTPUTS)
            .find_output(&"DP-3".parse().unwrap())
            .unwrap()
            .mirrored_mode(Some(30.0));

        assert_eq!(mode.to_string(), "1080x1920@30Hz");
    }

    #[test]
    fn test_missing_output_is_reported() {
        assert!(matches!(
            info(OUTPUTS).find_output(&"DP-9".parse().unwrap()),
            Err(super::Error::OutputNotFound(_))
        ));
    }

    #[test]
    fn test_output_without_mode_has_no_refresh() {
        let info = info(
            r#"{"outputs":[{"name":"DP-1","width":1920,"height":1080,"refresh":null,"transform":"normal"}]}"#,
        );

        assert_eq!(
            info.find_output(&"DP-1".parse().unwrap())
                .unwrap()
                .mirrored_mode(None)
                .to_string(),
            "1920x1080"
        );
    }
}
