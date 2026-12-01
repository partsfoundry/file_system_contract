use super::directory;
use super::file_system::{self, Operation};

/// **What the length field of a request word counts**, which is the only thing about a request
/// a proxy has to understand in order to forward it faithfully.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum Operand {
    /// Nothing. The request names a handle and the length field is unused, so a caretaker
    /// forwards a length of **zero** rather than whatever the client happened to send. That is
    /// not tidiness: it means a client cannot smuggle a length into a verb that has none and
    /// have some later server give it a meaning.
    None,
    /// A **directory name**, `request_length_bytes` bytes at the start of the shared page, resolved
    /// under the request's handle. This is the operand a name filter applies to, and the only one:
    /// a name-set caretaker asks its question exactly when this is the shape.
    Name,
    /// `request_length_bytes` bytes of **payload** that are not a directory name: file data
    /// ([`file_system::Operation::READ`]/[`file_system::Operation::WRITE`]), or an attribute name
    /// and value. Forwarded verbatim, and **never filtered**, because an attribute name is not a
    /// name in the namespace the capability narrows.
    Payload,
    /// Two directories and two names, [`file_system::Operation::RENAME`] alone: the source is the
    /// request word's handle and length, the destination rides in the second word
    /// ([`file_system::rename_destination`]), and both names sit back to back in the page. The only
    /// shape a proxy must rewrite rather than forward, because both handles are the client's.
    Rename,
}

/// One row: everything a proxy needs to know about one verb.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub struct Verb {
    /// The opcode. Rows are stored in opcode order and the ordering is asserted at compile time.
    operation: Operation,
    /// Its name, for a diagnostic and for a test's failure message. Costs nothing at runtime in
    /// the caretakers, which never read it.
    name: &'static str,
    /// What the length field counts.
    operand: Operand,
    /// Whether the **second word** carries something the server reads (an offset, a size, a
    /// cursor, a rights mask, an attribute spec). When it does not, a caretaker forwards zero,
    /// for [`Operand::None`]'s reason.
    carries_second_word: bool,
    /// Whether a successful reply is a **new handle**, which a proxy that renumbers handles must
    /// install in its own table before handing back.
    mints_handle: bool,
    /// The [`directory`] rights the server demands, **all of them**. Zero where the verb needs none
    /// ([`file_system::Operation::CLOSE`], [`file_system::Operation::GET_SIZE_BYTES`]) or where the
    /// requirement is "any of" rather than "all of" (see [`Verb::needs_any`]).
    needs_all: u64,
    /// The rights where **any one** of them will do: only [`file_system::Operation::OPEN`], which
    /// takes [`directory::rights::READ`] or [`directory::rights::WRITE`]. Kept apart from
    /// [`Verb::needs_all`] because `Rights::allows` is deliberately "all of", and folding an any-of
    /// requirement into it would be a hole rather than a simplification.
    needs_any: u64,
}

impl Verb {
    /// The verb's opcode.
    #[must_use]
    pub const fn operation(&self) -> Operation {
        self.operation
    }

    /// The verb's name, as its constant in [`file_system::Operation`] spells it.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// What the length field counts.
    #[must_use]
    pub const fn operand(&self) -> Operand {
        self.operand
    }

    /// Whether the **second word** carries something the server reads (an offset, a size, a
    /// cursor, a rights mask, an attribute specification). When it does not, the second word is
    /// zero on the wire, and a caretaker forwards zero.
    #[must_use]
    pub const fn carries_second_word(&self) -> bool {
        self.carries_second_word
    }

    /// Whether a successful reply is a **new handle**, which a proxy that renumbers handles must
    /// install in its own table before handing back.
    #[must_use]
    pub const fn mints_handle(&self) -> bool {
        self.mints_handle
    }

    /// The [`directory`] rights the server demands, **all of them**. Zero where the verb needs
    /// none ([`file_system::Operation::CLOSE`], [`file_system::Operation::GET_SIZE_BYTES`]) or
    /// where the requirement is "any of" rather than "all of" (see [`Verb::needs_any`]).
    #[must_use]
    pub const fn needs_all(&self) -> u64 {
        self.needs_all
    }

