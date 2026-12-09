/// **The session's bound directory, which is always handle 0.** The server installs it in the
/// handle table before it serves anything, so every name-taking verb resolves against a handle.
/// Two clients on two endpoints both say `0` and mean different directories; file handles start
/// at 1.
pub const ROOT: u64 = 0;

/// **The one handle value a server never mints**: the handle field's all-ones value, `u32::MAX`.
/// A request that names it is always answered `EBADF`, so a client can use it as "no
/// handle" and a probe can send it knowing no file answers.
///
/// Every other value of the 32-bit field is the server's to choose. A handle is opaque: a server
/// may carry a table index and a generation in it, so a handle closed and later reused names no
/// newer file, and a client never reads anything into its bits.
pub const NEVER_MINTED_HANDLE: u64 = u32::MAX as u64;

/// The file protocol's version, 3.0: the breaking part in bits 31:16 and the additions part in
/// bits 15:0, which stays zero.
///
/// The version covers every number a peer compiles in: the request word (the operation in bits
/// 63:56, the handle in bits 55:24, seven reserved bits in 23:17 and the length in bits 16:0),
/// each [`Operation`] and what its second word, reply words and shared page carry, [`ROOT`],
/// [`NEVER_MINTED_HANDLE`], [`TRANSFER_PAGES`], [`MAXIMUM_TRANSFER_BYTES`], [`CLIENT_WINDOWS`]
/// and [`MAXIMUM_LENGTH_BYTES`]. It also covers the records and limits the verbs carry: the rights
/// bits and refusals of [`super::directory`], the verb table of [`super::verb`], and the encodings
/// of [`super::directory_entry`], [`super::volume_statistics`] and
/// [`super::extended_attribute`]. The reply word's error range ([`super::error`]) is shared with
/// the block protocol and covered by both versions.
///
/// Any change to them that a peer can see raises the breaking part, a new verb, right or code
/// included, and is a breaking release of this crate. [`super::start_conventions`] is not part of
/// this interface, and this version does not cover it.
///
/// No request carries the version. A program declares it beside [`INTERFACE_ID`] in the note that
/// lists its interfaces, and the program that starts it compares the pair there.
pub const VERSION: u32 = 3 << 16;

/// This interface's number: 15, naming the file protocol.
///
/// The number is this interface's for good. No other interface takes it, and a format change is a
/// new version, never a new number. A program that speaks this interface declares the pair of
/// this id and [`VERSION`] in the note that lists its interfaces.
pub const INTERFACE_ID: u64 = 15;

