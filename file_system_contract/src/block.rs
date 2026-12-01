use super::PAGE_BYTES;

/// The block protocol's version, 1.0: the breaking part in bits 31:16 and the additions part in
/// bits 15:0, which stays zero.
///
/// The version covers every number a peer compiles in: the request word (the operation in bits
/// 63:56 and the block count in bits 7:0), each [`Operation`] and what its second word and reply
/// word carry, [`BLOCK_BYTES`], [`LOGICAL_BLOCK_BYTES`], [`TRANSFER_BLOCKS`] and
/// [`MAXIMUM_TRANSFER_BYTES`]. The reply word's error range ([`super::error`]) is shared with the
/// file protocol and covered by both versions.
///
/// Any change to them that a peer can see raises the breaking part, a new operation or code
/// included, and is a breaking release of this crate. The file protocol has its own version
/// ([`crate::file_system::VERSION`]).
///
/// No request carries the version. A program declares it beside [`INTERFACE_ID`] in the note that
/// lists its interfaces, and the program that starts it compares the pair there.
pub const VERSION: u32 = 1 << 16;

/// This interface's number: 14, naming the block protocol.
///
/// The number is this interface's for good. No other interface takes it, and a format change is a
/// new version, never a new number. A program that speaks this interface declares the pair of
/// this id and [`VERSION`] in the note that lists its interfaces.
pub const INTERFACE_ID: u64 = 14;

/// **An operation of the block protocol**: the opcode in bits 63:56 of a request's first word.
///
/// A value this crate does not name survives [`operation`] and [`From<u8>`], so a server can
/// refuse it as unknown ([`Request::decode`]). A file verb is a different type
/// ([`crate::file_system::Operation`]), so one protocol's opcode cannot be packed into the other's
/// request by mistake.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Operation(pub(crate) u8);

impl From<u8> for Operation {
    fn from(opcode: u8) -> Self {
        Self(opcode)
    }
}

impl From<Operation> for u8 {
    fn from(operation: Operation) -> u8 {
        operation.0
    }
}

impl From<Operation> for u64 {
    fn from(operation: Operation) -> u64 {
        operation.0 as u64
    }
}

impl Operation {
    /// Read [`request_block_count`] filesystem blocks starting at block `w1` from the disk into
    /// the shared region. Reply `r0` = 0 on success, or [`super::error::word`] on failure; the
    /// bytes land at the start of the shared region, block `w1` first.
    pub const READ: Self = Self(1);
    /// Write [`request_block_count`] filesystem blocks, now in the shared region, to the disk
    /// starting at block `w1`. Reply `r0` = 0 on success, or [`super::error::word`] on failure.
    pub const WRITE: Self = Self(2);
    /// Ask the disk's size in bytes. The count field and `w1` are 0. Reply `r0` = the size
    /// (always non-negative here).
    pub const GET_SIZE_BYTES: Self = Self(3);
    /// **Make everything the device has already acknowledged durable**:
    /// a `VIRTUAL_IO_BLK_T_FLUSH` the block server does not reply to until the device completes
    /// it. The count field and `w1` are 0.
    ///
    /// Reply `r0` = how many flushes this block server has completed since it started, this one
    /// included, so a success is `>= 1` and strictly increases across calls. `EOPNOTSUPP` (95)
    /// when the device did not offer `VIRTIO_BLK_F_FLUSH`; `EIO` (5) for any status but
    /// `VIRTIO_BLK_S_OK`, `VIRTIO_BLK_S_UNSUPP` included. Both reach a file client unchanged
    /// through [`crate::file_system::Operation::SYNCHRONIZE`].
    pub const FLUSH: Self = Self(4);
    /// **Ask the device's logical block size in bytes**: the smallest unit it reads or writes, and
    /// the unit it writes whole or not at all. The count field and `w1` are 0.
    ///
    /// Reply `r0` = the size, a power of two from 512 to [`BLOCK_BYTES`]. A server that does not
    /// know its device's size answers `EINVAL` (22), and a client never reads a size out of that
    /// refusal. A client that only reads may then assume [`LOGICAL_BLOCK_BYTES`]; one that writes
    /// structures laid out in logical blocks refuses to write.
    pub const GET_LOGICAL_BLOCK_BYTES: Self = Self(5);
}

/// One filesystem block, in bytes: the transfer unit [`Operation::GET_SIZE_BYTES`] and
/// [`Operation::FLUSH`] see and the unit [`request_block_count`] counts in. A server whose
/// filesystem engine uses another block size should check it against this one when it builds, so
/// a change fails the build rather than corrupting a volume.
pub const BLOCK_BYTES: usize = PAGE_BYTES;

/// The logical block size a partition table counts in, in bytes, when the block server cannot say:
/// 512. A server that knows its device's size answers it through
/// [`Operation::GET_LOGICAL_BLOCK_BYTES`]. Stated here once so every consumer that falls back
/// takes the same number, an installer included, which depends on no test data.
pub const LOGICAL_BLOCK_BYTES: u64 = 512;

