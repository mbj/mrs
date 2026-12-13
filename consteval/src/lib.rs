#![no_std]
#![doc = include_str!("../README.md")]

/// A value of type `T` carried as a type: `VALUE` is the value.
///
/// Implemented by the types [`literal!`] generates.
pub trait Literal<T> {
    const VALUE: T;
}

/// A type that can be built from a literal of type `Raw`.
pub trait FromLiteral: Sized {
    type Raw;
}

/// Builds `Self` from the literal `L`.
///
/// `VALUE` validates `L::VALUE`. It is always evaluated at compile time, so a
/// panic in it is a compile error.
pub trait Construct<L: Literal<Self::Raw>>: FromLiteral {
    const VALUE: Self;
}

/// `literal!(Type, value)` builds a `Type` from a literal through its
/// [`Construct`] impl, validated at compile time wherever the macro is used.
///
/// `value` is any constant expression of `Type`'s [`FromLiteral::Raw`] type.
#[macro_export]
macro_rules! literal {
    ($type:ty, $value:expr $(,)?) => {
        const {
            struct __ConstevalLiteral;

            impl $crate::Literal<<$type as $crate::FromLiteral>::Raw> for __ConstevalLiteral {
                const VALUE: <$type as $crate::FromLiteral>::Raw = $value;
            }

            <$type as $crate::Construct<__ConstevalLiteral>>::VALUE
        }
    };
}
