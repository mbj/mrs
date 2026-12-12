#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum Transform {
    #[serde(rename = "normal")]
    Normal,
    #[serde(rename = "90")]
    Rotate90,
    #[serde(rename = "180")]
    Rotate180,
    #[serde(rename = "270")]
    Rotate270,
    #[serde(rename = "flipped")]
    Flipped,
    #[serde(rename = "flipped-90")]
    Flipped90,
    #[serde(rename = "flipped-180")]
    Flipped180,
    #[serde(rename = "flipped-270")]
    Flipped270,
}

impl std::fmt::Display for Transform {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Normal => write!(formatter, "normal"),
            Self::Rotate90 => write!(formatter, "90"),
            Self::Rotate180 => write!(formatter, "180"),
            Self::Rotate270 => write!(formatter, "270"),
            Self::Flipped => write!(formatter, "flipped"),
            Self::Flipped90 => write!(formatter, "flipped-90"),
            Self::Flipped180 => write!(formatter, "flipped-180"),
            Self::Flipped270 => write!(formatter, "flipped-270"),
        }
    }
}

impl Transform {
    #[must_use]
    pub fn swaps_axes(self) -> bool {
        matches!(
            self,
            Self::Rotate90 | Self::Rotate270 | Self::Flipped90 | Self::Flipped270
        )
    }

    /// A rotated output shows a portrait surface to a fullscreen client even
    /// though its panel is landscape, so a stream aimed at it must match the
    /// rotated size, not the panel size.
    #[must_use]
    pub fn logical_size(self, width: u32, height: u32) -> (u32, u32) {
        if self.swaps_axes() {
            (height, width)
        } else {
            (width, height)
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_normal_keeps_orientation() {
        assert_eq!(
            super::Transform::Normal.logical_size(1920, 1080),
            (1920, 1080)
        );
    }

    #[test]
    fn test_rotations_swap_axes() {
        for transform in [
            super::Transform::Rotate90,
            super::Transform::Rotate270,
            super::Transform::Flipped90,
            super::Transform::Flipped270,
        ] {
            assert!(transform.swaps_axes(), "{transform}");
            assert_eq!(
                transform.logical_size(1920, 1080),
                (1080, 1920),
                "{transform}"
            );
        }
    }

    #[test]
    fn test_half_turns_and_flips_keep_axes() {
        for transform in [
            super::Transform::Normal,
            super::Transform::Rotate180,
            super::Transform::Flipped,
            super::Transform::Flipped180,
        ] {
            assert!(!transform.swaps_axes(), "{transform}");
            assert_eq!(
                transform.logical_size(1920, 1080),
                (1920, 1080),
                "{transform}"
            );
        }
    }
}
