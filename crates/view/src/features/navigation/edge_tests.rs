use super::*;
use editor_core::Rope;

#[test]
fn references_preserve_the_primary_at_aligned_edges() {
    let text = Rope::from("a\u{301}b");
    let slice = text.slice(..);
    let first = Range::new(2, 3);

    assert_eq!(
        aligned_primary_index(slice, &[first, Range::new(1, 2)], 0),
        1
    );
    assert_eq!(
        aligned_primary_index(slice, &[first, Range::point(1)], 0),
        1
    );
    assert_eq!(
        aligned_primary_index(slice, &[first, Range::new(1, 2)], 2),
        0
    );
    assert_eq!(
        aligned_primary_index(slice, &[first, Range::point(3)], 3),
        1
    );
}
