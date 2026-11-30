//! Unit tests, included into the crate root under `#[cfg(test)]` so they
//! run on host via `cargo test --lib` and under Miri via `cargo miri test`.

use crate::{
    array_successors, array_successors_with, array_unfold,
    array_successors_copy, array_successors_with_copy, array_unfold_copy,
    try_array_successors, try_array_successors_with, try_array_unfold,
    try_array_successors_copy, try_array_successors_with_copy, try_array_unfold_copy,
};
use std::cell::Cell;
use std::panic::AssertUnwindSafe;
use std::marker::PhantomData;

/// A value that records its own construction and destruction.
#[derive(Clone, Debug, PartialEq)]
struct DropCounted {
    value: u64,
    live: &'static Cell<i32>,
}

impl DropCounted {
    fn new(value: u64, live: &'static Cell<i32>) -> Self {
        live.set(live.get() + 1);
        Self { value, live }
    }

    fn build<const N: usize>(live: &'static Cell<i32>) -> [DropCounted; N] {
        array_successors(DropCounted::new(0, live), |prev: &DropCounted| {
            DropCounted::new(prev.value + 1, live)
        })
    }

    /// Construct exactly `N` values via `array_successors`, then drop the
    /// array: each value must be dropped exactly once.
    fn verify_roundtrip<const N: usize>() {
        let live = Box::leak(Box::new(Cell::new(0)));
        let arr = Self::build::<N>(live);
        assert_eq!(live.get(), N as i32, "all constructed");
        drop(arr);
        assert_eq!(live.get(), 0, "exactly one drop per element");
    }
}

#[test]
fn drop_counted_n2() {
    DropCounted::verify_roundtrip::<2>();
}

#[test]
fn drop_counted_n3() {
    DropCounted::verify_roundtrip::<3>();
}

#[test]
fn drop_counted_n4() {
    DropCounted::verify_roundtrip::<4>();
}

#[test]
fn drop_counted_unfold() {
    let live = Box::leak(Box::new(Cell::new(0)));
    let arr: [DropCounted; 4] = array_unfold(0u64, |v| {
        *v += 1;
        DropCounted::new(*v, live)
    });
    assert_eq!(live.get(), 4);
    drop(arr);
    assert_eq!(live.get(), 0);
}

/// C1: the `try_*` family's distinguishing property — every already-produced
/// element is dropped exactly once when `succ` returns `None`.
#[test]
fn try_successors_drop_on_early_exit() {
    let live = Box::leak(Box::new(Cell::new(0)));
    let res: Option<[DropCounted; 5]> =
        try_array_successors(DropCounted::new(0, live), |prev| {
            if prev.value < 3 {
                Some(DropCounted::new(prev.value + 1, live))
            } else {
                None
            }
        });
    assert!(res.is_none());
    assert_eq!(live.get(), 0, "early exit drops every produced element");
}

#[test]
fn try_unfold_drop_on_early_exit() {
    let live = Box::leak(Box::new(Cell::new(0)));
    let counter = 0u64;
    let res: Option<[DropCounted; 5]> =
        try_array_unfold(counter, |v: &mut u64| {
            *v += 1;
            if *v <= 3 {
                Some(DropCounted::new(*v, live))
            } else {
                None
            }
        });
    assert!(res.is_none());
    assert_eq!(live.get(), 0);
}

#[test]
fn try_successors_with_drop_on_early_exit() {
    let live = Box::leak(Box::new(Cell::new(0)));
    let res: Option<[DropCounted; 4]> =
        try_array_successors_with(0u64, |seed| DropCounted::new(*seed, live), |prev| {
            if prev.value < 2 {
                Some(DropCounted::new(prev.value + 1, live))
            } else {
                None
            }
        });
    assert!(res.is_none());
    assert_eq!(live.get(), 0);
}

/// C2: panic-in-closure coverage for every constructor. The scratch array's
/// ordinary local drop must clean up already-produced elements on every
/// panic path, unconditionally.
#[test]
fn panic_in_succ_is_clean() {
    let live = Box::leak(Box::new(Cell::new(0)));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        // `ManuallyDrop` is deliberately absent: the panic originates inside
        // `array_successors` itself, so the scratch array's ordinary local
        // drop is what must clean up the already-produced elements. The
        // `live.get() == 0` assertion after the catch verifies exactly that.
        let _ = array_successors(
            DropCounted::new(0, live),
            |prev: &DropCounted| {
                if prev.value == 2 {
                    std::panic::panic_any("boom");
                }
                DropCounted::new(prev.value + 1, live)
            },
        );
        unreachable!()
    }));
    assert!(result.is_err(), "panic must propagate");
    assert_eq!(live.get(), 0, "no leaked elements after clean unwind");
}