/// **A verb of the file protocol**: the opcode in bits 63:56 of a request's first word.
///
/// A value this crate does not name survives [`operation`] and [`From<u8>`], so a server can
/// refuse it as unknown ([`Request::decode`]). A block operation is a different type
/// ([`super::block::Operation`]), so one protocol's opcode cannot be packed into the other's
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
    /// Open the name in the shared page ([`request_length_bytes`] bytes) under the directory handle
    /// in [`request_handle`] ([`ROOT`] for the bound directory). Reply `r0` = a handle or an error,
    /// and `r1` = the file's size at the open, or 0 for "not given": a hint for sizing a buffer,
    /// never an answer to a later size question ([`Operation::FSTAT`]).
    ///
    /// Needs [`super::directory::rights::READ`] or [`super::directory::rights::WRITE`], and the
    /// handle inherits both bits; without either, `ENOENT`. `EISDIR` for a directory. A relative
    /// path `a/b/f` is walked as [`Operation::OPENDIR`] hops asking for `DESCEND | w1`, `w1`
    /// being the per-step rights: a step that comes up short is [`super::directory::EPERM`], and an
    /// empty step, `.` or `..` is `EINVAL`.
    ///
    /// POSIX call: `open(2)`.
    #[doc(alias = "open")]
    pub const OPEN: Self = Self(1);
    /// Read up to [`request_length_bytes`] bytes from the handle ([`request_handle`]) at offset
    /// `w1` into the shared page. Reply `r0` = bytes read (≥ 0, 0 at end of file) into the shared
    /// page, or an error.
    ///
    /// POSIX call: `read(2)`.
    #[doc(alias = "read")]
    pub const READ: Self = Self(2);
    /// Write [`request_length_bytes`] bytes from the shared page to the handle at offset `w1`.
    /// Reply `r0` = bytes written (≥ 0), or an error.
    ///
    /// POSIX call: `write(2)`.
    #[doc(alias = "write")]
    pub const WRITE: Self = Self(3);
    /// Close the handle ([`request_handle`]). Reply `r0` = 0, or an error if the handle was not
    /// open.
    ///
    /// POSIX call: `close(2)`.
    #[doc(alias = "close")]
    pub const CLOSE: Self = Self(4);
    /// The current size in bytes of the handle's file. Reply `r0` = size (≥ 0), or an error.
    ///
    /// POSIX call: `fstat(2)`.
    #[doc(alias = "file status")]
    pub const FSTAT: Self = Self(5);
    /// Create the name in the shared page ([`request_length_bytes`] bytes) under the directory
    /// handle in [`request_handle`] and open it: [`Operation::OPEN`]'s shape, second word 0. Reply
    /// `r0` = a handle, or an error.
    ///
    /// Needs [`super::directory::rights::CREATE`], else [`super::directory::EROFS`]. `EEXIST` if
    /// the name exists, and nothing is modified: create is create, not create-or-open.
    ///
    /// POSIX call: `creat(2)`.
    #[doc(alias = "create")]
    pub const CREATE: Self = Self(6);
    /// Set the size of the handle's ([`request_handle`]) file to exactly `w1` bytes;
    /// [`request_length_bytes`] is 0. Reply `r0` = 0, or an error.
    ///
    /// POSIX `ftruncate` in both directions: shrinking discards the bytes past the new size,
    /// growing extends with zeroes. Without the shrink a write shorter than the file would leave
    /// the old tail behind it. Truncating to the current size is a no-op, which
    /// `std::fs::write` relies on, since it truncates unconditionally.
    ///
    /// POSIX call: `ftruncate(2)`.
    #[doc(alias = "truncate")]
    pub const TRUNCATE: Self = Self(7);
    /// **Descend**: resolve the name in the shared page under the directory handle in
    /// [`request_handle`] and hand back a handle to the child directory. `w1` is the requested
    /// [`super::directory`] mask, or [`super::directory::rights::PARENT_RIGHTS`] for "the parent's
    /// rights, whatever they are", which a client that cannot read its own capability asks for when
    /// it holds the directory for later use. Reply `r0` = the new directory handle, or an error.
    ///
    /// The child's rights are [`super::directory::Rights::attenuate`] of the parent's, so no
    /// descendant carries a right its ancestor lacked. A short intersection is
    /// [`super::directory::EPERM`]; no [`super::directory::rights::DESCEND`] on the parent is
    /// `ENOENT`; a file is `ENOTDIR`; an empty component, `.` or `..` is `EINVAL`. A relative path
    /// is walked hop by hop, each step obeying these rules and asking for `DESCEND | requested`.
    ///
    /// POSIX call: `opendir(3)`.
    #[doc(alias = "open directory")]
    pub const OPENDIR: Self = Self(8);
    /// **Enumerate a directory handle.** [`request_handle`] is the directory and `w1` a cursor, the
    /// index of the first entry to return. Reply `r0` = bytes written into the shared page as
    /// [`super::directory_entry`] records; 0 means the cursor is past the end.
    /// [`request_length_bytes`] is 0.
    ///
    /// Needs [`super::directory::rights::ENUMERATE`]; its absence is [`super::directory::EPERM`],
    /// not an empty listing (a filesystem declares what it offers and must be truthful). Entries
    /// are sorted by name, so a directory changed between two calls can repeat or skip a name.
    ///
    /// POSIX call: `readdir(3)`.
    #[doc(alias = "read directory")]
    pub const READDIR: Self = Self(9);
    /// **Make a child directory and hand back a capability to it**: [`Operation::OPENDIR`]'s
    /// shape and its attenuation, so making a directory mints no more authority than finding one.
    /// `w1` takes [`super::directory::rights::PARENT_RIGHTS`] as [`Operation::OPENDIR`]
    /// does. Needs [`super::directory::rights::CREATE`] and [`super::directory::rights::DESCEND`];
    /// `EEXIST` if the name is there, for [`Operation::CREATE`]'s reason.
    ///
    /// POSIX call: `mkdir(2)`.
    #[doc(alias = "make directory")]
    pub const MKDIR: Self = Self(10);
    /// **Move a name to another directory, or to another name in the same one.** The source is
    /// [`request_handle`]/[`request_length_bytes`] of the request word; the destination rides in
    /// `w1`, packed by [`rename_destination`]. Both names are in the shared page, source first:
    /// `[0, request_length_bytes)`, then `[request_length_bytes, request_length_bytes +
    /// destination_length_bytes)`. Reply `r0` = 0, or an error.
    ///
    /// Atomic against concurrency and against a crash. Needs [`super::directory::rights::REMOVE`]
    /// on the source and [`super::directory::rights::CREATE`] on the destination, else
    /// [`super::directory::EROFS`]. A destination of the same kind is replaced; a file over a
    /// directory is `EISDIR`, the reverse `ENOTDIR`, a non-empty destination directory `ENOTEMPTY`,
    /// and a directory moved between directories `EINVAL`. A rename onto itself succeeds.
    ///
    /// POSIX call: `rename(2)`.
    #[doc(alias = "rename")]
    pub const RENAME: Self = Self(11);
    /// **Remove a name from a directory: `unlink`, not revocation.** The name in the shared page
    /// ([`request_length_bytes`] bytes) leaves the directory in [`request_handle`]; second word 0.
    /// Reply `r0` = 0, or an error.
    ///
    /// A handle already open on the file keeps reading; the node goes when its last name and last
    /// handle are gone. Needs [`super::directory::rights::REMOVE`], else
    /// [`super::directory::EROFS`], checked before the name is resolved so a refusal says nothing
    /// about the name. A directory is [`super::directory::EISDIR`]: [`Operation::RMDIR`]
    /// takes only an empty one, so no single call removes a subtree.
    ///
    /// POSIX call: `unlink(2)`.
    #[doc(alias = "unlink")]
    pub const UNLINK: Self = Self(12);
    /// **Remove an empty directory**, `rmdir(2)`: [`Operation::UNLINK`]'s shape, and it hands
    /// nothing back. Reply `r0` = 0, or an error.
    ///
    /// A non-empty directory is [`super::directory::ENOTEMPTY`], refused rather than emptied; `rm
    /// -r` recurses in userspace one step and one set of rights at a time. Needs
    /// [`super::directory::rights::REMOVE`] on the parent, else [`super::directory::EROFS`],
    /// checked before the name is resolved. A file is `ENOTDIR`. Not revocation: a handle onto the
    /// removed directory then fails with `ENOENT`.
    ///
    /// POSIX call: `rmdir(2)`.
    #[doc(alias = "remove directory")]
    pub const RMDIR: Self = Self(13);

    /// **Read one extended attribute of the node a handle names**, file or directory. The name is
    /// [`request_length_bytes`] bytes at the start of the shared page, and `w1` is 0. Reply `r0` =
    /// [`super::extended_attribute::reply`], packing the value's type code and length, with the
    /// value in the shared page; `ENOATTR` if it is not set.
    ///
    /// Needs [`super::directory::rights::READ`] on the handle, else `EBADF`, as [`Operation::READ`]
    /// does. See [`super::extended_attribute`] for why there is no attribute right.
    ///
    /// POSIX call: `getxattr(2)`.
    #[doc(alias = "get extended attribute")]
    pub const GETXATTR: Self = Self(14);
    /// **Set one extended attribute on the node a handle names.** The name is
    /// [`request_length_bytes`] bytes at the start of the shared page and the value follows it;
    /// `w1` packs the value's length and type code ([`super::extended_attribute::specification`]).
    /// Reply `r0` = 0.
    ///
    /// Create and replace are one operation, and `XATTR_CREATE`/`XATTR_REPLACE` are not offered
    /// (the same rule). Needs [`super::directory::rights::WRITE`], else
    /// [`super::directory::EROFS`]. `ERANGE` for a name the store cannot hold,
    /// [`super::extended_attribute::E2BIG`] for an over-long value,
    /// [`super::extended_attribute::ENOSPC`] at [`super::extended_attribute::MAXIMUM_ATTRIBUTES`]
    /// attributes.
    ///
    /// POSIX call: `setxattr(2)`.
    #[doc(alias = "set extended attribute")]
    pub const SETXATTR: Self = Self(15);
    /// **List the attribute names on the node a handle names**.
    ///
    /// [`request_length_bytes`] and the second word are both 0. Reply `r0` = how many bytes of the
    /// shared page were filled with [`super::extended_attribute::list`] records; 0 means the node
    /// has no attributes.
    ///
    /// There is **no cursor**, unlike [`Operation::READDIR`], and that is a property rather
    /// than an omission: [`super::extended_attribute::MAXIMUM_ATTRIBUTES`] names of
    /// [`super::extended_attribute::MAXIMUM_NAME_BYTES`] bytes fit one page exactly, so a listing
    /// is always complete in one reply and cannot be observed half-changed.
    ///
    /// Needs [`super::directory::rights::READ`], refused with `EBADF`, for
    /// [`Operation::GETXATTR`]'s reason.
    ///
    /// POSIX call: `listxattr(2)`.
    #[doc(alias = "list extended attributes")]
    pub const LISTXATTR: Self = Self(16);
    /// **Remove one extended attribute from the node a handle names**.
    ///
    /// [`Operation::GETXATTR`]'s shape: the name is [`request_length_bytes`] bytes at
    /// the start of the shared page, the second word is 0. Reply `r0` = 0, or `ENOATTR` if the
    /// attribute was not set. Removing an attribute that is not there is an **error, not a no-op**,
    /// because the caller asked about a specific thing and "it was not there" is the answer.
    ///
    /// Needs [`super::directory::rights::WRITE`], refused with [`super::directory::EROFS`].
    ///
    /// POSIX call: `removexattr(2)`.
    #[doc(alias = "remove extended attribute")]
    pub const REMOVEXATTR: Self = Self(17);

    /// **How much room the store behind this capability has**: the volume's statistics, cut to
    /// three numbers. [`request_length_bytes`] and `w1` are 0; [`request_handle`] is any handle
    /// this server minted, [`ROOT`] included, and holding one is the whole qualification: it needs
    /// no right. Reply `r0` = the bytes of the shared page filled
    /// ([`super::volume_statistics::RECORD_BYTES`]) with the [`super::volume_statistics`] record,
    /// or an error; `EBADF` for a handle the server did not mint.
    ///
    /// # BUGS
    ///
    /// - It answers about the whole image, never a subtree; there are no quotas, so no smaller
    ///   number would be true.
    /// - Two subtrees on one image can signal through the free count; isolation needs two images
    ///   the same way.
    /// - The numbers are a forecast: the store's `ENOSPC` at write time decides.
    ///
    /// POSIX call: `statfs(2)`; `statfs` finds it as an alias.
    #[doc(alias = "statfs")]
    pub const GET_VOLUME_STATISTICS: Self = Self(18);

    /// **Make everything this server has acknowledged durable**.
    /// [`request_length_bytes`] and `w1` are 0; [`request_handle`] is any handle this server
    /// minted. Reply `r0` = how many device flushes the block server has completed since it
    /// started, this one included, so a success is `>= 1`; or an error, `EBADF` for a handle the
    /// server did not mint.
    ///
    /// The filesystem server applies each write before replying, so after a successful
    /// `SYNC` every acknowledged write is on the medium the device calls durable. A reply to a
    /// write means only that later requests see it: acknowledged work that is not yet synced may
    /// be lost on a power cut or when the server dies. Needs
    /// [`super::directory::rights::WRITE`], else [`super::directory::EROFS`]: a flush stalls the
    /// queue for every client, and a holder that may not write has nothing to make durable. The
    /// block server's `EOPNOTSUPP` passes through unchanged.
    ///
    /// # BUGS
    ///
    /// - It syncs the whole device, never a subtree or a file.
    /// - It does not fence: a write and a sync issued at once on two handles are unordered.
    /// - The count is a fact about the device, so two clients of one image can watch each other
    ///   sync.
    ///
    /// POSIX call: `fsync(2)`.
    #[doc(alias = "synchronize")]
    pub const SYNC: Self = Self(19);

    /// **The modification time of `name`, in Unix seconds** (`touch`'s two behaviors
    /// need two rights). [`Operation::UNLINK`]'s shape: the name is [`request_length_bytes`]
    /// bytes at the start of the shared page, resolved directly under [`request_handle`], `w1` 0.
    /// Reply `r0` = the mtime, or an error.
    ///
    /// Name-taking, as the setters are, because `touch` never opens what it acts on. Needs
    /// [`super::directory::rights::READ`], a naming right, so its absence is `ENOENT`, checked
    /// before the name is resolved. A directory answers as a file does.
    ///
    /// The seconds are the server's stamp of the last change, taken from the wall clock once that
    /// clock is set, or the value [`Operation::SET_MODIFICATION_TIME_AT_UNIX_SECONDS`] stored.
    /// Until the clock is set the stamp is a counter, so a file stamped then reads as a time in
    /// January 1970.
    pub const GET_MODIFICATION_TIME_UNIX_SECONDS: Self = Self(20);

    /// **Set `name`'s modification time to now**.
    /// [`Operation::GET_MODIFICATION_TIME_UNIX_SECONDS`]'s shape, `w1` 0. Reply `r0` = 0, or an
    /// error.
    ///
    /// "Now" is the server's wall clock, as seconds and nanoseconds, once that clock is set; before
    /// then it is the counter that stamps every [`Operation::WRITE`]. The stamp is always later
    /// than the server's previous one, so a `touch` never lands earlier than an earlier write or
    /// `touch`, even if the clock steps backward. Needs [`super::directory::rights::WRITE`], else
    /// [`super::directory::EROFS`], checked before the name is resolved: the value is one the
    /// server observed, so recording it needs no more than writing the file.
    ///
    /// Until the wall clock is set, the stamp is a tick of the server's logical clock: it
    /// starts at 1 and rises by one for each operation that changes a node, and it is stored in the
    /// field that holds Unix seconds. That value is a counter, not a time in seconds, so only its
    /// order means anything.
    pub const SET_MODIFICATION_TIME: Self = Self(21);

    /// **Set `name`'s modification time to a value the caller supplies** (`touch -t`).
    /// [`Operation::GET_MODIFICATION_TIME_UNIX_SECONDS`]'s shape, with the Unix-seconds value in
    /// `w1`. Reply `r0` = 0, or an error.
    ///
    /// Needs [`super::directory::rights::WRITE`] and
    /// [`super::directory::rights::SET_MODIFICATION_TIME_AT`], else [`super::directory::EROFS`],
    /// checked before the name is resolved: the caller asserts this value, and that authority stays
    /// out of `WRITE`. Any `u64` is accepted.
    pub const SET_MODIFICATION_TIME_AT_UNIX_SECONDS: Self = Self(22);
    /// **Narrow a directory handle you already hold**: [`request_handle`] is the directory and `w1`
    /// the requested [`super::directory`] mask. No name is resolved and [`request_length_bytes`] is
    /// 0. Reply `r0` = a second directory handle, or an error. The handle in [`request_handle`]
    /// stays open and unchanged.
    ///
    /// The new handle's rights are [`super::directory::Rights::attenuate`] of the held handle's,
    /// the same function [`Operation::OPENDIR`] and [`Operation::MKDIR`] narrow
    /// through, so it carries no right the held handle lacks. A short intersection is
    /// [`super::directory::EPERM`], as for [`Operation::OPENDIR`]: no silent degradation. A
    /// file handle is [`super::directory::ENOTDIR`]. It needs no right, because narrowing cannot
    /// widen, and that is what lets the holder of [`ROOT`] attenuate the directory it is bound to
    /// when no name leads down to it.
    pub const NARROW: Self = Self(23);

    /// **Bind a badge to a directory: a subtree grant the server enforces itself**.
    /// [`request_handle`] is a directory handle the caller holds, `w1` a badge (a client window's
    /// index, under badged endpoint capabilities). A request carrying that badge then sees the
    /// directory as its [`ROOT`] and reaches only handles it minted. Reply `r0` = 0, or `EPERM`
    /// when the caller's own badge is bound, the badge is 0, or it is bound already.
    ///
    /// Outside the verb table's range ([`super::verb::of`] answers `None`), so no caretaker
    /// forwards it. A server that does not keep badge bindings answers `EINVAL`. Name and
    /// number provisional; the number sits above the directory verbs on purpose.
    pub const BIND: Self = Self(64);
    /// **Take a badge's grant back** ([`Operation::BIND`]'s inverse). The second word is the badge;
    /// the handle field is 0. The server closes the grant's root and every handle the badge minted,
    /// and the badge reaches nothing from then on: it never falls back to the endpoint's whole
    /// authority. Same caller rule as [`Operation::BIND`]. Reply `r0` = 0 or an error.
    ///
    /// This is revocation for a server-enforced grant. The kernel has no way to take a capability
    /// back out of a client's table, so the client keeps an endpoint that answers `EBADF`, where a
    /// caretaker grant's revocation ended the caretaker instead.
    pub const UNBIND: Self = Self(65);

    /// **Make a badge sync-only**. `w1` is the badge; the handle field is 0. A request carrying it
    /// may then be [`Operation::SYNC`] and nothing else, answered as any writer's; every
    /// other verb is `EPERM` before a handle is read. [`Operation::BIND`]'s caller rule and
    /// [`Operation::UNBIND`]'s revocation apply. The one holder is the program that restarts the
    /// machine, which syncs first. Outside the verb table's range, for [`Operation::BIND`]'s
    /// reason.
    pub const BIND_SYNC: Self = Self(66);
}

