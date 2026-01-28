use std::net::{Ipv4Addr, Ipv6Addr};

const MAX_LENGTH: usize = 253;

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize)]
#[serde(try_from = "String")]
pub enum Host {
    Domain(String),
    Ipv4(Ipv4Addr),
    Ipv6(Ipv6Addr),
}

impl Host {
    /// The form to hand to ssh, which takes IPv6 literals unbracketed.
    #[must_use]
    pub fn as_ssh(&self) -> String {
        self.to_string()
    }
}

impl std::fmt::Display for Host {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Domain(domain) => formatter.write_str(domain),
            Self::Ipv4(address) => write!(formatter, "{address}"),
            Self::Ipv6(address) => write!(formatter, "{address}"),
        }
    }
}

impl std::str::FromStr for Host {
    type Err = HostError;

    fn from_str(string: &str) -> Result<Self, Self::Err> {
        if string.is_empty() {
            return Err(HostError::Empty);
        }

        if string.len() > MAX_LENGTH {
            return Err(HostError::TooLong);
        }

        // Bracketed IPv6 is accepted so a URI-shaped value round-trips.
        let unbracketed = string
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .unwrap_or(string);

        if let Ok(address) = unbracketed.parse::<Ipv4Addr>() {
            return Ok(Self::Ipv4(address));
        }

        if let Ok(address) = unbracketed.parse::<Ipv6Addr>() {
            return Ok(Self::Ipv6(address));
        }

        if let Some(character) = string
            .chars()
            .find(|character| !is_permitted_character(*character))
        {
            return Err(HostError::InvalidCharacter(character));
        }

        Ok(Self::Domain(string.to_string()))
    }
}

fn is_permitted_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '-' | '.' | '_')
}

impl TryFrom<String> for Host {
    type Error = HostError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("Host cannot be empty")]
    Empty,
    #[error("Host cannot exceed {MAX_LENGTH} characters")]
    TooLong,
    #[error("Host cannot contain {0:?}")]
    InvalidCharacter(char),
}

#[cfg(test)]
mod tests {
    fn parse(input: &str) -> super::Host {
        input.parse().unwrap()
    }

    #[test]
    fn test_domain() {
        let host = parse("workstation.lan");

        assert_eq!(host.as_ssh(), "workstation.lan");
    }

    #[test]
    fn test_ipv4() {
        let host = parse("192.168.1.50");

        assert_eq!(host.as_ssh(), "192.168.1.50");
    }

    #[test]
    fn test_ipv6() {
        let host = parse("fd00::1");

        assert_eq!(host.as_ssh(), "fd00::1");
    }

    #[test]
    fn test_bracketed_ipv6_round_trips() {
        assert_eq!(parse("[fd00::1]"), parse("fd00::1"));
    }

    #[test]
    fn test_rejects_empty() {
        assert!(matches!(
            "".parse::<super::Host>(),
            Err(super::HostError::Empty)
        ));
    }

    #[test]
    fn test_rejects_user_at_host() {
        assert!(matches!(
            "alice@workstation".parse::<super::Host>(),
            Err(super::HostError::InvalidCharacter('@'))
        ));
    }
}
