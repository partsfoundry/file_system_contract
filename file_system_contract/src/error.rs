//! **The reply word's error range**, in one place: see [`MAXIMUM_ERRNO`].

/// The largest error code a reply word carries: an error reply is a word in `-MAXIMUM_ERRNO..=-1`
/// and its code is the word negated, `1..=MAXIMUM_ERRNO`. The bound is this contract's own, set
/// before any implementer outside this project exists, because a bound can be loosened later
/// compatibly and cannot be tightened. The numbers below it are FreeBSD's (`sys/sys/errno.h`).
///
/// **The reply word's whole rule**, in one place. The first word of a reply is an [`i64`]:
///
/// - `0..=i64::MAX` is a result (a length, a handle, a packed value) and never an error.
/// - `-MAXIMUM_ERRNO..=-1` is an error, and the code is `1..=MAXIMUM_ERRNO`.
/// - Any other negative word, `i64::MIN..=-MAXIMUM_ERRNO - 1`, is a **protocol violation**. A
///   decoder reads it as [`EPROTO`], so a corrupt or hostile word is never read as success and
///   never as an arbitrary truncated code.
pub const MAXIMUM_ERRNO: i32 = 4095;

/// `EPROTO` (92): what [`code`] answers for a negative word outside
/// `-MAXIMUM_ERRNO..=-1`, a reply that breaks the protocol.
///
/// FreeBSD's number for it (`sys/sys/errno.h`), spelled as `errno.h` spells it.
#[doc(alias = "protocol error")]
pub const EPROTO: i32 = 92;

/// Turn a POSIX errno into a reply's first word: the negated number, so the client can invert
/// it. This is the one place the error convention is defined; the filesystem server calls it at its boundary.
///
/// # Panics
///
/// If `errno` is not in `1..=`[`MAXIMUM_ERRNO`], **in every build**. Zero would send success, a
/// negative code would send a positive result a client reads as a length, and a code past the bound
/// would be a protocol violation on arrival; each is a bug in the sender, and the sender is the
/// place that can still name it. The check is one comparison on a path that already builds a reply,
/// and a release build that skipped it would turn the same bug into a silent success on the wire.
/// Every caller passes a named errno constant or an engine errno, all far below the bound.
pub const fn word(code: i32) -> i64 {
    assert!(
        1 <= code && code <= MAXIMUM_ERRNO,
        "an error code is 1..=MAXIMUM_ERRNO"
    );
    -(code as i64)
}

/// The errno behind an error reply, or `None` if the reply is a (non-negative) success. The inverse
/// of [`word`], for a client turning a wire error back into an `ErrorKind`.
///
/// A word in `-MAXIMUM_ERRNO..=-1` is the code `1..=MAXIMUM_ERRNO`. Any other negative word is a
/// protocol violation and reads as [`EPROTO`]; it is never `None`, so it cannot pass for success,
/// and it never truncates (`i64::MIN` has no negation in an [`i64`]).
///
/// # Examples
///
/// One word, no flag bit: a length and an errno come out of the same register.
///
/// ```
/// use file_system_contract::EPROTO;
/// use file_system_contract::error::{code, word};
///
/// // A READ that moved 4096 bytes, and a READ at end of file. Both are results.
/// assert_eq!(code(4096), None);
/// assert_eq!(code(0), None);
///
/// // ENOENT, mapped once at the server's serve loop and nowhere else.
/// let wire = word(2);
/// assert_eq!(wire, -2);
/// assert_eq!(code(wire), Some(2));
///
/// // A negative word past the bound is a protocol violation, not an errno and not a success.
/// assert_eq!(code(-4096), Some(EPROTO));
/// assert_eq!(code(i64::MIN), Some(EPROTO));
/// ```
pub const fn code(word: i64) -> Option<i32> {
    if word >= 0 {
        None
    } else if word >= -(MAXIMUM_ERRNO as i64) {
        Some((-word) as i32)
    } else {
        Some(EPROTO)
    }
}

/// Machine-checked, because "an error word is never read as success and never truncates" is a claim
/// about every `i64`, and a test can only try the words somebody thought of.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// Falsification: replayable `falsifications/error.proofs.every_word_decodes_within_the_bound.patch`
    /// **Decoding is total and bounded for every word.** A non-negative word is no error, a
    /// negative one always is, and the code is in `1..=MAXIMUM_ERRNO` or is `EPROTO`.
    #[kani::proof]
    fn every_word_decodes_within_the_bound() {
        let word: i64 = kani::any();
        match code(word) {
            None => assert!(word >= 0),
            Some(decoded) => {
                assert!(word < 0);
                assert!((1..=MAXIMUM_ERRNO).contains(&decoded));
                if word >= -(MAXIMUM_ERRNO as i64) {
                    assert_eq!(decoded as i64, -word);
                } else {
                    assert_eq!(decoded, EPROTO);
                }
            }
        }
    }

    /// Falsification: replayable `falsifications/error.proofs.a_sent_code_round_trips.patch`
    /// **Every code the sender may send comes back as itself.**
    #[kani::proof]
    fn a_sent_code_round_trips() {
        let sent: i32 = kani::any();
        kani::assume((1..=MAXIMUM_ERRNO).contains(&sent));
        let on_the_wire = word(sent);
        assert!(on_the_wire < 0);
        assert_eq!(code(on_the_wire), Some(sent));
    }
}
