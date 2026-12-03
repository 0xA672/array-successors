//! Compile-fail (UI) coverage for the `*_static!` macros' `N` contract.
//!
//! The macros only accept a **literal** `N` in `0..=32`. Every other spelling —
//! an out-of-range literal, a `const`/identifier, a negative literal — has to
//! produce the crate's single actionable diagnostic ("use the generic
//! constructor") instead of leaking the internal token table as a raw
//! `macro_rules!` matching error. That fallback arm is the crate's error
//! contract, and before this test it was never exercised in CI.
//!
//! # Fixtures and the pinned toolchain
//!
//! `trybuild`'s `compile_fail` asserts each case against a committed
//! `.stderr` fixture (next to the case in `tests/ui/`). The fixtures pin the
//! *full* rendered diagnostic — including the crate's canonical message,
//! which deliberately quotes the supported `0..=32` range — so a regression
//! that replaces it with a raw token-table error fails the fixture diff, not
//! just "did it fail at all".
//!
//! The cost of pinning is that rustc rewords its framing (notes, labels,
//! `required by` lines) between releases, so the fixtures are valid on one
//! toolchain at a time. This target is therefore gated behind the `ui`
//! feature and CI runs it on the pinned toolchain (1.95.0, the same pin as
//! the perf gate), *not* the floating stable. To regenerate after a
//! deliberate toolchain bump:
//!
//! ```sh
//! TRYBUILD=overwrite cargo +1.95.0 test --features ui --test ui
//! ```
//!
//! and commit the refreshed fixtures.

#[test]
fn ui() {
    let t = trybuild::TestCases::new();

    // The control: valid literal lengths (including both ends, `0` and `32`)
    // must compile cleanly, proving the harness distinguishes "macros reject
    // bad `N`" from "the harness rejects everything".
    t.pass("tests/ui/ok_literal_n.rs");

    // The contract: every bad-`N` spelling fails with the canonical
    // diagnostic, pinned byte-for-byte by its committed `.stderr` fixture.
    t.compile_fail("tests/ui/n_too_large.rs");
    t.compile_fail("tests/ui/n_is_const.rs");
    t.compile_fail("tests/ui/n_negative.rs");
}
