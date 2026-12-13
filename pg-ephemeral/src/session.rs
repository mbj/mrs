//! Named pg-ephemeral sessions — running containers tagged with the
//! [`crate::label::SESSION_KEY`] label.

use crate::label;
use std::borrow::Cow;

/// User-facing identifier for a named container, paired with the
/// runtime-level OCI container name it derives at construction time.
///
/// Naming a container is independent of its lifecycle — see
/// [`crate::Definition::session_name`]. The OCI name is prefixed with
/// `pg-ephemeral-session-` so a session named `foo` cannot collide with an
/// unrelated `foo` container the user happens to be running.
///
/// The user-facing name is validated against [`ociman::ContainerName`]'s
/// rules at parse time, and the derived OCI name is constructed and
/// validated alongside it — so downstream callers can use either value
/// without re-parsing or unwrapping.
///
/// For compile-time-known names use the [`session_name!`](crate::session_name)
/// macro, which yields a `const` value instead of a fallible parse.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Name {
    name: Cow<'static, str>,
    container_name: ociman::ContainerName,
}

impl Name {
    /// Prefix applied to the user-facing name to derive the OCI container
    /// name.
    pub const OCI_PREFIX: &'static str = "pg-ephemeral-session-";

    /// Validated session name for `'static` inputs.
    ///
    /// `oci_name` must be `name` prefixed with [`Self::OCI_PREFIX`], and
    /// `container_name` is `oci_name` already validated as a container name.
    ///
    /// # Panics
    ///
    /// Panics if `name` is not a valid session name or `oci_name` is not its
    /// prefixed form. Only the `consteval::Construct` impl calls this, at
    /// compile time, so the panic is always a compile error.
    #[must_use]
    const fn from_static_or_panic(
        name: &'static str,
        oci_name: &'static str,
        container_name: ociman::ContainerName,
    ) -> Self {
        assert!(!name.is_empty(), "Session name cannot be empty");
        assert!(
            name.as_bytes()[0].is_ascii_alphanumeric(),
            "Session name must start with an ASCII alphanumeric"
        );
        assert!(
            is_prefixed_form(name, oci_name),
            "OCI name is not the session name prefixed with Name::OCI_PREFIX"
        );

        // The remaining per-byte character and length rules for `name` are
        // covered by validating `oci_name`, of which `name` is a suffix.
        Self {
            name: Cow::Borrowed(name),
            container_name,
        }
    }

    /// The user-facing name, e.g. `foo`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.name
    }

    /// The runtime-level OCI container name, e.g. `pg-ephemeral-session-foo`.
    #[must_use]
    pub fn container_name(&self) -> &ociman::ContainerName {
        &self.container_name
    }
}

impl ::consteval::FromLiteral for Name {
    /// The name and the OCI container name, which must be the name prefixed
    /// with [`Name::OCI_PREFIX`].
    type Raw = (&'static str, &'static str);
}

/// Creates a session name from a literal pair of the name and the OCI
/// container name.
///
/// Callers should not spell the OCI name out — the
/// [`session_name!`](crate::session_name) macro derives it from the name, so
/// the two cannot drift apart. Both are validated at compile time wherever
/// `literal!` or `session_name!` is used, so an invalid name fails the build.
impl<L: ::consteval::Literal<(&'static str, &'static str)>> ::consteval::Construct<L> for Name {
    const VALUE: Self = Self::from_static_or_panic(
        L::VALUE.0,
        L::VALUE.1,
        <ociman::ContainerName as ::consteval::Construct<OciName<L>>>::VALUE,
    );
}

/// The OCI name of a session name literal `L`, as a container name literal.
struct OciName<L>(core::marker::PhantomData<L>);

impl<L: ::consteval::Literal<(&'static str, &'static str)>> ::consteval::Literal<&'static str>
    for OciName<L>
{
    const VALUE: &'static str = L::VALUE.1;
}

