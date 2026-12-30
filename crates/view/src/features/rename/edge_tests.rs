use super::*;
use editor_core::Rope;

#[test]
fn rename_uses_the_selection_verbatim_or_the_word_to_the_right() {
    let text = Rope::from("word another");
    let slice = text.slice(..);
    assert_eq!(rename_prefill(slice, Range::point(0)), "word");
    assert_eq!(rename_prefill(slice, Range::new(0, 1)), "w");
    assert_eq!(rename_prefill(slice, Range::new(1, 0)), "w");
    assert_eq!(rename_prefill(slice, Range::point(4)), "");
    assert_eq!(rename_prefill(slice, Range::point(5)), "another");
    assert_eq!(rename_prefill(slice, Range::point(text.len_chars())), "");
}
