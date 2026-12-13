# Changelog

## Unreleased

### Added

- `literal!(Type, value)` builds a value from a literal and validates it at
  compile time, also when the macro is used in runtime code. An invalid literal
  fails the build instead of panicking at runtime.
- `Literal`, `FromLiteral` and `Construct` traits: a type implements
  `FromLiteral` to name its literal type (text, integers, tuples, …) and
  `Construct` to validate it.
- `literal!(NonZero<u16>, 5432)` builds a `core::num::NonZero` of any integer
  type without `unwrap`; a zero literal fails the build.
