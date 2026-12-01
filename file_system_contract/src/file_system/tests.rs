use crate::file_system::{DecodeError, Operation, Request, RequestError};
use crate::*;

#[test]
fn file_request_packs_and_unpacks() {
    // Every field survives the pack, at its extremes, without bleeding into another.
    for &(o, h, l) in &[
        (file_system::Operation::OPEN, 0u64, 7u64),
        (
            file_system::Operation::READ,
            file_system::MAXIMUM_HANDLE,
            file_system::MAXIMUM_LENGTH_BYTES,
        ),
        (file_system::Operation::WRITE, 1, 4096),
        (file_system::Operation::CLOSE, 65535, 0),
        (file_system::Operation::GET_SIZE_BYTES, 3, 0),
        (file_system::Operation::CREATE, 0, 11),
        (file_system::Operation::TRUNCATE, 42, 0),
    ] {
        let w = file_system::request(o, h, l).unwrap();
        assert_eq!(file_system::operation(w), o, "opcode");
        assert_eq!(file_system::request_handle(w), h, "handle");
        assert_eq!(file_system::request_length_bytes(w) as u64, l, "len");
    }
}

#[test]
fn a_handle_never_collides_with_the_opcode_or_length() {
    // A big handle must not spill into the opcode field, and a max length must not spill into
    // the handle: the READ path packs all three and reads them back independently.
    let w = file_system::request(
        file_system::Operation::READ,
        file_system::MAXIMUM_HANDLE,
        file_system::MAXIMUM_LENGTH_BYTES,
    )
    .unwrap();
    assert_eq!(file_system::operation(w), file_system::Operation::READ);
    assert_eq!(file_system::request_handle(w), file_system::MAXIMUM_HANDLE);
    assert_eq!(
        file_system::request_length_bytes(w) as u64,
        file_system::MAXIMUM_LENGTH_BYTES
    );
}

#[test]
fn a_request_refuses_a_handle_past_the_field() {
    let handle = file_system::MAXIMUM_HANDLE + 1;
    assert_eq!(
        file_system::request(Operation::READ, handle, 0),
        Err(RequestError::HandlePastMaximum { handle })
    );
}

#[test]
fn a_request_refuses_a_length_past_the_field() {
    let length_bytes = file_system::MAXIMUM_LENGTH_BYTES + 1;
    assert_eq!(
        file_system::request(Operation::READ, 3, length_bytes),
        Err(RequestError::LengthPastMaximum { length_bytes })
    );
}

#[test]
fn a_rename_destination_refuses_a_handle_past_the_field() {
    let handle = file_system::MAXIMUM_HANDLE + 1;
    assert_eq!(
        file_system::rename_destination(handle, 1),
        Err(RequestError::HandlePastMaximum { handle })
    );
}

#[test]
fn a_rename_destination_refuses_a_length_past_the_field() {
    let length_bytes = file_system::MAXIMUM_LENGTH_BYTES + 1;
    assert_eq!(
        file_system::rename_destination(1, length_bytes),
        Err(RequestError::LengthPastMaximum { length_bytes })
    );
}

/// **Every byte packs as an operation**, so no operation turns into another verb, and the
/// conversions agree with the field.
#[test]
fn every_operation_byte_packs_as_itself() {
    for byte in 0..=u8::MAX {
        let first_word = file_system::request(Operation::from(byte), 0, 0).unwrap();
        assert_eq!(file_system::operation(first_word), Operation::from(byte));
        assert_eq!(u8::from(Operation::from(byte)), byte);
        assert_eq!(u64::from(Operation::from(byte)), u64::from(byte));
    }
}

// --- The directory capability ---

/// `ROOT` stays 0 because every client that ever sent an `OPEN` sent 0 in that field.
#[test]
fn the_root_handle_stays_zero() {
    assert_eq!(
        file_system::ROOT,
        0,
        "every existing client sends 0 and means this"
    );
}

