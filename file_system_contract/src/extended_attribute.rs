/// The longest attribute **name**, in bytes. 255, which is Linux's `XATTR_NAME_MAX`, chosen so
/// that nothing Samba writes is refused for its name: `user.org.netatalk.Metadata` and
/// `user.com.apple.metadata:_kMDItemUserTags` are both well inside it, and a limit that refused
/// a real client's name would be discovered on the board rather than here. It is also exactly
/// what one length byte holds, which is what makes [`list`]'s records a byte cheaper than
/// [`super::directory_entry`]'s.
pub const MAXIMUM_NAME_BYTES: usize = 255;

/// The longest attribute **value**, in bytes.
///
/// Three kibibytes, set by the transport: [`file_system::Operation::SET_EXTENDED_ATTRIBUTE`]
/// carries a name and a value in one [`super::PAGE_BYTES`], so `MAXIMUM_NAME_BYTES +
/// MAXIMUM_VALUE_BYTES` must fit 4096 with room to spare. Apple's `AFP_AfpInfo` is 60 bytes and a
/// `FinderInfo` blob 32, while Samba's `streams_xattr` can ask for far more.
///
/// **BUGS.** A larger value is refused with [`E2BIG`], loudly, since a filesystem
/// declares what it offers and must be truthful; lifting the limit means chunking the transfer.
pub const MAXIMUM_VALUE_BYTES: usize = 3072;

/// The most attributes one file or directory may carry.
///
/// Sixteen, and it is the number that makes [`file_system::Operation::LIST_EXTENDED_ATTRIBUTES`]
/// complete in one reply: sixteen names of [`MAXIMUM_NAME_BYTES`] bytes plus their length prefixes
/// is 4096 bytes, exactly one [`super::PAGE_BYTES`]. A cursor would otherwise be needed, and a
/// cursored listing can be observed half-changed, which is a worse property than a ceiling. Samba
/// with `fruit` uses a handful per file.
///
/// **BUGS.** The seventeenth attribute is [`ENOSPC`], not an eviction.
pub const MAXIMUM_ATTRIBUTES: usize = 16;

/// The largest **kind** code, [`i32::MAX`] as a `u32`. See this module's header: the kind rides
/// in a reply word whose sign bit means "error", so bit 31 is not available to it.
pub const MAXIMUM_KIND: u32 = i32::MAX as u32;

/// The kind a POSIX-style client writes: an uninterpreted byte string. Zero, so a client that
/// knows nothing about kinds writes the right one by writing nothing.
pub const RAW: u32 = 0;

/// `ENODATA`: the named attribute is not set on this node. The only error that means absence,
/// which is the discipline `ENOENT` earns in [`directory::explain`]: an instrument that reads any
/// failure as "not there" reports filesystems that never existed.
///
/// The POSIX error number, spelled as `errno.h` spells it.
#[doc(alias = "no data available")]
pub const ENODATA: i32 = 61;
/// `ERANGE`: the name is empty, longer than [`MAXIMUM_NAME_BYTES`], or holds a zero byte. A fact
/// about the name, not about the capability.
///
/// The POSIX error number, spelled as `errno.h` spells it.
#[doc(alias = "result out of range")]
pub const ERANGE: i32 = 34;
/// `E2BIG`: the value is longer than [`MAXIMUM_VALUE_BYTES`].
///
/// The POSIX error number, spelled as `errno.h` spells it.
#[doc(alias = "argument list too long")]
pub const E2BIG: i32 = 7;
/// `ENOSPC`: the node already holds [`MAXIMUM_ATTRIBUTES`] attributes and this would be a new one.
///
/// The POSIX error number, spelled as `errno.h` spells it.
#[doc(alias = "no space left on device")]
pub const ENOSPC: i32 = 28;
/// `EOPNOTSUPP`: **this capability does not offer extended attributes at all.**
///
/// The rule is that a backend which cannot meet a verb's guarantee does not offer
/// the verb, and that the refusal is loud. A caretaker (a proxy that narrows a directory
/// capability to a subtree, a set of names or one file) answers this: it serves this same protocol
/// over a narrowed namespace and do not forward attribute requests, so a program behind one
/// learns that its capability does not carry attributes rather than that its request was
/// malformed. `EINVAL` would have been the silent degradation, because it reads as "you sent
/// nonsense" rather than "this does not do that".
///
/// The POSIX error number, spelled as `errno.h` spells it.
#[doc(alias = "operation not supported")]
pub const ENOTSUP: i32 = 95;

