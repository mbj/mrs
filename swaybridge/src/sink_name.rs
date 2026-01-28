const MAX_LENGTH: usize = 128;

/// The character set is deliberately narrow, kept to what hostnames and
/// `~/.ssh/config` aliases use. Express a non-default user as a `Host` alias
/// rather than as `user@host`.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct SinkName(String);

impl SinkName {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for SinkName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl std::str::FromStr for SinkName {
    type Err = SinkNameError;

    fn from_str(string: &str) -> Result<Self, Self::Err> {
        if string.is_empty() {
            return Err(SinkNameError::Empty);
        }

        if string.len() > MAX_LENGTH {
            return Err(SinkNameError::TooLong);
        }

        if let Some(character) = string
            .chars()
            .find(|character| !is_permitted_character(*character))
        {
            return Err(SinkNameError::InvalidCharacter(character));
        }

        Ok(Self(string.to_string()))
    }
}

fn is_permitted_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
}

impl TryFrom<String> for SinkName {
    type Error = SinkNameError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SinkNameError {
    #[error("Sink name cannot be empty")]
    Empty,
    #[error("Sink name cannot exceed {MAX_LENGTH} characters")]
    TooLong,
    #[error(
        "Sink name cannot contain {0:?}; use an SSH host alias of [A-Za-z0-9._-] instead of user@host"
    )]
    InvalidCharacter(char),
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_accepts_host_alias() {
        assert_eq!(
            "workstation".parse::<super::SinkName>().unwrap().as_str(),
            "workstation"
        );
    }

    #[test]
    fn test_accepts_dotted_hostname() {
        assert!("work.example.com".parse::<super::SinkName>().is_ok());
    }

    #[test]
    fn test_rejects_user_at_host() {
        let error = "alice@workstation".parse::<super::SinkName>().unwrap_err();

        assert!(matches!(error, super::SinkNameError::InvalidCharacter('@')));
    }

    #[test]
    fn test_rejects_colon() {
        let error = "work:1".parse::<super::SinkName>().unwrap_err();

        assert!(matches!(error, super::SinkNameError::InvalidCharacter(':')));
    }

    #[test]
    fn test_rejects_empty() {
        assert!(matches!(
            "".parse::<super::SinkName>().unwrap_err(),
            super::SinkNameError::Empty
        ));
    }
}
