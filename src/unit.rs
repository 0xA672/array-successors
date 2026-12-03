//! Unit tests, included into the crate root under `#[cfg(test)]` so they run on
//! host via `cargo test --lib` and under Miri via `cargo miri test`.
//!
//! The crate is `#![no_std]`, so every `std` item used here is imported
//! explicitly; `std` itself is linked by the test harness (`extern crate std`
//! in `lib.rs`).

use crate::{
    array_successors, array_successors_copy, array_successors_static, array_successors_with,
    array_successors_with_copy, array_successors_with_static, array_unfold, array_unfold_copy,
    array_unfold_static, try_array_successors, try_array_successors_copy,
    try_array_successors_static, try_array_successors_with, try_array_successors_with_copy,
    try_array_successors_with_static, try_array_unfold, try_array_unfold_copy,
    try_array_unfold_static,
};
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::panic::AssertUnwindSafe;
use std::rc::Rc;
use std::string::String;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::vec::Vec;

/// A value that records its own construction and destruction.
///
/// The live-element counter is an `Rc<Cell<i32>>` rather than a leaked
/// `&'static Cell<i32>`: Miri runs leak detection by default, and
/// `Box::leak` would report every one of these tests as a leak.
#[derive(Debug)]
struct DropCounted {
    value: u64,
    live: Rc<Cell<i32>>,
}

impl Drop for DropCounted {
    fn drop(&mut self) {
        self.live.set(self.live.get() - 1);
    }
}

impl DropCounted {
    fn new(value: u64, live: &Rc<Cell<i32>>) -> Self {
        live.set(live.get() + 1);
        Self {
            value,
            live: Rc::clone(live),
        }
    }

    fn build<const N: usize>(live: &Rc<Cell<i32>>) -> [DropCounted; N] {
        array_successors(DropCounted::new(0, live), |prev: &DropCounted| {
            DropCounted::new(prev.value + 1, live)
        })
    }

    /// Construct exactly `N` values via `array_successors`, then drop the
    /// array: each value must be dropped exactly once.
    fn verify_roundtrip<const N: usize>() {
        let live = Rc::new(Cell::new(0));
        let arr = Self::build::<N>(&live);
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
    let live = Rc::new(Cell::new(0));
    let arr: [DropCounted; 4] = array_unfold(0u64, |v| {
        *v += 1;
        DropCounted::new(*v, &live)
    });
    assert_eq!(live.get(), 4);
    drop(arr);
    assert_eq!(live.get(), 0);
}

/// C1: the `try_*` family's distinguishing property — every already-produced
/// element is dropped exactly once when `succ` returns `None`.
#[test]
fn try_successors_drop_on_early_exit() {
    let live = Rc::new(Cell::new(0));
    let res: Option<[DropCounted; 5]> = try_array_successors(DropCounted::new(0, &live), |prev| {
        if prev.value < 3 {
            Some(DropCounted::new(prev.value + 1, &live))
        } else {
            None
        }
    });
    assert!(res.is_none());
    assert_eq!(live.get(), 0, "early exit drops every produced element");
}

#[test]
fn try_unfold_drop_on_early_exit() {
    let live = Rc::new(Cell::new(0));
    let counter = 0u64;
    let res: Option<[DropCounted; 5]> = try_array_unfold(counter, |v: &mut u64| {
        *v += 1;
        if *v <= 3 {
            Some(DropCounted::new(*v, &live))
        } else {
            None
        }
    });
    assert!(res.is_none());
    assert_eq!(live.get(), 0);
}

#[test]
fn try_successors_with_drop_on_early_exit() {
    let live = Rc::new(Cell::new(0));
    let res: Option<[DropCounted; 4]> = try_array_successors_with(
        0u64,
        |seed| DropCounted::new(*seed, &live),
        |prev| {
            if prev.value < 2 {
                Some(DropCounted::new(prev.value + 1, &live))
            } else {
                None
            }
        },
    );
    assert!(res.is_none());
    assert_eq!(live.get(), 0);
}

/// C2: panic-in-closure coverage for every constructor. The scratch array's
/// ordinary local drop must clean up already-produced elements on every
/// panic path, unconditionally.
///
/// Each case panics at the first, a middle, and the last generator call, so a
/// drop that only works for interior positions is caught.
#[test]
fn panic_in_succ_is_clean() {
    // `succ` runs for `k == 1..=3` (N = 4): first, middle, last.
    for panic_at in 1..=3u64 {
        let live = Rc::new(Cell::new(0));
        let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
            // `ManuallyDrop` is deliberately absent: the panic originates inside
            // `array_successors` itself, so the scratch array's ordinary local
            // drop is what must clean up the already-produced elements. The
            // `live.get() == 0` assertion after the catch verifies exactly that.
            let _ = array_successors::<DropCounted, _, 4>(DropCounted::new(0, &live), |prev| {
                let next = prev.value + 1;
                if next == panic_at {
                    std::panic::panic_any("boom");
                }
                DropCounted::new(next, &live)
            });
            unreachable!()
        }));
        assert!(result.is_err(), "panic must propagate");
        assert_eq!(
            live.get(),
            0,
            "no leaked elements after clean unwind (panic at step {panic_at})"
        );
    }
}

#[test]
fn panic_in_succ_with_is_clean() {
    // `first` panics before any element is produced.
    let live = Rc::new(Cell::new(0));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _ = array_successors_with::<u64, DropCounted, _, _, 4>(
            0u64,
            |_seed| std::panic::panic_any("boom"),
            |prev| DropCounted::new(prev.value + 1, &live),
        );
        unreachable!()
    }));
    assert!(result.is_err(), "panic in `first` must propagate");
    assert_eq!(live.get(), 0, "nothing to leak when `first` panics");

    // `succ` panics on the first, a middle, and the last of its 3 calls.
    for panic_at in 1..=3u64 {
        let live = Rc::new(Cell::new(0));
        let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
            let _ = array_successors_with::<u64, DropCounted, _, _, 4>(
                0u64,
                |seed| DropCounted::new(*seed, &live),
                |prev| {
                    let next = prev.value + 1;
                    if next == panic_at {
                        std::panic::panic_any("boom");
                    }
                    DropCounted::new(next, &live)
                },
            );
            unreachable!()
        }));
        assert!(result.is_err());
        assert_eq!(live.get(), 0, "panic at succ step {panic_at}");
    }
}

