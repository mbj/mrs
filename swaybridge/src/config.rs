use std::collections::BTreeSet;

use crate::{OutputName, SinkName};

const CONFIG_FILE: &str = "swaybridge.toml";

/// Sinks are stateless: everything they need is passed on the command line by
/// the source over SSH, so no sink carries a config file of its own.
///
/// Virtual outputs are deliberately absent. Sway names headless outputs itself
/// from a counter that never reuses a number, so naming them here would make the
/// config unsatisfiable as soon as one was destroyed. `setup-displays` assigns
/// them instead.
///
/// Constructing one validates the connection set, so a `Config` value always
/// denotes one display driven by at most one connection.
#[derive(Debug, serde::Deserialize)]
#[serde(try_from = "ConfigFields")]
pub struct Config {
    pub sinks: Vec<Sink>,
    pub connections: Vec<Connection>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFields {
    #[serde(default, rename = "sink")]
    sink: Vec<Sink>,
    #[serde(default, rename = "connection")]
    connection: Vec<Connection>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sink {
    pub name: SinkName,
    pub host: crate::Host,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    pub sink: ConnectionSink,
    /// Refresh rate for the source output, in Hz; defaults to the sink's.
    ///
    /// Capture takes every compositor frame that changes, so this caps the frame
    /// rate of the whole pipeline. Halving it halves encode, transport, decode
    /// and present work while the screen changes.
    pub refresh: Option<f64>,
    pub scale: Option<f64>,
    pub transform: Option<crate::Transform>,
    pub relative: Option<Relative>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionSink {
    pub name: SinkName,
    pub output: OutputName,
}

/// The values are scheme-qualified: `relative.right-of = "source:eDP-1"` places
/// this output to the right of the laptop panel, and `"sink:DP-1"` to the right
/// of whichever virtual output serves that sink display. Exactly one may be set.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relative {
    #[serde(rename = "left-of")]
    pub left_of: Option<crate::Location>,
    #[serde(rename = "right-of")]
    pub right_of: Option<crate::Location>,
    pub above: Option<crate::Location>,
    pub below: Option<crate::Location>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edge {
    LeftOf,
    RightOf,
    Above,
    Below,
}

impl Relative {
    pub fn placement(&self) -> Result<(Edge, &crate::Location), ConfigError> {
        let mut set = [
            (Edge::LeftOf, self.left_of.as_ref()),
            (Edge::RightOf, self.right_of.as_ref()),
            (Edge::Above, self.above.as_ref()),
            (Edge::Below, self.below.as_ref()),
        ]
        .into_iter()
        .filter_map(|(edge, reference)| reference.map(|reference| (edge, reference)));

        match (set.next(), set.next()) {
            (Some(placement), None) => Ok(placement),
            (Some(_), Some(_)) => Err(ConfigError::MultipleEdges),
            (None, _) => Err(ConfigError::NoEdge),
        }
    }
}

impl Connection {
    #[must_use]
    pub fn targets(&self, sink: &SinkName) -> bool {
        &self.sink.name == sink
    }
}

impl TryFrom<ConfigFields> for Config {
    type Error = ConfigError;

    fn try_from(fields: ConfigFields) -> Result<Self, Self::Error> {
        validate(&fields.sink, &fields.connection)?;

        Ok(Self {
            sinks: fields.sink,
            connections: fields.connection,
        })
    }
}

fn validate(sinks: &[Sink], connections: &[Connection]) -> Result<(), ConfigError> {
    let mut names = BTreeSet::new();

    for sink in sinks {
        if !names.insert(&sink.name) {
            return Err(ConfigError::DuplicateSink(sink.name.clone()));
        }
    }

    let mut displays = BTreeSet::new();

    for connection in connections {
        if !names.contains(&connection.sink.name) {
            return Err(ConfigError::UndeclaredSink(connection.sink.name.clone()));
        }

        if let Some(relative) = &connection.relative {
            let (_edge, location) = relative.placement()?;

            if let crate::Location::Sink(output) = location {
                if output == &connection.sink.output {
                    return Err(ConfigError::SelfPlacement(location.clone()));
                }

                if !connections
                    .iter()
                    .any(|candidate| &candidate.sink.output == output)
                {
                    return Err(ConfigError::UnknownPlacementLocation(location.clone()));
                }
            }
        }

        let display = (&connection.sink.name, &connection.sink.output);

        if !displays.insert(display) {
            return Err(ConfigError::DuplicateDisplay {
                sink: connection.sink.name.clone(),
                output: connection.sink.output.clone(),
            });
        }
    }

    Ok(())
}

impl Config {
    pub fn default_path() -> Result<std::path::PathBuf, ConfigError> {
        Ok(crate::xdg::config_dir()?.join(CONFIG_FILE))
    }

    pub fn load_default() -> Result<Self, ConfigError> {
        Self::load(&Self::default_path()?)
    }

    pub fn load(path: &std::path::Path) -> Result<Self, ConfigError> {
        Ok(toml::from_str(&std::fs::read_to_string(path)?)?)
    }

    pub fn sink(&self, name: &SinkName) -> Result<&Sink, ConfigError> {
        self.sinks
            .iter()
            .find(|sink| &sink.name == name)
            .ok_or_else(|| ConfigError::SinkNotDeclared(name.clone()))
    }

    #[must_use]
    pub fn position_of_display(&self, sink: &SinkName, output: &OutputName) -> Option<usize> {
        self.connections.iter().position(|connection| {
            &connection.sink.name == sink && &connection.sink.output == output
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error(transparent)]
    Directory(#[from] crate::xdg::Error),
    #[error("Sink not declared: {0}")]
    SinkNotDeclared(SinkName),
    #[error("Failed to read config file")]
    Io(#[from] std::io::Error),
    #[error("Failed to parse config")]
    Parse(#[from] toml::de::Error),
    #[error("Display {sink}:{output} is driven by more than one connection")]
    DuplicateDisplay { sink: SinkName, output: OutputName },
    #[error("Sink {0} is declared more than once")]
    DuplicateSink(SinkName),
    #[error("Connection refers to sink {0}, which has no [[sink]] declaration")]
    UndeclaredSink(SinkName),
    #[error("Placement location {0} names no configured display")]
    UnknownPlacementLocation(crate::Location),
    #[error("Placement location {0} points at the connection's own display")]
    SelfPlacement(crate::Location),
    #[error("relative sets more than one edge; set exactly one of left-of/right-of/above/below")]
    MultipleEdges,
    #[error("relative sets no edge; set exactly one of left-of/right-of/above/below")]
    NoEdge,
}

#[cfg(test)]
mod tests {
    use indoc::indoc;

    fn parse(input: &str) -> Result<super::Config, toml::de::Error> {
        toml::from_str(input)
    }

    /// The mbj-workstation layout: DP-1, DP-3, DP-4, DP-5 left-to-right. Sizes
    /// are absent by design; setup-displays mirrors them from the sink.
    const WORKSTATION: &str = indoc! {r#"
        [[sink]]
        name = "mbj-workstation"
        host = "mbj-workstation.lan"

        [[connection]]
        sink.name = "mbj-workstation"
        sink.output = "DP-1"
        relative.right-of = "source:eDP-1"

        [[connection]]
        sink.name = "mbj-workstation"
        sink.output = "DP-3"
        relative.right-of = "sink:DP-1"

        [[connection]]
        sink.name = "mbj-workstation"
        sink.output = "DP-4"
        relative.right-of = "sink:DP-3"

        [[connection]]
        sink.name = "mbj-workstation"
        sink.output = "DP-5"
        relative.right-of = "sink:DP-4"
    "#};

    fn connection(output: &str) -> String {
        format!("[[connection]]\nsink.name = \"work\"\nsink.output = \"{output}\"\n\n")
    }

    fn parse_connections(outputs: &[&str]) -> Result<super::Config, toml::de::Error> {
        let mut input = String::from("[[sink]]\nname = \"work\"\nhost = \"work.lan\"\n\n");

        input.extend(outputs.iter().map(|output| connection(output)));

        parse(&input)
    }

    #[test]
    fn test_workstation_example() {
        let config = parse(WORKSTATION).unwrap();
        let sink: crate::SinkName = "mbj-workstation".parse().unwrap();

        assert_eq!(config.connections.len(), 4);
        assert!(
            config
                .connections
                .iter()
                .all(|connection| connection.targets(&sink))
        );
    }

    #[test]
    fn test_lookup_by_display() {
        let config = parse(WORKSTATION).unwrap();
        let sink: crate::SinkName = "mbj-workstation".parse().unwrap();

        assert_eq!(
            config.position_of_display(&sink, &"DP-4".parse().unwrap()),
            Some(2)
        );
    }

    #[test]
    fn test_lookup_of_absent_display() {
        let config = parse(WORKSTATION).unwrap();
        let sink: crate::SinkName = "mbj-workstation".parse().unwrap();

        assert_eq!(
            config.position_of_display(&sink, &"DP-2".parse().unwrap()),
            None
        );
    }

    #[test]
    fn test_placement_edge() {
        let config = parse(WORKSTATION).unwrap();
        let connection = &config.connections[1];

        let (edge, location) = connection.relative.as_ref().unwrap().placement().unwrap();

        assert_eq!(edge, super::Edge::RightOf);
        assert_eq!(location, &crate::Location::Sink("DP-1".parse().unwrap()));
    }

    #[test]
    fn test_placement_is_optional() {
        let config = parse_connections(&["DP-1"]).unwrap();

        assert!(config.connections[0].relative.is_none());
    }

    #[test]
    fn test_reject_duplicate_display() {
        let error = parse_connections(&["DP-1", "DP-1"]).unwrap_err();

        assert!(error.to_string().contains("more than one"), "{error}");
    }

    /// `port` belonged to the UDP transport. A config still carrying it must
    /// fail to load rather than have it silently ignored.
    #[test]
    fn test_reject_removed_port_field() {
        let error = parse(indoc! {r#"
            [[sink]]
            name = "work"
            host = "work.lan"

            [[connection]]
            sink.name = "work"
            sink.output = "DP-1"
            port = 9000
        "#})
        .unwrap_err();

        assert!(
            error.to_string().contains("unknown field `port`"),
            "{error}"
        );
    }

    #[test]
    fn test_reject_multiple_edges() {
        let error = parse(indoc! {r#"
            [[sink]]
            name = "work"
            host = "work.lan"

            [[connection]]
            sink.name = "work"
            sink.output = "DP-1"
            relative.left-of = "source:eDP-1"
            relative.right-of = "source:eDP-1"
        "#})
        .unwrap_err();

        assert!(error.to_string().contains("more than one edge"), "{error}");
    }

    #[test]
    fn test_reject_empty_relative() {
        let error = parse(indoc! {r#"
            [[sink]]
            name = "work"
            host = "work.lan"

            [[connection]]
            sink.name = "work"
            sink.output = "DP-1"
            relative = {}
        "#})
        .unwrap_err();

        assert!(error.to_string().contains("no edge"), "{error}");
    }

    #[test]
    fn test_reject_unknown_field() {
        let error = parse(indoc! {r#"
            [[sink]]
            name = "work"
            host = "work.lan"

            [[connection]]
            sink.name = "work"
            sink.output = "DP-1"
            unknown = true
        "#})
        .unwrap_err();

        assert!(error.to_string().contains("unknown"), "{error}");
    }

    #[test]
    fn test_empty_config() {
        let config = parse("").unwrap();

        assert!(config.connections.is_empty());
        assert!(config.sinks.is_empty());
    }

    #[test]
    fn test_sink_host_lookup() {
        let config = parse(WORKSTATION).unwrap();
        let sink = config.sink(&"mbj-workstation".parse().unwrap()).unwrap();

        assert_eq!(sink.host.as_ssh(), "mbj-workstation.lan");
    }

    #[test]
    fn test_reject_undeclared_sink() {
        let error = parse(indoc! {r#"
            [[connection]]
            sink.name = "missing"
            sink.output = "DP-1"
        "#})
        .unwrap_err();

        assert!(
            error.to_string().contains("no [[sink]] declaration"),
            "{error}"
        );
    }

    #[test]
    fn test_reject_duplicate_sink() {
        let error = parse(indoc! {r#"
            [[sink]]
            name = "work"
            host = "work.lan"

            [[sink]]
            name = "work"
            host = "other.lan"
        "#})
        .unwrap_err();

        assert!(error.to_string().contains("more than once"), "{error}");
    }
}