/// **The reserved name the attribute store lives under**, in the image root.
///
/// Every name-taking verb refuses it with `EINVAL`, as for `..`, and
/// [`file_system::Operation::READ_DIRECTORY`] skips it, in every directory, so no client reaches
/// attributes as ordinary bytes. Recovery does see it: a host tool that extracts an image and
/// upstream's FUSE (filesystem in userspace) mount carry it out with the files, a decision and not
/// a leak.
///
/// **BUGS.** No file anywhere on a filesystem of this stack can be called `.extended-attributes`,
/// at any rights.
pub const STORE_DIRECTORY: &str = ".extended-attributes";

/// Pack [`file_system::Operation::SET_EXTENDED_ATTRIBUTE`]'s second word: the value's type code in
/// the high 32 bits, its length in the low 32. The name's length rides in the request word's own
/// length field, as every other verb's payload length does, so the two lengths never share a field.
///
/// # Panics
///
/// When `value_len` needs more than 32 bits, because a masked length would name a shorter value
/// than the caller wrote. The panic is provisional (restrictive first).
pub const fn specification(kind: u32, value_len: u64) -> u64 {
    assert!(value_len <= u32::MAX as u64);
    ((kind as u64) << 32) | value_len
}
/// The type code from a [`file_system::Operation::SET_EXTENDED_ATTRIBUTE`] second word.
pub const fn specification_kind(second_word: u64) -> u32 {
    (second_word >> 32) as u32
}
/// The value length from a [`file_system::Operation::SET_EXTENDED_ATTRIBUTE`] second word.
pub const fn specification_value_len(second_word: u64) -> usize {
    (second_word & 0xffff_ffff) as usize
}

/// Pack [`file_system::Operation::GET_EXTENDED_ATTRIBUTE`]'s reply: the kind in the high bits, the
/// value's length in the low 32.
///
/// **It is an [`i64`] and it must stay non-negative**, because this whole protocol's error
/// boundary is "negative is a negated errno" ([`super::error::word`]). That is what costs the kind
/// its 32nd bit, and it is the right trade: a separate reply word does not exist, and a header
/// in front of the value would make every client copy the value twice.
///
/// `kind` must be at most [`MAXIMUM_KIND`] and `value_len` must fit 32 bits; a caller that passes
/// more is a bug, and the packer panics rather than hand back a different kind or length. The
/// store never yields such a kind ([`store::iter`] stops before one), so the server, which packs
/// what the store read, never reaches the panic.
pub const fn reply(kind: u32, value_len: usize) -> i64 {
    assert!(kind <= MAXIMUM_KIND && value_len <= u32::MAX as usize);
    ((kind as i64) << 32) | value_len as i64
}
/// The kind of a [`file_system::Operation::GET_EXTENDED_ATTRIBUTE`] reply. Only meaningful when the
/// reply is non-negative.
pub const fn reply_kind(reply_word: i64) -> u32 {
    ((reply_word >> 32) as u32) & MAXIMUM_KIND
}
/// The value's length, in bytes, of a [`file_system::Operation::GET_EXTENDED_ATTRIBUTE`] reply.
pub const fn reply_value_len(reply_word: i64) -> usize {
    (reply_word as u64 & 0xffff_ffff) as usize
}