/// `try_array_successors_with` is the one general constructor that combines the
/// `if N > 0` guard, seed staging, an `FnOnce` first call and `?` inside the
/// relay loop — so its unwind path is worth pinning separately from the
/// `try_array_successors` case above.
#[test]
fn panic_in_try_succ_with_is_clean() {
    // `first` panics before any element is produced.
    let live = Rc::new(Cell::new(0));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _res: Option<[DropCounted; 4]> = try_array_successors_with(
            0u64,
            |_seed: &u64| -> DropCounted { std::panic::panic_any("boom") },
            |prev: &DropCounted| Some(DropCounted::new(prev.value + 1, &live)),
        );
        unreachable!()
    }));
    assert!(result.is_err(), "panic in `first` must propagate");
    assert_eq!(live.get(), 0, "nothing to leak when `first` panics");

    // `succ` runs for `k == 1..=3` (N = 4): first, middle, last.
    for panic_at in 1..=3u64 {
        let live = Rc::new(Cell::new(0));
        let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
            let _res: Option<[DropCounted; 4]> = try_array_successors_with(
                0u64,
                |seed| DropCounted::new(*seed, &live),
                |prev| {
                    let next = prev.value + 1;
                    if next == panic_at {
                        std::panic::panic_any("boom");
                    }
                    Some(DropCounted::new(next, &live))
                },
            );
            unreachable!()
        }));
        assert!(result.is_err(), "panic must propagate");
        assert_eq!(live.get(), 0, "panic at succ step {panic_at}");
    }
}

#[test]
fn panic_in_try_succ_is_clean() {
    let live = Rc::new(Cell::new(0));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _res: Option<[DropCounted; 4]> =
            try_array_successors(DropCounted::new(0, &live), |prev| {
                if prev.value == 2 {
                    std::panic::panic_any("boom");
                }
                Some(DropCounted::new(prev.value + 1, &live))
            });
        unreachable!()
    }));
    assert!(result.is_err());
    assert_eq!(live.get(), 0);
}

#[test]
fn panic_in_try_unfold_is_clean() {
    let live = Rc::new(Cell::new(0));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _res: Option<[DropCounted; 4]> = try_array_unfold(0u64, |v| {
            *v += 1;
            if *v == 3 {
                std::panic::panic_any("boom");
            }
            Some(DropCounted::new(*v, &live))
        });
        unreachable!()
    }));
    assert!(result.is_err());
    assert_eq!(live.get(), 0);
}

#[test]
fn panic_in_unfold_is_clean() {
    // `f` runs exactly N = 4 times: first, two middles, last.
    for panic_at in 1..=4u64 {
        let live = Rc::new(Cell::new(0));
        let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
            let _ = array_unfold::<DropCounted, u64, _, 4>(0u64, |v| {
                *v += 1;
                if *v == panic_at {
                    std::panic::panic_any("boom");
                }
                DropCounted::new(*v, &live)
            });
            unreachable!()
        }));
        assert!(result.is_err());
        assert_eq!(live.get(), 0, "panic at unfold step {panic_at}");
    }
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
    let first_calls = Cell::new(0);
    let succ_calls = Cell::new(0);
    let _ = array_successors_with::<i32, i32, _, _, 5>(
        0,
        |_| {
            first_calls.set(first_calls.get() + 1);
            10
        },
        |_p| {
            succ_calls.set(succ_calls.get() + 1);
            1
        },
    );
    assert_eq!(first_calls.get(), 1, "`first` runs exactly once");
    assert_eq!(succ_calls.get(), 4, "`succ` runs N - 1 times");

    // N == 1: `first` runs once, `succ` never.
    let first_calls = Cell::new(0);
    let succ_calls = Cell::new(0);
    let _ = array_successors_with::<i32, i32, _, _, 1>(
        0,
        |_| {
            first_calls.set(first_calls.get() + 1);
            10
        },
        |_p| {
            succ_calls.set(succ_calls.get() + 1);
            1
        },
    );
    assert_eq!(first_calls.get(), 1);
    assert_eq!(succ_calls.get(), 0);

    // N == 0: neither closure runs.
    let first_calls = Cell::new(0);
    let succ_calls = Cell::new(0);
    let _: [i32; 0] = array_successors_with(
        0,
        |_| {
            first_calls.set(first_calls.get() + 1);
            10
        },
        |_p| {
            succ_calls.set(succ_calls.get() + 1);
            1
        },
    );
    assert_eq!(first_calls.get(), 0, "`first` must not run for N == 0");
    assert_eq!(succ_calls.get(), 0, "`succ` must not run for N == 0");

    // Same contract for the `T: Copy` seed-first constructor.
    let first_calls = Cell::new(0);
    let succ_calls = Cell::new(0);
    let _: [i32; 5] = array_successors_with_copy(
        0,
        |_| {
            first_calls.set(first_calls.get() + 1);
            10
        },
        |p| {
            succ_calls.set(succ_calls.get() + 1);
            p + 1
        },
    );
    assert_eq!(first_calls.get(), 1);
    assert_eq!(succ_calls.get(), 4);

    let first_calls = Cell::new(0);
    let succ_calls = Cell::new(0);
    let _: [i32; 0] = array_successors_with_copy(
        0,
        |_| {
            first_calls.set(first_calls.get() + 1);
            10
        },
        |p| {
            succ_calls.set(succ_calls.get() + 1);
            p + 1
        },
    );
    assert_eq!(first_calls.get(), 0);
    assert_eq!(succ_calls.get(), 0);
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
        assert_eq!(
            calls.get(),
            k as usize + 1,
            "fails at first mismatched step"
        );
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
fn relay_identity_general() {
    // `succ` must receive the *immediately previous element*, not the seed and
    // not a clone. Value-equality tests cannot distinguish an off-by-one relay
    // when values repeat, so compare allocation identity instead.
    let seen = RefCell::new(Vec::new());
    let first = Rc::new(0i32);
    let arr: [Rc<i32>; 4] = array_successors(first, |prev: &Rc<i32>| {
        seen.borrow_mut().push(Rc::as_ptr(prev));
        Rc::new(**prev + 1)
    });
    let seen = seen.into_inner();
    assert_eq!(seen.len(), 3);
    for (k, ptr) in seen.iter().enumerate() {
        assert!(
            std::ptr::eq(*ptr, Rc::as_ptr(&arr[k])),
            "succ call {k} did not receive arr[{k}]"
        );
    }
}

