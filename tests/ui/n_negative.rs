//! A negative length is the misuse `$n:tt` alone cannot report: `tt` splits
//! `-1` into `-` and `1`, which would surface as "no rules expected token".
//! The signed-literal arm must route it to the canonical diagnostic instead.

use array_successors::array_successors_static;

fn main() {
    let _arr: [u64; 1] = array_successors_static!(1u64, |p: &u64| *p, -1);
}
