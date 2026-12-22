## Caller scope in a literal expression

```rust
use consteval::literal;
use core::{mem::size_of, num::NonZeroUsize};

struct Caller(u64);

impl Caller {
    fn size_plus_one() -> NonZeroUsize {
        literal!(NonZeroUsize, size_of::<Self>() + 1)
    }
}

assert_eq!(Caller::size_plus_one().get(), size_of::<Caller>() + 1);
```

## A value supplied by a const generic parameter

```rust
use consteval::literal;
use core::num::NonZeroUsize;

fn make<const N: usize>() -> NonZeroUsize {
    literal!(NonZeroUsize, N)
}

assert_eq!(make::<8>().get(), 8);
```

## A zero literal in an uninstantiated generic function

```rust,compile_fail,E0080
use consteval::literal;
use core::num::NonZeroUsize;

fn unused<T>() -> NonZeroUsize {
    literal!(NonZeroUsize, 0)
}
```