#[test]
fn relay_identity_with_general() {
    let seen = RefCell::new(Vec::new());
    let seed = Rc::new(5i32);
    let arr: [Rc<i32>; 3] = array_successors_with(
        seed,
        |s| Rc::new(**s + 1),
        |prev: &Rc<i32>| {
            seen.borrow_mut().push(Rc::as_ptr(prev));
            Rc::new(**prev + 1)
        },
    );
    let seen = seen.into_inner();
    assert_eq!(seen.len(), 2);
    for (k, ptr) in seen.iter().enumerate() {
        assert!(
            std::ptr::eq(*ptr, Rc::as_ptr(&arr[k])),
            "succ call {k} did not receive the first/previous element"
        );
    }
}

#[test]
fn relay_identity_copy() {
    static XS: [i32; 5] = [10, 20, 30, 40, 50];

    let seen = RefCell::new(Vec::new());
    let arr: [&'static i32; 4] = array_successors_copy(&XS[0], |prev| {
        seen.borrow_mut().push(prev as *const i32);
        let next = match *prev {
            10 => 1,
            20 => 2,
            _ => 3,
        };
        &XS[next]
    });
    let seen = seen.into_inner();
    assert_eq!(seen.len(), 3);
    for (k, ptr) in seen.iter().enumerate() {
        assert!(
            std::ptr::eq(*ptr, arr[k]),
            "copy succ call {k} did not receive arr[{k}]"
        );
    }

    // Seed-first: the first relay step must receive the seed-derived first
    // element, never the seed itself.
    let seen = RefCell::new(Vec::new());
    let arr: [&'static i32; 3] = array_successors_with_copy(
        99i32,
        |_| &XS[0],
        |prev| {
            seen.borrow_mut().push(prev as *const i32);
            let next = match *prev {
                10 => 1,
                20 => 2,
                _ => 3,
            };
            &XS[next]
        },
    );
    let seen = seen.into_inner();
    assert_eq!(seen.len(), 2);
    for (k, ptr) in seen.iter().enumerate() {
        assert!(
            std::ptr::eq(*ptr, arr[k]),
            "copy seed-first succ call {k} did not receive the first/previous element"
        );
    }
}

#[test]
fn with_seed_dropped_exactly_once() {
    // Success: the seed is borrowed by `first`, then dropped exactly once.
    let live = Rc::new(Cell::new(0));
    let res: [i32; 3] =
        array_successors_with(DropCounted::new(7, &live), |s| s.value as i32, |p| p + 1);
    assert_eq!(res, [7, 8, 9]);
    assert_eq!(live.get(), 0, "seed must be dropped exactly once");

    // N == 0: `first` does not run, seed still drops exactly once.
    let live = Rc::new(Cell::new(0));
    let empty: [i32; 0] = array_successors_with(
        DropCounted::new(7, &live),
        |_| unreachable!(),
        |_| unreachable!(),
    );
    assert!(empty.is_empty());
    assert_eq!(live.get(), 0, "N == 0 seed must be dropped exactly once");

    // Panic in `first`: unwinding drops the seed exactly once.
    let live = Rc::new(Cell::new(0));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _: [i32; 3] = array_successors_with(
            DropCounted::new(7, &live),
            |_| -> i32 { std::panic::panic_any("boom") },
            |p| p + 1,
        );
    }));
    assert!(result.is_err(), "panic in `first` must propagate");
    assert_eq!(live.get(), 0, "seed must be dropped exactly once on panic");

    // Same seed contract for the `T: Copy` seed-first constructor.
    let live = Rc::new(Cell::new(0));
    let res: [i32; 3] =
        array_successors_with_copy(DropCounted::new(7, &live), |s| s.value as i32, |p| p + 1);
    assert_eq!(res, [7, 8, 9]);
    assert_eq!(live.get(), 0);

    let live = Rc::new(Cell::new(0));
    let empty: [i32; 0] =
        array_successors_with_copy(DropCounted::new(7, &live), |_| unreachable!(), |p| p);
    assert!(empty.is_empty());
    assert_eq!(live.get(), 0);

    let live = Rc::new(Cell::new(0));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _: [i32; 3] = array_successors_with_copy(
            DropCounted::new(7, &live),
            |_| -> i32 { std::panic::panic_any("boom") },
            |p| p + 1,
        );
    }));
    assert!(result.is_err());
    assert_eq!(live.get(), 0);

    // Fallible seed-first constructors follow the same drop contract.
    let live = Rc::new(Cell::new(0));
    let res: Option<[i32; 3]> = try_array_successors_with(
        DropCounted::new(7, &live),
        |s| s.value as i32,
        |p| Some(p + 1),
    );
    assert_eq!(res, Some([7, 8, 9]));
    assert_eq!(live.get(), 0);

    let live = Rc::new(Cell::new(0));
    let empty: Option<[i32; 0]> =
        try_array_successors_with(DropCounted::new(7, &live), |_| unreachable!(), |_| None);
    assert_eq!(empty, Some([]));
    assert_eq!(live.get(), 0);

    let live = Rc::new(Cell::new(0));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _: Option<[i32; 3]> = try_array_successors_with(
            DropCounted::new(7, &live),
            |_| -> i32 { std::panic::panic_any("boom") },
            |p| Some(p + 1),
        );
    }));
    assert!(result.is_err());
    assert_eq!(live.get(), 0);

    let live = Rc::new(Cell::new(0));
    let res: Option<[i32; 3]> = try_array_successors_with_copy(
        DropCounted::new(7, &live),
        |s| s.value as i32,
        |p| Some(p + 1),
    );
    assert_eq!(res, Some([7, 8, 9]));
    assert_eq!(live.get(), 0);

    let live = Rc::new(Cell::new(0));
    let empty: Option<[i32; 0]> =
        try_array_successors_with_copy(DropCounted::new(7, &live), |_| unreachable!(), |_| None);
    assert_eq!(empty, Some([]));
    assert_eq!(live.get(), 0);

    let live = Rc::new(Cell::new(0));
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _: Option<[i32; 3]> = try_array_successors_with_copy(
            DropCounted::new(7, &live),
            |_| -> i32 { std::panic::panic_any("boom") },
            |p| Some(p + 1),
        );
    }));
    assert!(result.is_err());
    assert_eq!(live.get(), 0);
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