/// **How many contiguous pages the file channel spans**, so one [`Operation::READ`] or
/// [`Operation::WRITE`] carries up to [`MAXIMUM_TRANSFER_BYTES`] bytes. Sixteen, so 64 KiB. Both
/// peers compile it in, so changing it raises the breaking part of [`VERSION`].
///
/// The filesystem server maps all of them. A client maps as many as it intends to use and asks for
/// no more, so one that moves 4096 bytes maps one page and needs no change. Nothing checks that a
/// client asked for no more than it mapped: one that sends `len = MAXIMUM_TRANSFER_BYTES` with one
/// page mapped faults on its own second page, after the server has done the work.
pub const TRANSFER_PAGES: usize = 16;

/// **The largest payload one [`Operation::READ`] or [`Operation::WRITE`] may carry**, in bytes:
/// the whole file channel ([`TRANSFER_PAGES`] pages). [`Request::decode`] refuses a request whose
/// length is past it, which is the one bound that keeps a request inside the region it shares.
///
/// Setting [`TRANSFER_PAGES`] to 1 makes this [`super::PAGE_BYTES`], the one-page contract, so the
/// two sizes can be measured against each other on one harness.
///
/// # Examples
///
/// A bulk request is the same word with a bigger length, and a one-page client is untouched.
///
/// ```
/// use file_system_contract::PAGE_BYTES;
/// use file_system_contract::file_system::{self, Operation};
///
/// // The largest read this contract permits, in one request.
/// let largest = file_system::MAXIMUM_TRANSFER_BYTES as u64;
/// let first_word = file_system::request(Operation::READ, 3, largest)?;
/// assert_eq!(file_system::request_length_bytes(first_word), file_system::MAXIMUM_TRANSFER_BYTES);
/// assert_eq!(file_system::MAXIMUM_TRANSFER_BYTES, file_system::TRANSFER_PAGES * PAGE_BYTES);
///
/// // A client that shares only the first page keeps working untouched: it asks for one page,
/// // and one page is what the region behind its request has always been.
/// let first_word = file_system::request(Operation::READ, 3, PAGE_BYTES as u64)?;
/// assert_eq!(file_system::request_length_bytes(first_word), PAGE_BYTES);
/// # Ok::<(), file_system::RequestError>(())
/// ```
pub const MAXIMUM_TRANSFER_BYTES: usize = TRANSFER_PAGES * super::PAGE_BYTES;

