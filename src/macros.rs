//! Literal-`N` macro-unrolled constructors.
//!
//! The generic constructors (`array_successors` and siblings) thread the
//! previous element through a `[Option<T>; N]` staging array because a generic
//! `N` cannot be unrolled at compile time. When `N` *is* a literal, the whole
//! relay can be written out as an explicit chain of locals:
//!
//! ```text
//! let v0 = first;
//! let v1 = succ(&v0);
//! …
//! [v0, v1, …]
//! ```
//!
//! That shape is Pareto-better than every generic constructor on three axes:
//!
//! * **Stack**: `N` locals are stack-coloured as the aggregate literal moves
//!   each one into the caller's `sret` buffer, so the peak is ~1× the result
//!   (plus that buffer) *even for non-`Copy` payloads* — the generic general
//!   path needs 2–3× staging for non-niche `T`.
//! * **Checks**: no `Option` discriminant is ever tested.
//! * **Stores**: one store per element, versus `2N - 1` for the `_copy` family
//!   under an opaque `succ` (`[value; N]` bulk fill plus overwrites).
//!
//! The machinery below is ordinary `macro_rules!`: everything the chain binds
//! is a plain local, so the crate stays `#![forbid(unsafe_code)]`.
//!
//! # Mechanism (internal)
//!
//! `N` is a literal, so the chain needs exactly `N` distinct bindings. Those
//! names come from one fixed list (`v0 … v31`) spliced in by
//! [`__as_begin!`](crate::__as_begin), and the chain consumes one name per step. The step count is
//! decremented by [`__as_dec!`](crate::__as_dec) — a table exists because `macro_rules!` cannot
//! do arithmetic, and a decremented *literal* has to be written back as a
//! token for the next match to dispatch on it.
//!
//! All four helpers are `#[doc(hidden)]`; only the six public macros at the
//! bottom of this file are API.

/// The crate's single "bad `N`" diagnostic.
///
/// Every `*_static!` misuse funnels through here so the message cannot drift
/// between the decrement table and the public macros' own argument parsing.
/// `0..=32`, not `1..=32`: `0` is accepted by every macro (each has an explicit
/// `0` arm), so `0` never reaches this diagnostic — but the bound it quotes must
/// match the documented range.
#[doc(hidden)]
#[macro_export]
macro_rules! __as_bad_n {
    () => {
        compile_error!(
            "array-successors: the unrolled constructors need a literal `N` in `0..=32`; \
             use the generic constructor for any other length"
        )
    };
}

/// Decrements the unrolled-element budget and re-enters the chain.
///
/// `macro_rules!` has no arithmetic, so the decrement is a table: the arm
/// writes the next-lower *literal token*, which is what lets
/// [`__as_step!`](crate::__as_step)'s base-case arm (`0`) dispatch on it. The final arm turns a
/// non-literal `N` (a `const`, say — or an out-of-range literal) into an
/// actionable error.
#[doc(hidden)]
#[macro_export]
macro_rules! __as_dec {
    (1, $($rest:tt)*) => { $crate::__as_step!(0, $($rest)*) };
    (2, $($rest:tt)*) => { $crate::__as_step!(1, $($rest)*) };
    (3, $($rest:tt)*) => { $crate::__as_step!(2, $($rest)*) };
    (4, $($rest:tt)*) => { $crate::__as_step!(3, $($rest)*) };
    (5, $($rest:tt)*) => { $crate::__as_step!(4, $($rest)*) };
    (6, $($rest:tt)*) => { $crate::__as_step!(5, $($rest)*) };
    (7, $($rest:tt)*) => { $crate::__as_step!(6, $($rest)*) };
    (8, $($rest:tt)*) => { $crate::__as_step!(7, $($rest)*) };
    (9, $($rest:tt)*) => { $crate::__as_step!(8, $($rest)*) };
    (10, $($rest:tt)*) => { $crate::__as_step!(9, $($rest)*) };
    (11, $($rest:tt)*) => { $crate::__as_step!(10, $($rest)*) };
    (12, $($rest:tt)*) => { $crate::__as_step!(11, $($rest)*) };
    (13, $($rest:tt)*) => { $crate::__as_step!(12, $($rest)*) };
    (14, $($rest:tt)*) => { $crate::__as_step!(13, $($rest)*) };
    (15, $($rest:tt)*) => { $crate::__as_step!(14, $($rest)*) };
    (16, $($rest:tt)*) => { $crate::__as_step!(15, $($rest)*) };
    (17, $($rest:tt)*) => { $crate::__as_step!(16, $($rest)*) };
    (18, $($rest:tt)*) => { $crate::__as_step!(17, $($rest)*) };
    (19, $($rest:tt)*) => { $crate::__as_step!(18, $($rest)*) };
    (20, $($rest:tt)*) => { $crate::__as_step!(19, $($rest)*) };
    (21, $($rest:tt)*) => { $crate::__as_step!(20, $($rest)*) };
    (22, $($rest:tt)*) => { $crate::__as_step!(21, $($rest)*) };
    (23, $($rest:tt)*) => { $crate::__as_step!(22, $($rest)*) };
    (24, $($rest:tt)*) => { $crate::__as_step!(23, $($rest)*) };
    (25, $($rest:tt)*) => { $crate::__as_step!(24, $($rest)*) };
    (26, $($rest:tt)*) => { $crate::__as_step!(25, $($rest)*) };
    (27, $($rest:tt)*) => { $crate::__as_step!(26, $($rest)*) };
    (28, $($rest:tt)*) => { $crate::__as_step!(27, $($rest)*) };
    (29, $($rest:tt)*) => { $crate::__as_step!(28, $($rest)*) };
    (30, $($rest:tt)*) => { $crate::__as_step!(29, $($rest)*) };
    (31, $($rest:tt)*) => { $crate::__as_step!(30, $($rest)*) };
    (32, $($rest:tt)*) => { $crate::__as_step!(31, $($rest)*) };
    ($n:tt, $($rest:tt)*) => {
        $crate::__as_bad_n!()
    };
}