    /// The rights where **any one** of them will do: only [`file_system::Operation::OPEN`], which
    /// takes [`directory::rights::READ`] or [`directory::rights::WRITE`].
    #[must_use]
    pub const fn needs_any(&self) -> u64 {
        self.needs_any
    }

    /// Whether the length field means anything, so a caretaker knows to forward it.
    pub const fn carries_len(&self) -> bool {
        !matches!(self.operand, Operand::None)
    }

    /// Whether the operand is a name in the namespace a caretaker narrows. **This is what a
    /// name filter keys off**, and the reason it is a table field rather than a list inside a
    /// name-set caretaker: a name-taking verb added to the contract is filtered from the
    /// moment its row exists, instead of from the moment somebody remembers.
    pub const fn takes_name(&self) -> bool {
        matches!(self.operand, Operand::Name | Operand::Rename)
    }

    /// Whether the verb **hands back a handle on a directory the request names no entry of**: a
    /// minted handle ([`Verb::mints_handle`]) with no operand ([`Operand::None`]). That is
    /// [`file_system::Operation::NARROW`] today. A name filter must refuse it at the directory it
    /// filters, because the new handle reaches every entry and carries no filter. Derived from the
    /// two fields rather than listed, so a verb added with this shape is refused from the day its
    /// row exists.
    pub const fn reissues_handle(&self) -> bool {
        self.mints_handle && matches!(self.operand, Operand::None)
    }

    /// Whether the verb **mutates**, which is the one question a direction-carrying grant asks.
    /// A read-only per-file grant refuses exactly these with
    /// [`super::start_conventions::grant::EROFS`], so a mutating verb added to the contract is
    /// refused by a read-only grant from its first day rather than forwarded because nobody updated
    /// a list.
    pub const fn mutates(&self) -> bool {
        self.needs_all
            & (directory::rights::WRITE | directory::rights::CREATE | directory::rights::REMOVE)
            != 0
    }
}

/// A row, spelled once so the table below reads as data.
const fn row(
    operation: Operation,
    name: &'static str,
    operand: Operand,
    carries_second_word: bool,
    mints_handle: bool,
    needs_all: u64,
) -> Verb {
    Verb {
        operation,
        name,
        operand,
        carries_second_word,
        mints_handle,
        needs_all,
        needs_any: 0,
    }
}

/// The lowest opcode in the contract, and the first row's.
pub const FIRST: Operation = Operation::OPEN;
/// The highest opcode in the contract, and the last row's. Raising it without adding a row is a
/// compile error.
pub const LAST: Operation = Operation::NARROW;

