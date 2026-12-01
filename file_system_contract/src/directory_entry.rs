/// The entry is a directory, so [`crate::file_system::Operation::OPEN_DIRECTORY`] is the verb for
/// it rather than [`crate::file_system::Operation::OPEN`]. Carried because a listing whose reader
/// has to open every name to find out what it is turns one enumeration into N opens, and because
/// completion wants to know.
pub const IS_DIRECTORY: u8 = 1 << 0;

/// Bytes one record takes: two for the header, plus the name.
pub const fn record_len(name_len: usize) -> usize {
    2 + name_len
}

/// Write one record at the start of `out`, returning its length, or `None` if it does not fit, the
/// name is empty or the name is too long to encode.
///
/// An empty name is refused because no directory entry has one, and because the two sibling
/// encodings ([`super::start_conventions::nameset`] and the attribute name list) cannot carry one:
/// zero is their terminator. A server that meets such a name ends the listing before it, as it does
/// for a name past 255 bytes. The refusal is provisional (restrictive first); [`iter`] still reads
/// an empty name, so relaxing it later breaks no reader.
pub fn encode(name: &[u8], is_directory: bool, out: &mut [u8]) -> Option<usize> {
    let n = record_len(name.len());
    if name.is_empty() || name.len() > u8::MAX as usize || out.len() < n {
        return None;
    }
    out[0] = if is_directory { IS_DIRECTORY } else { 0 };
    out[1] = name.len() as u8;
    out[2..n].copy_from_slice(name);
    Some(n)
}

/// Walk the records in `buf` (exactly the reply-word count of bytes a
/// `file_system::Operation::READ_DIRECTORY` reply filled). Stops at the first record that runs off
/// the end, which is what a truncated reply looks like and which must not be read as a name. It
/// stops too at a record whose flags byte sets a bit other than [`IS_DIRECTORY`]: a server sends
/// zero there, so a set bit is damage or a later version, and neither may be read as this version's
/// entry. [`Entries::damage_offset`] then tells that stop from the end of the listing.
///
/// # Examples
///
/// A server packs two entries into the shared page, and the client walks them back.
///
/// ```
/// use file_system_contract::directory_entry;
///
/// let mut page = [0u8; 64];
/// let mut used = directory_entry::encode(b"notes", true, &mut page).unwrap();
/// used += directory_entry::encode(b"report.txt", false, &mut page[used..]).unwrap();
///
/// let mut entries = directory_entry::iter(&page[..used]);
/// let first = entries.next().unwrap();
/// assert_eq!((first.name, first.is_directory), (&b"notes"[..], true));
/// let second = entries.next().unwrap();
/// assert_eq!((second.name, second.is_directory), (&b"report.txt"[..], false));
/// assert_eq!(entries.next(), None);
/// assert_eq!(entries.damage_offset(), None);
///
/// // A reply cut inside its second record ends early, and says where.
/// let mut cut = directory_entry::iter(&page[..used - 1]);
/// assert_eq!(cut.by_ref().count(), 1);
/// assert_eq!(cut.damage_offset(), Some(7));
/// ```
pub fn iter(buf: &[u8]) -> Entries<'_> {
    Entries {
        buf,
        at: 0,
        damage: None,
    }
}

/// **One directory entry, as a record carries it.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Entry<'a> {
    /// The entry's name: bytes, never empty in a record [`encode`] wrote.
    pub name: &'a [u8],
    /// Whether the entry is a directory ([`IS_DIRECTORY`]).
    pub is_directory: bool,
}

/// The iterator [`iter`] returns: one [`Entry`] per record.
#[derive(Clone, Debug)]
pub struct Entries<'a> {
    buf: &'a [u8],
    at: usize,
    damage: Option<usize>,
}

impl Entries<'_> {
    /// **Where the walk stopped at a record it could not read**, in bytes from the start of the
    /// buffer: `Some` once [`Iterator::next`] has answered `None` short of the buffer's end, and
    /// `None` while the walk goes on or when it read every byte.
    pub const fn damage_offset(&self) -> Option<usize> {
        self.damage
    }
}

impl<'a> Iterator for Entries<'a> {
    type Item = Entry<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.at == self.buf.len() {
            return None;
        }
        let Some(record) = self.read() else {
            self.damage = Some(self.at);
            return None;
        };
        self.at += record_len(record.name.len());
        Some(record)
    }
}

impl<'a> Entries<'a> {
    /// The record at the walk's position, or `None` when it runs off the end or sets a flag
    /// this version does not define.
    fn read(&self) -> Option<Entry<'a>> {
        let head = self.buf.get(self.at..self.at + 2)?;
        let (flags, len) = (head[0], head[1] as usize);
        if flags & !IS_DIRECTORY != 0 {
            return None;
        }
        let name = self.buf.get(self.at + 2..self.at + 2 + len)?;
        Some(Entry {
            name,
            is_directory: flags & IS_DIRECTORY != 0,
        })
    }
}

impl core::iter::FusedIterator for Entries<'_> {}

#[cfg(test)]
mod tests;