/// Whether `name` is a name this store can hold: non-empty, at most [`MAXIMUM_NAME_BYTES`] bytes,
/// and free of zero bytes.
///
/// **Bytes, not UTF-8, and no namespace prefix is required.** Linux insists on
/// `user.`/`security.`/`trusted.` because those namespaces mean different privilege; there is no
/// privilege here to mean, so requiring the prefix would be inventing a policy to enforce. A zero
/// byte is the one byte refused, because every client that will ever write one of these names
/// (Samba, and anything speaking the POSIX API) hands it over as a C string, and a name with a zero
/// byte in it would come back shorter than it went out.
pub const fn is_valid_name(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > MAXIMUM_NAME_BYTES {
        return false;
    }
    let mut i = 0;
    while i < name.len() {
        if name[i] == 0 {
            return false;
        }
        i += 1;
    }
    true
}

/// **How [`file_system::Operation::LIST_EXTENDED_ATTRIBUTES`] packs names into the shared page**:
/// one length byte, then that many bytes of name, repeated. No flags byte and no type code, because
/// a listing answers "what is attached" and [`file_system::Operation::GET_EXTENDED_ATTRIBUTE`]
/// answers "what is it"; carrying the kind here would double the record header to save a round trip
/// nobody has asked for.
///
/// The reply's `r0` is how many bytes were filled, so a client iterates until it has consumed
/// exactly that many, exactly as [`super::directory_entry`] works.
pub mod list {
    /// Bytes one record takes: one for the length, plus the name.
    pub const fn record_len(name_len: usize) -> usize {
        1 + name_len
    }

    /// The most bytes a complete listing can occupy: every attribute a node may hold, at the
    /// longest name each. Equal to [`super::super::PAGE_BYTES`], which is what lets
    /// [`crate::file_system::Operation::LIST_EXTENDED_ATTRIBUTES`] answer without a cursor.
    pub const MAXIMUM_BYTES: usize =
        super::MAXIMUM_ATTRIBUTES * record_len(super::MAXIMUM_NAME_BYTES);

    /// Write one record at the start of `out`, returning its length, or `None` if it does not
    /// fit or the name is not one this store holds.
    pub fn encode(name: &[u8], out: &mut [u8]) -> Option<usize> {
        let n = record_len(name.len());
        if !super::is_valid_name(name) || out.len() < n {
            return None;
        }
        out[0] = name.len() as u8;
        out[1..n].copy_from_slice(name);
        Some(n)
    }

    /// Walk the records in `buf` (exactly the reply-word count of bytes a
    /// [`crate::file_system::Operation::LIST_EXTENDED_ATTRIBUTES`] reply filled). Stops at a zero
    /// length byte and at the first record that runs off the end, which is what a truncated reply
    /// looks like and must not be read as a name. [`Names::damage_offset`] then tells the second
    /// stop from the first.
    ///
    /// # Examples
    ///
    /// ```
    /// use file_system_contract::extended_attribute::list;
    ///
    /// let mut page = [0u8; list::MAXIMUM_BYTES];
    /// let mut used = list::encode(b"user.comment", &mut page).unwrap();
    /// used += list::encode(b"user.mime_type", &mut page[used..]).unwrap();
    ///
    /// let names: Vec<&[u8]> = list::iter(&page[..used]).collect();
    /// assert_eq!(names, [&b"user.comment"[..], &b"user.mime_type"[..]]);
    ///
    /// // A reply cut inside its second record ends early, and says where.
    /// let mut cut = list::iter(&page[..used - 1]);
    /// assert_eq!(cut.by_ref().count(), 1);
    /// assert_eq!(cut.damage_offset(), Some(13));
    /// ```
    pub fn iter(buf: &[u8]) -> Names<'_> {
        Names {
            buf,
            at: 0,
            damage: None,
        }
    }

    /// The iterator [`iter`] returns.
    #[derive(Clone, Debug)]
    pub struct Names<'a> {
        buf: &'a [u8],
        at: usize,
        damage: Option<usize>,
    }

    impl Names<'_> {
        /// **Where the walk stopped at a record it could not read**, in bytes from the start of
        /// the buffer: `Some` once [`Iterator::next`] has answered `None` at a record that runs
        /// off the end, and `None` while the walk goes on or when it ended at the buffer's end or
        /// a zero length byte.
        pub const fn damage_offset(&self) -> Option<usize> {
            self.damage
        }
    }

    impl<'a> Iterator for Names<'a> {
        type Item = &'a [u8];

        fn next(&mut self) -> Option<Self::Item> {
            let len = *self.buf.get(self.at)? as usize;
            if len == 0 {
                return None;
            }
            let Some(name) = self.buf.get(self.at + 1..self.at + 1 + len) else {
                self.damage = Some(self.at);
                return None;
            };
            self.at += record_len(len);
            Some(name)
        }
    }

    impl core::iter::FusedIterator for Names<'_> {}
}