/// **How many blocks the shared region spans, and the most one [`Operation::READ`] or
/// [`Operation::WRITE`] may carry.** Equal to [`crate::file_system::TRANSFER_PAGES`] on purpose,
/// so a full file request fans out to one block request for each read or write the filesystem
/// engine makes of the disk.
///
/// The device reads and writes the region directly, by direct memory access, so a larger request
/// would overrun it. The count field stores `blocks - 1`, so a first word whose low bits are zero
/// asks for one block, and a caller that reads or writes one block at a time (a partition reader,
/// a formatter) passes 1.
pub const TRANSFER_BLOCKS: usize = 16;

/// The largest payload one [`Operation::READ`] or [`Operation::WRITE`] may carry, in bytes: the
/// whole shared region ([`TRANSFER_BLOCKS`] blocks). A block server refuses a request that asks
/// for more ([`Request::decode`]).
pub const MAXIMUM_TRANSFER_BYTES: usize = TRANSFER_BLOCKS * BLOCK_BYTES;

/// The count field's bits: bits 7:0 of the first word.
const COUNT_BITS: u64 = 0xff;
/// The bits of a block request's first word that carry nothing: bits 55:8, between the count and
/// the operation.
const RESERVED_REQUEST_BITS: u64 = !(COUNT_BITS | (0xff << super::OPERATION_SHIFT));

/// Pack a block request's first word: opcode (bits 63:56, [`super::OPERATION_SHIFT`]) and a
/// block count (bits 7:0, stored as `blocks - 1` so the all-zero low byte decodes as one block).
/// An operation that moves no blocks passes 1, which packs as zero.
///
/// # Errors
///
/// [`RequestError::BlockCountOutOfRange`] when `blocks` is outside `1..=TRANSFER_BLOCKS`. A
/// masked count would reach the server as a different count, a request the caller never made,
/// so the builder refuses rather than masks.
///
/// # Examples
///
/// ```
/// use file_system_contract::block::{self, Operation, RequestError};
///
/// let first_word = block::request(Operation::READ, 4)?;
/// assert_eq!(block::operation(first_word), Operation::READ);
/// assert_eq!(block::request_block_count(first_word), Some(4));
///
/// // The region holds TRANSFER_BLOCKS blocks, so a larger count is refused, never masked.
/// assert!(matches!(
///     block::request(Operation::READ, block::TRANSFER_BLOCKS + 1),
///     Err(RequestError::BlockCountOutOfRange { .. })
/// ));
/// # Ok::<(), RequestError>(())
/// ```
pub const fn request(operation: Operation, blocks: usize) -> Result<u64, RequestError> {
    if blocks < 1 || blocks > TRANSFER_BLOCKS {
        return Err(RequestError::BlockCountOutOfRange { blocks });
    }
    Ok(((operation.0 as u64) << super::OPERATION_SHIFT) | (blocks as u64 - 1))
}

/// Why [`request`] refused to pack a block request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RequestError {
    /// The block count is outside `1..=`[`TRANSFER_BLOCKS`].
    #[non_exhaustive]
    BlockCountOutOfRange {
        /// The count the caller passed.
        blocks: usize,
    },
}

impl core::fmt::Display for RequestError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            RequestError::BlockCountOutOfRange { blocks } => write!(
                formatter,
                "block count {blocks} is outside 1..={TRANSFER_BLOCKS}"
            ),
        }
    }
}

impl core::error::Error for RequestError {}

/// The operation of a block request's first word: bits 63:56, whatever the rest of the word
/// holds. [`Request::decode`] is the reader that refuses a malformed request.
#[must_use]
pub const fn operation(first_word: u64) -> Operation {
    Operation((first_word >> super::OPERATION_SHIFT) as u8)
}

/// The block count of a block request's first word: [`request`]'s inverse. A first word whose
/// low byte is zero decodes as 1.
///
/// `None` when the count field spells more than [`TRANSFER_BLOCKS`]: the eight-bit field can say
/// 256, and the region holds 16. A block server answers `None` with `EINVAL` rather than
/// clamping, because a clamped read returns fewer blocks than the caller asked for and says
/// nothing.
#[must_use]
pub const fn request_block_count(first_word: u64) -> Option<usize> {
    let blocks = ((first_word & COUNT_BITS) + 1) as usize;
    if blocks <= TRANSFER_BLOCKS {
        Some(blocks)
    } else {
        None
    }
}

/// **A request a block server accepts**: an operation this contract defines, a count the region
/// holds, and nothing set where the operation carries nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Request {
    /// The operation.
    pub operation: Operation,
    /// How many blocks the request moves: 1 to [`TRANSFER_BLOCKS`] for [`Operation::READ`] and
    /// [`Operation::WRITE`], and 1 for an operation that moves none.
    pub block_count: usize,
    /// The first block a transfer reads or writes, and 0 for an operation that moves none.
    pub block_index: u64,
}