impl std::str::FromStr for Name {
    type Err = ociman::ContainerNameError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        // Validate the user-facing shape using ContainerName's rules — we
        // discard the parsed value and keep the raw String, but the parse
        // is the validation gate.
        let _: ociman::ContainerName = value.parse()?;
        let container_name: ociman::ContainerName =
            format!("{}{value}", Self::OCI_PREFIX).parse()?;
        Ok(Self {
            name: Cow::Owned(value.to_owned()),
            container_name,
        })
    }
}

/// Whether `oci_name` is exactly [`Name::OCI_PREFIX`] followed by `name`.
const fn is_prefixed_form(name: &str, oci_name: &str) -> bool {
    let prefix = Name::OCI_PREFIX.as_bytes();
    let name = name.as_bytes();
    let oci_name = oci_name.as_bytes();

    if oci_name.len() != prefix.len() + name.len() {
        return false;
    }

    let mut index = 0;
    while index < prefix.len() {
        if oci_name[index] != prefix[index] {
            return false;
        }
        index += 1;
    }

    let mut index = 0;
    while index < name.len() {
        if oci_name[prefix.len() + index] != name[index] {
            return false;
        }
        index += 1;
    }

    true
}

/// Construct a [`Name`] from a string literal at compile time, wherever the
/// macro is used.
///
/// The OCI container name is derived from the literal via [`concat!`], so it
/// cannot drift from the user-facing name. The prefix is spelled out here
/// because `concat!` only accepts literals — the [`Name`] `Construct` impl
/// checks it against [`Name::OCI_PREFIX`], so a change to the constant breaks
/// every call site at compile time rather than silently.
///
/// ```
/// use pg_ephemeral::{session, session_name};
///
/// const NAME: session::Name = session_name!("fixtures");
///
/// assert_eq!(NAME.as_str(), "fixtures");
/// assert_eq!(NAME.container_name().as_str(), "pg-ephemeral-session-fixtures");
/// ```
#[macro_export]
macro_rules! session_name {
    ($name:literal) => {
        $crate::consteval::literal!(
            $crate::session::Name,
            ($name, ::core::concat!("pg-ephemeral-session-", $name))
        )
    };
}

impl std::fmt::Display for Name {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.name)
    }
}

/// A running pg-ephemeral container marked as a named session.
///
/// Pairs the OCI [`ociman::Container`] handle with the decoded
/// [`Name`] taken from the container's `pg-ephemeral.session` label.
#[derive(Debug)]
pub struct Session {
    container: ociman::Container,
    name: Name,
}

impl Session {
    /// The user-facing session name.
    #[must_use]
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// The underlying container handle.
    #[must_use]
    pub fn container(&self) -> &ociman::Container {
        &self.container
    }

    /// Consume this session, returning its ociman container handle.
    #[must_use]
    pub fn into_ociman_container(self) -> ociman::Container {
        self.container
    }

    /// Read and decode pg-ephemeral [`crate::label::Metadata`] from this
    /// session's container labels. Used by staleness detection and any
    /// other surface that needs to compare a session's recorded
    /// configuration to current state.
    pub async fn metadata(&self) -> Result<crate::label::Metadata, MetadataError> {
        let labels = self.container.labels().await?;
        Ok(crate::label::read_container(&labels)?)
    }

    /// Stop and remove the underlying container, consuming this `Session`.
    ///
    /// Force-removes via the runtime, which stops the container first if
    /// it's still running. After this call returns successfully the
    /// session no longer exists on the backend.
    pub async fn stop(mut self) -> Result<(), StopError> {
        self.container
            .remove_force()
            .await
            .map_err(StopError::Remove)
    }

    /// List every running pg-ephemeral session on the given backend.
    ///
    /// Containers are discovered by filtering on the
    /// [`crate::label::SESSION_KEY`] label. For each match, the container's
    /// labels are inspected to decode the session name — so this performs
    /// one `ps --filter` plus one `inspect` per match.
    pub async fn list(backend: &ociman::Backend) -> Result<Vec<Self>, ListError> {
        Self::list_filtered(backend, None).await
    }

