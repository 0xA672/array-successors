# array-successors

[![crates.io](https://img.shields.io/crates/v/array-successors.svg)](https://crates.io/crates/array-successors)
[![docs.rs](https://img.shields.io/docsrs/array-successors)](https://docs.rs/array-successors)
[![license](https://img.shields.io/crates/l/array-successors)](#license)

> `std::iter::successors`, but for fixed-size arrays `[T; N]`.
> **Zero-alloc · `no_std` · no redundant calls · no `Clone` bound · no `unsafe` · panic-clean.**

## Acknowledgement

This crate grew out of the Rust users forum thread
[**Avoid unnecessary copy for recursive `from_fn` evaluation**], asked by
**yolhan83**. The `itertools::iterate` + `collect_array` direction was explored
in-thread by **0xA672** (the author of this crate).

The core insight — threading the previous element through a plain `Option<T>`
slot so that each element can depend on the previous one **without any
`clone`, `unsafe`, or intermediate allocation** — is the accepted
(✓ Solution) answer posted in that thread by **SkiFire13**, to whom the
central credit belongs.

`array_successors` is that idea, packaged behind a documented API. The
`array_successors_with`, `try_array_successors`, `try_array_successors_with`,
`array_unfold`, and `try_array_unfold` variants are additions on top of it.
The six general constructors are built on the **same safe staging pattern**:
a `[Option<T>; N]` scratch array, filled sequentially, unwrapped into the
result. This makes them **order-independent** (no reliance on
`core::array::from_fn`'s index order) and **panic-clean unconditionally** —
already-produced elements are dropped exactly once via ordinary local
variable semantics, regardless of toolchain version.

## The problem

You want a `[T; N]` where each element is computed from the previous one
(`res[0] = first`, `res[i] = f(res[i-1])`). The standard library has
[`std::iter::successors`] for the *iterator* case, but **nothing that lands
directly in a fixed-size array**:

| Approach | generator calls | heap alloc | `Clone` needed | `unsafe` | panic-clean |
|---|---|---|---|---|---|
| `successors(..).take(N).collect::<Vec<_>>().try_into()` | N | ✅ intermediate `Vec` | no | no | ✅ (via `Vec` drop) |
| `itertools::iterate(seed, f).skip(1).take(N)…` | N | ✅ | no | no | ✅ |
| manual `Vec` + loop + `try_into` | N | ✅ | no | no | ✅ |
| hand-rolled `MaybeUninit` | N | no | no | ✅ | depends on drop glue |
| **this crate (general)** | **N−1 / N** | **none** | **no** | **no** | **✅ unconditional** |
| **this crate (`T: Copy`)** | **N−1 / N** | **none** | **no** | **no** | **✅ 1× stack** |

*`generator calls` counts the user's function invocations needed to produce N
items: one seed step plus N−1 recurrence steps. `array_successors` takes the
first item ready-made, so its `succ` runs N−1 times; `array_successors_with`
builds the first item from a seed and therefore calls its generators exactly N
times. `itertools::iterate(seed, f).skip(1).take(N)` is N calls for the
seed-derived shape — the genuine differential is **zero heap allocation** and
no `Vec::try_into` round-trip, not fewer calls.*

## Installation

```toml
[dependencies]
array-successors = "0.1"
```

## Usage

```rust
use array_successors::{
    array_successors, array_successors_with, try_array_successors,
    array_unfold, try_array_unfold,
};

// 1) Each element from the previous one — the core operation.
let powers = array_successors::<i32, _, 5>(1, |p| p * 2);
assert_eq!(powers, [1, 2, 4, 8, 16]);

// 2) First item from a seed, then recur — matches `res[0] = foo(&y)`.
let res: [i32; 5] = array_successors_with(1, |seed| seed * 10, |p| p + 1);
assert_eq!(res, [10, 11, 12, 13, 14]);

// 3) Fallible: stop early by returning `None`.
let ok = try_array_successors::<i32, _, 4>(1, |p| Some(p + 1));
assert_eq!(ok, Some([1, 2, 3, 4]));

let aborted = try_array_successors::<i32, _, 5>(1, |p| {
    if *p >= 3 { None } else { Some(p + 1) }
});
assert_eq!(aborted, None);

// 4) General state machine: carry any state, emit one element per step.
let sums = array_unfold(0, |acc| { *acc += 1; *acc });
assert_eq!(sums, [1, 2, 3, 4]);

// 5) Fallible state machine.
let maybe: Option<[i32; 4]> = try_array_unfold(0, |acc| {
    *acc += 1;
    if *acc > 3 { None } else { Some(*acc) }
});
assert_eq!(maybe, None);
```

Works with non-`Copy` types too — no cloning is forced on you:

```rust
let arr = array_successors::<Vec<i32>, _, 3>(vec![1], |p| {
    let mut next = Vec::with_capacity(p.len() + 1);
    next.extend_from_slice(p);
    next.push(next.len() as i32);
    next
});
assert_eq!(arr, [vec![1], vec![1, 1], vec![1, 1, 2]]);
```

## API

| Function | Signature (simplified) | When to use |
|---|---|---|
| `array_successors` | `(first: T, FnMut(&T) -> T) -> [T; N]` | next value depends on the previous output |
| `array_successors_with` | `(seed: S, FnOnce(&S) -> T, FnMut(&T) -> T) -> [T; N]` | the first item itself is derived from a seed |
| `try_array_successors` | `(first: T, FnMut(&T) -> Option<T>) -> Option<[T; N]>` | the recurrence may fail / stop early |
| `try_array_successors_with` | `(seed: S, FnOnce(&S) -> T, FnMut(&T) -> Option<T>) -> Option<[T; N]>` | seed-derived first item *and* fallible recurrence |
| `array_unfold` | `(state: S, FnMut(&mut S) -> T) -> [T; N]` | carry arbitrary state, most general form |
| `try_array_unfold` | `(state: S, FnMut(&mut S) -> Option<T>) -> Option<[T; N]>` | fallible state machine |
| `array_successors_copy` | `T: Copy` + same shape as `array_successors` | **1× stack** when `T: Copy` (primitives, small structs) |
| `array_successors_with_copy` | `T: Copy` + seed shape | **1× stack** seed-first |
| `array_unfold_copy` | `T: Copy` + state shape | **1× stack** state machine |
| `try_array_successors_copy` | `T: Copy` + fallible | **1× stack** early exit |
| `try_array_successors_with_copy` | `T: Copy` + seed + fallible | **1× stack** seed + early exit |
| `try_array_unfold_copy` | `T: Copy` + state + fallible | **1× stack** state + early exit |

All twelve return `[]` / `Some([])` for `N == 0` without calling any closure
(`first` in the `_with` variants is also not called for `N == 0`).

## How it works

Every *general* constructor is built on the same pattern — a `[Option<T>; N]`
scratch array, filled sequentially, unwrapped into the result. This is what
makes them **order-independent** and **panic-clean unconditionally**
(already-produced elements are dropped exactly once via the scratch array's
ordinary local drop — no toolchain version dependency). The `T: Copy`
`_copy` family needs no staging at all: it fills `[value; N]` directly.

### The infallible pair (`array_successors`, `array_successors_with`)

```rust
pub fn array_successors<T, F, const N: usize>(first: T, mut succ: F) -> [T; N]
where
    F: FnMut(&T) -> T,
{
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    if N > 0 {
        staged[0] = Some(first);
        for k in 1..N {
            staged[k] = Some(succ(staged[k - 1].as_ref().unwrap()));
        }
    }
    staged.map(Option::unwrap)
}
```

The `Option` slot is what makes the relay safe: each element borrows the
previous slot (NLL — the borrow ends before the write to the next slot).
There is no dependence on `from_fn`'s index order.

### The `try_*` family (`try_array_successors`, `try_array_successors_with`, `try_array_unfold`)

Same scratch array, but with **early exit** on the first `None` — the
`?` operator in the loop body. No dead calls, no post-hoc scan:

```rust
pub fn try_array_unfold<T, S, F, const N: usize>(mut state: S, mut f: F) -> Option<[T; N]>
where
    F: FnMut(&mut S) -> Option<T>,
{
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    for slot in &mut staged {
        *slot = Some(f(&mut state)?);
    }
    Some(staged.map(Option::unwrap))
}
```

### Stack usage

The general constructors hold one `Option<T>` per element in the scratch
array. Peak stack during the final `map(Option::unwrap)` depends on LLVM's
layout-dependent in-place folding:

| `T` | `N = 4096` (general) | `N = 4096` (`_copy`) |
|---|---|---|
| `u64` (8 B, non-niche) | 64–96 KiB (2–3×) | **32 KiB (1×)** |
| `String` / `Vec<_>` (24 B, niche) | 96 KiB (1×, folded) | n/a (`String` is not `Copy`) |
| `&T` / `NonZero*` / `Option<T>` (8 B, niche) | 32 KiB (1×) | n/a |

*Element sizes are `size_of::<T>()` (8 B for `u64`, 24 B for `String`/`Vec`);
the `N = 4096` column is `size_of::<T>() * 4096`.*

*For non-niche `T` the general path is 2–3× the result size; the
`T: Copy`-specialized `_copy` family (`array_successors_copy`,
`array_unfold_copy`, `try_*_copy`) is **unconditionally 1×**. The authoritative
per-target measurement is the generated assembly (`cargo asm`).*

### What was deliberately not done (and why)

* **`MaybeUninit` + drop-guard 1×-stack design** (literally std's
  `Guard` pattern): achieves 1× stack *and* unconditional panic-clean
  drops, but requires `unsafe` — which `#![forbid(unsafe_code)]`
  permanently excludes for the general (non-`Copy`) path. The 2–3×
  staging cost for non-niche `T` is the price of staying in safe Rust.
  The `T: Copy`-specialized `_copy` family reclaims the 1×-stack
  property for the dominant primitive case without `unsafe` (a plain
  `[value; N]` initialisation). For niche types the
  general path already costs the same as the result array.
* **`Copy` autoref specialisation on the general constructor** (rather
  than a separate `_copy` API): the `_copy` family is shipped as
  distinct functions because the bound is visible in the signature and
  the call site is explicit — autoref specialisation would be fragile
  and would not change the safe-path stack cost. The earlier rationale
  that "LLVM already folds the `Option` discriminant so the
  specialisation saves nothing" was empirically wrong for **non-niche**
  `T`, where the 2–3× stack layout (not the per-step discriminant
  branch) is the dominant cost; the `_copy` family is the fix.
* **`const fn` / compile-time table generation**: blocked on three fronts —
  `core::array::from_fn` is `const`-unstable (`const_array`, rustc#147606),
  `FnMut` calls in `const` context are unstable, and safe partial
  initialisation in `const` context is unavailable. A `Copy`-only macro
  version is feasible but not shipped. Revisit on `const_array`
  stabilization.
* **Carried `&T` relay (per-step `Option` check removal)**: in safe
  Rust there is no way to eliminate the per-iteration `Option` check
  without `T: Copy` (the `_copy` family) or `unsafe` (the `MaybeUninit`
  design above). The general path is at the safe-Rust floor. Recorded
  as a known limit; do not pursue.
* **Beating the `2N - 1` store floor of the `_copy` family**: `_copy`
  performs `N` stores for `[value; N]` plus `N - 1` relay overwrites. The
  pre-stores for slots `>= 1` are dead, but LLVM cannot prove it across
  the opaque `succ(&arr[k - 1])` call (the callee may read `arr[k]`); with
  inlined closures it folds them away and lands at ≈`N` stores. Every
  alternative loses: a `MaybeUninit` init needs `unsafe`, an
  `FnMut(&mut S, &mut T)`-out API still pays the `N` init stores, and an
  in-place `[Option<T>; N]` → `[T; N]` transpose needs `ptr::copy`
  (overlapping moves). `2N - 1` stores (≈`N` once `succ` is inlined) is
  the safe-Rust optimum, not an oversight.
* **Index-aware `FnMut(usize, &T)` variants or a `collect_array` sugar
  trait**: API surface without a use case. The twelve constructors form
  the complete lattice {infallible, fallible} × {relay, seed-first,
  stateful} × {general, `T: Copy`} — no gaps.
* **Tracking: `array_try_from_fn` (rustc#89379)**. Once stabilized, the
  `try_*` family becomes a thin wrapper over it (1× stack, unconditional
  panic-clean drops, order-independence — all handled by std's `Guard`),
  and the staging machinery is retired. Tracked, not shipped.

## Features

* `no_std` by default — only depends on `core`, zero dependencies.
* **100% safe Rust** — the crate carries `#![forbid(unsafe_code)]`, the
  `T: Copy`-specialized `_copy` family included (it initialises with
  `[value; N]`, never with `core::mem::zeroed`).
* Zero heap allocations; the array is built on the stack.
* No `Clone` / `Copy` bound on `T` (general path); `T: Copy` optional for
  the 1×-stack `_copy` path.
* **Panic-clean unconditionally**: already-produced elements are dropped
  exactly once on every panic path, via the scratch array's ordinary local
  drop. This does not depend on `core::array::from_fn`'s internal panic
  handling, which has changed across rustc versions (older stables leak;
  recent stables drop cleanly via `try_from_fn_erased`'s `Guard`).

## Minimum Supported Rust Version

Rust **1.63** (when `core::array::from_fn` was stabilized), enforced by
`rust-version` in `Cargo.toml`. The shipped library code uses no language
feature above 1.63.

## License

Licensed under either of [MIT](./LICENSE-MIT) or [Apache 2.0](./LICENSE-APACHE)
at your option.

[`std::iter::successors`]: https://doc.rust-lang.org/std/iter/fn.successors.html
[`core::array::from_fn`]: https://doc.rust-lang.org/core/array/fn.from_fn.html
[**Avoid unnecessary copy for recursive `from_fn` evaluation**]: https://users.rust-lang.org/t/avoid-unecesary-copy-for-recursive-from-fn-evaluation/144029/14
