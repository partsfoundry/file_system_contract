use crate::file_system::{DecodeError, Operation, Request, RequestError};

/// The largest handle the 32-bit field holds. The contract publishes no maximum: a handle is
/// opaque, and [`file_system::NEVER_MINTED_HANDLE`] is the one value no server mints.
const WIDEST_HANDLE: u64 = u32::MAX as u64;
use crate::*;

#[test]
fn file_request_packs_and_unpacks() {
    // Every field survives the pack, at its extremes, without bleeding into another.
    for &(o, h, l) in &[
        (file_system::Operation::OPEN, 0u64, 7u64),
        (
            file_system::Operation::READ,
            WIDEST_HANDLE,
            file_system::MAXIMUM_LENGTH_BYTES,
        ),
        (file_system::Operation::WRITE, 1, 4096),
        (file_system::Operation::CLOSE, 65535, 0),
        (file_system::Operation::CLOSE, 65536, 0),
        (file_system::Operation::FSTAT, 3, 0),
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
        WIDEST_HANDLE,
        file_system::MAXIMUM_LENGTH_BYTES,
    )
    .unwrap();
    assert_eq!(file_system::operation(w), file_system::Operation::READ);
    assert_eq!(file_system::request_handle(w), WIDEST_HANDLE);
    assert_eq!(
        file_system::request_length_bytes(w) as u64,
        file_system::MAXIMUM_LENGTH_BYTES
    );
}

#[test]
fn a_request_refuses_a_handle_past_the_field() {
    let handle = WIDEST_HANDLE + 1;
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
    let handle = WIDEST_HANDLE + 1;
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

/// **The length field holds 64 KiB exactly**: 65,536 bytes pack, decode and read back, and 65,537
/// is refused by the builder and, sent by hand, by the decoder.
#[test]
fn a_length_of_sixty_four_kibibytes_is_the_most() {
    let largest = file_system::request(Operation::READ, 7, 65536).unwrap();
    assert_eq!(file_system::request_length_bytes(largest), 65536);
    assert_eq!(Request::decode(largest, 0).unwrap().length_bytes, 65536);
    assert_eq!(
        file_system::request(Operation::READ, 7, 65537),
        Err(RequestError::LengthPastMaximum {
            length_bytes: 65537
        })
    );
    // The field is 17 bits, so a hand-built word can carry 65,537 to 131,071; each is refused.
    for length in [65537u64, (1 << 17) - 1] {
        let by_hand = largest - 65536 + length;
        assert_eq!(file_system::request_length_bytes(by_hand) as u64, length);
        assert_eq!(
            Request::decode(by_hand, 0),
            Err(DecodeError::LengthOutOfRange {
                length_bytes: length
            })
        );
    }
}

/// **The handle field is 32 bits at 55:24**: its lowest and highest bits read back alone, and
/// neither touches the operation byte or the reserved bits.
#[test]
fn the_handle_field_spans_bits_55_to_24() {
    let low = file_system::request(Operation::READ, 1, 0).unwrap();
    assert_eq!(low, (u64::from(Operation::READ) << 56) | (1 << 24));
    let high = file_system::request(Operation::READ, 1 << 31, 0).unwrap();
    assert_eq!(high, (u64::from(Operation::READ) << 56) | (1 << 55));
    assert_eq!(file_system::request_handle(high), 1 << 31);
    let widest = file_system::request(Operation::READ, WIDEST_HANDLE, 0).unwrap();
    assert_eq!(widest & ((1 << 24) - 1), 0, "no handle bit below 24");
    assert_eq!(file_system::operation(widest), Operation::READ);
    assert_eq!(
        file_system::request(Operation::READ, WIDEST_HANDLE + 1, 0),
        Err(RequestError::HandlePastMaximum {
            handle: WIDEST_HANDLE + 1
        })
    );
}

/// **The never-minted handle is the field's all-ones value**, which a request still carries: a
/// server refuses it, by answering a bad handle, and the packing does not.
#[test]
fn the_never_minted_handle_packs_like_any_other() {
    assert_eq!(file_system::NEVER_MINTED_HANDLE, WIDEST_HANDLE);
    let first_word =
        file_system::request(Operation::FSTAT, file_system::NEVER_MINTED_HANDLE, 0).unwrap();
    let asked = Request::decode(first_word, 0).unwrap();
    assert_eq!(asked.handle, file_system::NEVER_MINTED_HANDLE);
}

/// **Each of the seven reserved bits, 23:17, is refused alone**, for a verb that carries a length,
/// one that does not and the badge verbs, and in a rename destination.
#[test]
fn every_reserved_layout_bit_is_refused() {
    for bit in 17..=23 {
        let set = 1u64 << bit;
        for (operation, second_word) in [
            (Operation::READ, 0),
            (Operation::CLOSE, 0),
            (Operation::BIND, 9),
            (Operation::UNBIND, 9),
        ] {
            let first_word = file_system::request(operation, 0, 0).unwrap() | set;
            assert_eq!(
                Request::decode(first_word, second_word),
                Err(DecodeError::ReservedBitsSet {
                    first_word: set,
                    second_word: 0
                }),
                "bit {bit} of {operation:?}"
            );
        }
        let rename = file_system::request(Operation::RENAME, 0, 1).unwrap();
        let destination = file_system::rename_destination(0, 1).unwrap() | set;
        assert_eq!(
            Request::decode(rename, destination),
            Err(DecodeError::ReservedBitsSet {
                first_word: 0,
                second_word: set
            })
        );
    }
    // Bit 16 is the length's top bit and bit 24 the handle's lowest, so neither is reserved.
    let read = file_system::request(Operation::READ, 1, 1 << 16).unwrap();
    assert!(Request::decode(read, 0).is_ok());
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
            WIDEST_HANDLE,
            file_system::MAXIMUM_LENGTH_BYTES,
            WIDEST_HANDLE,
            file_system::MAXIMUM_LENGTH_BYTES,
        ),
        (WIDEST_HANDLE, 1, 0, file_system::MAXIMUM_LENGTH_BYTES),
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
    // Known inputs, spelled as bit fields: operation in bits 63:56, handle in 55:24, reserved
    // zero in 23:17, length in 16:0.
    let w0 = file_system::request(file_system::Operation::READ, 3, 1024).unwrap();
    assert_eq!(
        w0,
        (u64::from(file_system::Operation::READ) << 56) | (3 << 24) | 1024
    );
    assert_eq!(file_system::request_handle(w0), 3);
    assert_eq!(file_system::request_length_bytes(w0), 1024);

    // A rename's second word is the same two fields without the opcode.
    let w1 = file_system::rename_destination(5, 12).unwrap();
    assert_eq!(w1, (5 << 24) | 12);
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
                first_word: 4 << 24,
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
    // The builder refuses this length, so the word is built by hand, as a careless client might.
    let read = file_system::request(Operation::READ, 1, largest).unwrap() + 1;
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
        RequestError::HandlePastMaximum { handle: 1 << 32 }.to_string(),
        "handle 4294967296 is past 4294967295, the most a request word carries"
    );
    assert_eq!(
        RequestError::LengthPastMaximum {
            length_bytes: 65537
        }
        .to_string(),
        "length 65537 is past 65536, the most a request word carries"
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

/// **The version is 3.0**: the breaking part in bits 31:16, the additions part zero.
#[test]
fn the_version_is_three_point_zero() {
    assert_eq!(file_system::VERSION >> 16, 3);
    assert_eq!(file_system::VERSION & 0xffff, 0);
}