/// **A rename names two directories, so its second word is a packed pair rather than a scalar**,
/// and the two halves must not bleed into each other or a rename lands somewhere nobody asked
/// for. The destination fields use the same bit positions as the request word's, which is the
/// point of reusing them, so this also pins that they stay in step.
#[test]
fn a_rename_carries_two_directories_and_two_lengths_without_them_bleeding() {
    for &(sh, sl, dh, dl) in &[
        (file_system::ROOT, 3u64, file_system::ROOT, 4u64),
        (1, 16, 2, 1),
        (
            file_system::MAXIMUM_HANDLE,
            file_system::MAXIMUM_LENGTH_BYTES,
            file_system::MAXIMUM_HANDLE,
            file_system::MAXIMUM_LENGTH_BYTES,
        ),
        (
            file_system::MAXIMUM_HANDLE,
            1,
            0,
            file_system::MAXIMUM_LENGTH_BYTES,
        ),
    ] {
        let w0 = file_system::request(file_system::Operation::RENAME, sh, sl).unwrap();
        let w1 = file_system::rename_destination(dh, dl).unwrap();
        assert_eq!(file_system::operation(w0), file_system::Operation::RENAME);
        assert_eq!(file_system::request_handle(w0), sh, "source handle");
        assert_eq!(
            file_system::request_length_bytes(w0) as u64,
            sl,
            "source name length"
        );
        assert_eq!(
            file_system::destination_handle(w1),
            dh,
            "destination handle"
        );
        assert_eq!(
            file_system::destination_length_bytes(w1) as u64,
            dl,
            "destination name length"
        );
    }
    // A destination in the same directory is the ordinary rename, and it must not be confusable
    // with "no destination given": handle 0 IS a directory (the bound one), so a zero second
    // word means "rename inside your root", which is exactly what a plain `mv a b` wants.
    assert_eq!(file_system::destination_handle(0), file_system::ROOT);
}

// The tests from here down each pin something a mutation run over this crate showed nothing
// pinned. The equivalences (every `|` over disjoint masked fields, where `^` cannot differ) are
// recorded as such rather than tested.

/// **A single-page request still means one page**, which is the compatibility claim
/// [`file_system::TRANSFER_PAGES`] makes in prose, checked through the packing rather than beside
/// it.
///
/// The arithmetic the channel has to satisfy is a `const` block next to the constants
/// themselves, because a build is the only artifact that can be wrong about it and a test does
/// not run in the unprivileged build. What is left here is the round trip, which needs the packing.
#[test]
fn a_single_page_request_still_means_one_page() {
    let w0 = file_system::request(file_system::Operation::READ, 1, PAGE_BYTES as u64).unwrap();
    assert_eq!(file_system::request_length_bytes(w0), PAGE_BYTES);
    assert_eq!(file_system::request_handle(w0), 1);
    assert_eq!(file_system::operation(w0), file_system::Operation::READ);

    // And the largest the channel permits survives the same 40-bit field.
    let w0 = file_system::request(
        file_system::Operation::WRITE,
        1,
        file_system::MAXIMUM_TRANSFER_BYTES as u64,
    )
    .unwrap();
    assert_eq!(
        file_system::request_length_bytes(w0),
        file_system::MAXIMUM_TRANSFER_BYTES
    );
    assert_eq!(file_system::operation(w0), file_system::Operation::WRITE);
}

#[test]
fn the_packed_words_are_the_wire_bytes_they_always_were() {
    // Known inputs, spelled as bit fields: operation in bits 63:56, handle in 55:40, length in
    // 39:0.
    let w0 = file_system::request(file_system::Operation::READ, 3, 1024).unwrap();
    assert_eq!(
        w0,
        (u64::from(file_system::Operation::READ) << 56) | (3 << 40) | 1024
    );
    assert_eq!(file_system::request_handle(w0), 3);
    assert_eq!(file_system::request_length_bytes(w0), 1024);

    // A rename's second word is the same two fields without the opcode.
    let w1 = file_system::rename_destination(5, 12).unwrap();
    assert_eq!(w1, (5 << 40) | 12);
    assert_eq!(file_system::destination_handle(w1), 5);
    assert_eq!(file_system::destination_length_bytes(w1), 12);

    // A block request stores the count less one in the low byte.
    let w0 = block::request(block::Operation::READ, 4).unwrap();
    assert_eq!(w0, (u64::from(block::Operation::READ) << 56) | 3);
    assert_eq!(block::request_block_count(w0), Some(4));
}

/// **Every verb's request decodes**, with zero in every field the verb leaves undefined, and the
/// decoder hands each field back.
#[test]
fn a_well_formed_request_decodes_for_every_verb() {
    for verb in verb::iter() {
        let length_bytes = if verb.carries_len() { 3 } else { 0 };
        let second_word = if verb.carries_second_word() { 5 } else { 0 };
        let first_word = file_system::request(verb.operation(), 2, length_bytes).unwrap();
        let asked = Request::decode(first_word, second_word).unwrap();
        assert_eq!(asked.operation, verb.operation(), "{}", verb.name());
        assert_eq!(asked.handle, 2);
        assert_eq!(asked.length_bytes as u64, length_bytes);
        assert_eq!(asked.second_word, second_word);
    }
}

