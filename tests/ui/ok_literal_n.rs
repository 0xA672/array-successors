//! Control case for `tests/ui.rs`: valid literal lengths (including
//! both ends of the range, `0` and `32`) must compile cleanly, so a failure in
//! the harness cannot be mistaken for the macros being broken.

use array_successors::{array_successors_static, try_array_successors_static};

fn main() {
    let _four: [u64; 4] = array_successors_static!(1u64, |p: &u64| p.wrapping_add(1), 4);
    let _zero: [u64; 0] = array_successors_static!(1u64, |p: &u64| *p, 0);
    let _cap: [u64; 32] = array_successors_static!(1u64, |p: &u64| p.wrapping_add(1), 32);
    let _fallible: Option<[u64; 8]> =
        try_array_successors_static!(1u64, |p: &u64| Some(p.wrapping_add(1)), 8);
}
