use crate::start_conventions::{file_grant, grant};
use crate::*;

// The crate is `no_std`, so its own tests have to say where the allocating types come from. They
// are here only to build fixtures; nothing under test allocates.
extern crate std;
use std::vec::Vec;

/// **Every verb in the contract has a row, and the row agrees with the opcode's own doc.**
///
/// The compile-time assertions in [`verb`] already prove the table is complete and in order, so
/// this test proves the part a `const` cannot reach: that the rows say the *right* thing. It is
/// the mitigation for the table's own BUGS entry, which is that one wrong row is wrong in three
/// programs at once.
/// The build-time order check refuses a table with two rows swapped. The build only ever shows
/// it the real table, which passes whether or not the check runs.
#[test]
fn the_order_check_refuses_two_rows_out_of_place() {
    assert!(!verb::is_in_opcode_order(&[verb::TABLE[1], verb::TABLE[0]]));
}

#[test]
fn every_verb_has_a_row_that_says_what_its_words_mean() {
    for byte in verb::FIRST.0..=verb::LAST.0 {
        let operation = file_system::Operation::from(byte);
        let v = verb::of(operation).unwrap_or_else(|| panic!("opcode {byte} has no row"));
        assert_eq!(
            v.operation, operation,
            "{} is filed under the wrong opcode",
            v.name
        );
        assert!(!v.name.is_empty(), "opcode {byte} has no name");
        // A verb cannot state its rights two ways at once: `Rights::allows` is "all of", so an
        // any-of requirement folded into `needs_all` would demand both and refuse a capability
        // the server would have accepted.
        assert!(
            v.needs_all == 0 || v.needs_any == 0,
            "{} states its rights twice",
            v.name
        );
        assert_eq!(
            v.needs_all & !directory::rights::ALL,
            0,
            "{} names a right this contract does not define",
            v.name
        );
        assert_eq!(
            v.needs_any & !directory::rights::ALL,
            0,
            "{} names a right this contract does not define",
            v.name
        );
    }
    // The one any-of in the contract, pinned so that folding it into `needs_all` fails here.
    let open = *verb::of(file_system::Operation::OPEN).unwrap();
    assert_eq!(
        open.needs_any,
        directory::rights::READ | directory::rights::WRITE
    );
    assert_eq!(open.needs_all, 0);

    // The five verbs that hand back authority, which is what a renumbering proxy must install.
    let mints: Vec<&str> = verb::iter()
        .filter(|v| v.mints_handle)
        .map(|v| v.name)
        .collect();
    assert_eq!(
        mints,
        [
            "OPEN",
            "CREATE",
            "OPEN_DIRECTORY",
            "CREATE_DIRECTORY",
            "NARROW"
        ]
    );
}

/// **No caretaker can forward a binding**. `BIND` and `UNBIND` are
/// outside the verb table, so `verb::of` answers `None` and every caretaker refuses them, and a
/// verb added to the table later cannot land on their numbers by accident.
#[test]
fn bind_and_unbind_are_not_directory_verbs() {
    for code in [
        file_system::Operation::BIND,
        file_system::Operation::UNBIND,
        file_system::Operation::BIND_SYNC,
    ] {
        assert!(
            verb::of(code).is_none(),
            "a caretaker would forward opcode {}",
            code.0
        );
        assert!(code.0 > verb::LAST.0);
    }
}

/// **`NARROW` names a handle and a mask, resolves no name and demands no right**. A name
/// filter must not see it (nothing in it is a directory entry), a read-only grant must not refuse
/// it (it cannot widen), and a renumbering proxy must install the handle it mints.
#[test]
fn narrow_carries_a_mask_and_a_minted_handle_and_no_name() {
    let v = verb::of(file_system::Operation::NARROW).unwrap();
    assert_eq!(v.name, "NARROW");
    assert_eq!(u8::from(file_system::Operation::NARROW), 23);
    assert_eq!((v.needs_all, v.needs_any), (0, 0));
    assert!(!v.carries_len(), "NARROW resolves no name");
    assert!(
        v.carries_second_word,
        "the rights mask rides in the second word"
    );
    assert!(v.mints_handle);
    assert!(!v.mutates());
    assert!(!v.takes_name());
}

/// **A name filter refuses exactly the verbs that reissue a handle without a name**, and today that
/// is `NARROW` alone: every other minting verb names an entry the filter can check.
#[test]
fn only_narrow_reissues_a_handle_without_a_name() {
    let reissuing: Vec<&str> = verb::TABLE
        .iter()
        .filter(|v| v.reissues_handle())
        .map(|v| v.name)
        .collect();
    assert_eq!(reissuing, ["NARROW"]);
}