/// **How many client channels one file service keeps side by side, and the badge it refuses
/// from.** This is a contract fact, not a deployment choice: a server serves exactly this many
/// channels, and a client may rely on it. Each channel is its own [`MAXIMUM_TRANSFER_BYTES`]-byte
/// window backed by its own frame. A request carries a badge, the number the kernel stamps on the
/// endpoint copy a client was given, and the server uses window `badge`; window 0 is the unbadged
/// default. A server refuses a request whose badge is at or past this count before it reads any
/// window, so a badge outside the range is a wire refusal and never a fold onto window 0.
///
/// The count bounds how many file clients run at once and costs the server
/// `CLIENT_WINDOWS * MAXIMUM_TRANSFER_BYTES` = 512 KiB of mapped frames. Eight is provisional.
/// Changing it raises the breaking part of [`VERSION`], because a client wired for a ninth window
/// would meet a refusal from a server that keeps eight.
pub const CLIENT_WINDOWS: usize = 8;

/// **The largest length a request word carries**: 64 KiB exactly, [`MAXIMUM_TRANSFER_BYTES`]. The
/// length field is 17 bits, so 65,536 fits and the values above it up to 131,071 are refused:
/// [`request`] will not pack one and [`Request::decode`] answers [`DecodeError::LengthOutOfRange`].
/// An offset carries no such bound: it rides whole in the second word.
pub const MAXIMUM_LENGTH_BYTES: u64 = 1 << 16;

