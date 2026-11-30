//! Benchmarks: `array_successors` / `array_unfold` vs iterator-based
//! alternatives. `N` is pinned by full turbofish / type annotations on every
//! benchmark. The `N` values here are a small sweep; a fuller
//! `N \in {1, 4, 16, 256, 4096}` sweep is the natural follow-up.

use array_successors::{array_successors, array_unfold};
use criterion::{criterion_group, criterion_main, Criterion, Throughput};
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

    group.finish();
}

criterion_group!(benches, bench_array_successors, bench_array_unfold);
criterion_main!(benches);
