//! Frame-size smoke check (CI-gated).
//!
//! Three guards, one per documented stack claim:
//!
//! * `array_successors::<u64, _, 64>` (general, `[Option<T>; N]` staging) must
//!   stay within `3 * N * size_of::<u64>() + 64` bytes — the worst-case 3x
//!   non-niche staging bound the docs promise.
//! * `array_successors_static!` (literal `N`, no staging array) and
//!   `array_successors_copy` (filled in place) must each stay within `1x`.
//!
//! Gated to `x86_64` (the target the bounds are calibrated for) and
//! `#[ignore]`d so a plain `cargo test` does not fail on non-x86_64 hosts; run
//! them explicitly in CI:
//!
//! ```sh
//! cargo test --release --test frame_size -- --ignored
//! ```
//!
//! The authoritative per-target measurement is `cargo asm`; these tests are
//! coarse, regression-oriented guards.
//!
//! # Scope: staging only, not the result buffer
//!
//! This guard measures the constructor's own frame, i.e. the `[Option<T>; N]`
//! staging. It deliberately **excludes** the caller-resident `sret` buffer for
//! the returned `[T; N]`: that buffer lives in `probe()`'s frame, above the
//! RSP read point, so it never appears in `delta`. The bound is therefore
//! "staging growth", not absolute peak total (staging plus `1×` result). Do
//! not raise it to `4 * N * 8 + 64` believing that counts the result.
//!
//! # Why the RSP read must straddle the callee's prologue
//!
//! Reading RSP in `probe()` immediately before and after the call does not
//! work: when `array_successors` inlines (the case this test targets), its
//! stack allocas become part of `probe`'s frame and the prologue/epilogue
//! inserter hoists them into a single stack adjustment *at function entry*,
//! before the first read. If the call is outlined, the callee's frame is
//! established and torn down inside the call, so the caller-side delta is
//! zero again. Both paths measure zero.
//!
//! Instead, `measured()` reads RSP *inside itself*, after its own prologue
//! (which contains the inlined staging allocas), and `probe()` subtracts that
//! from its own pre-call RSP. The delta is therefore `measured`'s frame plus
//! the return address. A delta at or below `N * 8` means the staging bytes
//! escaped measurement (the call was outlined), which fails loudly.

#![allow(unused_imports)]

#[cfg(all(target_arch = "x86_64", test))]
mod x86_64 {
    use array_successors::{array_successors, array_successors_copy, array_successors_static};
    use std::hint::black_box;

    const N: usize = 64;

    /// The `*_static!` macros take a **literal** `N` and cap at 32, so their
    /// probe needs its own length (and a literal at the invocation site).
    const M: usize = 32;

    #[inline(always)]
    fn rsp() -> u64 {
        let rsp: u64;
        // SAFETY: reading the stack pointer is side-effect free and touches no
        // memory; `nomem`/`nostack`/`preserves_flags` record exactly that.
        unsafe {
            std::arch::asm!(
                "mov {}, rsp",
                out(reg) rsp,
                options(nomem, nostack, preserves_flags)
            )
        }
        rsp
    }

    /// The call is inlined here, so this function's frame contains the staging
    /// allocas. RSP is read after the prologue and before the call is lowered.
    /// The tuple result is returned through an sret pointer; the measured
    /// delta is this function's frame plus the return address pushed by the
    /// caller.
    #[inline(never)]
    fn measured() -> ([u64; N], u64) {
        let sp = rsp();
        let arr = array_successors::<u64, _, { N }>(0u64, |p| p.wrapping_add(1));
        (arr, sp)
    }

    #[inline(never)]
    fn probe() -> u64 {
        let outer = rsp();
        let (arr, inner) = measured();
        black_box(&arr);
        // `measured`'s frame plus the return address pushed by the call.
        outer.saturating_sub(inner)
    }

    /// Generalised [`probe`] for the other two shapes (same RSP-straddle
    /// reasoning; the callee is a plain `fn` pointer so it still inlines into
    /// its own body, not into `probe_generic`).
    #[inline(never)]
    fn probe_generic<T>(measured: fn() -> (T, u64)) -> u64 {
        let outer = rsp();
        let (value, inner) = measured();
        black_box(&value);
        outer.saturating_sub(inner)
    }

    /// The literal-`N` macro chain. It has no staging array at all: the locals
    /// are stack-coloured as the aggregate literal moves each one into the
    /// `sret` buffer, so the frame should be nearly empty *even though* this is
    /// a non-niche-`Copy` measurement — the row that pins the "~1× stack" claim
    /// for the macros.
    #[inline(never)]
    fn measured_static() -> ([u64; M], u64) {
        let sp = rsp();
        let arr: [u64; M] = array_successors_static!(0u64, |p: &u64| p.wrapping_add(1), 32);
        (arr, sp)
    }

