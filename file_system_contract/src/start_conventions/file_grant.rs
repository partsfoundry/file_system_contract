use super::grant;
use crate::file_system::Operation;
use crate::verb;

/// What the caretaker does with one verb.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum Policy {
    /// **Answered here, from what this process holds.** [`crate::file_system::Operation::OPEN`]
    /// resolves the one granted name; [`crate::file_system::Operation::CLOSE`] is a truthful no-op,
    /// because the caretaker owns the underlying handle for its whole life and a client closing
    /// "its" handle must not be able to make the next request fail.
    Local,
    /// **Forwarded on the handle the caretaker opened at startup**, with the caller's handle
    /// substituted. A mutating verb ([`verb::Verb::mutates`]) is refused with
    /// [`grant::EROFS`] when the grant carries no write direction, and the refusal is
    /// table-driven rather than listed, so a mutating verb added to the contract is refused
    /// by a read-only grant from the day its row exists.
    Forward,
    /// **Not offered, and the errno says why.** [`grant::ENOTDIR`] where the request does
    /// not *mean* anything through a file capability, which is a stronger and more useful
    /// statement than a refusal: a refusal implies a policy that could have said yes, and
    /// there is no policy here, only what the capability is.
    Refused(i32),
}

/// The policy for each verb, in the order of [`verb::iter`]: one row per opcode from
/// [`verb::FIRST`].
const POLICY: [Policy; (verb::LAST.0 - verb::FIRST.0 + 1) as usize] = [
    Policy::Local,                   // OPEN: the one granted name, anything else ENOENT.
    Policy::Forward,                 // READ
    Policy::Forward,                 // WRITE, EROFS without the direction
    Policy::Local,                   // CLOSE
    Policy::Forward,                 // GET_SIZE_BYTES
    Policy::Refused(grant::ENOTDIR), // CREATE: a file capability is not a directory.
    Policy::Forward,                 // TRUNCATE, EROFS without the direction
    // **All six say what `CREATE` says**: a file capability is not a directory, so "list it",
    // "make a name in it" or "take a name out of it" do not mean anything here. `EBADF` would
    // be about the caller's handle; `ENOTDIR` is about the request.
    Policy::Refused(grant::ENOTDIR), // OPEN_DIRECTORY
    Policy::Refused(grant::ENOTDIR), // READ_DIRECTORY
    Policy::Refused(grant::ENOTDIR), // CREATE_DIRECTORY
    Policy::Refused(grant::ENOTDIR), // RENAME
    Policy::Refused(grant::ENOTDIR), // REMOVE_FILE
    Policy::Refused(grant::ENOTDIR), // REMOVE_DIRECTORY
    // Forwarded: an attribute is part of what a file *is* (see `xattr`'s header), so a
    // capability that may read the file may read what is attached to it. The two that mutate
    // are refused with `EROFS` through a read-only grant by `Policy::Forward`'s own rule.
    Policy::Forward, // GET_EXTENDED_ATTRIBUTE
    Policy::Forward, // SET_EXTENDED_ATTRIBUTE, EROFS without the direction
    Policy::Forward, // LIST_EXTENDED_ATTRIBUTES
    Policy::Forward, // REMOVE_EXTENDED_ATTRIBUTE, EROFS without the direction
    // GET_VOLUME_STATISTICS is forwarded rather than refused, and it is the one directory-shaped
    // question that means something through a file capability: a program granted one file to write
    // still has to know whether its next write fits. The server takes any handle it minted,
    // so the caretaker's substituted file handle answers it.
    Policy::Forward, // GET_VOLUME_STATISTICS
    // SYNCHRONIZE is forwarded for GET_VOLUME_STATISTICS's reason (any handle qualifies, the
    // question is about the device) and refused with EROFS through a read-only grant by
    // `Policy::Forward`'s own rule, matching SYNCHRONIZE's own doc ("Rights:
    // directory::rights::WRITE").
    Policy::Forward, // SYNCHRONIZE
    // The mtime verbs are all name-taking, resolved under a
    // *directory* handle, exactly like CREATE/OPEN_DIRECTORY/REMOVE_FILE/RENAME above: a file
    // capability has no directory to resolve a name under.
    // (`directory::rights::SET_MODIFICATION_TIME_AT` never applies to a file handle anyway: a file
    // entry is attenuated to `READ | WRITE` when it is opened.)
    Policy::Refused(grant::ENOTDIR), // GET_MODIFICATION_TIME_UNIX_SECONDS
    Policy::Refused(grant::ENOTDIR), // SET_MODIFICATION_TIME
    Policy::Refused(grant::ENOTDIR), // SET_MODIFICATION_TIME_AT_UNIX_SECONDS
    // A file capability has no directory to narrow.
    Policy::Refused(grant::ENOTDIR), // NARROW
];

/// `EBADF`: no such handle, and only that (see [`of`]'s BUGS).
///
/// The POSIX error number, spelled as `errno.h` spells it.
#[doc(alias = "bad file descriptor")]
pub const EBADF: i32 = 9;

/// The policy for an opcode, or `None` for an opcode the contract does not carry.
///
/// # BUGS
///
/// Every directory verb answers `ENOTDIR`, the same statement `CREATE` makes: a file
/// capability is not a directory, so the request does not mean anything here. The two words
/// mean one thing each: `EBADF` is about the caller's handle (a handle this program never
/// minted), `ENOTDIR` is about the request.
pub const fn of(operation: Operation) -> Option<Policy> {
    if verb::of(operation).is_none() {
        return None;
    }
    Some(POLICY[(operation.0 - verb::FIRST.0) as usize])
}

/// **Every verb's policy, in opcode order**: the verb and what the caretaker does with it.
pub fn iter() -> impl ExactSizeIterator<Item = (&'static verb::Verb, Policy)> + Clone {
    verb::iter().zip(POLICY.iter().copied())
}

// A policy per verb, checked where a missing one is cheapest to find.
const _: () = assert!(
    POLICY.len() == (verb::LAST.0 - verb::FIRST.0 + 1) as usize,
    "every verb needs a per-file-grant policy; add the row next to the verb's"
);
