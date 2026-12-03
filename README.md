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

| Approach | generator calls | heap alloc | `Clone` needed | `unsafe` | order-independent | panic-clean |
|---|---|---|---|---|---|---|
| `successors(..).take(N).collect::<Vec<_>>().try_into()` | N | ✅ intermediate `Vec` | no | no | ✅ | ✅ (via `Vec` drop) |
| `itertools::iterate(seed, f).skip(1).take(N)…` | N | ✅ | no | no | ✅ | ✅ |
| manual `Vec` + loop + `try_into` | N | ✅ | no | no | ✅ | ✅ |
| hand-rolled `MaybeUninit` | N | no | no | ✅ | depends on loop | depends on drop glue |
| `core::array::from_fn` + `Cell` relay | N | no | no | no | ❌ relies on index order | ⚠️ version-dependent (std `Guard`) |
| **this crate (general)** | **N−1 / N** | **none** | **no** | **no** | **✅** | **✅ unconditional** |
| **this crate (`T: Copy`)** | **N−1 / N** | **none** | **no** | **no** | **✅** | **✅ (1× stack)** |

*`generator calls` counts the user's function invocations needed to produce N
items: one seed step plus N−1 recurrence steps. `array_successors` takes the
first item ready-made, so its `succ` runs N−1 times; `array_successors_with`
builds the first item from a seed and therefore calls its generators exactly N
times. `itertools::iterate(seed, f).skip(1).take(N)` is N calls for the
seed-derived shape — the genuine differential is **zero heap allocation** and
no `Vec::try_into` round-trip, not fewer calls.*

*`order-independent` means the result does not depend on the order in which
`core::array::from_fn` evaluates its closure's indices. The `Cell` baseline
does: it only produces the right array if `from_fn` visits `0..N` in order.
Its panic behaviour is also inherited from `from_fn`'s internal partial-
initialisation guard, which has changed across rustc versions; this crate's
scratch-array drop is unconditional.*

## Installation

```toml
[dependencies]
array-successors = "0.3"
```

## Usage

```rust
use array_successors::{
    array_successors, array_successors_copy, array_successors_with, try_array_successors,
    array_unfold, try_array_unfold,
};

// 1) Each element from the previous one — the core operation.
let powers = array_successors::<i32, _, 5>(1, |p| p * 2);
assert_eq!(powers, [1, 2, 4, 8, 16]);

// 1b) `T: Copy`: same shape, but `succ` receives `T` by value, not `&T`.
let powers = array_successors_copy::<u64, _, 5>(1, |p| p * 2);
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
| `array_successors_copy` | `T: Copy` + `(first: T, FnMut(T) -> T) -> [T; N]` | **1× stack**; by-value relay (`2N - 1` stores with opaque `succ`) |
| `array_successors_with_copy` | `T: Copy` + `(seed: S, FnOnce(&S) -> T, FnMut(T) -> T) -> [T; N]` | **1× stack** seed-first |
| `array_unfold_copy` | `T: Copy` + state shape | **1× stack** state machine |
| `try_array_successors_copy` | `T: Copy` + `(first: T, FnMut(T) -> Option<T>) -> Option<[T; N]>` | **1× stack** early exit |
| `try_array_successors_with_copy` | `T: Copy` + `(seed: S, FnOnce(&S) -> T, FnMut(T) -> Option<T>) -> Option<[T; N]>` | **1× stack** seed + early exit |
| `try_array_unfold_copy` | `T: Copy` + state + fallible | **1× stack** state + early exit |

All twelve return `[]` / `Some([])` for `N == 0` without calling any closure
(`first` in the `_with` variants is also not called for `N == 0`).

### Literal-`N` macros (unrolled)

When `N` is a literal you can ask the crate to unroll the relay at expansion
time instead of staging through `[Option<T>; N]`. The macro emits the explicit
chain `let v0 = first; let v1 = succ(&v0); … [v0, v1, …]`:

| Macro | Shape |
|---|---|
| `array_successors_static!(first, succ, N)` | the base recurrence |
| `array_successors_with_static!(seed, first, succ, N)` | seed-derived first item |
| `array_unfold_static!(state, f, N)` | state machine |
| `try_array_successors_static!(first, succ, N)` | fallible, early exit |
| `try_array_successors_with_static!(seed, first, succ, N)` | seed + fallible |
| `try_array_unfold_static!(state, f, N)` | state machine + fallible |

`N` must be an integer literal in `0..=32`; anything else is a compile error
pointing at the generic constructor. For literal `N` the chain is
Pareto-better than every function on all three axes:

| | general | `_copy` | static macro |
|---|---|---|---|
| stack peak, non-`Copy` non-niche `T` | 2–3× staging | n/a | **~1×** (locals) |
| stack peak, `T: Copy` | 1× (niche) / 2–3× | 1× | **~1×** |
| `Option` discriminant checks | `2N - 1` | 0 | **0** |
| stores with an opaque relay | ~`3N` | `2N - 1` | **`N`** |

Two behavioural notes. For `N == 0` the macro evaluates **no argument** (the
function form receives and drops `first` / `seed`). And on a panic the
produced elements drop **newest-first** — the chain is a nest of locals, not a
scratch array, so drop *order* differs from the function form; the crate's
promise is drop *count*, which is still exactly one per element.

## How it works

Every *general* constructor is built on the same pattern — a `[Option<T>; N]`
scratch array, filled sequentially, unwrapped into the result. This is what
makes them **order-independent** and **panic-clean unconditionally**
(already-produced elements are dropped exactly once via the scratch array's
ordinary local drop — no toolchain version dependency). The `T: Copy`
`_copy` family needs no staging at all: it fills `[value; N]` directly and
relays the previous value **by value**, not by borrowing `arr[k - 1]`.

### The infallible pair (`array_successors`, `array_successors_with`)

```rust
pub fn array_successors<T, F, const N: usize>(first: T, mut succ: F) -> [T; N]
where
    F: FnMut(&T) -> T,
{
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    if N > 0 {
        // Relay through a scalar: each slot is written once, never read back,
        // so a step costs no discriminant load.
        let mut cur = first;
        for k in 1..N {
            let next = succ(&cur);
            staged[k - 1] = Some(cur);
            cur = next;
        }
        staged[N - 1] = Some(cur);
    }
    core::array::from_fn(|k| match staged[k].take() {
        Some(value) => value,
        None => unfilled_slot(k), // #[cold] #[inline(never)] panic helper
    })
}
```

The `Option` slot is what makes the staging safe: each element is moved into
its slot exactly once and never read back out, so the relay is a plain SSA
chain for register-sized `T`. There is no dependence on `from_fn`'s index
order.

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
    Some(core::array::from_fn(|k| match staged[k].take() {
        Some(value) => value,
        None => unfilled_slot(k),
    }))
}
```

