# Changelog

A release's heading gets its date, in UTC, when the tag goes on; no release has one yet. One line per change, what changed and why, so a reader of the diff has the sentence beside
it.

## Unreleased

- First version.
- `block::GET_LOGICAL_BLOCK_BYTES` (opcode 5): a block server reports its device's logical block
  size, so a filesystem server can write structures laid out in it. An addition: `block::VERSION`
  stays 1, and an older server answers `EINVAL`.
- The four record walks report where they stopped short (`damage_offset`), and `store::set` and
  `store::remove` answer `store::EditError`, refusing a damaged blob as `Damaged` with its offset
  rather than writing back only the records before the damage.
- `grant::unpack_name` and `grant::specification_len` answer `None` for a length past the limit
  instead of clamping it.
- `directory::Rights` prints its rights by name and compares and hashes; `verb::Verb`,
  `verb::Operand` and `file_grant::Policy` hash.
- The documentation defines the call, the reply word, the shared region, a caretaker and the
  start words, and names no particular filesystem engine or system program.

## BUGS

- The template's lag check guards the CI pin, not this file; a change that matters to a user of
  the crate belongs in a release line here.