/// **`GET_VOLUME_STATISTICS` asks for no right and mints no handle**, which is the whole of its row
/// and the part a caretaker acts on. Spelled out rather than derived, for [`verb::TABLE`]'s reason:
/// a row that grew a rights requirement would silently make a write-only grant unable to ask
/// whether its next write fits.
#[test]
fn get_volume_statistics_names_a_handle_and_nothing_else() {
    let v = verb::of(file_system::Operation::GET_VOLUME_STATISTICS).unwrap();
    assert_eq!(v.name, "GET_VOLUME_STATISTICS");
    assert_eq!(v.needs_all, 0);
    assert_eq!(v.needs_any, 0);
    assert!(
        !v.carries_len(),
        "GET_VOLUME_STATISTICS's length field counts nothing"
    );
    assert!(
        !v.carries_second_word,
        "GET_VOLUME_STATISTICS has no second word"
    );
    assert!(!v.mints_handle);
    assert!(!v.mutates(), "asking how full a disk is changes nothing");
    assert!(!v.takes_name(), "a name filter has nothing to filter here");
    // Forwarded through a per-file grant: see the policy row's own comment.
    assert_eq!(
        file_grant::of(file_system::Operation::GET_VOLUME_STATISTICS),
        Some(file_grant::Policy::Forward)
    );
}

/// **A name filter must see every verb that names a directory entry, and no others.**
///
/// This is the row that decides a security property rather than a formatting one:
/// a name-set caretaker asks "is this name in the set" exactly when `takes_name` is true, so a
/// name-taking verb whose row says otherwise walks straight past the filter. The list is spelled
/// out rather than derived, because deriving it from the field it is checking would assert
/// nothing.
#[test]
fn the_filter_sees_exactly_the_verbs_that_name_a_directory_entry() {
    let filtered: Vec<&str> = verb::iter()
        .filter(|v| v.takes_name())
        .map(|v| v.name)
        .collect();
    assert_eq!(
        filtered,
        [
            "OPEN",
            "CREATE",
            "OPEN_DIRECTORY",
            "CREATE_DIRECTORY",
            "RENAME",
            "REMOVE_FILE",
            "REMOVE_DIRECTORY",
            "GET_MODIFICATION_TIME_UNIX_SECONDS",
            "SET_MODIFICATION_TIME",
            "SET_MODIFICATION_TIME_AT_UNIX_SECONDS",
        ],
        "a verb that resolves a name in the granted directory is missing from the filter, or a \
         verb that does not resolve one is being filtered"
    );
    // The attribute verbs carry a name in the page and it is NOT a directory name, which is the
    // distinction `Operand::Payload` exists to make. Filtering it would refuse a program its own
    // file's attributes on the grounds that the attribute is not in the directory.
    for operation in [
        file_system::Operation::GET_EXTENDED_ATTRIBUTE,
        file_system::Operation::SET_EXTENDED_ATTRIBUTE,
        file_system::Operation::LIST_EXTENDED_ATTRIBUTES,
        file_system::Operation::REMOVE_EXTENDED_ATTRIBUTE,
    ] {
        assert!(
            !verb::of(operation).unwrap().takes_name(),
            "an attribute name is not a name in the namespace a capability narrows"
        );
    }
}

/// **Every mutating verb is refused by a read-only per-file grant**, which is what makes the
/// attribute forwarding safe: `SET_EXTENDED_ATTRIBUTE` and `REMOVE_EXTENDED_ATTRIBUTE` mutate, so a
/// read grant must not pass them on, and a file caretaker decides that from `mutates()` rather than
/// from a list of verbs somebody maintains.
#[test]
fn a_read_only_file_grant_refuses_every_verb_that_mutates() {
    use file_grant::Policy;
    let mutating: Vec<&str> = verb::iter()
        .filter(|v| v.mutates())
        .map(|v| v.name)
        .collect();
    assert_eq!(
        mutating,
        [
            "WRITE",
            "CREATE",
            "TRUNCATE",
            "CREATE_DIRECTORY",
            "RENAME",
            "REMOVE_FILE",
            "REMOVE_DIRECTORY",
            "SET_EXTENDED_ATTRIBUTE",
            "REMOVE_EXTENDED_ATTRIBUTE",
            "SYNCHRONIZE",
            "SET_MODIFICATION_TIME",
            "SET_MODIFICATION_TIME_AT_UNIX_SECONDS",
        ]
    );
    // Nothing that mutates may be answered locally: `Forward` is the only policy that consults
    // the grant's direction, and `Refused` never reaches the server at all.
    for (v, p) in file_grant::iter() {
        if v.mutates() {
            assert!(
                matches!(p, Policy::Forward | Policy::Refused(_)),
                "{} mutates and must be refused or direction-gated, never answered locally",
                v.name
            );
        }
    }
}