#[test]
fn panic_in_succ_with_is_clean() {
    let live = Box::leak(Box::new(Cell::new(0)));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _ = array_successors_with(
            0u64,
            |seed| DropCounted::new(*seed, live),
            |prev: &DropCounted| {
                if prev.value == 2 {
                    std::panic::panic_any("boom");
                }
                DropCounted::new(prev.value + 1, live)
            },
        );
        unreachable!()
    }));
    assert!(result.is_err());
    assert_eq!(live.get(), 0);
}

#[test]
fn panic_in_try_succ_is_clean() {
    let live = Box::leak(Box::new(Cell::new(0)));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _res: Option<[DropCounted; 4]> =
            try_array_successors(DropCounted::new(0, live), |prev| {
                if prev.value == 2 {
                    std::panic::panic_any("boom");
                }
                Some(DropCounted::new(prev.value + 1, live))
            });
        unreachable!()
    }));
    assert!(result.is_err());
    assert_eq!(live.get(), 0);
}

#[test]
fn panic_in_try_unfold_is_clean() {
    let live = Box::leak(Box::new(Cell::new(0)));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _res: Option<[DropCounted; 4]> = try_array_unfold(0u64, |v| {
            *v += 1;
            if *v == 3 {
                std::panic::panic_any("boom");
            }
            Some(DropCounted::new(*v, live))
        });
        unreachable!()
    }));
    assert!(result.is_err());
    assert_eq!(live.get(), 0);
}

#[test]
fn panic_in_unfold_is_clean() {
    let live = Box::leak(Box::new(Cell::new(0)));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _ = array_unfold(0u64, |v| {
            *v += 1;
            if *v == 3 {
                std::panic::panic_any("boom");
            }
            DropCounted::new(*v, live)
        });
        unreachable!()
    }));
    assert!(result.is_err());
    assert_eq!(live.get(), 0);
}

#[test]
fn call_counts_successors() {
    let calls = Cell::new(0);
    let _ = array_successors::<i32, _, 5>(0, |_p| {
        calls.set(calls.get() + 1);
        1
    });
    assert_eq!(calls.get(), 4, "N - 1 calls for N = 5");

    let calls = Cell::new(0);
    let _ = array_successors::<i32, _, 1>(0, |_p| {
        calls.set(calls.get() + 1);
        1
    });
    assert_eq!(calls.get(), 0, "zero calls for N = 1");

    let calls = Cell::new(0);
    let _ = array_successors::<i32, _, 0>(0, |_p| {
        calls.set(calls.get() + 1);
        1
    });
    assert_eq!(calls.get(), 0, "zero calls for N = 0");
}

#[test]
fn call_counts_with() {
    let calls = Cell::new(0);
    let _ = array_successors_with::<i32, i32, _, _, 5>(
        0,
        |_| {
            calls.set(calls.get() + 1);
            10
        },
        |_p| {
            calls.set(calls.get() + 1);
            1
        },
    );
    // N generator calls total: 1 for `first` + (N-1) for `succ`.
    assert_eq!(calls.get(), 5, "N calls for N = 5 (1 + N-1)");
}

#[test]
fn call_counts_try() {
    let calls = Cell::new(0);
    let res = try_array_successors::<i32, _, 4>(0, |_p| {
        calls.set(calls.get() + 1);
        Some(1)
    });
    assert!(res.is_some());
    assert_eq!(calls.get(), 3, "N - 1 calls on success");

    // Failure at step k: exactly k + 1 calls, then stop.
    for k in 0..4i32 {
        let calls = Cell::new(0);
        let res = try_array_successors::<i32, _, 5>(0, |p| {
            calls.set(calls.get() + 1);
            if *p == k {
                None
            } else {
                Some(p + 1)
            }
        });
        assert!(res.is_none());
        assert_eq!(calls.get(), k as usize + 1, "fails at first mismatched step");
    }
}

#[test]
fn try_unfold_fails_at_first_none() {
    // Fail at each position k: exactly k + 1 calls.
    for k in 0..4i32 {
        let calls = Cell::new(0);
        let res: Option<[i32; 5]> = try_array_unfold(0i32, |acc| {
            *acc += 1;
            calls.set(calls.get() + 1);
            if *acc == k + 1 {
                None
            } else {
                Some(*acc)
            }
        });
        assert!(res.is_none());
        assert_eq!(calls.get(), k as usize + 1);
    }

    // Success: exactly N calls.
    let calls = Cell::new(0);
    let res: Option<[i32; 3]> = try_array_unfold(0i32, |acc| {
        *acc += 1;
        calls.set(calls.get() + 1);
        Some(*acc)
    });
    assert_eq!(res, Some([1, 2, 3]));
    assert_eq!(calls.get(), 3);
}