/// **Every verb the file-service contract carries, in opcode order.**
///
/// The rights column is the server's, copied from the doc comment on each opcode in [`file_system`]
/// and checked against the server's behavior by the server's own tests. It is here because a proxy
/// that knows a verb mutates can refuse it without having to know what mutating means.
const TABLE: [Verb; (LAST.0 - FIRST.0 + 1) as usize] = [
    // OPEN's requirement is "READ or WRITE", the one any-of in the contract, so it is the one
    // row built by hand rather than by `row`.
    // Its second word is the per-step rights request a relative path descends with, so a
    // caretaker must forward it.
    Verb {
        operation: file_system::Operation::OPEN,
        name: "OPEN",
        operand: Operand::Name,
        carries_second_word: true,
        mints_handle: true,
        needs_all: 0,
        needs_any: directory::rights::READ | directory::rights::WRITE,
    },
    // The second word is an offset for both, which is why they carry it and TRUNCATE's size
    // rides there too: an offset-shaped quantity is not a payload length.
    row(
        file_system::Operation::READ,
        "READ",
        Operand::Payload,
        true,
        false,
        directory::rights::READ,
    ),
    row(
        file_system::Operation::WRITE,
        "WRITE",
        Operand::Payload,
        true,
        false,
        directory::rights::WRITE,
    ),
    row(
        file_system::Operation::CLOSE,
        "CLOSE",
        Operand::None,
        false,
        false,
        0,
    ),
    row(
        file_system::Operation::GET_SIZE_BYTES,
        "GET_SIZE_BYTES",
        Operand::None,
        false,
        false,
        0,
    ),
    row(
        file_system::Operation::CREATE,
        "CREATE",
        Operand::Name,
        false,
        true,
        directory::rights::CREATE,
    ),
    row(
        file_system::Operation::TRUNCATE,
        "TRUNCATE",
        Operand::None,
        true,
        false,
        directory::rights::WRITE,
    ),
    // OPEN_DIRECTORY and CREATE_DIRECTORY carry the requested rights mask in the second word, which
    // is what makes them the two verbs that hand back *authority* rather than data.
    row(
        file_system::Operation::OPEN_DIRECTORY,
        "OPEN_DIRECTORY",
        Operand::Name,
        true,
        true,
        directory::rights::DESCEND,
    ),
    row(
        file_system::Operation::READ_DIRECTORY,
        "READ_DIRECTORY",
        Operand::None,
        true,
        false,
        directory::rights::ENUMERATE,
    ),
    row(
        file_system::Operation::CREATE_DIRECTORY,
        "CREATE_DIRECTORY",
        Operand::Name,
        true,
        true,
        directory::rights::CREATE | directory::rights::DESCEND,
    ),
    // RENAME needs REMOVE on the source directory and CREATE on the destination. Both are in
    // `needs_all` because a proxy asks only "does this mutate", and it does, twice over.
    row(
        file_system::Operation::RENAME,
        "RENAME",
        Operand::Rename,
        true,
        false,
        directory::rights::REMOVE | directory::rights::CREATE,
    ),
    row(
        file_system::Operation::REMOVE_FILE,
        "REMOVE_FILE",
        Operand::Name,
        false,
        false,
        directory::rights::REMOVE,
    ),
    row(
        file_system::Operation::REMOVE_DIRECTORY,
        "REMOVE_DIRECTORY",
        Operand::Name,
        false,
        false,
        directory::rights::REMOVE,
    ),
    // The extended-attribute verbs. Their operand is a **payload**, not a name:
    // an attribute name is not a name in the directory, so a name-set capability must not filter
    // it and a per-file capability must not compare it against the granted name. Getting that
    // wrong would have been the natural mistake here, which is why the distinction is a variant
    // of `Operand` rather than a comment.
    row(
        file_system::Operation::GET_EXTENDED_ATTRIBUTE,
        "GET_EXTENDED_ATTRIBUTE",
        Operand::Payload,
        false,
        false,
        directory::rights::READ,
    ),
    // The only attribute verb with a second word: the value's length and type code.
    row(
        file_system::Operation::SET_EXTENDED_ATTRIBUTE,
        "SET_EXTENDED_ATTRIBUTE",
        Operand::Payload,
        true,
        false,
        directory::rights::WRITE,
    ),
    row(
        file_system::Operation::LIST_EXTENDED_ATTRIBUTES,
        "LIST_EXTENDED_ATTRIBUTES",
        Operand::None,
        false,
        false,
        directory::rights::READ,
    ),
    row(
        file_system::Operation::REMOVE_EXTENDED_ATTRIBUTE,
        "REMOVE_EXTENDED_ATTRIBUTE",
        Operand::Payload,
        false,
        false,
        directory::rights::WRITE,
    ),
    // GET_VOLUME_STATISTICS names a handle and nothing else: no operand, no second word, no right.
    // The reply fills the shared page, which costs a proxy nothing because the page is the one all
    // three parties already share.
    row(
        file_system::Operation::GET_VOLUME_STATISTICS,
        "GET_VOLUME_STATISTICS",
        Operand::None,
        false,
        false,
        0,
    ),
    // SYNCHRONIZE: any handle qualifies, and it needs `directory::rights::WRITE`, for the reason
    // `file_system::Operation::SYNCHRONIZE` gives.
    row(
        file_system::Operation::SYNCHRONIZE,
        "SYNCHRONIZE",
        Operand::None,
        false,
        false,
        directory::rights::WRITE,
    ),
    // **The mtime verbs**. All three are name-taking,
    // resolved directly under a directory handle rather than against an open file handle,
    // because `touch` never opens what it acts on: `file_system::Operation::CREATE` and
    // `file_system::Operation::REMOVE_FILE` already take this shape for the same reason.
    row(
        file_system::Operation::GET_MODIFICATION_TIME_UNIX_SECONDS,
        "GET_MODIFICATION_TIME_UNIX_SECONDS",
        Operand::Name,
        false,
        false,
        directory::rights::READ,
    ),
    row(
        file_system::Operation::SET_MODIFICATION_TIME,
        "SET_MODIFICATION_TIME",
        Operand::Name,
        false,
        false,
        directory::rights::WRITE,
    ),
    // The only one of the three that carries a second word: the caller's asserted seconds
    // value, TRUNCATE's reason for putting an offset-shaped quantity in `w1` rather than the
    // length field. `needs_all` carries both rights, exactly as RENAME's does for its two: a
    // proxy that only asks "does this mutate" needs no finer answer, and the filesystem server is
    // what actually checks each bit.
    row(
        file_system::Operation::SET_MODIFICATION_TIME_AT_UNIX_SECONDS,
        "SET_MODIFICATION_TIME_AT_UNIX_SECONDS",
        Operand::Name,
        true,
        false,
        directory::rights::WRITE | directory::rights::SET_MODIFICATION_TIME_AT,
    ),
    // NARROW: a held directory handle and a rights mask in the second word, a second
    // handle back, and no name. It demands no right, since attenuation cannot widen, and it is
    // not `Operand::Name`: nothing in it is a name in the namespace a filter narrows.
    row(
        file_system::Operation::NARROW,
        "NARROW",
        Operand::None,
        true,
        true,
        0,
    ),
];

