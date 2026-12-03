//! `array-successors` — `std::iter::successors`, but for fixed-size arrays `[T; N]`.
//!
//! # Acknowledgement
//!
//! This crate grew out of the Rust users forum thread
//!
//! > *"Avoid unnecessary copy for recursive `from_fn` evaluation"*
//! > <https://users.rust-lang.org/t/avoid-unecesary-copy-for-recursive-from-fn-evaluation/144029/14>
//!
//! asked by **yolhan83**. The `itertools::iterate` + `collect_array` direction
//! was explored in-thread by **0xA672** (the author of this crate). The core
//! insight — threading the previous element through a plain `Option<T>` slot
//! so that each element can depend on the previous one **without `Clone`,
//! `unsafe`, or an intermediate allocation** — is the accepted (✓ Solution)
//! answer posted by **SkiFire13**, to whom the central credit belongs. This
//! crate packages that idea behind a documented API and adds the
//! state-machine constructors [`array_unfold`] and [`try_array_unfold`], the
//! seed-first variants [`array_successors_with`] and
//! [`try_array_successors_with`], and the fallible [`try_array_successors`].
//!
//! # Why this crate?
//!
//! Rust's standard library gives you
//! [`std::iter::successors`](https://doc.rust-lang.org/std/iter/fn.successors.html)
//! to build a *lazy iterator* where each element is computed from the previous
//! one. But there is no equivalent that produces a **fixed-size array** `[T; N]`
//! directly:
//!
//! * `successors(...).take(N).collect::<Vec<_>>().try_into()` forces a heap
//!   allocation for the intermediate `Vec` and an extra fallible conversion.
//! * `itertools::iterate(seed, f).skip(1).take(N)...` is **N** calls for the
//!   seed-derived shape (the seed is produced then discarded); for the
//!   `array_successors` shape it is N−1 calls, identical to this crate.
//!   The genuine differential is **zero heap allocation** and no
//!   `Vec::try_into` round-trip — not fewer calls.
//!
//! This crate fills that gap. It builds the array **on the stack** with
//! **no redundant generator calls**, performs **zero heap allocations**,
//! requires **no `Clone` bound**, and is fully **`no_std`**. Every
//! constructor — the general ones and the `T: Copy`-specialized `_copy`
//! family, which reclaims 1× stack for the dominant primitive case — is
//! **`unsafe`-free**; the crate carries `#![forbid(unsafe_code)]`.
//! Every general constructor is built
//! on the same safe staging pattern: a plain `[Option<T>; N]` scratch array,
//! filled sequentially, unwrapped into the result. On any panic or early
//! exit, the scratch array is dropped by ordinary local-variable semantics,
//! so **already-produced elements are dropped exactly once** regardless of
//! toolchain version.
//!
//! # The core idea
//!
//! Threading the previous element through a plain `Option<T>` scratch slot is
//! what lets each element depend on the previous one without `clone` or an
//! intermediate allocation. The relay itself stays in a scalar local: each step
//! writes the finished element into its slot exactly once and never reads a
//! slot back, so no discriminant is loaded on the hot path. The general
//! constructors implement this on a sequential, index-order-independent scratch
//! loop:
//!
//! * The infallible pair ([`array_successors`], [`array_successors_with`])
//!   fills a `[Option<T>; N]` slot by slot — the `Option` discriminant is
//!   what makes the relay safe, and the loop structure means there is no
//!   dependence on [`core::array::from_fn`](https://doc.rust-lang.org/core/array/fn.from_fn.html)'s
//!   index order at all.
//! * The `try_*` family fills the same scratch array but **exits early** on
//!   the first `None`, and no dead calls follow a failure.
//! * The `T: Copy`-specialized `_copy` family (`array_successors_copy` and
//!   siblings) skips the `Option` staging entirely for `T: Copy`, giving
//!   unconditionally 1× stack.
//!
//! No raw pointers, no `MaybeUninit`, and no `unsafe` anywhere.
//!
//! # Literal-`N` macros
//!
//! Every constructor above has a `*_static!` counterpart that takes `N` as an
//! integer literal in `0..=32` and **unrolls** the relay at expansion time —
//! [`array_successors_static!`](macro@array_successors_static),
//! [`array_successors_with_static!`](macro@array_successors_with_static),
//! [`array_unfold_static!`](macro@array_unfold_static),
//! [`try_array_successors_static!`](macro@try_array_successors_static),
//! [`try_array_successors_with_static!`](macro@try_array_successors_with_static),
//! and [`try_array_unfold_static!`](macro@try_array_unfold_static). The
//! explicit `let` chain needs no staging array, tests no `Option`
//! discriminant, and stores each element once, so it is roughly **1× stack
//! even for non-`Copy` payloads** and Pareto-dominates the generic
//! constructors for a literal `N`. The trade-offs: a literal `N` (with a cap
//! of 32), no argument evaluation for `N == 0`, and **newest-first** drop order
//! on panic (the crate guarantees drop *count*, not order). The generic
//! constructors remain the default for dynamic `N`.
//!
//! Note the deliberate cost: the general scratch array is 2–3× the result
//! size for non-niche `T` (1× for niche `T`), and the authoritative
//! per-target measurement is `cargo asm`. For `T: Copy`, use the `_copy`
//! family for 1× stack.
//!
//! Doctests are compiled with `std` available (as all rustdoc doctests are); the
//! library itself does not depend on `std`.
//!
//! # Examples
//!
//! ```
//! use array_successors::array_successors;
//!
//! // Doubling: each element depends on the previous one.
//! let arr = array_successors::<i32, _, 6>(1, |prev| prev * 2);
//! assert_eq!(arr, [1, 2, 4, 8, 16, 32]);
//! ```
//!
//! ```
//! use array_successors::array_successors_with;
//!
//! // The first item is derived from a seed, then the recurrence takes over.
//! let res: [i32; 5] = array_successors_with(1, |seed| seed * 10, |p| p + 1);
//! assert_eq!(res, [10, 11, 12, 13, 14]);
//! ```
//!
//! ```
//! use array_successors::try_array_successors;
//!
//! let ok = try_array_successors::<i32, _, 4>(1, |p| Some(p + 1));
//! assert_eq!(ok, Some([1, 2, 3, 4]));
//!
//! let none: Option<[i32; 4]> =
//!     try_array_successors(1, |p| if *p < 3 { Some(p + 1) } else { None });
//! assert_eq!(none, None);
//! ```
//!
//! ```
//! use array_successors::array_unfold;
//!
//! // A real Fibonacci sequence needs two previous values, so carry them as state.
//! let fib = array_unfold((0i32, 1i32), |state| {
//!     let out = state.0;
//!     state.0 = state.1;
//!     state.1 = out + state.1;
//!     out
//! });
//! assert_eq!(fib, [0, 1, 1, 2, 3, 5, 8, 13]);
//! ```
//!
//! ```
//! use array_successors::try_array_unfold;
//!
//! let aborted: Option<[i32; 5]> = try_array_unfold(0, |acc| {
//!     *acc += 1;
//!     if *acc > 3 { None } else { Some(*acc) }
//! });
//! assert_eq!(aborted, None);
//! ```