/// Splices in the fixed binding list and hands off to [`__as_init!`](crate::__as_init).
///
/// The list is the one place the `N` binding names exist: each step consumes
/// the next name from the front, so no name is ever created twice and the list
/// is written exactly once. `32` names means the unrolled constructors support
/// `N <= 32`; longer arrays use the generic constructors.
#[doc(hidden)]
#[macro_export]
macro_rules! __as_begin {
    ($shape:tt, $n:tt, $($args:tt)*) => {
        $crate::__as_init!(
            $shape, $n, $($args)*,
            [v0 v1 v2 v3 v4 v5 v6 v7 v8 v9 v10 v11 v12 v13 v14 v15
             v16 v17 v18 v19 v20 v21 v22 v23 v24 v25 v26 v27 v28 v29 v30 v31]
        )
    };
}

/// Binds the first element (and the relay closure / state machine) for one of
/// the six shapes, then enters the chain with `N - 1` elements left.
///
/// The fresh identities that later steps must reuse (`_as_succ`, `_as_f`,
/// `_as_state`, `_as_seed`) are introduced here and passed down as *matched
/// identifier fragments*, which is what preserves their hygiene across macro
/// recursion.
#[doc(hidden)]
#[macro_export]
macro_rules! __as_init {
    // `array_successors_static!`
    (succ, $n:tt, $first:expr, $succ:expr, [$v0:ident $($ids:ident)*]) => {{
        let $v0 = $first;
        #[allow(unused_mut)]
        let mut _as_succ = $succ;
        $crate::__as_dec!($n, succ, [], $v0, _as_succ, [$($ids)*])
    }};

    // `array_successors_with_static!`
    (succ_with, $n:tt, $seed:expr, $first:expr, $succ:expr, [$v0:ident $($ids:ident)*]) => {{
        let _as_seed = $seed;
        let $v0 = $first(&_as_seed);
        #[allow(unused_mut)]
        let mut _as_succ = $succ;
        $crate::__as_dec!($n, succ, [], $v0, _as_succ, [$($ids)*])
    }};

    // `array_unfold_static!`
    (unfold, $n:tt, $state:expr, $f:expr, [$v0:ident $($ids:ident)*]) => {{
        #[allow(unused_mut)]
        let mut _as_state = $state;
        #[allow(unused_mut)]
        let mut _as_f = $f;
        let $v0 = _as_f(&mut _as_state);
        $crate::__as_dec!($n, unfold, [], $v0, _as_state, _as_f, [$($ids)*])
    }};

    // `try_array_successors_static!`: the `?` in the step arms must return from
    // something, so the whole chain lives in an immediately-invoked closure
    // whose `Option` return type is fixed by the base arm's `Some([...])`.
    (try_succ, $n:tt, $first:expr, $succ:expr, [$v0:ident $($ids:ident)*]) => {{
        // A labelled block (`'a: { break 'a None }`) would be the natural early
        // exit, but it needs Rust 1.65 and this crate's MSRV is 1.63; an
        // immediately-invoked closure gives `?` a function to return from.
        #[allow(clippy::redundant_closure_call)]
        let __as_result = (|| {
            let $v0 = $first;
            #[allow(unused_mut)]
            let mut _as_succ = $succ;
            $crate::__as_dec!($n, try_succ, [], $v0, _as_succ, [$($ids)*])
        })();
        __as_result
    }};

    // `try_array_successors_with_static!`
    (try_succ_with, $n:tt, $seed:expr, $first:expr, $succ:expr, [$v0:ident $($ids:ident)*]) => {{
        #[allow(clippy::redundant_closure_call)]
        let __as_result = (|| {
            let _as_seed = $seed;
            let $v0 = $first(&_as_seed);
            #[allow(unused_mut)]
            let mut _as_succ = $succ;
            $crate::__as_dec!($n, try_succ, [], $v0, _as_succ, [$($ids)*])
        })();
        __as_result
    }};

    // `try_array_unfold_static!`
    (try_unfold, $n:tt, $state:expr, $f:expr, [$v0:ident $($ids:ident)*]) => {{
        #[allow(clippy::redundant_closure_call)]
        let __as_result = (|| {
            #[allow(unused_mut)]
            let mut _as_state = $state;
            #[allow(unused_mut)]
            let mut _as_f = $f;
            let $v0 = _as_f(&mut _as_state)?;
            $crate::__as_dec!($n, try_unfold, [], $v0, _as_state, _as_f, [$($ids)*])
        })();
        __as_result
    }};
}