/// **The store's on-disk record format, and the layer's semantics as pure functions.**
///
/// One node's attributes are one blob of records, each a [`store::RECORD_HEADER_BYTES`]-byte header
/// (a name length, a `u32` kind, a `u16` value length, little-endian), then the name, then the
/// value. The filesystem server keeps one blob per node in a file named for the node's number, the
/// `u32` its engine identifies the node by ([`store::file_name`]), inside [`STORE_DIRECTORY`], so
/// attributes follow a file across a rename. The format is public so its rules are host-tested and
/// a recovery tool can read it.
pub mod store {
    use super::{
        E2BIG, ENODATA, ENOSPC, ERANGE, MAXIMUM_ATTRIBUTES, MAXIMUM_KIND, MAXIMUM_VALUE_BYTES,
        is_valid_name,
    };

    /// A record's fixed header: one byte of name length, four of kind, two of value length.
    pub const RECORD_HEADER_BYTES: usize = 1 + 4 + 2;

    /// Bytes one record occupies.
    pub const fn record_len(name_len: usize, value_len: usize) -> usize {
        RECORD_HEADER_BYTES + name_len + value_len
    }

    /// The largest a node's whole blob can be: [`MAXIMUM_ATTRIBUTES`] records at the widest each.
    /// This is the ceiling on what one node costs the store, and the reason the count limit exists
    /// at all rather than being left to the disk.
    pub const MAXIMUM_BYTES: usize =
        MAXIMUM_ATTRIBUTES * record_len(super::MAXIMUM_NAME_BYTES, MAXIMUM_VALUE_BYTES);

    /// The name of the file that holds a node's blob: its node number in lowercase hex, always
    /// eight characters, so the store directory's entries sort and read predictably in a
    /// recovery listing.
    pub const fn file_name(node_id: u32) -> [u8; 8] {
        let mut out = [b'0'; 8];
        let mut i = 0;
        while i < 8 {
            let nibble = ((node_id >> (28 - 4 * i)) & 0xf) as u8;
            out[i] = if nibble < 10 {
                b'0' + nibble
            } else {
                b'a' + nibble - 10
            };
            i += 1;
        }
        out
    }

