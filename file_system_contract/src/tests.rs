use super::*;
extern crate std;

#[test]
fn every_opcode_is_distinct_and_fits_its_field() {
    // Two verbs sharing a number is a wire bug the packing tests cannot see: each would pack and
    // unpack perfectly and mean the wrong thing. Cheap to assert, so assert it.
    // The table lists every verb from `FIRST` to `LAST`, and the compile-time assertions in `verb`
    // prove it complete and in order; the three bind verbs sit outside it.
    let mut operations = std::vec::Vec::new();
    for row in verb::iter() {
        operations.push((row.name(), u8::from(row.operation())));
    }
    operations.push(("BIND", u8::from(file_system::Operation::BIND)));
    operations.push(("UNBIND", u8::from(file_system::Operation::UNBIND)));
    operations.push(("BIND_SYNC", u8::from(file_system::Operation::BIND_SYNC)));
    for (i, (na, a)) in operations.iter().enumerate() {
        assert_ne!(
            *a, 0,
            "0 is not a verb: a zeroed word must not decode as one"
        );
        for (nb, b) in &operations[i + 1..] {
            assert_ne!(a, b, "{na} and {nb} share an opcode");
        }
    }
    // The blk protocol is a separate namespace on a separate endpoint, so its numbers may and do
    // overlap. Asserted so nobody "fixes" the overlap and renumbers a live wire.
    assert_eq!(
        u8::from(block::Operation::READ),
        u8::from(file_system::Operation::OPEN),
        "the two protocols are deliberately independent"
    );
}

#[test]
fn errors_are_negated_errnos_and_invert() {
    // The boundary convention: -errno on the wire, invertible, and successes read as no error.
    assert_eq!(error::word(2), -2); // ENOENT
    assert_eq!(error::word(5), -5); // EIO
    assert_eq!(error::code(error::word(9)), Some(9)); // EBADF round trips
    assert_eq!(error::code(0), None);
    assert_eq!(error::code(4096), None); // a byte count is a success, not an error
}

#[test]
fn the_error_range_is_bounded_at_both_ends() {
    // The bounds: -1 and -MAXIMUM_ERRNO are the first and last errors.
    assert_eq!(MAXIMUM_ERRNO, 4095);
    assert_eq!(error::code(-1), Some(1));
    assert_eq!(error::code(-4095), Some(4095));
    // One past the bound is a protocol violation, and so is the word with no negation.
    assert_eq!(error::code(-4096), Some(EPROTO));
    assert_eq!(error::code(i64::MIN), Some(EPROTO));
    assert_eq!(error::code(-5_000_000_000), Some(EPROTO)); // once a truncated 705_032_704
    assert_eq!(EPROTO, 92);
    // Success never reads as an error, at its own bounds.
    assert_eq!(error::code(0), None);
    assert_eq!(error::code(i64::MAX), None);
    // The sender's end of the same bounds.
    assert_eq!(error::word(1), -1);
    assert_eq!(error::word(MAXIMUM_ERRNO), -4095);
}

#[test]
#[should_panic(expected = "1..=MAXIMUM_ERRNO")]
fn a_sender_cannot_send_zero_as_an_error() {
    // Zero would be a success on the wire.
    let _ = error::word(0);
}

#[test]
#[should_panic(expected = "1..=MAXIMUM_ERRNO")]
fn a_sender_cannot_send_a_code_past_the_bound() {
    let _ = error::word(MAXIMUM_ERRNO + 1);
}

#[test]
#[should_panic(expected = "1..=MAXIMUM_ERRNO")]
fn a_sender_cannot_send_a_negative_code() {
    let _ = error::word(-2);
}

/// **Every error number this contract names is FreeBSD's**, as `sys/sys/errno.h` on freebsd-src
/// main numbers it (revision fe814492cbf0, where `ELAST` is 97). The middle column is transcribed
/// from that file; a constant that drifts from it, or a number past `ELAST`, fails here. The bare
/// numbers [`directory::explain`] matches (`ENOENT`, `EBADF`, `EEXIST`, `EMFILE`) are pinned by the
/// sentence each one renders as.
#[test]
fn every_error_number_is_freebsds() {
    use start_conventions::{file_grant, grant};
    let named: [(&str, i32, i32); 15] = [
        ("EPERM", 1, directory::EPERM),
        ("E2BIG", 7, extended_attribute::E2BIG),
        ("EBADF", 9, file_grant::EBADF),
        ("ENOTDIR", 20, directory::ENOTDIR),
        ("ENOTDIR", 20, grant::ENOTDIR),
        ("EISDIR", 21, directory::EISDIR),
        ("EINVAL", 22, directory::EINVAL),
        ("ENOSPC", 28, extended_attribute::ENOSPC),
        ("EROFS", 30, directory::EROFS),
        ("EROFS", 30, grant::EROFS),
        ("ERANGE", 34, extended_attribute::ERANGE),
        // `ENOTSUP` is defined as `EOPNOTSUPP` there.
        ("EOPNOTSUPP", 45, extended_attribute::ENOTSUP),
        ("ENOTEMPTY", 66, directory::ENOTEMPTY),
        ("ENOATTR", 87, extended_attribute::ENOATTR),
        ("EPROTO", 92, EPROTO),
    ];
    for (name, freebsd, ours) in named {
        assert_eq!(ours, freebsd, "{name}");
        assert!((1..=97).contains(&ours), "{name} is past ELAST");
    }
    for (name, freebsd, sentence) in [
        ("ENOENT", 2, "no such name in this directory"),
        ("EBADF", 9, "no such handle"),
        ("EEXIST", 17, "that name is already there"),
        ("EMFILE", 24, "too many handles open at once"),
    ] {
        assert_eq!(directory::explain(freebsd), sentence, "{name}");
    }
}