/// One step of the chain, or its base case.
///
/// Each expansion is nested inside the previous one's block, so every `let`
/// stays in scope for the final aggregate literal while its own block ends
/// right after the value has been moved into that literal — which is what lets
/// stack colouring reuse the slot. Base arms (`0`) must precede the general
/// arms because a count of `0` also matches `$n:tt`.
#[doc(hidden)]
#[macro_export]
macro_rules! __as_step {
    // ── array_successors_static! / array_successors_with_static! ────────────
    (0, succ, [$($out:expr,)*], $prev:ident, $succ:ident, [$($ids:ident)*]) => {
        [$($out,)* $prev]
    };
    ($n:tt, succ, [$($out:expr,)*], $prev:ident, $succ:ident, [$next:ident $($ids:ident)*]) => {{
        let $next = $succ(&$prev);
        $crate::__as_dec!($n, succ, [$($out,)* $prev,], $next, $succ, [$($ids)*])
    }};

    // ── array_unfold_static! ────────────────────────────────────────────────
    (0, unfold, [$($out:expr,)*], $last:ident, $state:ident, $f:ident, [$($ids:ident)*]) => {
        [$($out,)* $last]
    };
    ($n:tt, unfold, [$($out:expr,)*], $last:ident, $state:ident, $f:ident,
        [$next:ident $($ids:ident)*]) => {{
        let $next = $f(&mut $state);
        $crate::__as_dec!($n, unfold, [$($out,)* $last,], $next, $state, $f, [$($ids)*])
    }};

    // ── try_array_successors_static! / try_array_successors_with_static! ────
    (0, try_succ, [$($out:expr,)*], $prev:ident, $succ:ident, [$($ids:ident)*]) => {
        Some([$($out,)* $prev])
    };
    ($n:tt, try_succ, [$($out:expr,)*], $prev:ident, $succ:ident,
        [$next:ident $($ids:ident)*]) => {{
        let $next = $succ(&$prev)?;
        $crate::__as_dec!($n, try_succ, [$($out,)* $prev,], $next, $succ, [$($ids)*])
    }};

    // ── try_array_unfold_static! ────────────────────────────────────────────
    (0, try_unfold, [$($out:expr,)*], $last:ident, $state:ident, $f:ident,
        [$($ids:ident)*]) => {
        Some([$($out,)* $last])
    };
    ($n:tt, try_unfold, [$($out:expr,)*], $last:ident, $state:ident, $f:ident,
        [$next:ident $($ids:ident)*]) => {{
        let $next = $f(&mut $state)?;
        $crate::__as_dec!($n, try_unfold, [$($out,)* $last,], $next, $state, $f, [$($ids)*])
    }};
}

