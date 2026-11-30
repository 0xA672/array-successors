//! Frame-size smoke check (CI-gated).
//!
//! Verifies that the stack frame for `array_successors::<u64, _, 64>` does not
//! exceed `3 * N * size_of::<u64>()` bytes, catching any codegen regression
//! that blows up the `Option<u64>` staging layout. Gated to `x86_64` (the
//! target the bound is calibrated for) and `#[ignore]`d so a plain
//! `cargo test` does not fail on non-x86_64 hosts; run it explicitly in CI:
//!
//! ```sh
//! cargo test --release --test frame_size -- --ignored
//! ```
//!
//! The authoritative per-target measurement is `cargo asm`; this test is a
//! coarse, regression-oriented guard.
//!
//! # Why this measures the stack pointer
//!
//! Taking the address of a local before and after the call measures nothing:
//! both addresses are the same local, so the delta is always zero and the
//! assertion passes vacuously. Instead the RSP is read *around* the call, so
//! the delta is the stack the (inlined) call actually consumed.
//!
//! The probe only sees the staging bytes if `array_successors` inlines into
//! `probe()`; if it is ever outlined, the delta is zero and the test fails
//! loudly instead of silently passing. Run it in release mode.

#![allow(unused_imports)]

#[cfg(all(target_arch = "x86_64", test))]
mod x86_64 {
    use array_successors::array_successors;
    use std::hint::black_box;

    const N: usize = 64;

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

    /// Bytes of stack consumed by the (inlined) `array_successors` call.
    #[inline(never)]
    fn probe() -> u64 {
        let entry = rsp();
        let arr = array_successors::<u64, _, { N }>(0u64, |p| p.wrapping_add(1));
        let after = rsp();
        black_box(&arr);
        entry.saturating_sub(after)
    }

    #[test]
    #[ignore = "frame-size guard; run with `cargo test --release --test frame_size -- --ignored`"]
    fn array_successors_u64_frame_is_bounded() {
        let delta = probe();
        // A zero delta means the call was outlined (or the build is debug) and
        // this probe therefore measured nothing — fail loudly rather than pass
        // vacuously.
        assert!(
            delta > 0,
            "probe measured no stack growth for array_successors::<u64, _, {N}>; \
             the call was outlined or this is a debug build — run with --release"
        );
        // Allow up to 3 * N * 8 bytes: the worst-case 3x non-niche bound the
        // docs promise. A real regression to 4x would exceed this.
        let limit = 3 * N * 8;
        assert!(
            delta <= limit as u64,
            "frame delta {delta} exceeds {limit}-byte bound for N={N} u64"
        );
    }
}
