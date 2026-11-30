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
//! * `itertools::iterate(seed, f).skip(1).take(N)...` calls your generator
//!   **N+1** times for the seed-derived shape (the seed is produced then
//!   discarded); for the `array_successors` shape it is N−1 calls, identical
//!   to this crate.
//!
//! This crate fills that gap. It builds the array **on the stack** with
//! **no redundant generator calls**, performs **zero heap allocations**,
//! requires **no `Clone` / `Copy` bound**, and is fully **`no_std`** and
//! **`unsafe`-free**. Every constructor — including the infallible pair —
//! is built on the same safe staging pattern: a plain
//! `[Option<T>; N]` scratch array, filled sequentially, unwrapped into the
//! result. On any panic or early exit, the scratch array is dropped by
//! ordinary local-variable semantics, so **already-produced elements are
//! dropped exactly once** regardless of toolchain version.
//!
//! # The core idea
//!
//! Threading the previous element through a plain `Option<T>` slot via
//! [`Option::take`](https://doc.rust-lang.org/core/option/enum.Option.html#method.take)
//! is what lets each element depend on the previous one without `clone`,
//! `unsafe`, or an intermediate allocation. All six constructors implement
//! this on a sequential, index-order-independent scratch loop:
//!
//! * The infallible pair ([`array_successors`], [`array_successors_with`])
//!   fills a `[Option<T>; N]` slot by slot — the `Option` discriminant is
//!   what makes the relay safe, and the loop structure means there is no
//!   dependence on [`core::array::from_fn`](https://doc.rust-lang.org/core/array/fn.from_fn.html)'s
//!   index order at all.
//! * The `try_*` family fills the same scratch array but **exits early** on
//!   the first `None`, and no dead calls follow a failure.
//!
//! No raw pointers, no `MaybeUninit`, no `unsafe`.
//!
//! Note the deliberate cost: the scratch array doubles stack usage for
//! non-niche `T` (see the `# Stack usage` sections on individual functions).
//! For niche types (`Vec`, `String`, references, `NonZero*`, `Option`
//! payloads) the `Option` costs nothing extra.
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
#![forbid(unsafe_code)]
#![deny(missing_docs)]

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
/// The scratch array holds one `Option<T>` per element, so peak stack usage
/// is up to `2 * size_of::<T>() * N` for non-niche types (e.g. `N = 4096` of
/// `u64` costs 64 KiB instead of 32 KiB). For niche types (`Vec`, `String`,
/// references, `NonZero*`, `Option` payloads) the `Option` costs nothing
/// extra.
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
#[track_caller]
pub fn array_successors<T, F, const N: usize>(first: T, mut succ: F) -> [T; N]
where
    F: FnMut(&T) -> T,
{
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    if N > 0 {
        staged[0] = Some(first);
        for k in 1..N {
            // `staged[k - 1]` holds the previous value; the borrow ends
            // before the write to `staged[k]` (NLL).
            staged[k] = Some(succ(staged[k - 1].as_ref().unwrap()));
        }
    }
    staged.map(Option::unwrap)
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
#[track_caller]
pub fn array_successors_with<S, T, F, G, const N: usize>(seed: S, first: F, mut succ: G) -> [T; N]
where
    F: FnOnce(&S) -> T,
    G: FnMut(&T) -> T,
{
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    if N > 0 {
        staged[0] = Some(first(&seed));
        for k in 1..N {
            staged[k] = Some(succ(staged[k - 1].as_ref().unwrap()));
        }
    }
    staged.map(Option::unwrap)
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
/// element.
///
/// # Panics
///
/// If `succ` panics, the panic propagates; already-produced elements are
/// dropped exactly once via the scratch array's ordinary drop.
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
#[track_caller]
pub fn try_array_successors<T, F, const N: usize>(first: T, mut succ: F) -> Option<[T; N]>
where
    F: FnMut(&T) -> Option<T>,
{
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    if N > 0 {
        staged[0] = Some(first);
        for k in 1..N {
            staged[k] = Some(succ(staged[k - 1].as_ref().unwrap())?);
        }
    }
    Some(staged.map(Option::unwrap))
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
/// # Stack usage
///
/// Same as [`array_successors`].
///
/// # Panics
///
/// If `f` panics, the panic propagates; already-produced elements are dropped
/// exactly once via the scratch array's ordinary drop.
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
#[track_caller]
pub fn array_unfold<T, S, F, const N: usize>(mut state: S, mut f: F) -> [T; N]
where
    F: FnMut(&mut S) -> T,
{
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    for slot in &mut staged {
        *slot = Some(f(&mut state));
    }
    staged.map(Option::unwrap)
}

/// Fallible counterpart of [`array_unfold`].
///
/// `f` returns `Option<T>`; on the first `None` the whole call returns `None`
/// and `f` is **not invoked again**. The early exit is unconditional.
///
/// Order independent like every constructor in this crate.
///
/// # Stack usage
///
/// Same as [`array_successors`].
///
/// # Panics
///
/// If `f` panics, the panic propagates; already-produced elements are dropped
/// exactly once via the scratch array's ordinary drop.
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
#[track_caller]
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

/// Fallible counterpart of [`array_successors_with`]: the first element is
/// derived from a seed by `first` (an infallible `FnOnce`), the rest by the
/// fallible `succ`.
///
/// `first` is called exactly once (never, when `N == 0`), `succ` at most
/// `N - 1` times, and neither is called again after `succ` returns `None`.
/// Order independent, like every constructor in this crate.
///
/// # Stack usage
///
/// Same as [`array_successors`].
///
/// # Panics
///
/// If `first` or `succ` panics, the panic propagates; already-produced
/// elements are dropped exactly once via the scratch array's ordinary drop.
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
    let mut staged: [Option<T>; N] = core::array::from_fn(|_| None);
    // For N == 0 the loop below runs zero times; `first` is never called,
    // which is the documented behaviour.
    if N > 0 {
        staged[0] = Some(first(&seed));
        for k in 1..N {
            staged[k] = Some(succ(staged[k - 1].as_ref().unwrap())?);
        }
    }
    Some(staged.map(Option::unwrap))
}

#[cfg(test)]
#[path = "unit.rs"]
mod unit;