#![no_std]
// Every constructor — including the `T: Copy`-specialized `_copy` family — is
// implemented without `unsafe`. The `_copy` family initialises its array with
// `[value; N]` and relays through plain index borrows, so no uninitialised or
// otherwise invalid value is ever constructed (a previous `mem::zeroed`
// initialisation was unsound for `Copy` types with niche validity, such as
// `&T`, `&dyn Trait`, and `NonZero*`).
#![forbid(unsafe_code)]
#![deny(missing_docs)]

// The `unit` tests use `std` (allocation, `Rc`, `catch_unwind`) even though the
// library itself is `no_std`; the test harness links `std` regardless.
#[cfg(test)]
extern crate std;

// Literal-`N` macro-unrolled constructors (`array_successors_static!` and
// siblings). The macros are `#[macro_export]`, so they land at the crate root;
// the module exists to keep their machinery out of this file.
mod macros;

/// Reports an unfilled staging slot at transpose time.
///
/// `#[cold] #[inline(never)]` keeps the panic formatting machinery out of the
/// constructors' hot paths; the helper is only reachable if the "every slot is
/// filled before the transpose" invariant is broken. `#[track_caller]` makes
/// the panic point at the caller of the constructor, matching the
/// `#[track_caller]` on every public constructor.
#[cold]
#[inline(never)]
#[track_caller]
fn unfilled_slot(k: usize) -> ! {
    panic!("array-successors: unfilled slot {k} at unwrap time")
}

