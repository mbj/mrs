const SOURCE_SCHEME: &str = "source";
const SINK_SCHEME: &str = "sink";

/// Source and sink output names are separate namespaces and can collide — a
/// laptop may well have its own `DP-1` — so the scheme is required rather than
/// inferred. A `Sink` location resolves to whichever virtual output currently
/// serves that display, which is only known after assignment.
#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize)]
#[serde(try_from = "String")]
pub enum Location {
    Source(crate::OutputName),
    Sink(crate::OutputName),
}

impl Location {
    #[must_use]
    pub fn output(&self) -> &crate::OutputName {
        match self {
            Self::Source(output) | Self::Sink(output) => output,
        }
    }
}

impl std::fmt::Display for Location {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Source(output) => write!(formatter, "{SOURCE_SCHEME}:{output}"),
            Self::Sink(output) => write!(formatter, "{SINK_SCHEME}:{output}"),
        }
    }
}

impl std::str::FromStr for Location {
    type Err = LocationError;

    fn from_str(string: &str) -> Result<Self, Self::Err> {
        let (scheme, name) = string
            .split_once(':')
            .ok_or_else(|| LocationError::MissingScheme(string.to_string()))?;

        let output = name.parse().map_err(LocationError::Output)?;

        match scheme {
            SOURCE_SCHEME => Ok(Self::Source(output)),
            SINK_SCHEME => Ok(Self::Sink(output)),
            _ => Err(LocationError::UnknownScheme(scheme.to_string())),
        }
    }
}

impl TryFrom<String> for Location {
    type Error = LocationError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LocationError {
    #[error("Location {0:?} must be qualified as {SOURCE_SCHEME}:<name> or {SINK_SCHEME}:<name>")]
    MissingScheme(String),
    #[error("Location scheme {0:?} must be {SOURCE_SCHEME} or {SINK_SCHEME}")]
    UnknownScheme(String),
    #[error(transparent)]
    Output(crate::OutputNameError),
}

#[cfg(test)]
mod tests {
    fn parse(input: &str) -> super::Location {
        input.parse().unwrap()
    }

    #[test]
    fn test_source_location() {
        let reference = parse("source:eDP-1");

        assert_eq!(reference, super::Location::Source("eDP-1".parse().unwrap()));
        assert_eq!(reference.to_string(), "source:eDP-1");
    }

    #[test]
    fn test_sink_location() {
        let reference = parse("sink:DP-1");

        assert_eq!(reference, super::Location::Sink("DP-1".parse().unwrap()));
        assert_eq!(reference.to_string(), "sink:DP-1");
    }

    #[test]
    fn test_same_name_differs_by_scheme() {
        assert_ne!(parse("source:DP-1"), parse("sink:DP-1"));
    }

    #[test]
    fn test_rejects_unqualified() {
        assert!(matches!(
            "eDP-1".parse::<super::Location>(),
            Err(super::LocationError::MissingScheme(_))
        ));
    }

    #[test]
    fn test_rejects_unknown_scheme() {
        assert!(matches!(
            "laptop:eDP-1".parse::<super::Location>(),
            Err(super::LocationError::UnknownScheme(_))
        ));
    }

    #[test]
    fn test_rejects_empty_name() {
        assert!(matches!(
            "source:".parse::<super::Location>(),
            Err(super::LocationError::Output(_))
        ));
    }
}