static ZST_DROPS: AtomicUsize = AtomicUsize::new(0);

/// A zero-sized type that is *not* drop-glue-free: this exercises
/// `[Option<ZstDrop>; N]` staging and the `from_fn`/`take` transpose with a
/// `T` that runs `Drop` but occupies no bytes.
#[derive(Debug)]
struct ZstDrop;

impl Drop for ZstDrop {
    fn drop(&mut self) {
        ZST_DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn zst_with_drop_glue() {
    ZST_DROPS.store(0, Ordering::SeqCst);
    {
        let a: [ZstDrop; 4] = array_successors(ZstDrop, |_| ZstDrop);
        assert_eq!(a.len(), 4);
    }
    assert_eq!(
        ZST_DROPS.load(Ordering::SeqCst),
        4,
        "each staged ZST dropped exactly once"
    );

    ZST_DROPS.store(0, Ordering::SeqCst);
    let res: Option<[ZstDrop; 3]> = try_array_successors(ZstDrop, |_| Some(ZstDrop));
    assert!(res.is_some());
    drop(res);
    assert_eq!(ZST_DROPS.load(Ordering::SeqCst), 3);

    ZST_DROPS.store(0, Ordering::SeqCst);
    let res: Option<[ZstDrop; 4]> = try_array_successors(ZstDrop, |_| None);
    assert!(res.is_none());
    assert_eq!(
        ZST_DROPS.load(Ordering::SeqCst),
        1,
        "the already-staged ZST is dropped on early exit"
    );
}

#[test]
fn option_payload() {
    // T = Option<X>: no ambiguity between slot and payload.
    let a: [Option<i32>; 3] = array_successors(Some(0), |p| Some(p.unwrap() + 1));
    assert_eq!(a, [Some(0), Some(1), Some(2)]);

    let b: Option<[Option<i32>; 3]> = try_array_successors(Some(0), |p| Some(Some(p.unwrap() + 1)));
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
        let res: Option<[i32; 4]> = try_array_successors_with(
            0i32,
            |_| 1,
            |p| {
                calls.set(calls.get() + 1);
                if *p == k + 1 {
                    None
                } else {
                    Some(p + 1)
                }
            },
        );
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
        state.1 += out;
        out
    });
    assert_eq!(fib, [0, 1, 1, 2, 3, 5, 8, 13]);
}

// ── 3.1: `PhantomData` payload (ZST with niche) ────────────────────────────