    /// Look up a session by its user-facing name.
    ///
    /// Returns `Ok(None)` when no session with this name is running.
    /// Multiple matches indicate an invariant violation (the OCI name
    /// derivation enforces uniqueness on `start`) and surface as
    /// [`FindError::MultipleMatches`].
    pub async fn find(backend: &ociman::Backend, name: &Name) -> Result<Option<Self>, FindError> {
        // `Name` is already validated as a `ContainerName`, whose character
        // set is a strict subset of what a label value allows — so this
        // conversion cannot fail in practice.
        let value: ociman::label::Value = name.as_str().to_string().try_into().unwrap();
        let mut sessions = Self::list_filtered(backend, Some(&value))
            .await
            .map_err(FindError::List)?;
        match sessions.len() {
            0 => Ok(None),
            1 => Ok(Some(sessions.pop().unwrap())),
            count => Err(FindError::MultipleMatches { count }),
        }
    }

    async fn list_filtered(
        backend: &ociman::Backend,
        value: Option<&ociman::label::Value>,
    ) -> Result<Vec<Self>, ListError> {
        let key = label::SESSION_KEY;
        let filter = match value {
            None => ociman::label::Filter::key_only(&key),
            Some(value) => ociman::label::Filter::exact(&key, value),
        };
        let entries = backend
            .container_list_with_name([filter])
            .await
            .map_err(ListError::ListWithName)?;

        entries
            .into_iter()
            .map(|(container, container_name)| {
                let raw = container_name
                    .as_str()
                    .strip_prefix(Name::OCI_PREFIX)
                    .ok_or(ListError::MissingOciPrefix {
                        container_name: container_name.clone(),
                    })?;
                let name: Name = raw.parse().map_err(ListError::InvalidSessionName)?;
                Ok(Self { container, name })
            })
            .collect()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StopError {
    #[error("failed to remove session container")]
    Remove(#[source] cmd_proc::CommandError),
}

#[derive(Debug, thiserror::Error)]
pub enum FindError {
    #[error(transparent)]
    List(#[from] ListError),
    /// More than one container carried the same session label value.
    /// `Definition::session_name` derives a deterministic OCI container
    /// name and the runtime atomically rejects duplicates on `start`, so
    /// this should be impossible — it indicates a tampered or
    /// hand-crafted container that bypassed the start path.
    #[error("multiple containers ({count}) carry the same session label value")]
    MultipleMatches { count: usize },
}

#[derive(Debug, thiserror::Error)]
pub enum MetadataError {
    #[error("failed to read session container labels")]
    ReadLabels(#[from] ociman::label::ContainerError),
    #[error("failed to decode pg-ephemeral metadata from session labels")]
    Decode(#[from] crate::label::ReadError),
}

/// Seed-chain status of a running session relative to the current
/// instance config.
#[derive(Clone, Debug, PartialEq)]
pub enum SeedStatus {
    /// Chain shape and every seed hash match — re-booting today would
    /// land on the same cache layer the session is running.
    Sync,
    /// Anything else: base image differs, chain shape differs (seeds
    /// added/removed/renamed/reordered), or at least one seed hash
    /// differs at a matching-name position.
    Diverged,
}

impl std::fmt::Display for SeedStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sync => formatter.write_str("sync"),
            Self::Diverged => formatter.write_str("diverged"),
        }
    }
}

/// Diff a session's stored seed chain (decoded from labels) against the
/// current instance config's chain. Binary outcome — see [`SeedStatus`].
///
/// Pure: no IO. Callers feed it the decoded [`crate::label::Metadata`]
/// (from [`Session::metadata`]) plus the current
/// [`crate::seed::LoadedSeeds`] (from `definition.load_seeds(...)`).
#[must_use]
pub fn compute_seed_status(
    stored_image: &ociman::image::Reference,
    stored_seeds: &[crate::label::SeedEntry],
    current_image: &crate::image::Image,
    current_seeds: &crate::seed::LoadedSeeds<'_>,
) -> SeedStatus {
    let current_image_reference = ociman::image::Reference::from(current_image);
    if stored_image != &current_image_reference {
        return SeedStatus::Diverged;
    }
    let current: Vec<_> = current_seeds.iter_seeds().collect();
    if stored_seeds.len() != current.len() {
        return SeedStatus::Diverged;
    }
    for (stored_entry, current_seed) in stored_seeds.iter().zip(current.iter()) {
        if &stored_entry.name != current_seed.name() {
            return SeedStatus::Diverged;
        }
        if stored_entry.hash.as_ref() != current_seed.cache_status().hash() {
            return SeedStatus::Diverged;
        }
    }
    SeedStatus::Sync
}

#[derive(Debug, thiserror::Error)]
pub enum ListError {
    #[error("failed to list session containers")]
    ListWithName(#[source] ociman::backend::ContainerListWithNameError),
    /// A container carried [`label::SESSION_KEY`] but its runtime name did not
    /// start with [`Name::OCI_PREFIX`]. Sessions can only be created through
    /// our codepath (which sets the name via [`Name::container_name`]), so
    /// this indicates a hand-crafted or tampered container.
    #[error(
        "container {container_name} matched session label filter but name does not start with {:?}",
        Name::OCI_PREFIX
    )]
    MissingOciPrefix {
        container_name: ociman::ContainerName,
    },
    #[error("session container name suffix is not a valid session name")]
    InvalidSessionName(#[source] ociman::ContainerNameError),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_derives_prefixed_oci_name() {
        let session: Name = "foo".parse().unwrap();
        assert_eq!(session.as_str(), "foo");
        assert_eq!(session.to_string(), "foo");
        assert_eq!(
            session.container_name().as_str(),
            "pg-ephemeral-session-foo"
        );
    }

    #[test]
    fn name_rejects_invalid_user_facing() {
        // Empty input fails ContainerName validation.
        assert!("".parse::<Name>().is_err());
        // Leading dash is invalid for ContainerName.
        assert!("-foo".parse::<Name>().is_err());
    }

    #[test]
    fn name_from_static_or_panic_in_const_context() {
        const PLAIN: Name = crate::session_name!("foo");
        const WITH_DASH: Name = crate::session_name!("foo-bar");
        const WITH_DIGITS: Name = crate::session_name!("pg17");

        assert_eq!(PLAIN.as_str(), "foo");
        assert_eq!(PLAIN.container_name().as_str(), "pg-ephemeral-session-foo");
        assert_eq!(WITH_DASH.as_str(), "foo-bar");
        assert_eq!(
            WITH_DASH.container_name().as_str(),
            "pg-ephemeral-session-foo-bar"
        );
        assert_eq!(WITH_DIGITS.as_str(), "pg17");
    }

    #[test]
    fn name_from_static_or_panic_equals_parsed() {
        assert_eq!(crate::session_name!("foo"), "foo".parse::<Name>().unwrap());
    }

    #[test]
    #[should_panic(expected = "Session name cannot be empty")]
    fn name_from_static_or_panic_rejects_empty() {
        let _ = Name::from_static_or_panic(
            "",
            "pg-ephemeral-session-",
            consteval::literal!(ociman::ContainerName, "pg-ephemeral-session-foo"),
        );
    }

    #[test]
    #[should_panic(expected = "Session name must start with an ASCII alphanumeric")]
    fn name_from_static_or_panic_rejects_leading_dash() {
        let _ = Name::from_static_or_panic(
            "-foo",
            "pg-ephemeral-session--foo",
            consteval::literal!(ociman::ContainerName, "pg-ephemeral-session-foo"),
        );
    }

    #[test]
    #[should_panic(expected = "OCI name is not the session name prefixed")]
    fn name_from_static_or_panic_rejects_unprefixed_oci_name() {
        let _ = Name::from_static_or_panic(
            "foo",
            "foo",
            consteval::literal!(ociman::ContainerName, "pg-ephemeral-session-foo"),
        );
    }

    #[test]
    #[should_panic(expected = "OCI name is not the session name prefixed")]
    fn name_from_static_or_panic_rejects_mismatched_oci_name() {
        let _ = Name::from_static_or_panic(
            "foo",
            "pg-ephemeral-session-bar",
            consteval::literal!(ociman::ContainerName, "pg-ephemeral-session-foo"),
        );
    }
}
