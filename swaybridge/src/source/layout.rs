use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize)]
pub(crate) struct Rect {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

#[derive(Debug)]
pub(crate) struct Placement {
    pub(crate) output: crate::OutputName,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) relative: Option<(crate::config::Edge, crate::OutputName)>,
}

/// Sway positions outputs absolutely, so relative placement is arithmetic rather
/// than a compositor feature. Placements are resolved in order and each result
/// feeds the next, which is what lets a chain reference the output before it
/// without re-querying Sway between steps.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Output not found: {0}")]
    OutputNotFound(crate::OutputName),
}

pub(crate) fn resolve(
    existing: &BTreeMap<crate::OutputName, Rect>,
    placements: &[Placement],
) -> Result<Vec<(crate::OutputName, Rect)>, Error> {
    let mut known = existing.clone();
    let mut resolved = Vec::new();

    for placement in placements {
        let width = i32::try_from(placement.width).unwrap_or(i32::MAX);
        let height = i32::try_from(placement.height).unwrap_or(i32::MAX);

        let (x, y) = match &placement.relative {
            None => (0, 0),
            Some((edge, reference)) => {
                let anchor = known
                    .get(reference)
                    .ok_or_else(|| Error::OutputNotFound(reference.clone()))?;

                match edge {
                    crate::config::Edge::LeftOf => (anchor.x - width, anchor.y),
                    crate::config::Edge::RightOf => (anchor.x + anchor.width, anchor.y),
                    crate::config::Edge::Above => (anchor.x, anchor.y - height),
                    crate::config::Edge::Below => (anchor.x, anchor.y + anchor.height),
                }
            }
        };

        let rect = Rect {
            x,
            y,
            width,
            height,
        };

        known.insert(placement.output.clone(), rect);
        resolved.push((placement.output.clone(), rect));
    }

    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    fn output(name: &str) -> crate::OutputName {
        name.parse().unwrap()
    }

    fn existing() -> BTreeMap<crate::OutputName, super::Rect> {
        BTreeMap::from([(
            output("eDP-1"),
            super::Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1200,
            },
        )])
    }

    fn placement(
        name: &str,
        width: u32,
        height: u32,
        relative: Option<(crate::config::Edge, &str)>,
    ) -> super::Placement {
        super::Placement {
            output: output(name),
            width,
            height,
            relative: relative.map(|(edge, reference)| (edge, output(reference))),
        }
    }

    #[test]
    fn test_chain_accumulates_widths() {
        let resolved = super::resolve(
            &existing(),
            &[
                placement(
                    "HEADLESS-1",
                    1920,
                    1080,
                    Some((crate::config::Edge::RightOf, "eDP-1")),
                ),
                placement(
                    "HEADLESS-2",
                    1080,
                    1920,
                    Some((crate::config::Edge::RightOf, "HEADLESS-1")),
                ),
                placement(
                    "HEADLESS-3",
                    1080,
                    1920,
                    Some((crate::config::Edge::RightOf, "HEADLESS-2")),
                ),
                placement(
                    "HEADLESS-4",
                    1920,
                    1080,
                    Some((crate::config::Edge::RightOf, "HEADLESS-3")),
                ),
            ],
        )
        .unwrap();

        let positions: Vec<(i32, i32)> = resolved
            .iter()
            .map(|(_name, rect)| (rect.x, rect.y))
            .collect();

        assert_eq!(positions, [(1920, 0), (3840, 0), (4920, 0), (6000, 0)]);
    }

    #[test]
    fn test_left_of_offsets_by_own_width() {
        let resolved = super::resolve(
            &existing(),
            &[placement(
                "HEADLESS-1",
                1080,
                1920,
                Some((crate::config::Edge::LeftOf, "eDP-1")),
            )],
        )
        .unwrap();

        assert_eq!((resolved[0].1.x, resolved[0].1.y), (-1080, 0));
    }

    #[test]
    fn test_above_offsets_by_own_height() {
        let resolved = super::resolve(
            &existing(),
            &[placement(
                "HEADLESS-1",
                1920,
                1080,
                Some((crate::config::Edge::Above, "eDP-1")),
            )],
        )
        .unwrap();

        assert_eq!((resolved[0].1.x, resolved[0].1.y), (0, -1080));
    }

    #[test]
    fn test_below_abuts_reference_height() {
        let resolved = super::resolve(
            &existing(),
            &[placement(
                "HEADLESS-1",
                1920,
                1080,
                Some((crate::config::Edge::Below, "eDP-1")),
            )],
        )
        .unwrap();

        assert_eq!((resolved[0].1.x, resolved[0].1.y), (0, 1200));
    }

    #[test]
    fn test_unplaced_output_goes_to_origin() {
        let resolved =
            super::resolve(&existing(), &[placement("HEADLESS-1", 1920, 1080, None)]).unwrap();

        assert_eq!((resolved[0].1.x, resolved[0].1.y), (0, 0));
    }

    #[test]
    fn test_unknown_reference_is_reported() {
        let result = super::resolve(
            &existing(),
            &[placement(
                "HEADLESS-1",
                1920,
                1080,
                Some((crate::config::Edge::RightOf, "DP-9")),
            )],
        );

        assert!(matches!(result, Err(super::Error::OutputNotFound(_))));
    }

    #[test]
    fn test_forward_reference_is_reported() {
        let result = super::resolve(
            &existing(),
            &[
                placement(
                    "HEADLESS-1",
                    1920,
                    1080,
                    Some((crate::config::Edge::RightOf, "HEADLESS-2")),
                ),
                placement(
                    "HEADLESS-2",
                    1920,
                    1080,
                    Some((crate::config::Edge::RightOf, "eDP-1")),
                ),
            ],
        );

        assert!(matches!(result, Err(super::Error::OutputNotFound(_))));
    }
}