#[test]
fn phantom_payload() {
    let a: [PhantomData<&'static u32>; 3] = array_successors(PhantomData, |_| PhantomData);
    assert_eq!(a.len(), 3);
    let b: Option<[PhantomData<&'static u32>; 2]> = try_array_unfold((), |_| Some(PhantomData));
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
    let a: [ManuallyDrop<String>; 3] = array_successors(ManuallyDrop::new(String::new()), |prev| {
        let mut s = String::with_capacity(prev.len() + 1);
        s.push_str(prev);
        s.push('x');
        ManuallyDrop::new(s)
    });
    // All 3 slots filled; consume them by value so the inner `String`s are
    // actually dropped (`ManuallyDrop` has no drop glue). Consuming the array
    // also keeps Miri's leak checker clean.
    for slot in a {
        let s = ManuallyDrop::into_inner(slot);
        assert!(s.chars().all(|c| c == 'x'));
        drop(s);
    }
}

// ── 3.4: large-`N` smoke test ────────────────────────────────────────────────

#[test]
fn large_n_smoke() {
    // Peak stack here is well under the 2 MiB default test-thread stack; this
    // used to be `#[ignore]`d on the mistaken assumption that it needed the
    // main-thread stack.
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

    let b: Option<[i32; 5]> =
        try_array_successors_copy(1, |p| if p >= 3 { None } else { Some(p + 1) });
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

// ── 4.1: `T: Copy` does not imply "all-zero bits is a valid value" ──────────
//
// `Copy` types with niche validity (`&T`, `&dyn Trait`, `NonZero*`,
// `Option<&T>`) make a `mem::zeroed()` initialisation instant UB, even if the
// value is never read. These tests fail under Miri against a `zeroed`-based
// `_copy` implementation and pass against the `[value; N]` initialisation.

#[test]
fn copy_family_supports_niche_copy_types() {
    static X: i32 = 7;

    // `&'static i32`: a null reference is not a valid `&i32`.
    let a: Option<[&'static i32; 4]> = try_array_successors_copy(&X, |_| Some(&X));
    assert_eq!(a, Some([&X, &X, &X, &X]));

    let b: Option<[&'static i32; 2]> = try_array_successors_with_copy(&X, |_| &X, |_| Some(&X));
    assert_eq!(b, Some([&X, &X]));

    let c: [&'static i32; 3] = array_successors_copy(&X, |_| &X);
    assert!(c.iter().all(|r| std::ptr::eq(*r, &X)));

    let d: [&'static i32; 3] = array_successors_with_copy(&X, |_| &X, |_| &X);
    assert!(d.iter().all(|r| std::ptr::eq(*r, &X)));

    // `NonZeroU32`: zero is not a valid value by construction.
    let seed = core::num::NonZeroU32::new(1).unwrap();
    let e: Option<[core::num::NonZeroU32; 3]> = try_array_unfold_copy(seed, |s| {
        let out = *s;
        *s = core::num::NonZeroU32::new(s.get() + 1)?;
        Some(out)
    });
    assert_eq!(
        e,
        Some([
            core::num::NonZeroU32::new(1).unwrap(),
            core::num::NonZeroU32::new(2).unwrap(),
            core::num::NonZeroU32::new(3).unwrap(),
        ])
    );

    let f: [core::num::NonZeroU32; 2] = array_unfold_copy(seed, |s| {
        let out = *s;
        *s = core::num::NonZeroU32::new(s.get() + 1).unwrap();
        out
    });
    assert_eq!(
        f,
        [
            core::num::NonZeroU32::new(1).unwrap(),
            core::num::NonZeroU32::new(2).unwrap(),
        ]
    );

    let g: Option<[core::num::NonZeroU32; 2]> =
        try_array_successors_copy(seed, |s| core::num::NonZeroU32::new(s.get() + 1));
    assert!(g.is_some());

    let h: Option<[core::num::NonZeroU32; 2]> =
        try_array_successors_with_copy(seed, |s| *s, |s| core::num::NonZeroU32::new(s.get() + 1));
    assert!(h.is_some());
}

// ── 4.2: no closure runs for `N == 0` — all twelve constructors ─────────────

#[test]
fn n_zero_calls_no_closure() {
    let calls = Cell::new(0);

    let _: [u8; 0] = array_successors(0u8, |_| {
        calls.set(calls.get() + 1);
        0
    });
    assert_eq!(calls.get(), 0, "array_successors");

    let _: Option<[u8; 0]> = try_array_successors(0u8, |_| {
        calls.set(calls.get() + 1);
        None
    });
    assert_eq!(calls.get(), 0, "try_array_successors");

    let _: [u8; 0] = array_successors_with(
        0u8,
        |_| {
            calls.set(calls.get() + 1);
            0
        },
        |_| {
            calls.set(calls.get() + 1);
            0
        },
    );
    assert_eq!(calls.get(), 0, "array_successors_with (first and succ)");

    let _: Option<[u8; 0]> = try_array_successors_with(
        0u8,
        |_| {
            calls.set(calls.get() + 1);
            0
        },
        |_| {
            calls.set(calls.get() + 1);
            None
        },
    );
    assert_eq!(calls.get(), 0, "try_array_successors_with (first and succ)");

    let _: [u8; 0] = array_unfold(0u8, |_| {
        calls.set(calls.get() + 1);
        0
    });
    assert_eq!(calls.get(), 0, "array_unfold");

    let _: Option<[u8; 0]> = try_array_unfold(0u8, |_| {
        calls.set(calls.get() + 1);
        None
    });
    assert_eq!(calls.get(), 0, "try_array_unfold");

    let _: [u8; 0] = array_successors_copy(0u8, |_| {
        calls.set(calls.get() + 1);
        0
    });
    assert_eq!(calls.get(), 0, "array_successors_copy");

    let _: Option<[u8; 0]> = try_array_successors_copy(0u8, |_| {
        calls.set(calls.get() + 1);
        None
    });
    assert_eq!(calls.get(), 0, "try_array_successors_copy");

    let _: [u8; 0] = array_successors_with_copy(
        0u8,
        |_| {
            calls.set(calls.get() + 1);
            0
        },
        |_| {
            calls.set(calls.get() + 1);
            0
        },
    );
    assert_eq!(
        calls.get(),
        0,
        "array_successors_with_copy (first and succ)"
    );

    let _: Option<[u8; 0]> = try_array_successors_with_copy(
        0u8,
        |_| {
            calls.set(calls.get() + 1);
            0
        },
        |_| {
            calls.set(calls.get() + 1);
            None
        },
    );
    assert_eq!(
        calls.get(),
        0,
        "try_array_successors_with_copy (first and succ)"
    );

    // The one this test was written for: `f` must not run once before the
    // `N == 0` check.
    let _: [u8; 0] = array_unfold_copy(0u8, |_| {
        calls.set(calls.get() + 1);
        0
    });
    assert_eq!(calls.get(), 0, "array_unfold_copy");

    let _: Option<[u8; 0]> = try_array_unfold_copy(0u8, |_| {
        calls.set(calls.get() + 1);
        None
    });
    assert_eq!(calls.get(), 0, "try_array_unfold_copy");
}

// ── 4.3: the `_copy` try family stops at the first `None` ───────────────────

#[test]
fn try_copy_aborts_at_first_none() {
    // `try_array_successors_copy`: `succ` fails at step k → exactly k+1 calls.
    for k in 0..3i32 {
        let calls = Cell::new(0);
        let res: Option<[i32; 4]> = try_array_successors_copy(0, |p| {
            calls.set(calls.get() + 1);
            if p == k {
                None
            } else {
                Some(p + 1)
            }
        });
        assert!(res.is_none());
        assert_eq!(
            calls.get(),
            k as usize + 1,
            "copy successors stop at first None"
        );
    }

    // `try_array_unfold_copy`: same, `f` fails at step k.
    for k in 0..3i32 {
        let calls = Cell::new(0);
        let res: Option<[i32; 4]> = try_array_unfold_copy(0i32, |acc| {
            *acc += 1;
            calls.set(calls.get() + 1);
            if *acc == k + 1 {
                None
            } else {
                Some(*acc)
            }
        });
        assert!(res.is_none());
        assert_eq!(
            calls.get(),
            k as usize + 1,
            "copy unfold stops at first None"
        );
    }

    // `try_array_successors_with_copy`: `first` runs once, `succ` fails at step k.
    for k in 0..3i32 {
        let calls = Cell::new(0);
        let res: Option<[i32; 4]> = try_array_successors_with_copy(
            0i32,
            |_| 1,
            |p| {
                calls.set(calls.get() + 1);
                if p == k + 1 {
                    None
                } else {
                    Some(p + 1)
                }
            },
        );
        assert!(res.is_none());
        assert_eq!(
            calls.get(),
            k as usize + 1,
            "copy successors_with stops at first None"
        );
    }
}

// ── 4.4: parity with the std baseline the crate claims to replace ───────────

#[test]
fn matches_std_successors_baseline() {
    const SEED: u64 = 3;
    const STEP: u64 = 7;

    macro_rules! check_n {
        ($($n:literal),* $(,)?) => {$(
            {
                let expected: std::vec::Vec<u64> =
                    std::iter::successors(Some(SEED), |p| Some(p.wrapping_add(STEP)))
                        .take($n)
                        .collect();
                let got = array_successors::<u64, _, $n>(SEED, |p| p.wrapping_add(STEP));
                assert_eq!(got[..], expected[..], "mismatch at N = {}", $n);
            }
        )*};
    }

    check_n!(0, 1, 2, 3, 4, 8, 17, 64, 255);
}

/// The general path is pinned against `std::iter::successors` above; the
/// `_copy` family relays **by value** (`FnMut(T) -> T`) and had no such pin.
/// One `N` sweep per shipped shape, all compared against the std baseline.
#[test]
fn copy_family_matches_std_baselines() {
    const SEED: u64 = 5;
    const STEP: u64 = 11;

    macro_rules! check_n {
        ($($n:literal),* $(,)?) => {$({
            let successors_baseline: std::vec::Vec<u64> =
                std::iter::successors(Some(SEED), |p| Some(p.wrapping_add(STEP)))
                    .take($n)
                    .collect();

            // array_successors_copy: relay by value.
            let got = array_successors_copy::<u64, _, $n>(SEED, |p| p.wrapping_add(STEP));
            assert_eq!(got[..], successors_baseline[..], "successors_copy N = {}", $n);

            // array_successors_with_copy: first element from the seed.
            let with_baseline: std::vec::Vec<u64> = std::iter::successors(
                Some(SEED.wrapping_mul(3)),
                |p| Some(p.wrapping_add(STEP)),
            )
            .take($n)
            .collect();
            let got: [u64; $n] = array_successors_with_copy(
                SEED,
                |s: &u64| s.wrapping_mul(3),
                |p: u64| p.wrapping_add(STEP),
            );
            assert_eq!(got[..], with_baseline[..], "successors_with_copy N = {}", $n);

            // array_unfold_copy: a state machine that also mutates its state.
            let mut st = SEED;
            let unfold_baseline: std::vec::Vec<u64> = std::iter::from_fn(|| {
                let out = st.wrapping_add(STEP);
                st = out;
                Some(out)
            })
            .take($n)
            .collect();
            let got = array_unfold_copy::<u64, _, _, $n>(SEED, |st: &mut u64| {
                *st = st.wrapping_add(STEP);
                *st
            });
            assert_eq!(got[..], unfold_baseline[..], "unfold_copy N = {}", $n);

            // The fallible `_copy` shapes, in their success case.
            let got = try_array_successors_copy::<u64, _, $n>(SEED, |p| {
                Some(p.wrapping_add(STEP))
            });
            assert_eq!(
                got.as_ref().map(|a| &a[..]),
                Some(&successors_baseline[..]),
                "try_successors_copy N = {}",
                $n
            );

            let got: Option<[u64; $n]> =
                try_array_successors_with_copy(SEED, |s: &u64| s.wrapping_mul(3), |p: u64| {
                    Some(p.wrapping_add(STEP))
                });
            assert_eq!(
                got.as_ref().map(|a| &a[..]),
                Some(&with_baseline[..]),
                "try_successors_with_copy N = {}",
                $n
            );

            let got = try_array_unfold_copy::<u64, _, _, $n>(SEED, |st: &mut u64| {
                *st = st.wrapping_add(STEP);
                Some(*st)
            });
            assert_eq!(
                got.as_ref().map(|a| &a[..]),
                Some(&unfold_baseline[..]),
                "try_unfold_copy N = {}",
                $n
            );
        })*};
    }

    check_n!(0, 1, 2, 3, 4, 8, 17, 48);
}

// ── 4.5: literal-`N` unrolled macros ────────────────────────────────────────

/// The macro family must agree with the generic constructors element for
/// element, for every shape and across the supported `N` range (each macro
/// invocation needs a literal, hence the `check_n!` sweep).
#[test]
fn static_macros_match_generic_constructors() {
    const SEED: u64 = 3;
    const STEP: u64 = 5;

    macro_rules! check_n {
        ($($n:tt),* $(,)?) => {$({
            // array_successors_static! vs array_successors.
            let generic = array_successors::<u64, _, $n>(SEED, |p| p.wrapping_add(STEP));
            let unrolled: [u64; $n] =
                array_successors_static!(SEED, |p: &u64| p.wrapping_add(STEP), $n);
            assert_eq!(unrolled, generic, "successors_static N = {}", $n);

            // array_successors_with_static! vs array_successors_with.
            let generic = array_successors_with::<u64, u64, _, _, $n>(
                SEED,
                |s| s.wrapping_mul(2),
                |p| p.wrapping_add(STEP),
            );
            let unrolled: [u64; $n] = array_successors_with_static!(
                SEED,
                |s: &u64| s.wrapping_mul(2),
                |p: &u64| p.wrapping_add(STEP),
                $n
            );
            assert_eq!(unrolled, generic, "successors_with_static N = {}", $n);

            // array_unfold_static! vs array_unfold.
            let generic = array_unfold::<u64, u64, _, $n>(SEED, |st| {
                *st = st.wrapping_add(STEP);
                *st
            });
            let unrolled: [u64; $n] = array_unfold_static!(SEED, |st: &mut u64| {
                *st = st.wrapping_add(STEP);
                *st
            }, $n);
            assert_eq!(unrolled, generic, "unfold_static N = {}", $n);

            // try_array_successors_static! vs try_array_successors.
            let generic =
                try_array_successors::<u64, _, $n>(SEED, |p| Some(p.wrapping_add(STEP)));
            let unrolled: Option<[u64; $n]> =
                try_array_successors_static!(SEED, |p: &u64| Some(p.wrapping_add(STEP)), $n);
            assert_eq!(unrolled, generic, "try_successors_static N = {}", $n);

            // try_array_successors_with_static! vs the generic seed shape.
            let generic: Option<[u64; $n]> = try_array_successors_with::<u64, u64, _, _, $n>(
                SEED,
                |s| s.wrapping_mul(2),
                |p| Some(p.wrapping_add(STEP)),
            );
            let unrolled: Option<[u64; $n]> = try_array_successors_with_static!(
                SEED,
                |s: &u64| s.wrapping_mul(2),
                |p: &u64| Some(p.wrapping_add(STEP)),
                $n
            );
            assert_eq!(unrolled, generic, "try_successors_with_static N = {}", $n);

            // try_array_unfold_static! vs try_array_unfold.
            let generic: Option<[u64; $n]> = try_array_unfold::<u64, u64, _, $n>(SEED, |st| {
                *st = st.wrapping_add(STEP);
                Some(*st)
            });
            let unrolled: Option<[u64; $n]> = try_array_unfold_static!(SEED, |st: &mut u64| {
                *st = st.wrapping_add(STEP);
                Some(*st)
            }, $n);
            assert_eq!(unrolled, generic, "try_unfold_static N = {}", $n);
        })*};
    }

    check_n!(1, 2, 3, 4, 8, 17, 32);
}

/// Early exit, call counts and `N == 0` for the fallible macro shapes: the
/// macros must honour the same contracts as the functions, including "no call
/// after the first `None`".
#[test]
fn static_macros_fallible_contracts() {
    // try_array_successors_static!: stops at the first None, no dead calls.
    let calls = Cell::new(0);
    let res: Option<[i32; 8]> = try_array_successors_static!(
        1i32,
        |p: &i32| {
            calls.set(calls.get() + 1);
            if *p >= 3 {
                None
            } else {
                Some(*p + 1)
            }
        },
        8
    );
    assert_eq!(res, None);
    assert_eq!(calls.get(), 3, "no calls after the first None");

    let res: Option<[i32; 4]> = try_array_successors_static!(1i32, |p: &i32| Some(*p + 1), 4);
    assert_eq!(res, Some([1, 2, 3, 4]));

    // try_array_unfold_static!: same, for the state machine.
    let calls = Cell::new(0);
    let res: Option<[i32; 8]> = try_array_unfold_static!(
        0i32,
        |acc: &mut i32| {
            calls.set(calls.get() + 1);
            *acc += 1;
            if *acc > 2 {
                None
            } else {
                Some(*acc)
            }
        },
        8
    );
    assert_eq!(res, None);
    assert_eq!(calls.get(), 3, "no calls after the first None");

    // N == 0: no closure call, empty result.
    let calls = Cell::new(0);
    let res: Option<[i32; 0]> = try_array_successors_static!(
        1i32,
        |_: &i32| {
            calls.set(calls.get() + 1);
            None
        },
        0
    );
    assert_eq!(res, Some([]));
    assert_eq!(calls.get(), 0);
}

/// `N == 1` calls `succ` zero times, and a ZST with drop glue survives the
/// unrolled chain exactly once per element.
#[test]
fn static_macros_edge_lengths() {
    let calls = Cell::new(0);
    let arr: [i32; 1] = array_successors_static!(
        7i32,
        |p: &i32| {
            calls.set(calls.get() + 1);
            *p
        },
        1
    );
    assert_eq!(arr, [7]);
    assert_eq!(calls.get(), 0, "N == 1 never calls succ");

    let live = Rc::new(Cell::new(0));
    {
        let arr: [DropCounted; 4] = array_successors_static!(
            DropCounted::new(0, &live),
            |p: &DropCounted| { DropCounted::new(p.value + 1, &live) },
            4
        );
        assert_eq!(live.get(), 4);
        assert_eq!(arr[3].value, 3);
    }
    assert_eq!(live.get(), 0, "each element dropped exactly once");
}

/// Runs `f` under `catch_unwind` and asserts two things at once: the panic
/// propagated, and every element produced before it was dropped.
fn assert_panic_drops_everything<F>(live: &Rc<Cell<i32>>, f: F)
where
    F: FnOnce(),
{
    let result = std::panic::catch_unwind(AssertUnwindSafe(f));
    assert!(result.is_err(), "panic must propagate");
    assert_eq!(
        live.get(),
        0,
        "every produced element must be dropped exactly once"
    );
}

/// Drop-on-panic for the `*_static!` family.
///
/// This is the one documented behavioural *difference* of the macros: their
/// unwind topology is a nest of locals, so elements drop newest-first instead
/// of in slot order. Only the drop *count* is contractually guaranteed, which
/// is exactly what these tests pin — a macro refactor that changed the unwind
/// topology (for example replacing the fallible shapes' immediately-invoked
/// closure) would otherwise ship with success-path coverage only.
///
/// Each case panics at the first, a middle, and the last generator call;
/// `N == 4` therefore exercises three or four distinct positions.
#[test]
fn panic_in_successors_static_is_clean() {
    for panic_at in 1..=3u64 {
        let live = Rc::new(Cell::new(0));
        let guard = Rc::clone(&live);
        assert_panic_drops_everything(&live, move || {
            let _arr: [DropCounted; 4] = array_successors_static!(
                DropCounted::new(0, &guard),
                |prev: &DropCounted| {
                    let next = prev.value + 1;
                    if next == panic_at {
                        std::panic::panic_any("boom");
                    }
                    DropCounted::new(next, &guard)
                },
                4
            );
            unreachable!()
        });
    }
}

#[test]
fn panic_in_successors_with_static_is_clean() {
    // `first` panics before any element is produced.
    let live = Rc::new(Cell::new(0));
    let guard = Rc::clone(&live);
    assert_panic_drops_everything(&live, move || {
        let _arr: [DropCounted; 4] = array_successors_with_static!(
            0u64,
            |_seed: &u64| -> DropCounted { std::panic::panic_any("boom") },
            |prev: &DropCounted| DropCounted::new(prev.value + 1, &guard),
            4
        );
        unreachable!()
    });

    for panic_at in 1..=3u64 {
        let live = Rc::new(Cell::new(0));
        let guard = Rc::clone(&live);
        assert_panic_drops_everything(&live, move || {
            let _arr: [DropCounted; 4] = array_successors_with_static!(
                0u64,
                |seed: &u64| DropCounted::new(*seed, &guard),
                |prev: &DropCounted| {
                    let next = prev.value + 1;
                    if next == panic_at {
                        std::panic::panic_any("boom");
                    }
                    DropCounted::new(next, &guard)
                },
                4
            );
            unreachable!()
        });
    }
}

#[test]
fn panic_in_unfold_static_is_clean() {
    // `f` runs exactly `N = 4` times: first, two middles, last.
    for panic_at in 1..=4u64 {
        let live = Rc::new(Cell::new(0));
        let guard = Rc::clone(&live);
        assert_panic_drops_everything(&live, move || {
            let _arr: [DropCounted; 4] = array_unfold_static!(
                0u64,
                |v: &mut u64| {
                    *v += 1;
                    if *v == panic_at {
                        std::panic::panic_any("boom");
                    }
                    DropCounted::new(*v, &guard)
                },
                4
            );
            unreachable!()
        });
    }
}

#[test]
fn panic_in_try_successors_static_is_clean() {
    for panic_at in 1..=3u64 {
        let live = Rc::new(Cell::new(0));
        let guard = Rc::clone(&live);
        assert_panic_drops_everything(&live, move || {
            let _res: Option<[DropCounted; 4]> = try_array_successors_static!(
                DropCounted::new(0, &guard),
                |prev: &DropCounted| {
                    let next = prev.value + 1;
                    if next == panic_at {
                        std::panic::panic_any("boom");
                    }
                    Some(DropCounted::new(next, &guard))
                },
                4
            );
            unreachable!()
        });
    }
}

#[test]
fn panic_in_try_successors_with_static_is_clean() {
    // `first` panics before any element is produced.
    let live = Rc::new(Cell::new(0));
    let guard = Rc::clone(&live);
    assert_panic_drops_everything(&live, move || {
        let _res: Option<[DropCounted; 4]> = try_array_successors_with_static!(
            0u64,
            |_seed: &u64| -> DropCounted { std::panic::panic_any("boom") },
            |prev: &DropCounted| Some(DropCounted::new(prev.value + 1, &guard)),
            4
        );
        unreachable!()
    });

    for panic_at in 1..=3u64 {
        let live = Rc::new(Cell::new(0));
        let guard = Rc::clone(&live);
        assert_panic_drops_everything(&live, move || {
            let _res: Option<[DropCounted; 4]> = try_array_successors_with_static!(
                0u64,
                |seed: &u64| DropCounted::new(*seed, &guard),
                |prev: &DropCounted| {
                    let next = prev.value + 1;
                    if next == panic_at {
                        std::panic::panic_any("boom");
                    }
                    Some(DropCounted::new(next, &guard))
                },
                4
            );
            unreachable!()
        });
    }
}

#[test]
fn panic_in_try_unfold_static_is_clean() {
    for panic_at in 1..=4u64 {
        let live = Rc::new(Cell::new(0));
        let guard = Rc::clone(&live);
        assert_panic_drops_everything(&live, move || {
            let _res: Option<[DropCounted; 4]> = try_array_unfold_static!(
                0u64,
                |v: &mut u64| {
                    *v += 1;
                    if *v == panic_at {
                        std::panic::panic_any("boom");
                    }
                    Some(DropCounted::new(*v, &guard))
                },
                4
            );
            unreachable!()
        });
    }
}

/// Records *which* value dropped, so the documented drop **order** can be
/// asserted, not just the count that `DropCounted` checks.
struct OrderCounted {
    value: u64,
    log: Rc<RefCell<Vec<u64>>>,
}

impl Drop for OrderCounted {
    fn drop(&mut self) {
        self.log.borrow_mut().push(self.value);
    }
}

impl OrderCounted {
    fn new(value: u64, log: &Rc<RefCell<Vec<u64>>>) -> Self {
        Self {
            value,
            log: Rc::clone(log),
        }
    }
}

/// The generic constructors declare the relay carrier *before* the staging
/// array, so reverse-declaration drop order is: staging slots ascending, then
/// the carrier. That is literally slot order — the crate only promises count,
/// but the docs say "slot order", and this pins the claim so a future
/// reordering of the two `let`s cannot silently flip it.
///
/// The literal-`N` macro chain is the documented exception: a nest of locals
/// drops newest-first.
#[test]
fn generic_constructors_drop_in_slot_order() {
    // Panic at succ step 2 of N = 4: slot 0 is staged, the carrier holds 1.
    let log = Rc::new(RefCell::new(Vec::new()));
    let guard = Rc::clone(&log);
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _ = array_successors::<OrderCounted, _, 4>(OrderCounted::new(0, &guard), |prev| {
            if prev.value == 1 {
                std::panic::panic_any("boom");
            }
            OrderCounted::new(prev.value + 1, &guard)
        });
        unreachable!()
    }));
    assert!(result.is_err());
    assert_eq!(
        *log.borrow(),
        [0, 1],
        "generic constructors drop slots ascending, then the unstaged carrier"
    );

    // Early-`None` path: same order (slot 0, then the carrier 1).
    let log = Rc::new(RefCell::new(Vec::new()));
    let guard = Rc::clone(&log);
    let res: Option<[OrderCounted; 4]> =
        try_array_successors(OrderCounted::new(0, &guard), |prev| {
            if prev.value == 1 {
                None
            } else {
                Some(OrderCounted::new(prev.value + 1, &guard))
            }
        });
    assert!(res.is_none());
    assert_eq!(*log.borrow(), [0, 1], "early exit keeps slot order");

    // The macro family is the documented counter-example: newest first.
    let log = Rc::new(RefCell::new(Vec::new()));
    let guard = Rc::clone(&log);
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _arr: [OrderCounted; 4] = array_successors_static!(
            OrderCounted::new(0, &guard),
            |p: &OrderCounted| {
                if p.value == 1 {
                    std::panic::panic_any("boom");
                }
                OrderCounted::new(p.value + 1, &guard)
            },
            4
        );
        unreachable!()
    }));
    assert!(result.is_err());
    assert_eq!(
        *log.borrow(),
        [1, 0],
        "the unrolled chain drops newest-first"
    );
}