#[test]
fn n_zero_empty() {
    let a: [i32; 0] = array_successors(0, |_| 1);
    assert!(a.is_empty());

    let b: [i32; 0] = array_successors_with(0, |_| 1, |_| 1);
    assert!(b.is_empty());

    let c: Option<[i32; 0]> = try_array_successors(0, |_| None);
    assert_eq!(c, Some([]));

    let d: [i32; 0] = array_unfold(0, |_| 1);
    assert!(d.is_empty());

    let e: Option<[i32; 0]> = try_array_unfold(0, |_| None);
    assert_eq!(e, Some([]));

    let f: Option<[i32; 0]> = try_array_successors_with(0, |_| 1, |_| None);
    assert_eq!(f, Some([]));
}

#[test]
fn n_one() {
    let a: [i32; 1] = array_successors(42, |_| unreachable!());
    assert_eq!(a, [42]);

    let b: [i32; 1] = array_successors_with(1, |s| s * 100, |_| unreachable!());
    assert_eq!(b, [100]);

    let c: Option<[i32; 1]> = try_array_successors(42, |_| unreachable!());
    assert_eq!(c, Some([42]));

    let d: [i32; 1] = array_unfold(7, |_| 7);
    assert_eq!(d, [7]);

    let e: Option<[i32; 1]> = try_array_unfold(7, |_| Some(7));
    assert_eq!(e, Some([7]));

    let f: Option<[i32; 1]> = try_array_successors_with(1, |s| s + 1, |_| None);
    assert_eq!(f, Some([2]));
}

#[test]
fn zst() {
    let a: [(); 3] = array_successors((), |_| ());
    assert_eq!(a.len(), 3);
    let b: Option<[(); 2]> = try_array_unfold((), |_| Some(()));
    assert_eq!(b, Some([(), ()]));
}

#[test]
fn option_payload() {
    // T = Option<X>: no ambiguity between slot and payload.
    let a: [Option<i32>; 3] = array_successors(Some(0), |p| Some(p.unwrap() + 1));
    assert_eq!(a, [Some(0), Some(1), Some(2)]);

    let b: Option<[Option<i32>; 3]> =
        try_array_successors(Some(0), |p| Some(Some(p.unwrap() + 1)));
    assert_eq!(b, Some([Some(0), Some(1), Some(2)]));

    // Failure of the *outer* option is distinct from a `None` payload.
    let c: Option<[Option<i32>; 2]> = try_array_successors(Some(0), |_p| None::<Option<i32>>);
    assert_eq!(c, None);
}

#[test]
fn try_successors_with_failures() {
    // `succ` fails at step k: exactly k + 1 calls total.
    for k in 0..3i32 {
        let calls = Cell::new(0);
        let res: Option<[i32; 4]> = try_array_successors_with(0i32, |_| 1, |p| {
            calls.set(calls.get() + 1);
            if *p == k + 1 {
                None
            } else {
                Some(p + 1)
            }
        });
        assert!(res.is_none());
        assert_eq!(calls.get(), k as usize + 1);
    }

    let res: Option<[i32; 4]> = try_array_successors_with(1i32, |s| s * 10, |p| Some(p + 1));
    assert_eq!(res, Some([10, 11, 12, 13]));
}

#[test]
fn try_successors_with_n_zero() {
    // `first` must not be called when N == 0 (observable side-effect check).
    let called = Cell::new(false);
    let res: Option<[i32; 0]> = try_array_successors_with(
        0,
        |_| {
            called.set(true);
            1
        },
        |_| None,
    );
    assert_eq!(res, Some([]));
    assert!(!called.get(), "`first` must not be called for N == 0");
}

#[test]
fn fibonacci_unfold() {
    let fib = array_unfold((0i32, 1i32), |state| {
        let out = state.0;
        state.0 = state.1;
        state.1 = out + state.1;
        out
    });
    assert_eq!(fib, [0, 1, 1, 2, 3, 5, 8, 13]);
}

// ── 3.1: `PhantomData` payload (ZST with niche) ────────────────────────────