/// **The four attribute verbs are forwarded through a per-file grant**.
///
/// Pinned as its own test because the old behavior was uniform and defensible: all four
/// answered `EOPNOTSUPP`, which was honest about a capability that did not carry them. What
/// makes forwarding right is `xattr`'s own rule, that an attribute is part of what a file *is*,
/// so a capability that may read the file may read what is attached to it. A future edit that
/// quietly reverted this would pass every other test here.
#[test]
fn a_per_file_grant_carries_its_files_attributes() {
    use file_grant::Policy;
    for operation in [
        file_system::Operation::GET_EXTENDED_ATTRIBUTE,
        file_system::Operation::SET_EXTENDED_ATTRIBUTE,
        file_system::Operation::LIST_EXTENDED_ATTRIBUTES,
        file_system::Operation::REMOVE_EXTENDED_ATTRIBUTE,
    ] {
        assert_eq!(
            file_grant::of(operation),
            Some(Policy::Forward),
            "{} is not forwarded, so a program behind a per-file grant cannot reach its own \
             file's attributes",
            verb::of(operation).unwrap().name
        );
    }
    // The read half must be reachable through a read-only grant, which is the case that
    // motivated the milestone: `wc report.txt` should be able to ask what is attached to it.
    assert!(
        !verb::of(file_system::Operation::GET_EXTENDED_ATTRIBUTE)
            .unwrap()
            .mutates()
    );
    assert!(
        !verb::of(file_system::Operation::LIST_EXTENDED_ATTRIBUTES)
            .unwrap()
            .mutates()
    );
}

/// **A file capability is not a directory, and the refusals still say which kind of "no" it is.**
///
/// The distinction the table was most at risk of flattening. `CREATE` answers `ENOTDIR` because
/// the request does not mean anything here, not `EACCES` and not a generic "denied"; the other
/// directory verbs answer it too. All seven are pinned, so a change to any of
/// them is a change somebody made on purpose, and `EBADF` stays available to mean the one thing
/// it should: the caller named a handle this program never minted.
#[test]
fn a_file_grants_refusals_keep_their_separate_meanings() {
    use file_grant::Policy;
    assert_eq!(
        file_grant::of(file_system::Operation::CREATE),
        Some(Policy::Refused(grant::ENOTDIR)),
        "CREATE must say `this is not a directory`, never `you were denied`"
    );
    // Every directory verb answers what CREATE answers. `EBADF` would be a claim about the
    // caller's handle; these are refusals about the REQUEST, which a file capability cannot
    // give meaning to. The two must stay distinguishable, because `EBADF` is also what a
    // forged handle gets, and a client cannot act on a word that means both.
    for operation in [
        file_system::Operation::OPEN_DIRECTORY,
        file_system::Operation::READ_DIRECTORY,
        file_system::Operation::CREATE_DIRECTORY,
        file_system::Operation::RENAME,
        file_system::Operation::REMOVE_FILE,
        file_system::Operation::REMOVE_DIRECTORY,
        file_system::Operation::NARROW,
    ] {
        assert_eq!(
            file_grant::of(operation),
            Some(Policy::Refused(grant::ENOTDIR)),
            "a directory verb through a file grant is ENOTDIR, not EBADF",
        );
    }
    // The two the caretaker answers out of what it holds rather than by asking the server.
    assert_eq!(
        file_grant::of(file_system::Operation::OPEN),
        Some(Policy::Local)
    );
    assert_eq!(
        file_grant::of(file_system::Operation::CLOSE),
        Some(Policy::Local)
    );
    // An opcode the contract does not carry has no row and no policy, in both tables at once, so
    // a caretaker's one refusal site covers a forged opcode as well as a forged handle.
    let past = file_system::Operation::from(verb::LAST.0 + 1);
    assert!(verb::of(past).is_none());
    assert!(file_grant::of(past).is_none());
    assert!(
        verb::of(file_system::Operation::from(0)).is_none(),
        "0 is not a verb"
    );
    assert!(file_grant::of(file_system::Operation::from(0)).is_none());
}

// The tests from here down each pin something a mutation run over this crate showed nothing
// pinned. The equivalences (every `|` over disjoint masked fields, where `^` cannot differ) are
// recorded as such rather than tested.