/// Build a `[T; N]` where the first element is `first` and each subsequent
/// element is produced by applying `succ` to the previous element.
///
/// This is the fixed-size-array analogue of
/// [`std::iter::successors`](https://doc.rust-lang.org/std/iter/fn.successors.html).
/// The closure is called **exactly `N - 1` times** (zero times when `N <= 1`),
/// there is **no heap allocation**, and `T` needs **no `Clone` / `Copy`
/// bound**. The construction is **order-independent**: it fills a scratch
/// `[Option<T>; N]` slot by slot in sequence, so it does not rely on
/// [`core::array::from_fn`](https://doc.rust-lang.org/core/array/fn.from_fn.html)'s
/// index order at all.
///
/// # Stack usage
///
/// Peak stack usage during the final `take`/transpose:
///
/// * **Niche `T`** (`Vec`, `String`, `&T`, `NonZero*`, `Option<T>` payloads):
///   `Option<T>` has the same layout as `T`, so the scratch array is the same
///   size as the result — peak is `1 * size_of::<T>() * N`, and LLVM reliably
///   elides the temporary.
/// * **Non-niche `T`** (`u64`, `f64`, small `#[derive(Copy)]` structs, …):
///   `Option<T>` carries a discriminant, so the scratch array is larger than
///   the result. Depending on whether LLVM folds the transpose in place,
///   peak is **2×–3×** the result size. For `N = 4096` of `u64` that
///   is 64–96 KiB vs a 32 KiB result. If stack is tight for a non-niche
///   primitive `T`, prefer the `T: Copy`-specialized [`array_successors_copy`],
///   which is unconditionally 1×.
///
/// The authoritative measurement for a specific `T` / `N` / target is the
/// generated assembly (`cargo asm`); the exact bound is LLVM layout-dependent.
///
/// These figures count the constructor's own **scratch** frame only. The
/// returned `[T; N]` additionally occupies `1×` in the caller's frame (the
/// `sret` buffer the constructor writes into), so a non-niche `T` sees a
/// transient total of up to `4×` (`2–3×` staging plus `1×` result) while the
/// value is being produced. `_copy` remains `1×` scratch, i.e. `2×` total.
///
/// # Panics
///
/// If `succ` panics, the panic propagates; already-produced elements are
/// dropped exactly once via the scratch array's ordinary local drop. This
/// is unconditional — it does not depend on `core::array::from_fn`'s
/// internal panic handling, which has changed across rustc versions.
///
/// # Examples
///
/// ```
/// use array_successors::array_successors;
///
/// let arr = array_successors::<u64, _, 5>(1, |p| p * 2);
/// assert_eq!(arr, [1, 2, 4, 8, 16]);
///
/// // N == 0: the closure is never called, an empty array is returned.
/// let empty: [String; 0] = array_successors(String::new(), |_| unreachable!());
/// assert!(empty.is_empty());
///
/// // Works with non-Copy types, and no cloning is forced on the caller.
/// let arr = array_successors::<Vec<i32>, _, 3>(vec![1], |p| {
///     let mut next = Vec::with_capacity(p.len() + 1);
///     next.extend_from_slice(p);
///     next.push(next.len() as i32);
///     next
/// });
/// assert_eq!(arr, [vec![1], vec![1, 1], vec![1, 1, 2]]);
/// ```
#[must_use]
#[inline]
#[track_caller]
pub fn array_successors<T, F, const N: usize>(first: T, mut succ: F) -> [T; N]
where
    F: FnMut(&T) -> T,
{
    // `cur` is declared *before* the staging array on purpose: locals drop in
    // reverse declaration order, so on an early return or a panic `staged`
    // drops first (slots ascending, `None` slots being no-ops) and the not yet
    // staged `cur` drops last. That makes the documented "the generic
    // constructors drop in slot order" literally true instead of merely
    // count-true. Deferred initialisation costs no codegen: the compiler knows
    // the initialisation state statically on every path that can reach a drop.
    let mut cur;
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    if N > 0 {
        // Relay through a scalar: each slot is written exactly once and never
        // read back, so the step costs no discriminant load/branch. The relay
        // is a plain SSA chain for register-sized `T`.
        cur = first;
        for k in 1..N {
            let next = succ(&cur);
            staged[k - 1] = Some(cur);
            cur = next;
        }
        staged[N - 1] = Some(cur);
    }
    // `unfilled_slot` carries the slot index into its panic message, so a
    // future refactor that breaks the "every slot is Some" invariant produces
    // a targeted panic rather than a mystery.
    // `take` moves each filled slot out in place instead of moving the whole
    // staging array into `map`; the result is built index-for-index. The
    // index-preserving transpose is order-independent: every slot is filled
    // before this runs, so call order cannot change which value lands where.
    //
    // A `staged.map(|slot| …)` transpose (one `map` closure with a counter for
    // the panic index) was measured as an A/B experiment: it is exactly
    // instruction-count-neutral (Callgrind `Ir`, rustc 1.95, opaque `succ`),
    // because LLVM already deletes the dead `None` write-backs. It was not
    // adopted: it buys no codegen and would make the *panic index* depend on
    // `map`'s evaluation order, i.e. trade the crate's stated order
    // independence for nothing. See the README's "deliberately not done".
    core::array::from_fn(|k| match staged[k].take() {
        Some(value) => value,
        None => unfilled_slot(k),
    })
}

