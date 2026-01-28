pub struct Mapping {
    pub file: std::fs::File,
    pub memory: memmap2::MmapMut,
}

impl Mapping {
    pub fn new(name: &str, size: usize) -> std::io::Result<Self> {
        let fd = rustix::fs::memfd_create(name, rustix::fs::MemfdFlags::CLOEXEC)?;

        rustix::fs::ftruncate(&fd, crate::widen::u64_from_usize(size))?;

        let file = std::fs::File::from(fd);

        // SAFETY: the memfd is private to this process and the compositor it is
        // handed to. Callers only touch a buffer's pixels while the protocol
        // says the compositor is not: after a release, or after a capture has
        // completed.
        let memory = unsafe { memmap2::MmapMut::map_mut(&file) }?;

        Ok(Self { file, memory })
    }
}
