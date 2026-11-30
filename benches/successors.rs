//! Benchmarks: `array_successors` / `array_unfold` vs iterator-based
//! alternatives. `N` is pinned by full turbofish / type annotations on every
//! benchmark. The `N` values here are a small sweep; a fuller
//! `N \in {1, 4, 16, 256, 4096}` sweep is the natural follow-up.

use array_successors::{
    array_successors, array_successors_copy, array_unfold, array_unfold_copy,
};
use criterion::{criterion_group, criterion_main, Criterion, Throughput};
use std::cell::Cell;
use std::hint::black_box;

fn bench_array_successors(c: &mut Criterion) {
    let mut group = c.benchmark_group("successors");
    group.throughput(Throughput::Elements(16));

    group.bench_function("array_successors::<u64, 16>", |b| {
        b.iter(|| {
            let arr = array_successors::<u64, _, 16>(1u64, |p| p + 1);
            black_box(arr)
        })
    });

    group.bench_function("iter_successors_take_collect::<u64, 16>", |b| {
        b.iter(|| {
            let arr: [u64; 16] = std::iter::successors(Some(1u64), |p| Some(*p + 1))
                .take(16)
                .collect::<Vec<u64>>()
                .try_into()
                .unwrap();
            black_box(arr)
        })
    });

    group.bench_function("manual_vec_loop::<u64, 16>", |b| {
        b.iter(|| {
            let mut v: Vec<u64> = Vec::with_capacity(16);
            let mut cur = 1u64;
            v.push(cur);
            for _ in 0..15 {
                cur = cur + 1;
                v.push(cur);
            }
            black_box(<[u64; 16]>::try_from(v).unwrap())
        })
    });

    // Non-Copy payload: `String` is niche (`Option<String>` is the same size
    // as `String`), so the staging array costs no extra stack — this row
    // exposes the *value-move* cost of the scratch array for real-world types.
    group.bench_function("array_successors::<String, 16>", |b| {
        b.iter(|| {
            let arr = array_successors::<String, _, 16>(
                "seed".to_string(),
                |p| {
                    let mut next = p.clone();
                    next.push_str("_n");
                    next
                },
            );
            black_box(arr)
        })
    });

    // `T: Copy`-specialized: unconditionally 1× stack, no `Option` relay.
    group.bench_function("array_successors_copy::<u64, 16>", |b| {
        b.iter(|| {
            let arr = array_successors_copy::<u64, _, 16>(1u64, |p| p + 1);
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

    // Baseline: the "natural" way users build a state-machine array today —
    // `core::array::from_fn` with a `Cell`-captured mutable state. This is
    // the head-to-head the crate needs to win. Note `from_fn`'s panic
    // behaviour depends on the std `Guard` machinery (which has changed
    // across rustc versions) — exactly the dependency the crate removes.
    group.bench_function("core_from_fn_cell_state::<u64, 16>", |b| {
        b.iter(|| {
            let state = Cell::new(0u64);
            let arr: [u64; 16] = core::array::from_fn(|_|
                {
                    let v = state.get() + 1;
                    state.set(v);
                    v
                }
            );
            black_box(arr)
        })
    });

    group.finish();
}

criterion_group!(benches, bench_array_successors, bench_array_unfold);
criterion_main!(benches);
