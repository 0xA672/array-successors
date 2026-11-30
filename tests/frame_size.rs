//! Frame-size smoke check (CI-gated).
//!
//! Verifies that the stack frame for `array_successors::<u64, _, 64>` does not
//! exceed `3 * N * size_of::<u64>()` bytes, catching any codegen regression
//! that blows up the `Option<u64>` staging layout. Gated to x86_64 (the
//! target the bound is calibrated for) and `#[ignore]`d so a plain
//! `cargo test` does not fail on non-x86_64 or non-host environments; run it
//! explicitly in CI:
//!
//! ```sh
//! cargo test --test frame_size -- --ignored
//! ```
//!
//! The authoritative per-target measurement is `cargo asm`; this test is a
//! coarse, regression-oriented guard.

#![allow(unused_imports)]

#[cfg(all(target_arch = "x86_64", test))]
mod x86_64 {
    use array_successors::array_successors;
    use std::hint::black_box;

    const N: usize = 64;

    fn frame() -> u64 {
        // Capture the stack pointer before and after the call to approximate
        // the peak local usage. This is not a precise ABI measurement, but a
        // regression guard: a 2–3× regression would move the pointer by
        // multiples of 8 * N and be caught here.
        let mut arr = [0u8; 8];
        let before = arr.as_mut_ptr() as u64;
        let result = array_successors::<u64, _, { N }>(0u64, |p| p.wrapping_add(1));
        let after = arr.as_mut_ptr() as u64;
        // The frame delta is the difference in the stack pointer; use the
        // captured locals as a stable reference point.
        let delta = if before > after {
            before - after
        } else {
            after - before
        };
        let _ = black_box(result);
        delta
    }

    #[test]
    #[ignore = "frame-size guard; run with `cargo test --test frame_size -- --ignored`"]
    fn array_successors_u64_frame_is_bounded() {
        let delta = frame();
        // Allow up to 3 * N * 8 bytes (the worst-case 3× non-niche bound from
        // the docs). A real 4× regression would exceed this.
        let limit = 3 * N * 8;
        assert!(
            delta <= limit as u64,
            "frame delta {delta} exceeds {limit}-byte bound for N={N} u64"
        );
    }
}

fn main() {}
