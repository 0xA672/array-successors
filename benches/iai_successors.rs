//! Instruction-count benchmarks via [iai-callgrind](https://iai-callgrind.github.io).
//!
//! The criterion suite in `benches/successors.rs` measures wall-clock time:
//! useful, but noisy and machine-dependent, so it cannot serve as a
//! codegen-regression gate. These benchmarks instead measure *instructions
//! retired* under Valgrind's Callgrind, which is exact and
//! machine-independent — the same metric the crate's store-count claims are
//! about, just without the "run twice at different iteration counts and
//! subtract" trick: Callgrind only collects the benchmarked function, so
//! process startup never leaks into the number.
//!
//! The three shapes mirror the codegen claims:
//!
//! * `general_opaque` — the generic constructor with an opaque successor: the
//!   pessimistic `2N - 1`-store relay.
//! * `copy_opaque` — the by-value relay; the `[first; N]` bulk fill's dead
//!   pre-stores must be eliminated (`N` stores, not `2N - 1`).
//! * `static_opaque` — the literal-`N` unrolled chain: one store per element
//!   even with an opaque successor, the crate's headline claim.
//!
//! Each builds `N = 16` elements; the `#[inline(never)]` opaque successor
//! keeps the relay from collapsing into a closed form.
//!
//! Instruction counts are only comparable across *identical* builds, so CI
//! runs this suite on the pinned toolchain (see `.github/workflows/test.yml`,
//! `perf` job). A toolchain bump that moves the numbers must be confirmed
//! with `cargo asm` before being shipped.
//!
//! Requirements: `valgrind` on `PATH` and the `iai-callgrind-runner` binary
//! (installed separately, version-pinned to the `iai-callgrind` dependency).
//!
//! ```sh
//! cargo bench --features bench --bench iai_successors
//! ```

// The clippy job compiles this target on a modern, floating toolchain, and recent
// cargo forwards the manifest's `rust-version = "1.63"` into clippy's
// `incompatible-msrv` lint. That baseline is right for the zero-dep library —
// the MSRV CI job enforces it with plain cargo — but wrong for a target that
// only builds under `--features bench` and depends on iai-callgrind, whose own
// MSRV is 1.74.1 and whose macro expansion uses post-1.63 std APIs. This crate
// has no 1.63 guarantee, so the lint is suppressed at the crate level rather
// than across the whole package.
#![allow(clippy::incompatible_msrv)]

use array_successors::{array_successors, array_successors_copy, array_successors_static};
use iai_callgrind::{library_benchmark, library_benchmark_group, main};
use std::hint::black_box;

/// Deliberately opaque successor: prevents the compiler from folding the
/// relay into a closed form, which is the store-count case the numbers are
/// about.
#[inline(never)]
fn opaque_inc(x: u64) -> u64 {
    x.wrapping_add(1)
}

const N: usize = 16;

// Generic constructor: the `2N - 1` worst case behind the docs' store-count
// table for a non-`Copy`-erased relay.
#[library_benchmark]
fn general_opaque() -> [u64; N] {
    black_box(array_successors::<u64, _, N>(1u64, |p| opaque_inc(*p)))
}

// By-value relay: bulk-fills the result, so the dead pre-stores must be
// eliminated by the compiler for the `N`-store claim to hold.
#[library_benchmark]
fn copy_opaque() -> [u64; N] {
    black_box(array_successors_copy::<u64, _, N>(1u64, opaque_inc))
}

// The literal-`N` chain: one store per element even with an opaque
// successor — the regression a lost unroll fold or resurrected dead store
// would show up in.
#[library_benchmark]
fn static_opaque() -> [u64; N] {
    black_box(array_successors_static!(1u64, |p: &u64| opaque_inc(*p), 16))
}

library_benchmark_group!(
    name = successors;
    benchmarks = general_opaque, copy_opaque, static_opaque
);

// The `main!` macro *is* the crate's entry point: it expands to `fn main`
// containing the harness that collects every benchmark in the group and runs
// each of them under Callgrind (via the `iai-callgrind-runner` binary, which
// re-invokes this executable under `valgrind`), reporting instruction
// counts per construction. Call it at top level — not inside a user-written
// `fn main`, which would nest the generated entry point and silently run
// nothing.
main!(library_benchmark_groups = successors);