    /// **One attribute, as a blob's record carries it.**
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    #[non_exhaustive]
    pub struct Attribute<'a> {
        /// The attribute's name.
        pub name: &'a [u8],
        /// Its type code, which the store keeps and never interprets.
        pub kind: u32,
        /// Its value.
        pub value: &'a [u8],
    }

    /// Walk a blob's records: one [`Attribute`] each.
    ///
    /// Stops at a zero name length and at the end of the blob, which is where a blob ends, and at
    /// the first record that runs off the end. That last stop is what a **truncated** blob looks
    /// like, and it may not be read as an attribute: a torn write that left half a record behind
    /// must produce fewer attributes, never a value with somebody else's bytes on the end of it. It
    /// stops too at a record whose kind is past [`super::MAXIMUM_KIND`], which [`set`] never
    /// writes, so a damaged blob cannot hand [`super::reply`] a kind it refuses.
    /// [`Records::damage_offset`] tells these last two stops from the end.
    pub fn iter(blob: &[u8]) -> Records<'_> {
        Records {
            blob,
            at: 0,
            damage: None,
        }
    }

    /// How many attributes a blob holds.
    pub fn count(blob: &[u8]) -> usize {
        iter(blob).count()
    }

    /// The value and kind of one attribute, or `None` if it is not set.
    pub fn get<'a>(blob: &'a [u8], name: &[u8]) -> Option<(u32, &'a [u8])> {
        iter(blob)
            .find(|attribute| attribute.name == name)
            .map(|attribute| (attribute.kind, attribute.value))
    }

    /// Write the [`super::list`] records for every attribute in `blob` into `out`, returning the
    /// bytes used. A complete listing always fits [`super::list::MAXIMUM_BYTES`]; a shorter `out`
    /// stops before the record that will not fit rather than splitting one.
    pub fn list(blob: &[u8], out: &mut [u8]) -> usize {
        let mut used = 0;
        for attribute in iter(blob) {
            match super::list::encode(attribute.name, &mut out[used..]) {
                Some(n) => used += n,
                None => break,
            }
        }
        used
    }

    /// **Set `name` to `value`, producing the new blob in `out` and returning its length.** An
    /// existing attribute is replaced in place, so
    /// [`crate::file_system::Operation::LIST_EXTENDED_ATTRIBUTES`]'s order does not shuffle; a new
    /// one is appended.
    ///
    /// `out` must hold `blob.len() + record_len(name.len(), value.len())`, which is enough for any
    /// blob this function wrote. A damaged blob that holds `name` twice has both copies replaced,
    /// so a longer value can need more room than that.
    ///
    /// # Errors
    ///
    /// [`EditError::Rejected`] with the errno a server answers as it stands: [`ERANGE`] for a name
    /// the store cannot hold, [`E2BIG`] for a value past [`MAXIMUM_VALUE_BYTES`], `EINVAL` (22) for
    /// a kind past [`MAXIMUM_KIND`], and [`ENOSPC`] for a seventeenth attribute or an `out` too
    /// short. [`EditError::Damaged`] for a blob whose walk stopped short of its end
    /// ([`Records::damage_offset`]), so the edit never drops what follows the damage.
    ///
    /// # Examples
    ///
    /// A node with no attributes gains one and has it replaced.
    ///
    /// ```
    /// use file_system_contract::extended_attribute::{RAW, store};
    ///
    /// let mut blob = [0u8; 64];
    /// let n = store::set(&[], b"user.comment", RAW, b"draft", &mut blob)?;
    /// assert_eq!(store::get(&blob[..n], b"user.comment"), Some((RAW, &b"draft"[..])));
    ///
    /// let mut replaced = [0u8; 64];
    /// let n = store::set(&blob[..n], b"user.comment", RAW, b"final", &mut replaced)?;
    /// assert_eq!(store::count(&replaced[..n]), 1);
    ///
    /// // A blob cut inside its record is damaged, and an edit refuses it rather than drop it.
    /// assert_eq!(
    ///     store::set(&replaced[..n - 1], b"user.title", RAW, b"x", &mut blob),
    ///     Err(store::EditError::Damaged { offset: 0 }),
    /// );
    /// # Ok::<(), store::EditError>(())
    /// ```
    pub fn set(
        blob: &[u8],
        name: &[u8],
        kind: u32,
        value: &[u8],
        out: &mut [u8],
    ) -> Result<usize, EditError> {
        if !is_valid_name(name) {
            return Err(EditError::Rejected { code: ERANGE });
        }
        if value.len() > MAXIMUM_VALUE_BYTES {
            return Err(EditError::Rejected { code: E2BIG });
        }
        if kind > MAXIMUM_KIND {
            return Err(EditError::Rejected {
                code: system_call_einval(),
            });
        }
        let mut walk = iter(blob);
        let records = walk.by_ref().count();
        if let Some(offset) = walk.damage_offset() {
            return Err(EditError::Damaged { offset });
        }
        let no_room = EditError::Rejected { code: ENOSPC };
        let mut used = 0;
        let mut replaced = false;
        for attribute in iter(blob) {
            let (n, k, v) = if attribute.name == name {
                replaced = true;
                (name, kind, value)
            } else {
                (attribute.name, attribute.kind, attribute.value)
            };
            used += write_record(&mut out[used..], n, k, v).ok_or(no_room)?;
        }
        if !replaced {
            if records >= MAXIMUM_ATTRIBUTES {
                return Err(no_room);
            }
            used += write_record(&mut out[used..], name, kind, value).ok_or(no_room)?;
        }
        Ok(used)
    }

    /// **Remove `name`, producing the new blob in `out` and returning its length.** `out` must be
    /// at least `blob.len()`.
    ///
    /// # Errors
    ///
    /// [`EditError::Rejected`] with [`ERANGE`] for a name the store cannot hold, with
    /// [`ENODATA`] when `name` was not set (the caller asked about one specific thing, so "it was
    /// not there" is the answer rather than a silent success), and with [`ENOSPC`] when a record
    /// the walk read is one the store never writes. [`EditError::Damaged`] for a blob whose walk
    /// stopped short of its end, as [`set`] refuses one.
    ///
    /// # Examples
    ///
    /// ```
    /// use file_system_contract::extended_attribute::{ENODATA, RAW, store};
    ///
    /// let mut blob = [0u8; 64];
    /// let n = store::set(&[], b"user.comment", RAW, b"draft", &mut blob)?;
    /// let mut emptied = [0u8; 64];
    /// assert_eq!(store::remove(&blob[..n], b"user.comment", &mut emptied)?, 0);
    /// assert_eq!(
    ///     store::remove(&[], b"user.comment", &mut emptied),
    ///     Err(store::EditError::Rejected { code: ENODATA }),
    /// );
    /// # Ok::<(), store::EditError>(())
    /// ```
    pub fn remove(blob: &[u8], name: &[u8], out: &mut [u8]) -> Result<usize, EditError> {
        if !is_valid_name(name) {
            return Err(EditError::Rejected { code: ERANGE });
        }
        let mut walk = iter(blob);
        walk.by_ref().for_each(drop);
        if let Some(offset) = walk.damage_offset() {
            return Err(EditError::Damaged { offset });
        }
        let mut used = 0;
        let mut found = false;
        for attribute in iter(blob) {
            if attribute.name == name {
                found = true;
                continue;
            }
            used += write_record(
                &mut out[used..],
                attribute.name,
                attribute.kind,
                attribute.value,
            )
            .ok_or(EditError::Rejected { code: ENOSPC })?;
        }
        if found {
            Ok(used)
        } else {
            Err(EditError::Rejected { code: ENODATA })
        }
    }

    /// **Why [`set`] or [`remove`] refused**: an error number for the serve loop to answer, or
    /// damage in the blob, with its offset.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    #[non_exhaustive]
    pub enum EditError {
        /// The request was refused with this error number, one the serve loop answers as it is.
        Rejected {
            /// The error number: [`ERANGE`], [`E2BIG`], `EINVAL`, [`ENOSPC`] or [`ENODATA`].
            code: i32,
        },
        /// The blob holds a record the walk could not read, so an edit would drop it and every
        /// record after it. The store needs repair, which is the server's to report.
        Damaged {
            /// Where the unreadable record starts, in bytes from the start of the blob.
            offset: usize,
        },
    }

    impl core::fmt::Display for EditError {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            match self {
                Self::Rejected { code } => write!(f, "the edit was refused with error {code}"),
                Self::Damaged { offset } => {
                    write!(f, "the attribute store is damaged at byte {offset}")
                }
            }
        }
    }

    impl core::error::Error for EditError {}

    /// `EINVAL`, spelled here so this module needs no dependency on the error crate. The kind
    /// field is the only thing that answers it: a code with bit 31 set cannot ride home in a
    /// reply word, and truncating it would hand back a type that was never written.
    const fn system_call_einval() -> i32 {
        22
    }

    /// Lay one record at the start of `out`; `None` if it does not fit.
    fn write_record(out: &mut [u8], name: &[u8], kind: u32, value: &[u8]) -> Option<usize> {
        let n = record_len(name.len(), value.len());
        if out.len() < n
            || name.len() > super::MAXIMUM_NAME_BYTES
            || value.len() > MAXIMUM_VALUE_BYTES
        {
            return None;
        }
        out[0] = name.len() as u8;
        out[1..5].copy_from_slice(&kind.to_le_bytes());
        out[5..7].copy_from_slice(&(value.len() as u16).to_le_bytes());
        out[RECORD_HEADER_BYTES..RECORD_HEADER_BYTES + name.len()].copy_from_slice(name);
        out[RECORD_HEADER_BYTES + name.len()..n].copy_from_slice(value);
        Some(n)
    }

    /// The iterator [`iter`] returns.
    #[derive(Clone, Debug)]
    pub struct Records<'a> {
        blob: &'a [u8],
        at: usize,
        damage: Option<usize>,
    }

    impl Records<'_> {
        /// **Where the walk stopped at a record it could not read**, in bytes from the start of
        /// the blob: `Some` once [`Iterator::next`] has answered `None` at a record that runs off
        /// the end or carries a kind past [`super::MAXIMUM_KIND`], and `None` while the walk goes
        /// on or when it ended at the blob's end or a zero name length.
        pub const fn damage_offset(&self) -> Option<usize> {
            self.damage
        }
    }

    impl<'a> Iterator for Records<'a> {
        type Item = Attribute<'a>;

        fn next(&mut self) -> Option<Self::Item> {
            if self.blob.get(self.at).is_none_or(|&name_len| name_len == 0) {
                return None;
            }
            let Some(record) = self.read() else {
                self.damage = Some(self.at);
                return None;
            };
            self.at += record_len(record.name.len(), record.value.len());
            Some(record)
        }
    }

    impl<'a> Records<'a> {
        /// The record at the walk's position, or `None` when it runs off the end or carries a
        /// kind [`set`] never writes.
        fn read(&self) -> Option<Attribute<'a>> {
            let head = self.blob.get(self.at..self.at + RECORD_HEADER_BYTES)?;
            let name_len = head[0] as usize;
            let kind = u32::from_le_bytes([head[1], head[2], head[3], head[4]]);
            if kind > super::MAXIMUM_KIND {
                return None;
            }
            let value_len = u16::from_le_bytes([head[5], head[6]]) as usize;
            let body = self.at + RECORD_HEADER_BYTES;
            let name = self.blob.get(body..body + name_len)?;
            let value = self
                .blob
                .get(body + name_len..body + name_len + value_len)?;
            Some(Attribute { name, kind, value })
        }
    }

    impl core::iter::FusedIterator for Records<'_> {}
}

