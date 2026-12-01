/// Bytes one record takes. Also the value
/// [`crate::file_system::Operation::GET_VOLUME_STATISTICS`] answers with on success; see the
/// module header on why the length is the version.
pub const RECORD_BYTES: usize = 24;

/// **The volume's numbers, as one record carries them.**
///
/// A later version of the record may carry more fields, so the struct cannot be built outside
/// this crate; [`decode`] is how a client gets one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct VolumeStatistics {
    /// The allocation unit, in bytes.
    pub block_bytes: u64,
    /// The volume's size, in allocation units.
    pub total_blocks: u64,
    /// How many allocation units are free.
    pub free_blocks: u64,
}

impl VolumeStatistics {
    /// The volume's size in bytes ([`total_bytes`]).
    #[must_use]
    pub const fn total_bytes(&self) -> u64 {
        total_bytes(self.block_bytes, self.total_blocks)
    }

    /// The free bytes ([`free_bytes`]).
    #[must_use]
    pub const fn free_bytes(&self) -> u64 {
        free_bytes(self.block_bytes, self.free_blocks)
    }
}

/// Write a record at the start of `out`, returning its length, or `None` if it does not fit.
pub fn encode(
    block_bytes: u64,
    total_blocks: u64,
    free_blocks: u64,
    out: &mut [u8],
) -> Option<usize> {
    if out.len() < RECORD_BYTES {
        return None;
    }
    out[0..8].copy_from_slice(&block_bytes.to_le_bytes());
    out[8..16].copy_from_slice(&total_blocks.to_le_bytes());
    out[16..24].copy_from_slice(&free_blocks.to_le_bytes());
    Some(RECORD_BYTES)
}

/// Read a record from the start of `buf` (the reply-word count of bytes a
/// `file_system::Operation::GET_VOLUME_STATISTICS` reply filled). `None` if the reply is shorter
/// than this version of the record, which is what a truncated reply looks like and must not be read
/// as zeroes.
///
/// # Examples
///
/// ```
/// use file_system_contract::volume_statistics;
///
/// let mut page = [0u8; volume_statistics::RECORD_BYTES];
/// let used = volume_statistics::encode(4096, 1 << 20, 3 << 18, &mut page).unwrap();
/// let statistics = volume_statistics::decode(&page[..used]).unwrap();
/// assert_eq!(statistics.block_bytes, 4096);
/// assert_eq!(statistics.total_bytes(), 4 << 30);
/// assert_eq!(statistics.free_bytes(), 3 << 30);
///
/// // A reply cut short is not a volume of zero bytes.
/// assert_eq!(volume_statistics::decode(&page[..used - 1]), None);
/// ```
pub fn decode(buf: &[u8]) -> Option<VolumeStatistics> {
    if buf.len() < RECORD_BYTES {
        return None;
    }
    let w = |at: usize| u64::from_le_bytes(buf[at..at + 8].try_into().unwrap());
    Some(VolumeStatistics {
        block_bytes: w(0),
        total_blocks: w(8),
        free_blocks: w(16),
    })
}

/// The volume's size in bytes, saturating rather than wrapping: the numbers come off a disk and
/// a corrupt pair must not become a small plausible answer.
pub const fn total_bytes(block_bytes: u64, total_blocks: u64) -> u64 {
    block_bytes.saturating_mul(total_blocks)
}

/// The free bytes, saturating for [`total_bytes`]'s reason.
pub const fn free_bytes(block_bytes: u64, free_blocks: u64) -> u64 {
    block_bytes.saturating_mul(free_blocks)
}

#[cfg(test)]
mod tests;