/// Build a `[T; N]` whose **first** element is derived from a seed.
///
/// This is the shape of the original forum question: `res[0] = foo(&y)` and
/// `res[i] = foo(&res[i-1])`. `first` is called once with `&seed`, then `succ`
/// takes over for the remaining `N - 1` elements — exactly N generator calls in
/// total, with no extra seed step to discard.
///
/// For `N == 0` neither closure is called and `seed` is simply dropped.
///
/// Like [`array_successors`], the construction is **order-independent** and
/// panic-safe via the scratch array's ordinary drop.
///
/// # Stack usage
///
/// Same as [`array_successors`].
///
/// # Panics
///
/// If `first` or `succ` panic, the panic propagates; already-produced
/// elements are dropped exactly once via the scratch array's ordinary drop.
///
/// # Examples
///
/// ```
/// use array_successors::array_successors_with;
///
/// let y = 1i32;
/// let res: [i32; 5] = array_successors_with(y, |seed| seed * 10, |p| p + 1);
/// assert_eq!(res, [10, 11, 12, 13, 14]);
///
/// // N == 0: `first` is never called.
/// let empty: [i32; 0] = array_successors_with(7, |_| unreachable!(), |p| p + 1);
/// assert!(empty.is_empty());
///
/// // The seed can be a non-Copy type; it is borrowed, not cloned.
/// let y: Vec<f64> = vec![1.0, 2.0];
/// let res: [Vec<f64>; 3] = array_successors_with(
///     y,
///     |seed| seed.to_vec(),
///     |prev| prev.to_vec(),
/// );
/// assert_eq!(res[0], vec![1.0, 2.0]);
/// assert_eq!(res.len(), 3);
/// ```
#[must_use]
#[inline]
#[track_caller]
pub fn array_successors_with<S, T, F, G, const N: usize>(seed: S, first: F, mut succ: G) -> [T; N]
where
    F: FnOnce(&S) -> T,
    G: FnMut(&T) -> T,
{
    // `cur` before `staged`: see `array_successors` (reverse declaration order
    // gives slot-order drops on the unwind path).
    let mut cur;
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    if N > 0 {
        // Relay through a scalar; see `array_successors`.
        cur = first(&seed);
        for k in 1..N {
            let next = succ(&cur);
            staged[k - 1] = Some(cur);
            cur = next;
        }
        staged[N - 1] = Some(cur);
    }
    // `take` moves each filled slot out in place; `from_fn` builds the result
    // index-for-index. The transpose is order-independent because every slot
    // is filled before it starts, and the panic names the offending slot.
    core::array::from_fn(|k| match staged[k].take() {
        Some(value) => value,
        None => unfilled_slot(k),
    })
}

/// Fallible counterpart of [`array_successors`].
///
/// `succ` returns `Option<T>`; if it ever yields `None`, construction aborts
/// and the whole call returns `None`. On success it returns `Some([T; N])`.
/// The closure is called **at most `N - 1` times** and is **not called again
/// after a failure** — the early exit is unconditional, not a post-hoc scan.
///
/// Order independent like every constructor in this crate.
///
/// # Stack usage
///
/// Same as [`array_successors`]: the scratch array holds one `Option<T>` per
/// element; peak is 1× for niche `T` and 2–3× for non-niche `T`.
///
/// # Panics
///
/// If `succ` panics, the panic propagates; already-produced elements are
/// dropped exactly once via the scratch array's ordinary local drop.
///
/// # Examples
///
/// ```
/// use array_successors::try_array_successors;
///
/// let ok = try_array_successors::<i32, _, 3>(10, |p| Some(p - 1));
/// assert_eq!(ok, Some([10, 9, 8]));
///
/// // Abort while producing the fourth element.
/// let aborted = try_array_successors::<i32, _, 5>(1, |p| {
///     if *p >= 3 { None } else { Some(p + 1) }
/// });
/// assert_eq!(aborted, None);
///
/// // N == 1: `succ` is never called.
/// let single: Option<[i32; 1]> = try_array_successors(42, |_| unreachable!());
/// assert_eq!(single, Some([42]));
///
/// // N == 0 succeeds trivially without calling the closure.
/// let empty: Option<[String; 0]> = try_array_successors(String::new(), |_| None);
/// assert_eq!(empty, Some([]));
/// ```
#[must_use]
#[inline]
#[track_caller]
pub fn try_array_successors<T, F, const N: usize>(first: T, mut succ: F) -> Option<[T; N]>
where
    F: FnMut(&T) -> Option<T>,
{
    // `cur` before `staged`: see `array_successors` (reverse declaration order
    // gives slot-order drops on both the early-`None` and panic paths).
    let mut cur;
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    if N > 0 {
        // Relay through a scalar; see `array_successors`. On the first `None`
        // the staged elements and `cur` are dropped by ordinary local drops:
        // each already-produced element exactly once.
        cur = first;
        for k in 1..N {
            let next = succ(&cur)?;
            staged[k - 1] = Some(cur);
            cur = next;
        }
        staged[N - 1] = Some(cur);
    }
    // `take` moves each filled slot out in place; `from_fn` builds the result
    // index-for-index (see `array_successors`).
    Some(core::array::from_fn(|k| match staged[k].take() {
        Some(value) => value,
        None => unfilled_slot(k),
    }))
}