/// **The channel's arithmetic, checked by the build rather than by a test**, because a test does
/// not run in the unprivileged build and a build is the only artifact that can be wrong about this.
///
/// Both halves have a failure mode worth naming. A channel that is not a whole number of pages
/// cannot be wired at all, since a mapping is per page. And a length the packing truncates would
/// arrive at the server as a **smaller successful** read rather than as an error, which is
/// a half-working write wearing a different hat.
const _: () = {
    assert!(TRANSFER_PAGES >= 1);
    assert!(MAXIMUM_TRANSFER_BYTES == TRANSFER_PAGES * super::PAGE_BYTES);
    assert!(MAXIMUM_TRANSFER_BYTES as u64 <= MAXIMUM_LENGTH_BYTES);
    assert!(MAXIMUM_LENGTH_BYTES <= LENGTH_BITS);
    // The fields tile the word below the operation's byte: the handle, the reserved bits and the
    // length, with no bit in two of them.
    assert!(HANDLE_BITS & LENGTH_BITS == 0);
    assert!(HANDLE_BITS & RESERVED_LAYOUT_BITS == 0);
    assert!(LENGTH_BITS & RESERVED_LAYOUT_BITS == 0);
    assert!(HANDLE_BITS | RESERVED_LAYOUT_BITS | LENGTH_BITS == (1 << super::OPERATION_SHIFT) - 1);
};

