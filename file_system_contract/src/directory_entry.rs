/// The entry is a directory, so [`super::file_system::OPENDIR`] is the verb for it rather than
/// [`super::file_system::OPEN`]. Carried because a listing whose reader has to open every name to find
/// out what it is turns one enumeration into N opens, and because completion wants to know.
pub const IS_DIRECTORY: u8 = 1 << 0;

/// Bytes one record takes: two for the header, plus the name.
pub const fn record_len(name_len: usize) -> usize {
    2 + name_len
}

/// Write one record at the start of `out`, returning its length, or `None` if it does not fit, the
/// name is empty or the name is too long to encode.
///
/// An empty name is refused because no directory entry has one, and because the two sibling
/// encodings ([`super::nameset`] and the attribute name list) cannot carry one: zero is their
/// terminator. A server that meets such a name ends the listing before it, as it does for a name
/// past 255 bytes. The refusal is provisional (restrictive first); [`iter`] still reads an empty
/// name, so relaxing it later breaks no reader.
pub fn encode(out: &mut [u8], name: &[u8], is_directory: bool) -> Option<usize> {
    let n = record_len(name.len());
    if name.is_empty() || name.len() > u8::MAX as usize || out.len() < n {
        return None;
    }
    out[0] = if is_directory { IS_DIRECTORY } else { 0 };
    out[1] = name.len() as u8;
    out[2..n].copy_from_slice(name);
    Some(n)
}

/// Walk the records in `buf` (exactly the reply-word count of bytes a `file_system::READDIR`
/// reply filled). Stops at the first record that runs off the end, which is what a truncated or
/// corrupt reply looks like and which must not be read as a name. [`Entries::damage_offset`] then
/// tells that stop from the end of the listing.
///
/// # Examples
///
/// A server packs two entries into the shared page, and the client walks them back.
///
/// ```
/// use file_system_contract::directory_entry;
///
/// let mut page = [0u8; 64];
/// let mut used = directory_entry::encode(&mut page, b"notes", true).unwrap();
/// used += directory_entry::encode(&mut page[used..], b"report.txt", false).unwrap();
///
/// let mut entries = directory_entry::iter(&page[..used]);
/// assert_eq!(entries.next(), Some((&b"notes"[..], true)));
/// assert_eq!(entries.next(), Some((&b"report.txt"[..], false)));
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

/// The iterator [`iter`] returns: `(name, is_directory)` per entry.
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
    type Item = (&'a [u8], bool);

    fn next(&mut self) -> Option<Self::Item> {
        if self.at == self.buf.len() {
            return None;
        }
        let Some(record) = self.read() else {
            self.damage = Some(self.at);
            return None;
        };
        self.at += record_len(record.0.len());
        Some(record)
    }
}

impl<'a> Entries<'a> {
    /// The record at the walk's position, or `None` when it runs off the end.
    fn read(&self) -> Option<(&'a [u8], bool)> {
        let head = self.buf.get(self.at..self.at + 2)?;
        let (flags, len) = (head[0], head[1] as usize);
        let name = self.buf.get(self.at + 2..self.at + 2 + len)?;
        Some((name, flags & IS_DIRECTORY != 0))
    }
}

impl core::iter::FusedIterator for Entries<'_> {}

#[cfg(test)]
mod tests;