/// Build a `[T; N]` by repeatedly applying `f` to a mutable state.
///
/// The state-machine constructor: instead of threading the previous *output*, you
/// thread an arbitrary *state* `S`. On each step `f` receives `&mut S`, produces
/// the next output `T`, and may mutate the state in place. This is the
/// fixed-size-array analogue of
/// [`std::iter::from_fn`](https://doc.rust-lang.org/std/iter/fn.from_fn.html).
///
/// The construction fills the scratch array sequentially, so it is
/// **order-independent** and does not rely on
/// [`core::array::from_fn`](https://doc.rust-lang.org/core/array/fn.from_fn.html)'s
/// index order.
///
/// For `N == 0` the closure is never called and an empty array is returned.
///
/// # Stack usage
///
/// Same as [`array_successors`]: peak is 1× for niche `T` and 2–3× for
/// non-niche `T`.
///
/// # Panics
///
/// If `f` panics, the panic propagates; already-produced elements are dropped
/// exactly once via the scratch array's ordinary local drop.
///
/// # Examples
///
/// ```
/// use array_successors::array_unfold;
///
/// // Running counter.
/// let sums = array_unfold(0, |acc| {
///     *acc += 1;
///     *acc
/// });
/// assert_eq!(sums, [1, 2, 3, 4]);
///
/// // N == 0 never calls the closure.
/// let empty: [u8; 0] = array_unfold(999i32, |_| unreachable!());
/// assert!(empty.is_empty());
/// ```
#[must_use]
#[inline]
#[track_caller]
pub fn array_unfold<T, S, F, const N: usize>(mut state: S, mut f: F) -> [T; N]
where
    F: FnMut(&mut S) -> T,
{
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    for slot in &mut staged {
        *slot = Some(f(&mut state));
    }
    // `take` moves each filled slot out in place; `from_fn` builds the result
    // index-for-index. The transpose is order-independent because every slot
    // is filled before it starts, and the panic names the offending slot.
    core::array::from_fn(|k| match staged[k].take() {
        Some(value) => value,
        None => unfilled_slot(k),
    })
}

/// Fallible counterpart of [`array_unfold`].
///
/// `f` returns `Option<T>`; on the first `None` the whole call returns `None`
/// and `f` is **not invoked again**. The early exit is unconditional.
///
/// For `N == 0` the closure is never called and `Some([])` is returned.
///
/// Order independent like every constructor in this crate.
///
/// # Stack usage
///
/// Same as [`array_successors`]: peak is 1× for niche `T` and 2–3× for
/// non-niche `T`.
///
/// # Panics
///
/// If `f` panics, the panic propagates; already-produced elements are dropped
/// exactly once via the scratch array's ordinary local drop.
///
/// # Examples
///
/// ```
/// use array_successors::try_array_unfold;
///
/// let ok: Option<[i32; 4]> = try_array_unfold(0, |acc| {
///     *acc += 1;
///     Some(*acc)
/// });
/// assert_eq!(ok, Some([1, 2, 3, 4]));
///
/// let aborted: Option<[i32; 5]> = try_array_unfold(0, |acc| {
///     *acc += 1;
///     if *acc > 3 { None } else { Some(*acc) }
/// });
/// assert_eq!(aborted, None);
///
/// // N == 0 succeeds trivially without calling the closure.
/// let empty: Option<[String; 0]> = try_array_unfold(String::new(), |_| None);
/// assert_eq!(empty, Some([]));
/// ```
#[must_use]
#[inline]
#[track_caller]
pub fn try_array_unfold<T, S, F, const N: usize>(mut state: S, mut f: F) -> Option<[T; N]>
where
    F: FnMut(&mut S) -> Option<T>,
{
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    for slot in &mut staged {
        *slot = Some(f(&mut state)?);
    }
    // `take` moves each filled slot out in place; `from_fn` builds the result
    // index-for-index (see `array_successors`).
    Some(core::array::from_fn(|k| match staged[k].take() {
        Some(value) => value,
        None => unfilled_slot(k),
    }))
}