impl Request {
    /// **Read a request's two words, refusing one a block server does not serve.**
    ///
    /// A server answers a refused request with `EINVAL` and does nothing else. A client sends
    /// zero in every bit its operation does not define. Refusing a set bit, rather than ignoring
    /// it, leaves the bit free for a later version.
    ///
    /// # Errors
    ///
    /// The checks run in this order, and the first that fails is the refusal:
    ///
    /// - [`DecodeError::UnknownOperation`] when the operation is not one this contract defines.
    /// - [`DecodeError::ReservedBitsSet`] when bits 55:8 of the first word are not zero, or, for
    ///   an operation that moves no blocks, the count field or the second word is not zero.
    /// - [`DecodeError::CountOutOfRange`] when the count field spells more than
    ///   [`TRANSFER_BLOCKS`].
    ///
    /// # Examples
    ///
    /// ```
    /// use file_system_contract::block::{self, DecodeError, Operation, Request};
    ///
    /// let first_word = block::request(Operation::WRITE, 2)?;
    /// let asked = Request::decode(first_word, 40)?;
    /// assert_eq!(asked.operation, Operation::WRITE);
    /// assert_eq!((asked.block_count, asked.block_index), (2, 40));
    ///
    /// // FLUSH moves no blocks, so a block index beside it is a refusal.
    /// let flush = block::request(Operation::FLUSH, 1)?;
    /// assert!(Request::decode(flush, 0).is_ok());
    /// assert!(matches!(
    ///     Request::decode(flush, 40),
    ///     Err(DecodeError::ReservedBitsSet { .. })
    /// ));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub const fn decode(first_word: u64, second_word: u64) -> Result<Self, DecodeError> {
        let operation = operation(first_word);
        if operation.0 < Operation::READ.0 || operation.0 > Operation::GET_LOGICAL_BLOCK_BYTES.0 {
            return Err(DecodeError::UnknownOperation { operation });
        }
        let reserved_bits = first_word & RESERVED_REQUEST_BITS;
        let moves_blocks = operation.0 == Operation::READ.0 || operation.0 == Operation::WRITE.0;
        if reserved_bits != 0
            || (!moves_blocks && (first_word & COUNT_BITS != 0 || second_word != 0))
        {
            return Err(DecodeError::ReservedBitsSet {
                first_word: reserved_bits
                    | if moves_blocks {
                        0
                    } else {
                        first_word & COUNT_BITS
                    },
                second_word: if moves_blocks { 0 } else { second_word },
            });
        }
        let Some(block_count) = request_block_count(first_word) else {
            return Err(DecodeError::CountOutOfRange {
                count_field: (first_word & COUNT_BITS) as u8,
            });
        };
        Ok(Self {
            operation,
            block_count,
            block_index: second_word,
        })
    }
}

/// Why [`Request::decode`] refused a block request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DecodeError {
    /// A bit the operation does not define is set.
    #[non_exhaustive]
    ReservedBitsSet {
        /// The set bits of the first word that the operation leaves undefined.
        first_word: u64,
        /// The set bits of the second word that the operation leaves undefined.
        second_word: u64,
    },
    /// The operation is not one this contract defines.
    #[non_exhaustive]
    UnknownOperation {
        /// The operation the first word carries.
        operation: Operation,
    },
    /// The count field spells more blocks than [`TRANSFER_BLOCKS`].
    #[non_exhaustive]
    CountOutOfRange {
        /// The count field as sent, which is the block count less one.
        count_field: u8,
    },
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DecodeError::ReservedBitsSet {
                first_word,
                second_word,
            } => write!(
                formatter,
                "the request sets bits its operation does not define: {first_word:#x} in the \
                 first word and {second_word:#x} in the second"
            ),
            DecodeError::UnknownOperation { operation } => write!(
                formatter,
                "operation {} is not an operation of the block protocol",
                operation.0
            ),
            DecodeError::CountOutOfRange { count_field } => write!(
                formatter,
                "the count field asks for {} blocks, past {TRANSFER_BLOCKS}",
                *count_field as usize + 1
            ),
        }
    }
}

impl core::error::Error for DecodeError {}

/// **The channel's arithmetic, checked by the build rather than by a test**, for
/// `file_system::MAXIMUM_TRANSFER_BYTES`'s reason: this contract has no test harness in an
/// unprivileged process, and a build is the only artifact that can be wrong about it there.
const _: () = {
    assert!(TRANSFER_BLOCKS >= 1);
    assert!(TRANSFER_BLOCKS <= 256); // the 8-bit count field's range
    assert!(MAXIMUM_TRANSFER_BYTES == TRANSFER_BLOCKS * BLOCK_BYTES);
    // A first word whose count field is zero must mean one block, which is what an operation that
    // moves no blocks sends.
    assert!(matches!(request_block_count(0), Some(1)));
};

#[cfg(test)]
mod tests;