    /// The `T: Copy` family: `[first; N]` is filled in place, so exactly one
    /// result array (and no `Option` staging) lives in the frame.
    #[inline(never)]
    fn measured_copy() -> ([u64; N], u64) {
        let sp = rsp();
        let arr = array_successors_copy::<u64, _, { N }>(0u64, |p| p.wrapping_add(1));
        (arr, sp)
    }

    /// The literal-`N` macro chain and the `_copy` family are the two "1×
    /// stack" claims in the docs, so they get the same coarse guard as the
    /// general constructor.
    ///
    /// Both currently measure **8 bytes** — just the return address, i.e. *zero*
    /// staging in the callee's own frame, because the values are written
    /// straight through to the caller-resident `sret` buffer (for `_copy`) or
    /// stack-coloured into it (for the macro chain). The bounds below are the
    /// documented *contract* (`1×`), not today's better-than-contract number, so
    /// a legitimate layout change is not a false failure while a 2–3×
    /// regression still trips.
    #[test]
    #[ignore = "frame-size guard; run with `cargo test --release --test frame_size -- --ignored`"]
    fn static_macro_u64_frame_is_bounded() {
        let delta = probe_generic(measured_static);
        assert!(
            delta > 0,
            "probe measured 0 bytes for array_successors_static!; expected at least \
             the return address — the chain was outlined or this is a debug build"
        );
        let limit = (M * 8 + 64) as u64;
        assert!(
            delta <= limit,
            "frame delta {delta} exceeds the {limit}-byte 1x bound for the N={M} \
             literal-N chain (no staging array may be materialised in-frame)"
        );
    }

    #[test]
    #[ignore = "frame-size guard; run with `cargo test --release --test frame_size -- --ignored`"]
    fn copy_u64_frame_is_bounded() {
        let delta = probe_generic(measured_copy);
        assert!(
            delta > 0,
            "probe measured 0 bytes for array_successors_copy::<u64, _, {N}>; expected \
             at least the return address — the call was outlined or this is a debug build"
        );
        let limit = (N * 8 + 64) as u64;
        assert!(
            delta <= limit,
            "frame delta {delta} exceeds the {limit}-byte 1x bound for \
             array_successors_copy::<u64, _, {N}>"
        );
    }

    #[test]
    #[ignore = "frame-size guard; run with `cargo test --release --test frame_size -- --ignored`"]
    fn array_successors_u64_frame_is_bounded() {
        let delta = probe();
        // A delta at or below `N * 8` means the staging bytes were not part of
        // `measured`'s frame: the call was outlined (or this is a debug build
        // with a different layout). Fail loudly rather than pass vacuously.
        let floor = (N * 8) as u64;
        assert!(
            delta > floor,
            "probe measured {delta} bytes for array_successors::<u64, _, {N}>; \
             expected more than {floor} — the call was outlined or this is a \
             debug build — run with --release"
        );
        // Allow up to 3 * N * 8 bytes: the worst-case 3x non-niche *staging*
        // bound the docs promise, plus the return address and alignment slack.
        // The caller-resident sret result buffer is not in `delta` (see the
        // module docs), so this is not a 4x total bound.
        let limit = (3 * N * 8 + 64) as u64;
        assert!(
            delta <= limit,
            "frame delta {delta} exceeds {limit}-byte bound for N={N} u64"
        );
    }

    /// Belt-and-suspenders: run the constructor on a thread whose stack is
    /// only slightly larger than the documented 3x bound. A regression that
    /// blows the frame overflows the thread stack and crashes the test.
    #[test]
    #[ignore = "frame-size guard; run with `cargo test --release --test frame_size -- --ignored`"]
    fn array_successors_u64_fits_bounded_thread_stack() {
        // Debug builds have inflated frames; the bound is calibrated for
        // release, which is what CI runs.
        if cfg!(debug_assertions) {
            return;
        }
        let stack_size = 3 * N * core::mem::size_of::<u64>() + 8192;
        let handle = std::thread::Builder::new()
            .stack_size(stack_size)
            .spawn(|| {
                let arr = array_successors::<u64, _, { N }>(0u64, |p| p.wrapping_add(1));
                black_box(arr)
            })
            .expect("spawn bounded-stack thread");
        handle
            .join()
            .expect("constructor must fit the bounded stack");
    }
}
