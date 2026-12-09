# Changelog

A release's heading gets its date, in UTC, when the tag goes on; no release has one yet. One line per change, what changed and why, so a reader of the diff has the sentence beside
it.

## Unreleased

- First version.
- Error numbers are FreeBSD's (`sys/sys/errno.h`): `ENOTEMPTY` is 66, `EPROTO` 92, `ENOTSUP` 45,
  and "no such attribute" is `extended_attribute::ENOATTR` (87). `MAXIMUM_ERRNO`, 4095, is this
  contract's own bound.
- `block::Operation::GET_LOGICAL_BLOCK_BYTES` (opcode 5): a block server reports its device's
  logical block size, so a filesystem server can write structures laid out in it.
- A directory record's first byte is its entry's `directory_entry::Kind`: 0 regular file, 1
  directory, 2 symbolic link, 3 other. Any other value is damage. `Entry::kind` replaces
  `Entry::is_directory`, `encode` takes a `Kind`, and `directory_entry::IS_DIRECTORY` is gone. A
  listing can then say what a symbolic link is. The names of the kinds are provisional.
- `file_system::VERSION` is `3 << 16` (3.0), because the request word changed.
- A file request word carries a 32-bit opaque handle in bits 55:24, seven reserved bits that must
  be zero in 23:17 and a 17-bit length of at most 64 KiB in 16:0. A server can then carry a
  generation in a handle, so a closed handle reused never names a newer file. `Request::decode`
  refuses a set reserved bit. `MAXIMUM_HANDLE` is gone; `NEVER_MINTED_HANDLE` (`u32::MAX`) names
  the one value no server mints, and `MAXIMUM_LENGTH_BYTES` is 65,536.
- `block::VERSION` is `1 << 16` (1.0). Any change a peer can see raises the breaking part, a new
  verb included. A peer then never guesses whether an addition breaks it.
- An opcode is an `Operation` struct over the byte in each protocol. A word of the wrong protocol
  then fails to type-check, and an unknown opcode survives a round trip.
- `OPERATION_SHIFT` stays at the crate root, shared by both protocols. The root `request` and
  `operation` are gone, since each protocol has its own.
- `block::request`, `file_system::request` and `file_system::rename_destination` answer a
  `Result`. They refuse a count, handle or length that does not fit rather than mask it into a
  different request.
- `block::Request::decode` and `file_system::Request::decode` read a request for a server. They
  refuse an unknown operation, a set reserved bit, an unused word that is not zero and a count
  past the shared region. Every unused bit then stays free for a later version.
- A name-set record that sets an unknown flag bit is damage, for the same reason.
- The verb table and the per-file policy table are private. `verb::of`, `verb::iter`,
  `file_grant::of` and `file_grant::iter` reach them instead.
- `Verb`, `Operand` and `Policy` are `#[non_exhaustive]`, and methods read a `Verb`. A row can
  then grow without breaking a caller. `carries_w1` is `carries_second_word`.
- `grant`, `nameset`, `file_grant`, `READY` and `DESCENT_REFUSED` move into
  `start_conventions`. They are one system's start conventions, and neither interface carries
  them.
- Every encoder takes the output buffer last, so each one reads the same way: what to write, then
  where.
- `VolumeStatistics`, `directory_entry::Entry` and `store::Attribute` replace tuples. Each is a
  `#[non_exhaustive]` struct, so a later version can add a field and a caller names what it reads.
- Parameters that hold a whole word are `first_word`, `second_word` and `reply_word`.
- The four record walks report where they stopped short (`damage_offset`), and `store::set` and
  `store::remove` answer `store::EditError`, refusing a damaged blob as `Damaged` with its offset
  rather than writing back only the records before the damage.
- `start_conventions::grant::unpack_name` and `start_conventions::grant::specification_len`
  answer `None` for a length past the limit instead of clamping it.
- `directory::Rights` prints its rights by name and compares and hashes; `verb::Verb`,
  `verb::Operand` and `start_conventions::file_grant::Policy` hash.
- The documentation defines the call, the reply word, the shared region, a caretaker and the
  start words, and names no particular filesystem engine or system program.

## BUGS

- The template's lag check guards the CI pin, not this file; a change that matters to a user of
  the crate belongs in a release line here.