/// The handle field's widest value: 32 bits, so a handle is at most `u32::MAX`.
const HANDLE_FIELD: u64 = u32::MAX as u64;
/// Where the handle sits in a request's first word and in a rename destination: bits 55:24.
const HANDLE_SHIFT: u32 = 24;
/// The handle field's bits.
const HANDLE_BITS: u64 = HANDLE_FIELD << HANDLE_SHIFT;
/// The length field's bits: 16:0.
const LENGTH_BITS: u64 = (1 << 17) - 1;
/// Bits 23:17, between the handle and the length, which carry nothing in any word and which every
/// server refuses set.
const RESERVED_LAYOUT_BITS: u64 = 0x7f << 17;
/// The bits of a rename destination that carry nothing: the top byte, where a request's first
/// word carries its operation, and the reserved bits.
const RESERVED_DESTINATION_BITS: u64 = !(HANDLE_BITS | LENGTH_BITS);

/// Pack a file request's first word: opcode (bits 63:56), handle (bits 55:24), reserved zero
/// (bits 23:17), length (bits 16:0). [`Operation::OPEN`] and [`Operation::CREATE`] pass handle 0 and length = the name
/// length; [`Operation::READ`] and [`Operation::WRITE`] pass the handle and the byte count;
/// [`Operation::CLOSE`], [`Operation::FSTAT`] and [`Operation::TRUNCATE`] pass the handle
/// and length 0 ([`Operation::TRUNCATE`]'s new size rides in the second word).
///
/// # Errors
///
/// A masked field would reach the server as a different handle or a shorter length, a request
/// the caller never made, so the builder refuses rather than masks:
///
/// - [`RequestError::HandlePastMaximum`] when `handle` is past `u32::MAX`, the most the 32-bit
///   field holds.
/// - [`RequestError::LengthPastMaximum`] when `length_bytes` is past [`MAXIMUM_LENGTH_BYTES`].
///
/// # Examples
///
/// Control needs no shared page; the page is for the bytes.
///
/// ```
/// use file_system_contract::file_system::{self, Operation, RequestError};
///
/// // `read(handle 3, 1024)`.
/// let first_word = file_system::request(Operation::READ, 3, 1024)?;
/// assert_eq!(file_system::operation(first_word), Operation::READ);
/// assert_eq!(file_system::request_handle(first_word), 3);
/// assert_eq!(file_system::request_length_bytes(first_word), 1024);
///
/// // An OPEN sends handle ROOT and the *name's* length; the name itself is in the page.
/// let name = b"report.txt";
/// let first_word = file_system::request(Operation::OPEN, file_system::ROOT, name.len() as u64)?;
/// assert_eq!(file_system::request_handle(first_word), file_system::ROOT);
/// assert_eq!(file_system::request_length_bytes(first_word), 10);
///
/// // A handle the packing cannot carry is refused, never masked into another handle.
/// assert!(matches!(
///     file_system::request(Operation::READ, 0x1_0000_0000, 1024),
///     Err(RequestError::HandlePastMaximum { .. })
/// ));
/// # Ok::<(), RequestError>(())
/// ```
pub const fn request(
    operation: Operation,
    handle: u64,
    length_bytes: u64,
) -> Result<u64, RequestError> {
    match pack_handle_and_length(handle, length_bytes) {
        Ok(fields) => Ok(((operation.0 as u64) << super::OPERATION_SHIFT) | fields),
        Err(error) => Err(error),
    }
}

