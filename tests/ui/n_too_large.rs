//! An out-of-range literal `N` (the cap is 32) must name the supported range
//! and point at the generic constructor.

use array_successors::array_successors_static;

fn main() {
    let _arr: [u64; 33] = array_successors_static!(1u64, |p: &u64| *p, 33);
}