/// **A verb that carries nothing in a field refuses a set bit there**: the length of a verb with
/// no operand, and the second word of a verb that carries none.
#[test]
fn every_verb_refuses_what_it_does_not_carry() {
    for verb in verb::iter() {
        let first_word = file_system::request(verb.operation(), 2, 0).unwrap();
        let with_length = Request::decode(first_word | 1, 0);
        if verb.carries_len() {
            assert!(with_length.is_ok(), "{}", verb.name());
        } else {
            assert_eq!(
                with_length,
                Err(DecodeError::ReservedBitsSet {
                    first_word: 1,
                    second_word: 0
                }),
                "{}",
                verb.name()
            );
        }
        let with_second_word = Request::decode(first_word, 1 << 63);
        if verb.carries_second_word() && !matches!(verb.operand(), verb::Operand::Rename) {
            assert!(with_second_word.is_ok(), "{}", verb.name());
        } else {
            assert_eq!(
                with_second_word,
                Err(DecodeError::ReservedBitsSet {
                    first_word: 0,
                    second_word: 1 << 63
                }),
                "{}",
                verb.name()
            );
        }
    }
}

/// **The three verbs outside the table** decode with their own shapes: a badge grant names a
/// handle, and its inverse and the sync-only grant name none.
#[test]
fn the_badge_verbs_decode_with_their_own_shapes() {
    let bind = file_system::request(Operation::BIND, 4, 0).unwrap();
    assert_eq!(Request::decode(bind, 9).unwrap().handle, 4);
    assert_eq!(
        Request::decode(bind | 1, 9),
        Err(DecodeError::ReservedBitsSet {
            first_word: 1,
            second_word: 0
        })
    );
    for operation in [Operation::UNBIND, Operation::BIND_SYNC] {
        let first_word = file_system::request(operation, 0, 0).unwrap();
        assert_eq!(Request::decode(first_word, 9).unwrap().second_word, 9);
        let with_handle = file_system::request(operation, 4, 0).unwrap();
        assert_eq!(
            Request::decode(with_handle, 9),
            Err(DecodeError::ReservedBitsSet {
                first_word: 4 << 40,
                second_word: 0
            })
        );
    }
}

#[test]
fn an_unknown_operation_is_refused() {
    for byte in [0u8, 24, 63, 67, 0xff] {
        let first_word = file_system::request(Operation::from(byte), 0, 0).unwrap();
        assert_eq!(
            Request::decode(first_word, 0),
            Err(DecodeError::UnknownOperation {
                operation: Operation::from(byte)
            })
        );
    }
}

/// **A length the shared region cannot hold is refused**, and for a rename the two names
/// together are the length.
#[test]
fn a_length_past_the_region_is_refused() {
    let largest = file_system::MAXIMUM_TRANSFER_BYTES as u64;
    let read = file_system::request(Operation::READ, 1, largest).unwrap();
    assert!(Request::decode(read, 0).is_ok());
    let read = file_system::request(Operation::READ, 1, largest + 1).unwrap();
    assert_eq!(
        Request::decode(read, 0),
        Err(DecodeError::LengthOutOfRange {
            length_bytes: largest + 1
        })
    );
    let rename = file_system::request(Operation::RENAME, 0, largest - 4).unwrap();
    let fits = file_system::rename_destination(0, 4).unwrap();
    assert!(Request::decode(rename, fits).is_ok());
    let over = file_system::rename_destination(0, 5).unwrap();
    assert_eq!(
        Request::decode(rename, over),
        Err(DecodeError::LengthOutOfRange {
            length_bytes: largest + 1
        })
    );
    // The top byte of a rename destination carries nothing.
    let top = file_system::rename_destination(0, 4).unwrap() | (1 << 56);
    assert_eq!(
        Request::decode(rename, top),
        Err(DecodeError::ReservedBitsSet {
            first_word: 0,
            second_word: 1 << 56
        })
    );
}

#[test]
fn the_errors_say_what_was_refused() {
    extern crate std;
    use std::string::ToString;
    assert_eq!(
        RequestError::HandlePastMaximum { handle: 65536 }.to_string(),
        "handle 65536 is past 65535, the most a request word carries"
    );
    assert_eq!(
        RequestError::LengthPastMaximum {
            length_bytes: 1 << 40
        }
        .to_string(),
        "length 1099511627776 is past 1099511627775, the most a request word carries"
    );
    assert_eq!(
        DecodeError::UnknownOperation {
            operation: Operation::from(99)
        }
        .to_string(),
        "operation 99 is not a verb of the file protocol"
    );
    assert_eq!(
        DecodeError::ReservedBitsSet {
            first_word: 1,
            second_word: 2
        }
        .to_string(),
        "the request sets bits its verb does not define: 0x1 in the first word and 0x2 in the \
         second"
    );
    assert_eq!(
        DecodeError::LengthOutOfRange {
            length_bytes: 65537
        }
        .to_string(),
        "the request puts 65537 bytes in a shared region of 65536"
    );
}

/// **The version is 1.0**: the breaking part in bits 31:16, the additions part zero.
#[test]
fn the_version_is_one_point_zero() {
    assert_eq!(file_system::VERSION >> 16, 1);
    assert_eq!(file_system::VERSION & 0xffff, 0);
}