/// The handle and length fields of a request's first word or a rename destination, or the
/// refusal of the first that does not fit.
const fn pack_handle_and_length(handle: u64, length_bytes: u64) -> Result<u64, RequestError> {
    if handle > HANDLE_FIELD {
        return Err(RequestError::HandlePastMaximum { handle });
    }
    if length_bytes > MAXIMUM_LENGTH_BYTES {
        return Err(RequestError::LengthPastMaximum { length_bytes });
    }
    Ok((handle << HANDLE_SHIFT) | length_bytes)
}

/// Why [`request`] or [`rename_destination`] refused to pack a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RequestError {
    /// The handle is past `u32::MAX`, the most the 32-bit field holds.
    #[non_exhaustive]
    HandlePastMaximum {
        /// The handle the caller passed.
        handle: u64,
    },
    /// The length is past [`MAXIMUM_LENGTH_BYTES`], the most a request carries.
    #[non_exhaustive]
    LengthPastMaximum {
        /// The length the caller passed, in bytes.
        length_bytes: u64,
    },
}

impl core::fmt::Display for RequestError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            RequestError::HandlePastMaximum { handle } => write!(
                formatter,
                "handle {handle} is past {HANDLE_FIELD}, the most a request word carries"
            ),
            RequestError::LengthPastMaximum { length_bytes } => write!(
                formatter,
                "length {length_bytes} is past {MAXIMUM_LENGTH_BYTES}, the most a request word \
                 carries"
            ),
        }
    }
}

impl core::error::Error for RequestError {}

/// The operation of a file request's first word: bits 63:56, whatever the rest of the word holds.
/// [`Request::decode`] is the reader that refuses a malformed request.
///
/// # Examples
///
/// ```
/// use file_system_contract::file_system::{self, Operation};
///
/// let first_word = file_system::request(Operation::CLOSE, 3, 0)?;
/// assert_eq!(file_system::operation(first_word), Operation::CLOSE);
/// # Ok::<(), file_system::RequestError>(())
/// ```
#[must_use]
pub const fn operation(first_word: u64) -> Operation {
    Operation((first_word >> super::OPERATION_SHIFT) as u8)
}

/// The handle of a file request's first word.
#[must_use]
pub const fn request_handle(first_word: u64) -> u64 {
    (first_word >> HANDLE_SHIFT) & HANDLE_FIELD
}

/// The length of a file request's first word, in bytes: a name's or a payload's. The field is 17
/// bits, so this reads up to 131,071; [`Request::decode`] refuses anything past
/// [`MAXIMUM_LENGTH_BYTES`].
#[must_use]
pub const fn request_length_bytes(first_word: u64) -> usize {
    (first_word & LENGTH_BITS) as usize
}

/// Pack [`Operation::RENAME`]'s **destination** half into the second word: the same handle and
/// length fields [`request`] uses, with the top byte and the reserved bits zero, because a rename names two
/// directories and one word cannot carry both. Read back with [`destination_handle`] and
/// [`destination_length_bytes`].
///
/// # Errors
///
/// The refusals [`request`] makes, for its reason.
pub const fn rename_destination(handle: u64, length_bytes: u64) -> Result<u64, RequestError> {
    pack_handle_and_length(handle, length_bytes)
}

/// The destination directory handle of a [`Operation::RENAME`]'s second word.
#[must_use]
pub const fn destination_handle(second_word: u64) -> u64 {
    (second_word >> HANDLE_SHIFT) & HANDLE_FIELD
}

/// The destination name's length, in bytes, of a [`Operation::RENAME`]'s second word.
#[must_use]
pub const fn destination_length_bytes(second_word: u64) -> usize {
    (second_word & LENGTH_BITS) as usize
}

/// **A request a file server accepts**: a verb this contract defines, with nothing set where
/// the verb carries nothing, and a length the shared region holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Request {
    /// The verb.
    pub operation: Operation,
    /// The handle field, 0 for a verb that names no handle.
    pub handle: u64,
    /// The length field, in bytes: a name's or a payload's, 0 for a verb that carries neither.
    pub length_bytes: usize,
    /// The second word, whole: an offset, a size, a cursor, a rights mask, a badge, a value or a
    /// rename destination, as the verb says, and 0 for a verb that carries none.
    pub second_word: u64,
}

