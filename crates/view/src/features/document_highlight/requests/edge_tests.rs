use super::*;
use editor_core::Rope;

#[test]
fn document_highlights_keep_the_exact_rendered_union_without_expanding_points() {
    let text = Rope::from("a🦀bc");
    let highlight = |start, end| lsp::DocumentHighlight {
        range: lsp::Range::new(lsp::Position::new(0, start), lsp::Position::new(0, end)),
        kind: None,
    };

    assert_eq!(
        document_highlight_ranges(
            &text,
            OffsetEncoding::Utf8,
            vec![
                highlight(7, 7),
                highlight(5, 6),
                highlight(1, 6),
                highlight(0, 0)
            ]
        ),
        Vec::from([1..3])
    );
    assert!(document_highlight_ranges(
        &text,
        OffsetEncoding::Utf16,
        vec![highlight(1, 1), highlight(5, 5)],
    )
    .is_empty());
}
