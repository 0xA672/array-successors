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
All six constructors are built on the **same safe staging pattern**: a
`[Option<T>; N]` scratch array, filled sequentially, unwrapped into the
result. This makes every constructor **order-independent** (no reliance on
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
| `itertools::iterate(seed, f).skip(1).take(N)…` | see note | ✅ | no | no | ✅ |
| manual `Vec` + loop + `try_into` | N | ✅ | no | no | ✅ |
| hand-rolled `MaybeUninit` | N | no | no | ✅ | depends on drop glue |
| **this crate** | **N−1 / N** | **none** | **no** | **no** | **✅ unconditional** |

*`generator calls` counts the user's function invocations needed to produce N
items: one seed step plus N−1 recurrence steps. `array_successors` takes the
first item ready-made, so its `succ` runs N−1 times; `array_successors_with`
builds the first item from a seed and therefore calls its generators exactly N
times.*

*The `itertools` row costs N+1 only for the `res[0] = f(seed)` shape
(`iterate(seed, f).skip(1)` produces the seed, then discards it). For the
`array_successors` shape (`iterate(seed, f).take(N)`) it is N−1 calls —
identical to this crate. The differential is the zero-alloc, no-Vec round-trip.*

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

All six return `[]` / `Some([])` for `N == 0` without calling any closure
(`first` in the `_with` variants is also not called for `N == 0`).

## How it works

Every constructor is built on the same pattern — a `[Option<T>; N]` scratch
array, filled sequentially, unwrapped into the result. This is what makes
every constructor **order-independent** and **panic-clean unconditionally**
(already-produced elements are dropped exactly once via the scratch array's
ordinary local drop — no toolchain version dependency).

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

The scratch array holds one `Option<T>` per element:

| `T` | `N = 4096` |
|---|---|
| `u64` (non-niche) | 64 KiB (2× 32 KiB result) |
| `String` / `Vec<_>` (niche) | 128 KiB (same as the result array — `Option<String>` is 24 bytes, same as `String`) |
| `&T` / `NonZero*` / `Option<T>` | 32 KiB (free — niche `Option` costs 0) |

For niche types the scratch array is the same size as the result array. For
non-niche types it is 2×. This is the no-`unsafe` floor — see below.

### What was deliberately not done (and why)

* **`MaybeUninit` + drop-guard 1×-stack design** (literally std's
  `Guard` pattern): achieves 1× stack *and* unconditional panic-clean
  drops, but requires `unsafe` — which `#![forbid(unsafe_code)]`
  permanently excludes. The 2× staging cost for non-niche `T` is the price
  of staying in safe Rust. For niche types the cost is zero.
* **`Copy`/non-drop specialisation to elide the relay**: LLVM already
  folds the `Option` discriminant for any `T` without drop glue; the
  specialisation would save nothing measurable and adds API surface.
* **`const fn` / compile-time table generation**: blocked on three fronts —
  `core::array::from_fn` is `const`-unstable (`const_array`, rustc#147606),
  `FnMut` calls in `const` context are unstable, and safe partial
  initialisation in `const` context is unavailable. A `Copy`-only macro
  version is feasible but not shipped. Revisit on `const_array`
  stabilization.
* **`N = 1` / `N = 2` unrolling**: `from_fn` already const-unrolls small
  `N`; there is no branch to save.
* **Index-aware `FnMut(usize, &T)` variants or a `collect_array` sugar
  trait**: API surface without a use case. The six constructors already
  form the complete lattice {infallible, fallible} × {relay, seed-first,
  stateful} — no gaps.
* **Tracking: `array_try_from_fn` (rustc#89379)**. Once stabilized, the
  `try_*` family becomes a thin wrapper over it (1× stack, unconditional
  panic-clean drops, order-independence — all handled by std's `Guard`),
  and the staging machinery is retired. Tracked, not shipped.

## Features

* `no_std` by default — only depends on `core`, zero dependencies.
* `#![forbid(unsafe_code)]`.
* Zero heap allocations; the array is built on the stack.
* No `Clone` / `Copy` bound on `T`.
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
