//! A `const` (or any identifier) is not a literal token, so the macros cannot
//! unroll it. The diagnostic must say so and point at the generic constructor —
//! not leak the internal token table.

use array_successors::array_successors_static;

const N: usize = 8;

fn main() {
    let _arr: [u64; N] = array_successors_static!(1u64, |p: &u64| *p, N);
}