/// [`array_successors`](crate::array_successors) with a **literal** `N`, unrolled at expansion time.
///
/// `N` is written as an integer literal in `0..=32`. The macro expands to an
/// explicit chain of locals (`let v0 = first; let v1 = succ(&v0); …`) followed
/// by an array literal, so it needs **no `Option` staging array** and performs
/// **no discriminant check**. For non-`Copy` payloads the locals are
/// stack-coloured as the literal moves them into the result, giving roughly
/// **1× stack** where the generic general path needs 2–3×. An opaque `succ`
/// sees **one store per element** instead of the `_copy` family's `2N - 1`.
///
/// The closure is called **exactly `N - 1` times** (never when `N <= 1`).
/// For `N == 0` **no argument is evaluated** (including `first` — unlike the
/// function, which receives and drops it) and an empty array is produced.
///
/// # Panics
///
/// If `succ` panics, the panic propagates and every element produced so far is
/// dropped exactly once — in **reverse** order (newest first), because the
/// chain is a nest of locals rather than a scratch array. The crate promises
/// drop *count*, not drop *order*; the generic constructors drop in slot
/// order.
///
/// # Examples
///
/// ```
/// use array_successors::array_successors_static;
///
/// let arr: [u64; 4] = array_successors_static!(1, |p| p * 2, 4);
/// assert_eq!(arr, [1, 2, 4, 8]);
///
/// let empty: [u64; 0] = array_successors_static!(1, |p: &u64| *p, 0);
/// assert!(empty.is_empty());
/// ```
#[macro_export]
macro_rules! array_successors_static {
    ($first:expr, $succ:expr, 0 $(,)?) => {
        []
    };
    // `$n:tt` splits `-1` into `-` and `1`, so the token arm cannot report a
    // negative length (it would leave a trailing token behind and produce a
    // confusing "no rules expected token"). Matching the signed literal
    // explicitly routes it to the canonical diagnostic.
    ($first:expr, $succ:expr, - $n:literal $(,)?) => {
        $crate::__as_bad_n!()
    };
    ($first:expr, $succ:expr, $n:tt $(,)?) => {
        $crate::__as_begin!(succ, $n, $first, $succ)
    };
}

/// [`array_successors_with`](crate::array_successors_with) with a **literal** `N`, unrolled at expansion time.
///
/// See [`array_successors_static`] for the unrolling properties (roughly 1×
/// stack, no staging array, one store per element). `first` is called once with
/// `&seed`, then `succ` takes over — `N` calls in total.
///
/// For `N == 0` neither closure is called and **no argument is evaluated**;
/// an empty array is produced.
///
/// # Panics
///
/// If `first` or `succ` panics, already-produced elements are dropped exactly
/// once, newest first.
///
/// # Examples
///
/// ```
/// use array_successors::array_successors_with_static;
///
/// let arr: [i32; 4] = array_successors_with_static!(1, |s| s * 10, |p| p + 1, 4);
/// assert_eq!(arr, [10, 11, 12, 13]);
/// ```
#[macro_export]
macro_rules! array_successors_with_static {
    ($seed:expr, $first:expr, $succ:expr, 0 $(,)?) => {
        []
    };
    ($seed:expr, $first:expr, $succ:expr, - $n:literal $(,)?) => {
        $crate::__as_bad_n!()
    };
    ($seed:expr, $first:expr, $succ:expr, $n:tt $(,)?) => {
        $crate::__as_begin!(succ_with, $n, $seed, $first, $succ)
    };
}

/// [`array_unfold`](crate::array_unfold) with a **literal** `N`, unrolled at expansion time.
///
/// The state machine lives in a `mut` local; there is no `Option` staging
/// array. `f` is called **exactly `N` times** (never for `N == 0`, which also
/// evaluates no argument).
///
/// # Panics
///
/// If `f` panics, already-produced elements are dropped exactly once, newest
/// first.
///
/// # Examples
///
/// ```
/// use array_successors::array_unfold_static;
///
/// let arr: [u64; 4] = array_unfold_static!(0u64, |acc: &mut u64| { *acc += 1; *acc }, 4);
/// assert_eq!(arr, [1, 2, 3, 4]);
/// ```
#[macro_export]
macro_rules! array_unfold_static {
    ($state:expr, $f:expr, 0 $(,)?) => {
        []
    };
    ($state:expr, $f:expr, - $n:literal $(,)?) => {
        $crate::__as_bad_n!()
    };
    ($state:expr, $f:expr, $n:tt $(,)?) => {
        $crate::__as_begin!(unfold, $n, $state, $f)
    };
}

