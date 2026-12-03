//! Benchmarks: `array_successors` / `array_unfold` vs iterator-based and
//! `core::array::from_fn` alternatives.
//!
//! `N` is pinned per benchmark. Throughput is set immediately before each
//! benchmark so an N-sweep cannot silently inherit a stale element count.

use array_successors::{
    array_successors, array_successors_copy, array_successors_static, array_successors_with,
    array_unfold, array_unfold_copy, try_array_successors, try_array_successors_copy,
    try_array_successors_with, try_array_successors_with_copy, try_array_unfold,
    try_array_unfold_copy,
};
use criterion::{black_box, criterion_group, criterion_main, Criterion, Throughput};
use std::cell::Cell;

/// Deliberately opaque successor: prevents the compiler from folding the relay
/// into a closed form. This is the pessimistic store-count case (`2N - 1`
/// stores for every `_copy` constructor) and the row that would expose any
/// future improvement to the bulk-fill elimination.
#[inline(never)]
fn opaque_inc(x: u64) -> u64 {
    x.wrapping_add(1)
}

/// Wide, non-niche, `Copy` payload with no spare validity bits: `size_of::<T>()
/// == 24` and `size_of::<Option<T>>() == 32`, so the generic path's staging
/// array pays the full 2–3× inflation. This is the worst case behind the
/// docs' stack-usage table, which is otherwise only probed with an 8-byte
/// niche-free `u64` (where the inflation ratio is masked by alignment).
type Wide = (u64, u64, u64);

/// Opaque sibling of [`opaque_inc`] for the wide payload.
#[inline(never)]
fn opaque_inc_wide(x: Wide) -> Wide {
    (
        x.0.wrapping_add(1),
        x.1.wrapping_add(1),
        x.2.wrapping_add(1),
    )
}

/// Widens a `Wide` relay into the value the successor shapes thread through.
#[inline(never)]
fn wide_first() -> Wide {
    (1, 2, 3)
}

/// Opaque state-machine step for `array_unfold_copy`: keeps the `N` store count
/// from being optimised into a closed form, so `2N - 1` (vs the `N` a fully
/// unrolled literal-`N` chain reaches) stays measurable.
#[inline(never)]
fn opaque_unfold_inc(acc: &mut u64) -> u64 {
    *acc = acc.wrapping_add(1);
    *acc
}

macro_rules! bench_successors_for_n {
    ($group:expr, $($n:literal),+ $(,)?) => {$(
        $group.throughput(Throughput::Elements($n as u64));

        $group.bench_function(concat!("general/u64/", stringify!($n)), |b| {
            b.iter(|| {
                let arr = array_successors::<u64, _, $n>(1u64, |p| p.wrapping_add(1));
                black_box(arr)
            })
        });

        $group.bench_function(concat!("copy/u64/", stringify!($n)), |b| {
            b.iter(|| {
                let arr = array_successors_copy::<u64, _, $n>(1u64, |p| p.wrapping_add(1));
                black_box(arr)
            })
        });

        $group.bench_function(concat!("general/u64/opaque_succ/", stringify!($n)), |b| {
            b.iter(|| {
                let arr = array_successors::<u64, _, $n>(1u64, |p| opaque_inc(*p));
                black_box(arr)
            })
        });

        $group.bench_function(concat!("copy/u64/opaque_succ/", stringify!($n)), |b| {
            b.iter(|| {
                let arr = array_successors_copy::<u64, _, $n>(1u64, |p| opaque_inc(p));
                black_box(arr)
            })
        });

        // Baseline for the successors shape: order-dependent `from_fn` with a
        // `Cell` relay. It cannot start from a pre-made `first` without an
        // extra call, and its panic behaviour depends on `from_fn`'s internal
        // `Guard` machinery (which has changed across rustc versions).
        $group.bench_function(concat!("from_fn_cell/u64/", stringify!($n)), |b| {
            b.iter(|| {
                let state = Cell::new(1u64);
                let arr: [u64; $n] = core::array::from_fn(|_| {
                    let v = state.get();
                    state.set(v + 1);
                    v
                });
                black_box(arr)
            })
        });

        $group.bench_function(concat!("iter_vec/u64/", stringify!($n)), |b| {
            b.iter(|| {
                let arr: [u64; $n] = std::iter::successors(Some(1u64), |p| Some(*p + 1))
                    .take($n)
                    .collect::<Vec<u64>>()
                    .try_into()
                    .unwrap();
                black_box(arr)
            })
        });

        // The crate's origin story (the forum question: `res[0] = foo(&seed)`,
        // `res[i] = foo(&res[i-1])`). Same relay, one seed-derived first
        // element, so it isolates the `FnOnce`-plus-seed staging cost.
        $group.bench_function(concat!("general/u64/with/", stringify!($n)), |b| {
            b.iter(|| {
                let arr: [u64; $n] = array_successors_with(
                    1u64,
                    |s: &u64| s.wrapping_mul(2),
                    |p| p.wrapping_add(1),
                );
                black_box(arr)
            })
        });
    )+};
}