/// The two Verb predicates the caretakers key off, pinned per verb rather than by example. A
/// `carries_len` that answered true (or false) for everything, and a `mutates` that lost a
/// bit, would misroute requests in three programs at once, which is the table's own BUGS
/// entry.
#[test]
fn the_verb_predicates_partition_the_table_as_documented() {
    // Operand::None: the length field means nothing.
    let no_len = [
        "CLOSE",
        "GET_SIZE_BYTES",
        "TRUNCATE",
        "READ_DIRECTORY",
        "LIST_EXTENDED_ATTRIBUTES",
        "GET_VOLUME_STATISTICS",
        "SYNCHRONIZE",
        "NARROW",
    ];
    // needs_all intersects WRITE | CREATE | REMOVE. SET_MODIFICATION_TIME_AT_UNIX_SECONDS's
    // needs_all also carries SET_MODIFICATION_TIME_AT, but it mutates because it carries WRITE too;
    // SET_MODIFICATION_TIME_AT alone never appears without WRITE, by this table's own construction.
    let mutating = [
        "WRITE",
        "CREATE",
        "TRUNCATE",
        "CREATE_DIRECTORY",
        "RENAME",
        "REMOVE_FILE",
        "REMOVE_DIRECTORY",
        "SET_EXTENDED_ATTRIBUTE",
        "REMOVE_EXTENDED_ATTRIBUTE",
        "SYNCHRONIZE",
        "SET_MODIFICATION_TIME",
        "SET_MODIFICATION_TIME_AT_UNIX_SECONDS",
    ];
    for v in &verb::TABLE {
        assert_eq!(
            v.carries_len(),
            !no_len.contains(&v.name),
            "{}: carries_len",
            v.name
        );
        assert_eq!(
            v.mutates(),
            mutating.contains(&v.name),
            "{}: mutates",
            v.name
        );
    }
}

/// **A row the compiler built through `row` is the row `row` builds at run time.**
///
/// `row` is only ever evaluated by the compiler, building [`verb::TABLE`], so a coverage run counts
/// none of its lines; inside the old single-file crate root that went unnoticed, and in its own
/// file it put `verb.rs` under the per-file coverage floor. This runs it, and pins the one thing it
/// decides on its own: a row spelled through it asks for no any-of right.
#[test]
fn a_row_built_at_run_time_is_the_row_the_compiler_built() {
    let mut rebuilt = 0;
    for v in verb::TABLE.iter().filter(|v| v.needs_any == 0) {
        let r = super::row(
            v.operation,
            v.name,
            v.operand,
            v.carries_second_word,
            v.mints_handle,
            v.needs_all,
        );
        assert_eq!(
            (r.operation, r.name, r.operand, r.carries_second_word),
            (v.operation, v.name, v.operand, v.carries_second_word)
        );
        assert_eq!(
            (r.mints_handle, r.needs_all, r.needs_any),
            (v.mints_handle, v.needs_all, 0),
            "{}",
            v.name
        );
        rebuilt += 1;
    }
    assert!(rebuilt > 0, "no row was spelled through `row`");
}

/// The table's types compare and hash, so a caller can key a map off a row or a policy.
#[test]
fn rows_compare_and_hash() {
    let open = *verb::of(file_system::Operation::OPEN).unwrap();
    assert_eq!(open, verb::TABLE[0]);
    assert_ne!(open, verb::TABLE[1]);
    let operands: std::collections::HashSet<verb::Operand> =
        verb::TABLE.iter().map(|row| row.operand).collect();
    assert_eq!(operands.len(), 4);
    let rows: std::collections::HashSet<verb::Verb> = verb::TABLE.into_iter().collect();
    assert_eq!(rows.len(), verb::TABLE.len());
}

/// **The accessors read the row**, and the iterator walks the table in opcode order, once.
#[test]
fn the_accessors_and_the_iterator_agree_with_the_table() {
    assert_eq!(verb::iter().len(), verb::TABLE.len());
    for (v, row) in verb::iter().zip(verb::TABLE.iter()) {
        assert_eq!(v, row);
        assert_eq!(v.operation(), row.operation);
        assert_eq!(v.name(), row.name);
        assert_eq!(v.operand(), row.operand);
        assert_eq!(v.carries_second_word(), row.carries_second_word);
        assert_eq!(v.mints_handle(), row.mints_handle);
        assert_eq!(v.needs_all(), row.needs_all);
        assert_eq!(v.needs_any(), row.needs_any);
        assert_eq!(verb::of(v.operation()), Some(v));
    }
    assert_eq!(file_grant::iter().len(), verb::TABLE.len());
    for (v, policy) in file_grant::iter() {
        assert_eq!(file_grant::of(v.operation()), Some(policy), "{}", v.name);
    }
}
