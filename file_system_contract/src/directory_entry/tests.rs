use crate::*;

// The crate is `no_std`, so its own tests have to say where the allocating types come from. They
// are here only to build fixtures; nothing under test allocates.
extern crate std;
use std::vec;

// --- The directory capability ---

/// A listing round-trips: every name comes back byte for byte, with its kind, in order.
#[test]
fn a_directory_listing_round_trips_through_the_page() {
    let entries: [(&[u8], bool); 4] = [
        (b"a", false),
        (b"deeper", true),
        (b"inner", false),
        (b"a-name-that-is-quite-a-lot-longer-than-the-others", false),
    ];
    let mut page = [0u8; 128];
    let mut at = 0;
    for (name, is_directory) in entries {
        at += directory_entry::encode(name, is_directory, &mut page[at..]).expect("encode");
    }
    let mut seen = 0;
    for (i, directory_entry::Entry { name, is_directory }) in
        directory_entry::iter(&page[..at]).enumerate()
    {
        assert_eq!(name, entries[i].0, "entry {i}'s name");
        assert_eq!(is_directory, entries[i].1, "entry {i}'s kind");
        seen += 1;
    }
    assert_eq!(seen, entries.len());
}

/// **A record is never split**, and a truncated buffer yields the entries that are whole rather
/// than a fragment of a name. A reader that returned half a name would let a client act on a
/// name that was never in the directory.
#[test]
fn a_listing_that_does_not_fit_encodes_nothing_and_reads_back_nothing_partial() {
    let mut tiny = [0u8; 4];
    assert_eq!(directory_entry::encode(b"ab", false, &mut tiny), Some(4));
    assert_eq!(
        directory_entry::encode(b"abc", false, &mut tiny),
        None,
        "a record that does not fit must be refused, not clipped",
    );

    // A buffer cut in the middle of a name yields only the whole records before it.
    let mut page = [0u8; 32];
    let n = directory_entry::encode(b"one", false, &mut page).unwrap()
        + directory_entry::encode(b"two", false, &mut page[5..]).unwrap();
    for cut in 0..n {
        let seen = directory_entry::iter(&page[..cut]).count();
        assert!(seen <= 1, "a cut at {cut} produced a torn entry");
    }
    assert_eq!(directory_entry::iter(&page[..n]).count(), 2);
}

/// **A 255-byte name fills the length byte exactly, and 256 is refused.** The boundary is
/// load-bearing because `encode` writes `name.len() as u8`: a check that let 256 through would
/// write a length byte of 0, and the far side would read an empty name followed by 256 bytes of
/// somebody else's records.
#[test]
fn a_dirent_name_fills_the_length_byte_exactly_or_is_refused() {
    let mut page = [0u8; 512];
    let longest = [b'n'; 255];
    let n = directory_entry::encode(&longest, false, &mut page).expect("255 fits a length byte");
    assert_eq!(n, directory_entry::record_len(255));
    let directory_entry::Entry { name, is_directory } =
        directory_entry::iter(&page[..n]).next().expect("readable");
    assert_eq!(name, &longest[..]);
    assert!(!is_directory);
    let over = [b'n'; 256];
    assert_eq!(
        directory_entry::encode(&over, false, &mut page),
        None,
        "a length byte cannot say 256"
    );
}

// The tests from here down each pin something a mutation run over this crate showed nothing
// pinned. The equivalences (every `|` over disjoint masked fields, where `^` cannot differ) are
// recorded as such rather than tested.

/// A directory entry at both of its limits: the longest encodable name in an exact-fit
/// buffer, one byte over either limit refused, and the flag byte pinned.
#[test]
fn a_dirent_encodes_at_its_limits_and_not_past_them() {
    let name = vec![b'n'; 255];
    let mut out = vec![0u8; directory_entry::record_len(255)];
    assert_eq!(directory_entry::encode(&name, true, &mut out), Some(257));
    assert_eq!(out[0], directory_entry::IS_DIRECTORY);
    assert_eq!(out[1], 255);
    let mut short = vec![0u8; 256];
    assert_eq!(
        directory_entry::encode(&name, true, &mut short),
        None,
        "a buffer one byte short"
    );
    let long = vec![b'n'; 256];
    let mut out = vec![0u8; directory_entry::record_len(256)];
    assert_eq!(
        directory_entry::encode(&long, false, &mut out),
        None,
        "a name one byte too long"
    );
}

/// **An empty name is refused**, as its two sibling encodings refuse one, so no listing a server
/// writes carries an entry nobody can open.
#[test]
fn an_empty_name_is_refused() {
    let mut page = [0u8; 8];
    assert_eq!(directory_entry::encode(b"", false, &mut page), None);
    assert_eq!(directory_entry::encode(b"", true, &mut page), None);
    assert_eq!(page, [0u8; 8], "nothing is written");
}

/// The bounded half of `proofs::the_directory_entry_walk_ends`: a page of the smallest records,
/// each an empty name, walks to the page's end and no further.
#[test]
fn a_page_of_the_smallest_records_walks_to_its_end() {
    let page = [0u8; PAGE_BYTES];
    assert_eq!(
        directory_entry::iter(&page).count(),
        PAGE_BYTES / directory_entry::record_len(0)
    );
}

/// **A walk tells damage from the end, and says where the damage starts**: a header cut short,
/// a name that runs off the buffer, and a clean end each answer for themselves, and the walk stays
/// ended once it ends.
#[test]
fn a_walk_reports_where_it_stopped_short() {
    let mut page = [0u8; 32];
    let used = directory_entry::encode(b"one", false, &mut page).unwrap();
    let used = used + directory_entry::encode(b"two", true, &mut page[used..]).unwrap();

    let mut whole = directory_entry::iter(&page[..used]);
    assert_eq!(whole.damage_offset(), None);
    assert_eq!(whole.by_ref().count(), 2);
    assert_eq!(whole.damage_offset(), None);
    assert_eq!(whole.next(), None);

    // One byte of a second header.
    let mut header = directory_entry::iter(&page[..6]);
    assert_eq!(header.by_ref().count(), 1);
    assert_eq!(header.damage_offset(), Some(5));
    // A second name one byte short.
    let mut name = directory_entry::iter(&page[..used - 1]);
    assert_eq!(name.by_ref().count(), 1);
    assert_eq!(name.damage_offset(), Some(5));
    assert_eq!(name.next(), None);
    assert_eq!(name.damage_offset(), Some(5));
    // A clone walks on from where the original stood.
    let mut walk = directory_entry::iter(&page[..used]);
    walk.next();
    assert_eq!(
        walk.clone().next(),
        Some(directory_entry::Entry {
            name: &b"two"[..],
            is_directory: true
        })
    );
    assert!(std::format!("{walk:?}").starts_with("Entries"));
}