/// The literal-`N` macro rows. Separate from [`bench_successors_for_n`] because
/// the macros cap at `N <= 32`, so they cannot join the 256/4096 sweep.
///
/// `static/u64/opaque_succ` is the load-bearing row: it is the only measurement
/// of the crate's headline claim (`N` stores vs the `_copy` family's `2N - 1`
/// under an opaque successor) and the row that would silently degrade if a
/// macro refactor made the chain stop stack-colouring.
macro_rules! bench_static_for_n {
    // `$n:tt`, not `$n:literal`: a captured `literal` fragment is re-emitted as
    // an invisible-delimited group, which the macros' internal token table
    // (`__as_dec!`) cannot match against `1`/`2`/… — the sweep would fall into
    // the "needs a literal `N`" arm. A `tt` capture stays a plain literal token.
    ($group:expr, $($n:tt),+ $(,)?) => {$(
        $group.throughput(Throughput::Elements($n as u64));

        $group.bench_function(concat!("static/u64/", stringify!($n)), |b| {
            b.iter(|| {
                let arr: [u64; $n] = array_successors_static!(1u64, |p: &u64| p.wrapping_add(1), $n);
                black_box(arr)
            })
        });

        $group.bench_function(
            concat!("static/u64/opaque_succ/", stringify!($n)),
            |b| {
                b.iter(|| {
                    let arr: [u64; $n] =
                        array_successors_static!(1u64, |p: &u64| opaque_inc(*p), $n);
                    black_box(arr)
                })
            },
        );
    )+};
}

/// Wide, non-niche payload rows: the worst case for the generic path's
/// `[Option<T>; N]` staging (`Option<Wide>` is 32 bytes for a 24-byte `T`), so
/// these rows back the docs' 2–3× stack claim with a type where the inflation
/// is not masked by the 8-byte alignment of `u64`.
macro_rules! bench_wide_for_n {
    ($group:expr, $($n:literal),+ $(,)?) => {$(
        $group.throughput(Throughput::Elements($n as u64));

        $group.bench_function(concat!("general/wide/", stringify!($n)), |b| {
            b.iter(|| {
                let arr: [Wide; $n] = array_successors(wide_first(), |p: &Wide| opaque_inc_wide(*p));
                black_box(arr)
            })
        });

        $group.bench_function(concat!("copy/wide/", stringify!($n)), |b| {
            b.iter(|| {
                let arr: [Wide; $n] = array_successors_copy(wide_first(), opaque_inc_wide);
                black_box(arr)
            })
        });
    )+};
}

fn bench_successors(c: &mut Criterion) {
    let mut group = c.benchmark_group("successors");
    bench_successors_for_n!(group, 1, 4, 16, 256, 4096);
    bench_static_for_n!(group, 1, 4, 16, 32);
    bench_wide_for_n!(group, 256, 4096);
    group.finish();
}

fn bench_baselines(c: &mut Criterion) {
    let mut group = c.benchmark_group("baselines");
    group.throughput(Throughput::Elements(16));

    group.bench_function("manual_vec_loop/u64/16", |b| {
        b.iter(|| {
            let mut v: Vec<u64> = Vec::with_capacity(16);
            let mut cur = 1u64;
            v.push(cur);
            for _ in 0..15 {
                cur = cur.wrapping_add(1);
                v.push(cur);
            }
            black_box(<[u64; 16]>::try_from(v).unwrap())
        })
    });

    // Non-Copy payload: `String` is niche (`Option<String>` is the same size
    // as `String`), so the staging array costs no extra stack — this row
    // exposes the *value-move* cost of the scratch array for real-world types.
    group.bench_function("general/String/16", |b| {
        b.iter(|| {
            let arr = array_successors::<String, _, 16>("seed".to_string(), |p| {
                let mut next = p.clone();
                next.push_str("_n");
                next
            });
            black_box(arr)
        })
    });

    // The literal-`N` chain on the same non-`Copy` payload: the row behind the
    // "~1× stack even for non-`Copy` types" claim, since the generic row above
    // still needs a 16-wide staging array (cheap only because `String` is
    // niche). Same payload work, so the difference is the machinery.
    group.bench_function("static/String/16", |b| {
        b.iter(|| {
            let arr: [String; 16] = array_successors_static!(
                "seed".to_string(),
                |p: &String| {
                    let mut next = p.clone();
                    next.push_str("_n");
                    next
                },
                16
            );
            black_box(arr)
        })
    });

    group.finish();
}