/// Fallible counterpart of [`array_successors_with`]: the first element is
/// derived from a seed by `first` (an infallible `FnOnce`), the rest by the
/// fallible `succ`.
///
/// `first` is called exactly once (never, when `N == 0`), `succ` at most
/// `N - 1` times, and neither is called again after `succ` returns `None`.
/// For `N == 0`, `first` is not called and `Some([])` is returned.
/// Order independent, like every constructor in this crate.
///
/// # Stack usage
///
/// Same as [`array_successors`]: peak is 1× for niche `T` and 2–3× for
/// non-niche `T`.
///
/// # Panics
///
/// If `first` or `succ` panics, the panic propagates; already-produced
/// elements are dropped exactly once via the scratch array's ordinary local
/// drop.
///
/// # Examples
///
/// ```
/// use array_successors::try_array_successors_with;
///
/// let ok: Option<[i32; 4]> =
///     try_array_successors_with(1, |s| s * 10, |p| Some(p + 1));
/// assert_eq!(ok, Some([10, 11, 12, 13]));
///
/// // N == 0: `first` is never called.
/// let empty: Option<[i32; 0]> = try_array_successors_with(7, |_| 0, |_| None);
/// assert_eq!(empty, Some([]));
/// ```
#[must_use]
#[inline]
#[track_caller]
pub fn try_array_successors_with<S, T, F, G, const N: usize>(
    seed: S,
    first: F,
    mut succ: G,
) -> Option<[T; N]>
where
    F: FnOnce(&S) -> T,
    G: FnMut(&T) -> Option<T>,
{
    // `cur` before `staged`: see `array_successors` (reverse declaration order
    // gives slot-order drops on both the early-`None` and panic paths).
    let mut cur;
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    // For N == 0 the loop below runs zero times; `first` is never called,
    // which is the documented behaviour.
    if N > 0 {
        // Relay through a scalar; see `array_successors`.
        cur = first(&seed);
        for k in 1..N {
            let next = succ(&cur)?;
            staged[k - 1] = Some(cur);
            cur = next;
        }
        staged[N - 1] = Some(cur);
    }
    // `take` moves each filled slot out in place; `from_fn` builds the result
    // index-for-index (see `array_successors`).
    Some(core::array::from_fn(|k| match staged[k].take() {
        Some(value) => value,
        None => unfilled_slot(k),
    }))
}

/// `T: Copy`-specialized counterpart of [`array_successors`].
///
/// When `T: Copy`, the `Option<T>` staging layer is unnecessary: a plain
/// `[T; N]` can be filled directly with a single initialisation
/// (`[first; N]`) plus a relay loop that passes the previous element to
/// `succ` **by value**. This is **unconditionally 1× stack** (no `Option`
/// discriminant, no `map(Option::unwrap)` transpose) and avoids the per-step
/// niche/discriminant load the general path does.
///
/// Relaying by value (rather than `&arr[k-1]`) keeps a pointer into `arr` from
/// escaping into an opaque `succ`, and is more ergonomic for `Copy` types.
/// It does **not** currently change the store count: `[first; N]` lowers to a
/// bulk fill, so with an opaque `succ` the dead pre-stores survive and the
/// array still costs `2N - 1` stores. When `succ` inlines, LLVM typically
/// removes the dead pre-stores, leaving `N` stores. Reaching `N` with an
/// opaque `succ` would need a macro-unrolled literal-`N` chain or `unsafe`;
/// see the README's "What was deliberately not done".
///
/// The closure is called exactly `N - 1` times (zero for `N <= 1`); for
/// `N == 0`, no closure is called and an empty array is returned.
///
/// # When to use
///
/// Prefer this over [`array_successors`] whenever `T: Copy` — which covers
/// the dominant real-world cases (`u8`…`u64`, `i8`…`i64`, `f32`/`f64`,
/// `bool`, `char`, small `#[derive(Copy)]` structs and `[T; M]` arrays).
/// For non-`Copy` `T` use the general constructor.
///
/// # Panics
///
/// If `succ` panics, the panic propagates; the partially filled array is
/// dropped (no leak, no double-free).
///
/// # Examples
///
/// ```
/// use array_successors::array_successors_copy;
///
/// let arr = array_successors_copy(1u64, |p| p * 2);
/// assert_eq!(arr, [1, 2, 4, 8]);
/// ```
#[must_use]
#[inline]
#[track_caller]
pub fn array_successors_copy<T, F, const N: usize>(first: T, mut succ: F) -> [T; N]
where
    T: Copy,
    F: FnMut(T) -> T,
{
    let mut arr = [first; N];
    let mut prev = first;
    for slot in arr.iter_mut().skip(1) {
        prev = succ(prev);
        *slot = prev;
    }
    arr
}