### Stack usage

The general constructors hold one `Option<T>` per element in the scratch
array. Peak *scratch* stack during the final `take`/transpose depends on
LLVM's layout-dependent in-place folding:

| `T` | `N = 4096` scratch (general) | `N = 4096` (`_copy`) |
|---|---|---|
| `u64` (8 B, non-niche) | 64–96 KiB (2–3×) | **32 KiB (1×)** |
| `String` / `Vec<_>` (24 B, niche) | 96 KiB (1×, folded) | n/a (`String` is not `Copy`) |
| `&T` / `NonZero*` / `Option<T>` (8 B, niche) | 32 KiB (1×) | n/a |

*Element sizes are `size_of::<T>()` (8 B for `u64`, 24 B for `String`/`Vec`);
the `N = 4096` column is `size_of::<T>() * 4096`.*

*For non-niche `T` the general path's scratch array is 2–3× the result size;
the `T: Copy`-specialized `_copy` family (`array_successors_copy`,
`array_unfold_copy`, `try_*_copy`) is **unconditionally 1×**. Two accounting
caveats: (a) the table counts the scratch array only — the returned `[T; N]`
also occupies 1× in the caller's frame (`sret` buffer), so the transient
total for a non-niche `T` can be up to **4×** (`2–3×` staging + `1×` result),
not `2–3×`; (b) `tests/frame_size.rs` measures the constructor's own frame
(staging), deliberately *excluding* that caller-resident `sret` buffer, so its
`3 * N * 8 + 64` bound guards staging growth — do not "fix" it to `4 * N * 8`
believing it counts the result. The authoritative per-target measurement is
the generated assembly (`cargo asm`).*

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
* **Macro-unrolled constructors for literal `N`**: *shipped* as the
  `*_static!` family above (see "Literal-`N` macros"). The earlier estimate
  that the chain would cost "≈2× for non-`Copy`" was wrong: the locals are
  stack-coloured as the aggregate literal moves each one into the caller's
  `sret` buffer, so the chain is ~1× even for non-`Copy` payloads and
  Pareto-dominates the generic constructors on stack, checks and stores. The
  costs that remain are the ones that kept it an add-on rather than the
  default: a literal `N`, a cap of 32 (the decrement table and the fixed
  binding list are hand-written), one macro per shape, and newest-first drop
  order on panic. The generic constructors remain the single default
  implementation for dynamic `N`.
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
* **Pushing the `_copy` store count below `2N - 1`**: every result slot must
  be stored once, but `[first; N]` is a bulk fill, so the relay loop then
  overwrites `N - 1` of those slots. With an opaque successor this is
  measured as `2N - 1` stores — for both the old `&arr[k - 1]` relay and the
  current by-value relay, and for `array_unfold_copy` /
  `try_array_unfold_copy` too (where `f` only receives `&mut state`, never
  `arr`). The by-value relay removes the pointer escape and the per-step
  reference, but LLVM does not split the bulk fill to delete the dead
  pre-stores. A safe generic route to `N` stores is not currently available;
  the alternatives lose: a `MaybeUninit` init needs `unsafe`, an
  `FnMut(&mut S, &mut T)`-out API still pays the init stores, and an
  in-place `[Option<T>; N]` → `[T; N]` transpose needs `ptr::copy`
  (overlapping moves). `2N - 1` is the safe-Rust floor for generic `N`, not
  an oversight; the constructive proof is `cargo asm` on an opaque `succ`.
  Reaching `N` deterministically needs the macro-unrolled literal-`N` route
  listed above (future work). When `succ` inlines, LLVM typically removes
  the dead pre-stores and the array costs `N` stores.
* **`staged.map(|slot| …)` transpose (dead `None` write-backs)**: the
  transpose currently moves each slot out with `take` and builds the result
  with `array::from_fn`; each `take` stores a `None` back into a slot that is
  about to die, and the code relies on LLVM deleting those stores. Consuming
  the array with `array::map` (plus a counter for the panic index) would remove
  the write-backs at the IR level. It was implemented and measured as an A/B:
  **exactly instruction-count-neutral** (Callgrind `Ir`, rustc 1.95, opaque
  `succ`), because the dead stores are already eliminated. Not adopted: it buys
  no codegen and would make the *panic index* depend on `map`'s evaluation
  order, weakening the order-independence guarantee for nothing.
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
