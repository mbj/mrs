# consteval - Guaranteed Compile-Time Evaluation

Many programs wrap plain values — text, numbers, or anything else — in types
that only accept valid ones: a container name, an environment variable name, a
port number. When you write such a value directly in your source code, you want
a mistake in it to stop the build, not to crash the program later.

The usual way to get there in Rust is a `const fn` constructor that panics on an
invalid value. But whether Rust runs that check while compiling or while your
program runs depends on *where* you write the call:

```rust,ignore
// Checked while compiling: a typo here fails the build.
const NAME: ContainerName = ContainerName::from_static_or_panic("my-app");

fn start() {
    // Checked while the program runs: a typo here compiles fine and
    // crashes when `start` is called.
    let name = ContainerName::from_static_or_panic("my-app");
}
```

Both lines look the same, and nothing warns you that the second one only fails
at runtime.

`consteval` makes the check happen while compiling, wherever you write it:

```rust,ignore
fn start() {
    // A typo here fails the build, even inside a function.
    let name = consteval::literal!(ContainerName, "my-app");
}
```

The name comes from C++'s `consteval` keyword, which marks functions that must
run at compile time. Rust's `const fn` is closer to C++'s `constexpr`: it *can*
run at compile time, but does not have to.

## How it works

Rust only runs code while compiling in specific places, for example the value of
a `const` item or an associated constant of a trait (`const VALUE: Self = …`).
A normal function call is not one of them: called from ordinary code, a
`const fn` runs at runtime like any other function.

`literal!` therefore does not pass your value as an argument. It turns the value
into a small hidden type and looks up `<Type as Construct<ThatHiddenType>>::VALUE`
— an associated constant, which Rust always computes while compiling. The check
inside it runs then, and if it panics, the build fails with that message.

The one catch: Rust computes these constants when it generates code, so the
error appears with `cargo build` and `cargo test`, but `cargo check` and editor
diagnostics do not show it.

## Usage

A type names its literal type with `FromLiteral` and validates it in
`Construct`. Literals can be text, integers, or any other constant value:

```rust
use consteval::{Construct, FromLiteral, Literal, literal};

pub struct Name(&'static str);

impl FromLiteral for Name {
    type Raw = &'static str;
}

impl<L: Literal<&'static str>> Construct<L> for Name {
    const VALUE: Self = {
        assert!(!L::VALUE.is_empty(), "name cannot be empty");
        Self(L::VALUE)
    };
}

pub struct Port(u16);

impl FromLiteral for Port {
    type Raw = u16;
}

impl<L: Literal<u16>> Construct<L> for Port {
    const VALUE: Self = {
        assert!(L::VALUE != 0, "port cannot be zero");
        Self(L::VALUE)
    };
}

fn runtime_code() -> (Name, Port) {
    (literal!(Name, "valid"), literal!(Port, 5432))
}

let (name, port) = runtime_code();
assert_eq!(name.0, "valid");
assert_eq!(port.0, 5432);
```

An invalid literal fails the build, also inside a function:

```rust,compile_fail
use consteval::{Construct, FromLiteral, Literal, literal};

pub struct Name(&'static str);

impl FromLiteral for Name {
    type Raw = &'static str;
}

impl<L: Literal<&'static str>> Construct<L> for Name {
    const VALUE: Self = {
        assert!(!L::VALUE.is_empty(), "name cannot be empty");
        Self(L::VALUE)
    };
}

fn runtime_code() -> Name {
    literal!(Name, "")
}
```

The value can also be a constant: `literal!(Name, SOME_CONST)`.