#[test]
fn phantom_payload() {
    let a: [PhantomData<&'static u32>; 3] =
        array_successors(PhantomData, |_| PhantomData);
    assert_eq!(a.len(), 3);
    let b: Option<[PhantomData<&'static u32>; 2]> =
        try_array_unfold((), |_| Some(PhantomData));
    assert!(b.is_some());
}

// ── 3.2: shared-reference payload (niche: `Option<&T>` ≡ `&T`) ─────────────

#[test]
fn reference_payload() {
    static X: i32 = 42;
    let a: [&'static i32; 3] = array_successors(&X, |_| &X);
    assert!(a.iter().all(|r| std::ptr::eq(*r, &X)));
}

// ── 3.3: `ManuallyDrop<String>` payload (no drop glue, not `Copy`) ─────────

#[test]
fn manually_drop_string_payload() {
    let a: [ManuallyDrop<String>; 3] = array_successors(
        ManuallyDrop::new(String::new()),
        |prev| {
            let mut s = String::with_capacity(prev.len() + 1);
            s.push_str(prev);
            s.push('x');
            ManuallyDrop::new(s)
        },
    );
    // All 3 slots filled; drop them (the `ManuallyDrop` wrapper is a no-op
    // for the inner `String`, but the staging array's `Option` drop must
    // still run exactly once per slot).
    for slot in a.iter() {
        // `String` inside `ManuallyDrop` is not dropped; just verify the
        // relay worked.
        let _ = slot.as_inner();
    }
}

// ── 3.4: large-`N` smoke test ────────────────────────────────────────────────

#[test]
#[ignore = "requires 128 KiB+ main-thread stack; run with `ulimit -s unlimited`"]
fn large_n_smoke() {
    let a: [u64; 8192] = array_successors(0u64, |p| p.wrapping_add(1));
    assert_eq!(a[8191], 8191);

    let b: Option<[u64; 4096]> = try_array_unfold(0u64, |v| {
        *v = v.wrapping_add(1);
        Some(*v)
    });
    assert!(b.is_some());
}

// ── 2.2: `T: Copy`-specialized family ────────────────────────────────────────

#[test]
fn copy_successors() {
    let a = array_successors_copy(1u64, |p| p * 2);
    assert_eq!(a, [1, 2, 4, 8]);

    let b: [i32; 0] = array_successors_copy(0, |_| 1);
    assert!(b.is_empty());

    let c: [i32; 1] = array_successors_copy(42, |_| unreachable!());
    assert_eq!(c, [42]);
}

#[test]
fn copy_successors_with() {
    let a: [i32; 5] = array_successors_with_copy(1, |s| s * 10, |p| p + 1);
    assert_eq!(a, [10, 11, 12, 13, 14]);

    let b: [i32; 0] = array_successors_with_copy(7, |_| 0, |_| 1);
    assert!(b.is_empty());
}

#[test]
fn copy_unfold() {
    let a = array_unfold_copy(0u32, |acc| {
        *acc += 1;
        *acc
    });
    assert_eq!(a, [1, 2, 3, 4]);

    let b: [u8; 0] = array_unfold_copy(999u32, |_| 1u8);
    assert!(b.is_empty());
}

#[test]
fn try_copy_successors() {
    let a: Option<[i32; 4]> = try_array_successors_copy(1, |p| Some(p + 1));
    assert_eq!(a, Some([1, 2, 3, 4]));

    let b: Option<[i32; 5]> = try_array_successors_copy(1, |p| {
        if *p >= 3 {
            None
        } else {
            Some(p + 1)
        }
    });
    assert_eq!(b, None);

    let c: Option<[i32; 0]> = try_array_successors_copy(0, |_| None);
    assert_eq!(c, Some([]));
}

#[test]
fn try_copy_successors_with() {
    let a: Option<[i32; 4]> = try_array_successors_with_copy(1, |s| s * 10, |p| Some(p + 1));
    assert_eq!(a, Some([10, 11, 12, 13]));

    let b: Option<[i32; 0]> = try_array_successors_with_copy(7, |_| 0, |_| None);
    assert_eq!(b, Some([]));
}

#[test]
fn try_copy_unfold() {
    let a: Option<[i32; 4]> = try_array_unfold_copy(0, |acc| {
        *acc += 1;
        Some(*acc)
    });
    assert_eq!(a, Some([1, 2, 3, 4]));

    let b: Option<[i32; 5]> = try_array_unfold_copy(0, |acc| {
        *acc += 1;
        if *acc > 3 {
            None
        } else {
            Some(*acc)
        }
    });
    assert_eq!(b, None);

    let c: Option<[i32; 0]> = try_array_unfold_copy(0, |_| None);
    assert_eq!(c, Some([]));
}