/// **The row for an opcode, or `None` if the contract does not carry it.**
///
/// A caretaker's whole dispatch is this lookup plus the fields it returns, so an opcode a client
/// invents is refused at one site rather than falling through a match's catch-all.
pub const fn of(operation: Operation) -> Option<&'static Verb> {
    if operation.0 < FIRST.0 || operation.0 > LAST.0 {
        return None;
    }
    Some(&TABLE[(operation.0 - FIRST.0) as usize])
}

/// **Every verb the contract carries, in opcode order**, from [`FIRST`] to [`LAST`].
///
/// # Examples
///
/// ```
/// use file_system_contract::verb;
///
/// let mutating = verb::iter().filter(|verb| verb.mutates()).count();
/// assert!(mutating > 0 && mutating < verb::iter().len());
/// ```
pub fn iter() -> impl ExactSizeIterator<Item = &'static Verb> + Clone {
    TABLE.iter()
}

// **The compile-time half of the deliverable.** Adding an opcode to `file_system` and forgetting a
// row here fails the build instead of producing a caretaker that silently does not offer it. A
// runtime test cannot do this job: the three caretakers are `no_std` binaries and a test that
// has to boot them would find the gap long after the commit that made it.
const _: () = assert!(
    TABLE.len() == (LAST.0 - FIRST.0 + 1) as usize,
    "every opcode between verb::FIRST and verb::LAST needs a row in verb::TABLE"
);
const _: () = assert!(
    is_in_opcode_order(&TABLE),
    "verb::TABLE is stored in opcode order and indexed by it; a row is out of place"
);

/// Does `table` hold one row per opcode from [`FIRST`], in order? A function rather than a loop
/// inside the `const` above, because a check that only ever meets a good table cannot show it
/// would refuse a bad one, and this one is fed a bad one in `tests.rs`.
// The `const` assertion above is the only use outside the tests, and the minimum Rust version's
// dead-code pass does not count a use inside a `const _`.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const fn is_in_opcode_order(table: &[Verb]) -> bool {
    let mut i = 0;
    while i < table.len() {
        if table[i].operation.0 as usize != FIRST.0 as usize + i {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg(test)]
mod tests;