/// `T: Copy`-specialized counterpart of [`array_successors_with`].
///
/// Unconditionally 1× stack; see [`array_successors_copy`] for the rationale
/// and when to use it.
///
/// # Panics
///
/// If `first` or `succ` panics, the panic propagates; the partially filled
/// array is dropped.
///
/// # Examples
///
/// ```
/// use array_successors::array_successors_with_copy;
///
/// let res: [i32; 4] = array_successors_with_copy(1, |s| s * 10, |p| p + 1);
/// assert_eq!(res, [10, 11, 12, 13]);
/// ```
#[must_use]
#[inline]
#[track_caller]
pub fn array_successors_with_copy<S, T, F, G, const N: usize>(
    seed: S,
    first: F,
    mut succ: G,
) -> [T; N]
where
    T: Copy,
    F: FnOnce(&S) -> T,
    G: FnMut(T) -> T,
{
    if N == 0 {
        // `[T; 0]` is ZST; `from_fn` never calls the closure.
        return core::array::from_fn(|_| unreachable!());
    }
    let first = first(&seed);
    let mut arr = [first; N];
    let mut prev = first;
    for slot in arr.iter_mut().skip(1) {
        prev = succ(prev);
        *slot = prev;
    }
    arr
}

/// `T: Copy`-specialized counterpart of [`array_unfold`].
///
/// Unconditionally 1× stack; see [`array_successors_copy`] for the rationale.
///
/// `f` is called **exactly `N` times** — and **zero times for `N == 0`**, which
/// is checked before the first call.
///
/// # Panics
///
/// If `f` panics, the panic propagates; the partially filled array is
/// dropped.
///
/// # Examples
///
/// ```
/// use array_successors::array_unfold_copy;
///
/// let sums = array_unfold_copy(0u32, |acc| { *acc += 1; *acc });
/// assert_eq!(sums, [1, 2, 3, 4]);
/// ```
#[must_use]
#[inline]
#[track_caller]
pub fn array_unfold_copy<T, S, F, const N: usize>(mut state: S, mut f: F) -> [T; N]
where
    T: Copy,
    F: FnMut(&mut S) -> T,
{
    if N == 0 {
        // `f` is a closure and must not be called for `N == 0` — every other
        // constructor in this crate guarantees zero closure calls, and the
        // README states it. See `try_array_successors_with_copy` for why the
        // `from_fn` idiom is the only way to write `[T; 0]` under a generic
        // `N`.
        return core::array::from_fn(|_| unreachable!());
    }
    // Safe: the first value is produced once, then used to initialise the
    // whole array (a single `T: Copy` store replicated N times — the same
    // primitive as `[v; N]`), then overwritten slot by slot. No
    // `unsafe`, no `MaybeUninit`.
    let seed = f(&mut state);
    let mut arr = [seed; N];
    for slot in &mut arr[1..] {
        *slot = f(&mut state);
    }
    arr
}

/// `T: Copy`-specialized fallible counterpart of [`try_array_successors`].
///
/// Unconditionally 1× stack with early exit on the first `None`; see
/// [`array_successors_copy`] for the rationale.
///
/// `succ` is called **at most `N - 1` times** (zero for `N <= 1`) and is **not
/// called again** once it returns `None`.
///
/// # Cost of an early exit
///
/// The `[first; N]` bulk fill happens **before** the first fallible call, so a
/// failure at step 1 still pays for `N` element stores; a failure at step `k`
/// pays the fill plus `k - 1` overwritten slots. This is the price of 1× stack
/// in safe Rust: a partially initialised `[T; N]` may not exist (it would have
/// to be dropped), so the alternatives are a `MaybeUninit` + drop-guard design
/// (`unsafe`, which this crate forbids) or scalar locals (which need a literal
/// `N`). For a wide `Copy` payload with a high failure rate, the literal-`N`
/// macro is pay-as-you-go:
/// [`try_array_successors_static!`](crate::try_array_successors_static).
///
/// # Panics
///
/// If `succ` panics, the panic propagates; the partially filled array is
/// dropped.
///
/// # Examples
///
/// ```
/// use array_successors::try_array_successors_copy;
///
/// let ok: Option<[i32; 4]> = try_array_successors_copy(1, |p| Some(p + 1));
/// assert_eq!(ok, Some([1, 2, 3, 4]));
/// ```
#[must_use]
#[inline]
#[track_caller]
pub fn try_array_successors_copy<T, F, const N: usize>(first: T, mut succ: F) -> Option<[T; N]>
where
    T: Copy,
    F: FnMut(T) -> Option<T>,
{
    // `[first; N]` is a single `T: Copy` store replicated `N` times: no
    // `unsafe`, no uninitialised (or otherwise invalid) `T` is ever created.
    // For `N == 0` it is empty and `succ` is never called, so no guard is
    // needed here.
    let mut arr = [first; N];
    let mut prev = first;
    for slot in arr.iter_mut().skip(1) {
        prev = succ(prev)?;
        *slot = prev;
    }
    Some(arr)
}

