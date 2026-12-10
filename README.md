# file_system_contract

[![check](https://github.com/partsfoundry/file_system_contract/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/partsfoundry/file_system_contract/actions/workflows/ci.yml?query=branch%3Amain)
[![proofs](https://github.com/partsfoundry/file_system_contract/actions/workflows/proofs.yml/badge.svg?branch=main)](https://github.com/partsfoundry/file_system_contract/actions/workflows/proofs.yml?query=branch%3Amain)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/partsfoundry/file_system_contract#license)
[![minimum Rust version](https://img.shields.io/badge/rust-1.88%2B-blue.svg)](https://github.com/partsfoundry/file_system_contract/blob/main/file_system_contract/Cargo.toml)

> This crate moved to the modules `moho_abi::block` and `moho_abi::file_system` in [nifeos/moho_abi](https://github.com/nifeos/moho_abi).
> This repository is archived, and no change lands here.

This repository holds two crates of one filesystem stack, as one Cargo workspace:

- [`file_system_contract`](file_system_contract/README.md): the wire protocols, as code. The
  block protocol runs between a filesystem server and a block server, and the file-service protocol
  between a client and the filesystem server.
- [`file_system_fixture`](file_system_fixture/README.md): the test data both sides of those
  protocols agree on. It never publishes.

Each crate's README says how to build and test it. From this directory, `cargo test` runs both.

## License

Each crate is licensed under either of the [Apache License, Version 2.0](file_system_contract/LICENSE-APACHE)
or the [MIT license](file_system_contract/LICENSE-MIT), at your option.
