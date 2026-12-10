# file_system_contract

[![check](https://github.com/partsfoundry/file_system_contract/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/partsfoundry/file_system_contract/actions/workflows/ci.yml?query=branch%3Amain)
[![proofs](https://github.com/partsfoundry/file_system_contract/actions/workflows/proofs.yml/badge.svg?branch=main)](https://github.com/partsfoundry/file_system_contract/actions/workflows/proofs.yml?query=branch%3Amain)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/partsfoundry/file_system_contract#license)
[![minimum Rust version](https://img.shields.io/badge/rust-1.88%2B-blue.svg)](https://github.com/partsfoundry/file_system_contract/blob/main/file_system_contract/Cargo.toml)

> This crate moved to the modules `moho_abi::block` and `moho_abi::file_system` in [nifeos/moho_abi](https://github.com/nifeos/moho_abi).
> This repository is archived, and no change lands here.

The wire protocols of a filesystem stack, as code: the block protocol between a filesystem server
and a block server, and the file protocol between a client and the filesystem server. The crate is
`no_std` and has no dependencies and no system calls. The block server, the filesystem server, the
caretakers and the clients of one stack share this definition, so they cannot drift apart. A new
verb changes this crate. The kernel routes the words as any inter-process communication (IPC)
message and never reads an opcode.

Each request is an endpoint `CALL` of two words, answered through a one-shot reply capability. Bytes
travel only in a region the two parties share. A reply's first word is an `i64`: a non-negative
result, or the negated errno, numbered as FreeBSD numbers it (`sys/sys/errno.h`). `error::word` and
`error::code` are the one place that convention lives. A word in `-4095..=-1` is the error code
`1..=4095` (`MAXIMUM_ERRNO`, this contract's own bound). Any other negative word is a protocol
violation, and it reads as `EPROTO` (92), never as success. The sender's `error::word` refuses a
code outside `1..=4095`. The opcode sits in bits 63:56 of the first word in both protocols
(`OPERATION_SHIFT`). Each protocol has an `Operation` type over the opcode byte, a `request` builder
that refuses a value it cannot hold, and a `Request::decode` that refuses a set reserved bit, an
unknown operation or a count out of range. A sender writes zero in every field and word its
operation leaves undefined.

## The contract

- `block` is the block protocol, shaped like a block device trait: `READ`, `WRITE`,
  `GET_SIZE_BYTES`, `FLUSH` and `GET_LOGICAL_BLOCK_BYTES`. The unit is one block of `PAGE_BYTES`
  (4096) bytes, and a request moves up to `block::TRANSFER_BLOCKS` (16) of them.
  `block::VERSION` is its version.
- `file_system` is the file protocol. The endpoint a client holds is a directory capability, bound
  in the server to one directory node, and every name resolves relative to a handle under it.
  There is no global namespace and no absolute path. A handle is a small integer that the server
  mints and checks against the session's table, so forging one is meaningless.
  `file_system::ROOT` (0) is the bound directory. A transfer is up to
  `file_system::TRANSFER_PAGES` (16) pages, and `file_system::VERSION` is the version. The verbs
  are `OPEN`, `READ`, `WRITE`, `CLOSE`, `FSTAT`, `CREATE`, `TRUNCATE`, `OPENDIR`, `READDIR`,
  `MKDIR`, `RENAME`, `UNLINK`, `RMDIR`, `GETXATTR`, `SETXATTR`, `LISTXATTR`, `REMOVEXATTR`,
  `GET_VOLUME_STATISTICS`, `SYNC`,
  `GET_MODIFICATION_TIME_UNIX_SECONDS`, `SET_MODIFICATION_TIME`,
  `SET_MODIFICATION_TIME_AT_UNIX_SECONDS` and `NARROW`. `BIND`, `UNBIND` and `BIND_SYNC` sit
  outside the verb table's range, so no caretaker forwards them.
- `block::VERSION` is 1.0 and `file_system::VERSION` is 2.0: the breaking part in bits 31:16
  and the additions part in bits 15:0, held at zero. Any change a peer can see, a new verb, right
  or code included, raises the breaking part. The version travels in no message.
- `directory` is what a directory capability carries: a rights set of `ENUMERATE`, `READ`, `WRITE`,
  `CREATE`, `REMOVE`, `DESCEND` and `SET_MODIFICATION_TIME_AT`. A child's rights are the parent's rights combined by bitwise AND with
  the request (`Rights::attenuate`), so no child carries more than its parent. A missing right
  answers an errno chosen for what the holder learns. A naming right is `ENOENT`, a mutating right
  is `EROFS`, and `ENUMERATE` is `EPERM`. `explain` gives a fact-only sentence for each errno.
- `verb` declares each request's argument shape and the rights a server demands, once, so every
  caretaker dispatches off it. `verb::of` answers one operation's row, and `verb::iter` walks them
  all. A verb in `file_system` without a row is a compile error.
- `directory_entry`, `volume_statistics` and `extended_attribute` are the encodings. A listing in
  the shared page is a kind byte (0 regular file, 1 directory, 2 symbolic link, 3 other), a length
  byte, then the name, and a reader refuses any other kind. The names of the kinds are
  provisional. A `volume_statistics` reply is
  three little-endian `u64`: the allocation unit, the volume size and the free count in those
  units. The reply length is the version. `extended_attribute` holds the limits, the encodings
  and the store. Every encoder takes the output buffer last. The crate never truncates a set or
  name silently, and it refuses a limit with its own errno.
- `start_conventions` holds what one system's caretakers agree on at start, which neither
  interface carries: a per-file `grant`, a `nameset`, the `file_grant` policy table, the
  readiness word `READY` and the caretaker's refusal `DESCENT_REFUSED`. Its name is provisional.
  A `grant` is a name that fits two words or is longer, plus `READ` and `WRITE`. A `nameset` is
  a directory attenuated to at most eight names and 512 bytes of name.

## EXAMPLES

```rust
use file_system_contract::{block, directory, error, file_system};

// A request word packs the operation, a handle and a length, and refuses what does not fit.
let first_word = file_system::request(file_system::Operation::READ, 3, 512)?;
let asked = file_system::Request::decode(first_word, 0)?;
assert_eq!(asked.operation, file_system::Operation::READ);
assert_eq!((asked.handle, asked.length_bytes), (3, 512));
assert!(file_system::request(file_system::Operation::READ, file_system::MAXIMUM_HANDLE + 1, 0)
    .is_err());

// A block request carries its count, and a set reserved bit is refused.
let first_word = block::request(block::Operation::READ, 4).unwrap();
assert_eq!(block::request_block_count(first_word), Some(4));
assert!(block::Request::decode(first_word | (1 << 8), 0).is_err());

// An error is the negated errno; a length is itself.
assert_eq!(error::code(error::word(2)), Some(2));
assert_eq!(error::code(4096), None);

// A child directory never carries a right its parent lacks.
let parent = directory::Rights::root(directory::rights::READ | directory::rights::ENUMERATE);
let child = parent.attenuate(directory::rights::READ | directory::rights::WRITE);
assert!(child.allows(directory::rights::READ) && !child.allows(directory::rights::WRITE));
# Ok::<(), Box<dyn core::error::Error>>(())
```

## What is proven

Twenty Kani harnesses prove the contract, and each has a falsification patch in
`falsifications/`. Three are in `src/directory.rs`: `attenuate_never_widens`,
`a_grandchild_is_bounded_by_the_root` and `a_root_carries_nothing_undefined`. Two are in
`src/error.rs` and cover the reply word's error range for every `i64`:
`every_word_decodes_within_the_bound` and `a_sent_code_round_trips`. Fifteen are in
`src/proofs.rs`. They show that every field a request word carries comes back out unchanged, that
each builder refuses exactly the values its fields cannot hold, and that each decoder refuses
exactly the bits an operation leaves undefined. They also show that the verb table is total over
the opcode space, that a resolved request never widens and that a directory record's kind byte is
read exactly when a kind defines it. Four of them show that the walkers over a directory
listing, a name set, an attribute listing and an attribute store end and yield only whole records;
a host test walks a page of the smallest records for each.

## Building and testing

```sh
cargo build
cargo test
rustup target add x86_64-unknown-none aarch64-unknown-none-softfloat riscv64imac-unknown-none-elf
cargo build --lib --target x86_64-unknown-none   # and the other two targets
```

### Running the proofs

Run `cargo install --locked
kani-verifier --version 0.68.0`, then `cargo kani setup`. The setup
step downloads a model checker, so it needs network access. CI uses version 0.68.0, and another
version may verify differently. Then run `cargo kani`, or one harness with
`cargo kani --harness directory::proofs::attenuate_never_widens --exact`. A passing run prints some
alarming warnings that mean nothing: the unstable-feature warning, the unsupported-constructs
warning and the lines about aborting a path on `assume(false)`. The last line is the answer:
`Complete - 20 successfully verified harnesses, 0 failures, 20 total`.

The whole run is cheap: all twenty harnesses take about a minute on an x86_64 Linux machine,
compile included.

### Running one falsification patch

```sh
patch -p1 --no-backup-if-mismatch < falsifications/directory.proofs.attenuate_never_widens.patch
cargo kani --harness directory::proofs::attenuate_never_widens --exact   # ends VERIFICATION:- FAILED
git checkout -- src
```

The patch swaps the bitwise AND in `attenuate` for an OR, so the failing run reports the
`attenuate_never_widens` check as failed and ends with `VERIFICATION:- FAILED`.

### Fuzzing

`fuzz/` holds five cargo-fuzz targets in a workspace of their own, so `cargo test` never builds
them. `directory_entry_walk`, `name_set_walk` and `attribute_list_walk` walk an arbitrary reply,
encode what the walk read and walk the result again. `attribute_store_walk` walks, lists and
rebuilds an arbitrary attribute blob, and `attribute_store_edit` applies one `set` or `remove` to one
and checks every record it leaves. They need nightly and cargo-fuzz:

```sh
cargo install --locked cargo-fuzz --version 0.13.2
cargo +nightly fuzz run attribute_store_edit fuzz/corpus/attribute_store_edit fuzz/seeds/attribute_store_edit
```

The weekly fuzz job runs every target for a bounded time from its seeds in `fuzz/seeds/`.

## BUGS

- `GET_VOLUME_STATISTICS` answers about the whole image, never a subtree. Its free count is a forecast, not a
  reservation, because the store's `ENOSPC` at write time decides. Two subtrees on one image can
  signal through it.
- `SYNC` syncs the whole device and does not fence. A write and a sync issued at once on two
  handles have no order.
- The verb table does not make the caretakers interchangeable. What each one attenuates to stays
  hand-written.

## Minimum Rust version

Rust 1.88. Check it with `rustup toolchain install 1.88 --profile minimal`, then `cargo +1.88 test`
and the bare-metal build with the same `+1.88`.

## License

Licensed under either of the MIT license (`LICENSE-MIT`) or the Apache License,
Version 2.0 (`LICENSE-APACHE`), at your option.
