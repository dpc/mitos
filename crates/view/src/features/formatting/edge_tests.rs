use super::*;
use editor_core::Rope;

#[test]
fn range_formatting_uses_the_whole_containing_line_for_points() {
    let text = Rope::from("é\r\n🦀");
    let slice = text.slice(..);
    assert_eq!(formatting_range(slice, Range::point(0)), Range::new(0, 3));
    assert_eq!(formatting_range(slice, Range::point(4)), Range::new(3, 4));
    assert_eq!(formatting_range(slice, Range::new(1, 0)), Range::new(1, 0));
    let text = Rope::from("é\n");
    assert_eq!(
        formatting_range(text.slice(..), Range::point(2)),
        Range::point(2)
    );
}