fn bench_try(c: &mut Criterion) {
    let mut group = c.benchmark_group("try");
    group.throughput(Throughput::Elements(16));

    group.bench_function("try_successors/success/16", |b| {
        b.iter(|| {
            let arr = try_array_successors::<u64, _, 16>(1u64, |p| Some(p.wrapping_add(1)));
            black_box(arr)
        })
    });

    group.bench_function("try_successors/early_exit/16", |b| {
        b.iter(|| {
            let arr = try_array_successors::<u64, _, 16>(1u64, |p| {
                if *p >= 8 {
                    None
                } else {
                    Some(p.wrapping_add(1))
                }
            });
            black_box(arr)
        })
    });

    group.bench_function("try_successors_copy/success/16", |b| {
        b.iter(|| {
            let arr = try_array_successors_copy::<u64, _, 16>(1u64, |p| Some(p.wrapping_add(1)));
            black_box(arr)
        })
    });

    group.bench_function("try_successors_copy/early_exit/16", |b| {
        b.iter(|| {
            let arr = try_array_successors_copy::<u64, _, 16>(1u64, |p| {
                if p >= 8 {
                    None
                } else {
                    Some(p.wrapping_add(1))
                }
            });
            black_box(arr)
        })
    });

    group.bench_function("try_successors_with/success/16", |b| {
        b.iter(|| {
            let arr: Option<[u64; 16]> =
                try_array_successors_with(1u64, |s| s.wrapping_mul(2), |p| Some(p.wrapping_add(1)));
            black_box(arr)
        })
    });

    group.bench_function("try_successors_with/early_exit/16", |b| {
        b.iter(|| {
            let arr: Option<[u64; 16]> = try_array_successors_with(
                1u64,
                |s| s.wrapping_mul(2),
                |p| {
                    if *p >= 8 {
                        None
                    } else {
                        Some(p.wrapping_add(1))
                    }
                },
            );
            black_box(arr)
        })
    });

    group.bench_function("try_successors_with_copy/success/16", |b| {
        b.iter(|| {
            let arr: Option<[u64; 16]> = try_array_successors_with_copy(
                1u64,
                |s: &u64| s.wrapping_mul(2),
                |p: u64| Some(p.wrapping_add(1)),
            );
            black_box(arr)
        })
    });

    group.bench_function("try_successors_with_copy/early_exit/16", |b| {
        b.iter(|| {
            let arr: Option<[u64; 16]> = try_array_successors_with_copy(
                1u64,
                |s: &u64| s.wrapping_mul(2),
                |p: u64| {
                    if p >= 8 {
                        None
                    } else {
                        Some(p.wrapping_add(1))
                    }
                },
            );
            black_box(arr)
        })
    });

    group.bench_function("try_unfold/success/16", |b| {
        b.iter(|| {
            let arr = try_array_unfold::<u64, u64, _, 16>(0u64, |acc| {
                *acc += 1;
                Some(*acc)
            });
            black_box(arr)
        })
    });

    group.bench_function("try_unfold/early_exit/16", |b| {
        b.iter(|| {
            let arr = try_array_unfold::<u64, u64, _, 16>(0u64, |acc| {
                *acc += 1;
                if *acc > 8 {
                    None
                } else {
                    Some(*acc)
                }
            });
            black_box(arr)
        })
    });

    group.bench_function("try_unfold_copy/success/16", |b| {
        b.iter(|| {
            let arr = try_array_unfold_copy::<u64, u64, _, 16>(0u64, |acc| {
                *acc += 1;
                Some(*acc)
            });
            black_box(arr)
        })
    });

    group.bench_function("try_unfold_copy/early_exit/16", |b| {
        b.iter(|| {
            let arr = try_array_unfold_copy::<u64, u64, _, 16>(0u64, |acc| {
                *acc += 1;
                if *acc > 8 {
                    None
                } else {
                    Some(*acc)
                }
            });
            black_box(arr)
        })
    });

    group.finish();
}

fn bench_array_unfold(c: &mut Criterion) {
    let mut group = c.benchmark_group("unfold");
    group.throughput(Throughput::Elements(16));

    group.bench_function("array_unfold::<u64, 16>", |b| {
        b.iter(|| {
            let arr = array_unfold::<u64, u64, _, 16>(0u64, |acc| {
                *acc += 1;
                *acc
            });
            black_box(arr)
        })
    });

    // `T: Copy`-specialized: 1× stack, no `Option` relay.
    group.bench_function("array_unfold_copy::<u64, 16>", |b| {
        b.iter(|| {
            let arr = array_unfold_copy::<u64, u64, _, 16>(0u64, |acc| {
                *acc += 1;
                *acc
            });
            black_box(arr)
        })
    });

    // Pessimistic counterpart: an opaque `f` defeats the closed form, so the
    // `2N - 1` store count (`[seed; N]` bulk fill plus N-1 overwrites) is
    // visible. A future codegen regression to worse than `2N - 1` shows here.
    group.bench_function("array_unfold_copy::<u64, 16>/opaque_f", |b| {
        b.iter(|| {
            let arr = array_unfold_copy::<u64, u64, _, 16>(0u64, opaque_unfold_inc);
            black_box(arr)
        })
    });

    // Baseline: the "natural" way users build a state-machine array today —
    // `core::array::from_fn` with a `Cell`-captured mutable state.
    group.bench_function("core_from_fn_cell_state::<u64, 16>", |b| {
        b.iter(|| {
            let state = Cell::new(0u64);
            let arr: [u64; 16] = core::array::from_fn(|_| {
                let v = state.get() + 1;
                state.set(v);
                v
            });
            black_box(arr)
        })
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_successors,
    bench_baselines,
    bench_try,
    bench_array_unfold
);
criterion_main!(benches);