/// [`try_array_successors`](crate::try_array_successors) with a **literal** `N`, unrolled at expansion time.
///
/// Returns `Some([T; N])` on success and `None` as soon as `succ` yields
/// `None`, with no further calls. The early exit is the `?` operator inside an
/// immediately-invoked closure, so the produced elements drop exactly once.
///
/// For `N == 0` **no argument is evaluated** and `Some([])` is returned.
///
/// # Panics
///
/// If `succ` panics, already-produced elements are dropped exactly once,
/// newest first.
///
/// # Examples
///
/// ```
/// use array_successors::try_array_successors_static;
///
/// let ok: Option<[u64; 4]> = try_array_successors_static!(1, |p: &u64| Some(*p + 1), 4);
/// assert_eq!(ok, Some([1, 2, 3, 4]));
///
/// let stopped: Option<[u64; 8]> = try_array_successors_static!(
///     1,
///     |p: &u64| if *p < 3 { Some(*p + 1) } else { None },
///     8
/// );
/// assert_eq!(stopped, None);
/// ```
#[macro_export]
macro_rules! try_array_successors_static {
    ($first:expr, $succ:expr, 0 $(,)?) => {
        Some([])
    };
    ($first:expr, $succ:expr, - $n:literal $(,)?) => {
        $crate::__as_bad_n!()
    };
    ($first:expr, $succ:expr, $n:tt $(,)?) => {
        $crate::__as_begin!(try_succ, $n, $first, $succ)
    };
}

/// [`try_array_successors_with`](crate::try_array_successors_with) with a **literal** `N`, unrolled at expansion
/// time.
///
/// `first` is called once with `&seed`; `succ` is called at most `N - 1` times
/// and never again after it returns `None`. For `N == 0` no argument is
/// evaluated and `Some([])` is returned.
///
/// # Panics
///
/// If `first` or `succ` panics, already-produced elements are dropped exactly
/// once, newest first.
///
/// # Examples
///
/// ```
/// use array_successors::try_array_successors_with_static;
///
/// let ok: Option<[i32; 4]> =
///     try_array_successors_with_static!(1, |s: &i32| s * 10, |p: &i32| Some(*p + 1), 4);
/// assert_eq!(ok, Some([10, 11, 12, 13]));
/// ```
#[macro_export]
macro_rules! try_array_successors_with_static {
    ($seed:expr, $first:expr, $succ:expr, 0 $(,)?) => {
        Some([])
    };
    ($seed:expr, $first:expr, $succ:expr, - $n:literal $(,)?) => {
        $crate::__as_bad_n!()
    };
    ($seed:expr, $first:expr, $succ:expr, $n:tt $(,)?) => {
        $crate::__as_begin!(try_succ_with, $n, $seed, $first, $succ)
    };
}

/// [`try_array_unfold`](crate::try_array_unfold) with a **literal** `N`, unrolled at expansion time.
///
/// `f` is called at most `N` times, stopping at the first `None`; for `N == 0`
/// no argument is evaluated and `Some([])` is returned.
///
/// # Panics
///
/// If `f` panics, already-produced elements are dropped exactly once, newest
/// first.
///
/// # Examples
///
/// ```
/// use array_successors::try_array_unfold_static;
///
/// let arr: Option<[u64; 4]> =
///     try_array_unfold_static!(0u64, |acc: &mut u64| { *acc += 1; Some(*acc) }, 4);
/// assert_eq!(arr, Some([1, 2, 3, 4]));
///
/// let stopped: Option<[u64; 8]> = try_array_unfold_static!(
///     0u64,
///     |acc: &mut u64| { *acc += 1; if *acc > 3 { None } else { Some(*acc) } },
///     8
/// );
/// assert_eq!(stopped, None);
/// ```
#[macro_export]
macro_rules! try_array_unfold_static {
    ($state:expr, $f:expr, 0 $(,)?) => {
        Some([])
    };
    ($state:expr, $f:expr, - $n:literal $(,)?) => {
        $crate::__as_bad_n!()
    };
    ($state:expr, $f:expr, $n:tt $(,)?) => {
        $crate::__as_begin!(try_unfold, $n, $state, $f)
    };
}