use super::{directory, file_system};

/// A [`file_system::Operation::SET_EXTENDED_ATTRIBUTE`] carries a name and a value in one page, so
/// the two limits together must leave the transport room. Checked at compile time because both
/// sides are constants: a change that broke it should fail the build rather than wait for a request
/// that happens to be wide.
const _: () = assert!(MAXIMUM_NAME_BYTES + MAXIMUM_VALUE_BYTES <= super::PAGE_BYTES);
/// And a complete listing must fit one page, which is what lets
/// [`file_system::Operation::LIST_EXTENDED_ATTRIBUTES`] have no cursor.
const _: () = assert!(list::MAXIMUM_BYTES <= super::PAGE_BYTES);
/// The four verbs must not collide with the thirteen that were already on the wire.
const _: () = assert!(
    file_system::Operation::GET_EXTENDED_ATTRIBUTE.0 > file_system::Operation::REMOVE_DIRECTORY.0
);
/// The rights these verbs consult are the ones [`file_system::Operation::READ`] and
/// [`file_system::Operation::WRITE`] consult; nothing here invents a rung, so a mask this module
/// needs is a mask the ladder already defines.
const _: () =
    assert!((directory::rights::READ | directory::rights::WRITE) & !directory::rights::ALL == 0);

#[cfg(test)]
mod tests;