impl Request {
    /// **Read a request's two words, refusing one a server does not serve.**
    ///
    /// A server answers a refused request with `EINVAL` and does nothing else. A client sends
    /// zero in every bit its verb does not define. Refusing a set bit, rather than ignoring it,
    /// leaves the bit free for a later version.
    ///
    /// # Errors
    ///
    /// The checks run in this order, and the first that fails is the refusal:
    ///
    /// - [`DecodeError::UnknownOperation`] when the operation is not a verb of this contract.
    /// - [`DecodeError::ReservedBitsSet`] when a field the verb does not carry is not zero: the
    ///   length field of a verb with no operand ([`super::verb::Operand::None`]), the handle field
    ///   of [`Operation::UNBIND`] and [`Operation::BIND_SYNC`], the second word of a verb that
    ///   carries none ([`super::verb::Verb::carries_second_word`]), the top byte of a rename
    ///   destination, or bits 23:17 of a word that holds a handle and a length, which no verb
    ///   defines.
    /// - [`DecodeError::LengthOutOfRange`] when the bytes the request puts in the shared region
    ///   (both names, for a rename) are past [`MAXIMUM_TRANSFER_BYTES`].
    ///
    /// # Examples
    ///
    /// ```
    /// use file_system_contract::file_system::{self, DecodeError, Operation, Request};
    ///
    /// let first_word = file_system::request(Operation::READ, 3, 1024)?;
    /// let asked = Request::decode(first_word, 4096)?;
    /// assert_eq!((asked.operation, asked.handle, asked.length_bytes), (Operation::READ, 3, 1024));
    ///
    /// // CLOSE carries no length and no second word, so either set is a refusal.
    /// let close = file_system::request(Operation::CLOSE, 3, 0)?;
    /// assert!(Request::decode(close, 0).is_ok());
    /// assert!(matches!(Request::decode(close, 1), Err(DecodeError::ReservedBitsSet { .. })));
    /// assert!(matches!(
    ///     Request::decode(0x40 << 56 | 1, 0),
    ///     Err(DecodeError::ReservedBitsSet { .. })
    /// ));
    ///
    /// // Bits 23:17 sit between the handle and the length and carry nothing, for every verb.
    /// let read = file_system::request(Operation::READ, 3, 1024)?;
    /// assert!(matches!(
    ///     Request::decode(read | 1 << 17, 4096),
    ///     Err(DecodeError::ReservedBitsSet { .. })
    /// ));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub const fn decode(first_word: u64, second_word: u64) -> Result<Self, DecodeError> {
        let operation = operation(first_word);
        let Some((reserved_first, reserved_second, is_rename)) = reserved_bits(operation) else {
            return Err(DecodeError::UnknownOperation { operation });
        };
        let set_first = first_word & reserved_first;
        let set_second = second_word & reserved_second;
        if set_first != 0 || set_second != 0 {
            return Err(DecodeError::ReservedBitsSet {
                first_word: set_first,
                second_word: set_second,
            });
        }
        let length_bytes = request_length_bytes(first_word);
        let region_bytes = if is_rename {
            length_bytes as u64 + destination_length_bytes(second_word) as u64
        } else {
            length_bytes as u64
        };
        if region_bytes > MAXIMUM_TRANSFER_BYTES as u64 {
            return Err(DecodeError::LengthOutOfRange {
                length_bytes: region_bytes,
            });
        }
        Ok(Self {
            operation,
            handle: request_handle(first_word),
            length_bytes,
            second_word,
        })
    }
}

/// The bits a verb leaves undefined, in its first word and its second, and whether it is a
/// rename; `None` for an operation this contract does not define.
const fn reserved_bits(operation: Operation) -> Option<(u64, u64, bool)> {
    if operation.0 == Operation::BIND.0 {
        return Some((RESERVED_LAYOUT_BITS + LENGTH_BITS, 0, false));
    }
    if operation.0 == Operation::UNBIND.0 || operation.0 == Operation::BIND_SYNC.0 {
        return Some((HANDLE_BITS + RESERVED_LAYOUT_BITS + LENGTH_BITS, 0, false));
    }
    let Some(verb) = super::verb::of(operation) else {
        return None;
    };
    let reserved_first = if verb.carries_len() {
        RESERVED_LAYOUT_BITS
    } else {
        RESERVED_LAYOUT_BITS + LENGTH_BITS
    };
    let is_rename = matches!(verb.operand(), super::verb::Operand::Rename);
    let reserved_second = if !verb.carries_second_word() {
        u64::MAX
    } else if is_rename {
        RESERVED_DESTINATION_BITS
    } else {
        0
    };
    Some((reserved_first, reserved_second, is_rename))
}

/// Why [`Request::decode`] refused a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DecodeError {
    /// The operation is not a verb of this contract.
    #[non_exhaustive]
    UnknownOperation {
        /// The operation the first word carries.
        operation: Operation,
    },
    /// A field the verb does not carry is not zero.
    #[non_exhaustive]
    ReservedBitsSet {
        /// The set bits of the first word that the verb leaves undefined.
        first_word: u64,
        /// The set bits of the second word that the verb leaves undefined.
        second_word: u64,
    },
    /// The request puts more bytes in the shared region than [`MAXIMUM_TRANSFER_BYTES`].
    #[non_exhaustive]
    LengthOutOfRange {
        /// The bytes the request puts there: its length, or both names' for a rename.
        length_bytes: u64,
    },
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DecodeError::UnknownOperation { operation } => write!(
                formatter,
                "operation {} is not a verb of the file protocol",
                operation.0
            ),
            DecodeError::ReservedBitsSet {
                first_word,
                second_word,
            } => write!(
                formatter,
                "the request sets bits its verb does not define: {first_word:#x} in the first \
                 word and {second_word:#x} in the second"
            ),
            DecodeError::LengthOutOfRange { length_bytes } => write!(
                formatter,
                "the request puts {length_bytes} bytes in a shared region of \
                 {MAXIMUM_TRANSFER_BYTES}"
            ),
        }
    }
}

impl core::error::Error for DecodeError {}

#[cfg(test)]
mod tests;
