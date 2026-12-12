#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    /// Refresh rate in millihertz, mirroring Sway's own IPC representation.
    pub refresh: Option<u32>,
}

impl std::fmt::Display for Mode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}x{}", self.width, self.height)?;

        if let Some(refresh) = self.refresh {
            write!(formatter, "@{}Hz", f64::from(refresh) / 1000.0)?;
        }

        Ok(())
    }
}

impl std::str::FromStr for Mode {
    type Err = ModeError;

    fn from_str(string: &str) -> Result<Self, Self::Err> {
        let (resolution, refresh) = match string.split_once('@') {
            Some((resolution, refresh)) => (resolution, Some(refresh)),
            None => (string, None),
        };

        let (width, height) = resolution
            .split_once('x')
            .ok_or_else(|| ModeError::Malformed(string.to_string()))?;

        let refresh = refresh
            .map(|refresh| {
                refresh
                    .trim_end_matches("Hz")
                    .trim_end_matches("hz")
                    .parse::<f64>()
                    .ok()
                    .filter(|refresh| refresh.is_finite() && *refresh > 0.0)
                    .map(|refresh| (refresh * 1000.0).round() as u32)
                    .ok_or_else(|| ModeError::Refresh(string.to_string()))
            })
            .transpose()?;

        Ok(Self {
            width: width
                .parse()
                .map_err(|_| ModeError::Malformed(string.to_string()))?,
            height: height
                .parse()
                .map_err(|_| ModeError::Malformed(string.to_string()))?,
            refresh,
        })
    }
}

impl TryFrom<String> for Mode {
    type Error = ModeError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ModeError {
    #[error("Mode {0:?} must be <width>x<height>[@<refresh>Hz]")]
    Malformed(String),
    #[error("Mode {0:?} has an invalid refresh rate")]
    Refresh(String),
}

#[cfg(test)]
mod tests {
    fn parse(input: &str) -> super::Mode {
        input.parse().unwrap()
    }

    #[test]
    fn test_resolution_only() {
        let mode = parse("2560x1440");

        assert_eq!((mode.width, mode.height, mode.refresh), (2560, 1440, None));
        assert_eq!(mode.to_string(), "2560x1440");
    }

    #[test]
    fn test_with_refresh() {
        let mode = parse("2560x1440@60Hz");

        assert_eq!(mode.refresh, Some(60_000));
        assert_eq!(mode.to_string(), "2560x1440@60Hz");
    }

    #[test]
    fn test_fractional_refresh_round_trips() {
        let mode = parse("1920x1080@59.951Hz");

        assert_eq!(mode.refresh, Some(59_951));
        assert_eq!(mode.to_string(), "1920x1080@59.951Hz");
    }

    #[test]
    fn test_refresh_without_hz_suffix() {
        assert_eq!(parse("1920x1080@60").refresh, Some(60_000));
    }

    #[test]
    fn test_rejects_missing_separator() {
        assert!("2560-1440".parse::<super::Mode>().is_err());
    }

    #[test]
    fn test_rejects_zero_refresh() {
        assert!("2560x1440@0Hz".parse::<super::Mode>().is_err());
    }

    #[test]
    fn test_rejects_non_numeric() {
        assert!("wide x tall".parse::<super::Mode>().is_err());
    }
}