/// `T: Copy`-specialized fallible counterpart of [`try_array_successors_with`].
///
/// Unconditionally 1× stack with early exit; see [`array_successors_copy`]
/// for the rationale.
///
/// `first` is called **exactly once** (never for `N == 0`), `succ` **at most
/// `N - 1` times**, and neither is called again after `succ` returns `None`.
///
/// # Cost of an early exit
///
/// Same asymmetry as [`try_array_successors_copy`]: `first` runs once, then
/// `[first; N]` is bulk-filled, and only then does the first fallible `succ`
/// call happen — so an immediate `None` still costs the whole fill. The
/// literal-`N` macro [`try_array_successors_with_static!`](crate::try_array_successors_with_static)
/// avoids that by unrolling instead of pre-filling.
///
/// # Panics
///
/// If `first` or `succ` panics, the panic propagates; the partially filled
/// array is dropped.
///
/// # Examples
///
/// ```
/// use array_successors::try_array_successors_with_copy;
///
/// let ok: Option<[i32; 4]> =
///     try_array_successors_with_copy(1, |s| s * 10, |p| Some(p + 1));
/// assert_eq!(ok, Some([10, 11, 12, 13]));
/// ```
#[must_use]
#[inline]
#[track_caller]
pub fn try_array_successors_with_copy<S, T, F, G, const N: usize>(
    seed: S,
    first: F,
    mut succ: G,
) -> Option<[T; N]>
where
    T: Copy,
    F: FnOnce(&S) -> T,
    G: FnMut(T) -> Option<T>,
{
    if N == 0 {
        // `first` is a closure, so it must not run. `[T; 0]` cannot be written
        // as a literal `[]` under a generic `N` (length mismatch), hence the
        // `from_fn` idiom: `from_fn` never invokes the closure for `N == 0`,
        // so the `unreachable!()` is genuinely unreachable.
        return Some(core::array::from_fn(|_| unreachable!()));
    }
    let first = first(&seed);
    let mut arr = [first; N];
    let mut prev = first;
    for slot in arr.iter_mut().skip(1) {
        prev = succ(prev)?;
        *slot = prev;
    }
    Some(arr)
}

/// `T: Copy`-specialized fallible counterpart of [`try_array_unfold`].
///
/// Unconditionally 1× stack with early exit; see [`array_successors_copy`]
/// for the rationale.
///
/// `f` is called **at most `N` times** (zero for `N == 0`) and is **not called
/// again** once it returns `None`.
///
/// # Cost of an early exit
///
/// Unlike [`try_array_successors_copy`], the first call is already fail-fast:
/// `[f(&mut state)?; N]` evaluates `f` **before** the bulk fill, so a `None`
/// there costs nothing. A failure at step `k > 1` does pay the fill plus
/// `k - 1` overwritten slots — the same safe-Rust floor, since a partially
/// initialised `[T; N]` cannot exist. The literal-`N` macro
/// [`try_array_unfold_static!`](crate::try_array_unfold_static) is
/// pay-as-you-go.
///
/// # Panics
///
/// If `f` panics, the panic propagates; the partially filled array is
/// dropped.
///
/// # Examples
///
/// ```
/// use array_successors::try_array_unfold_copy;
///
/// let ok: Option<[i32; 4]> = try_array_unfold_copy(0, |acc| {
///     *acc += 1;
///     Some(*acc)
/// });
/// assert_eq!(ok, Some([1, 2, 3, 4]));
/// ```
#[must_use]
#[inline]
#[track_caller]
pub fn try_array_unfold_copy<T, S, F, const N: usize>(mut state: S, mut f: F) -> Option<[T; N]>
where
    T: Copy,
    F: FnMut(&mut S) -> Option<T>,
{
    if N == 0 {
        // `f` is a closure, so it must not run. See
        // `try_array_successors_with_copy` for why the `from_fn` idiom is the
        // only way to write `[T; 0]` under a generic `N`.
        return Some(core::array::from_fn(|_| unreachable!()));
    }
    let mut arr = [f(&mut state)?; N];
    for slot in &mut arr[1..] {
        *slot = f(&mut state)?;
    }
    Some(arr)
}

#[cfg(test)]
mod unit;
