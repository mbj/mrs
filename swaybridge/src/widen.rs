//! Lossless integer widenings std offers no `From` for, because `usize` could
//! in principle be narrower than 32 or wider than 64 bits. Checked here once,
//! at compile time, for the targets swaybridge builds on.

const _: () = assert!(usize::BITS >= u32::BITS);
const _: () = assert!(u64::BITS >= usize::BITS);

pub(crate) const fn usize_from_u32(value: u32) -> usize {
    value as usize
}

pub(crate) const fn u64_from_usize(value: usize) -> u64 {
    value as u64
}
