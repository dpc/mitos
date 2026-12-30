use crate::{syntax::TreeCursor, tree_sitter::Node, Syntax};
use editor_core::{
    movement::{Direction, Movement, TargetSelection},
    Range, RopeSlice, Selection,
};

// A point uses the scalar to its right, while an existing selection owns its full span.
fn object_byte_range(text: RopeSlice, range: Range) -> Option<std::ops::Range<usize>> {
    let span = if range.is_empty() {
        editor_core::selection::byte_range_at_edge(text, range.head).ok()?
    } else {
        let (from, to) = range.into_byte_range(text);
        from..to
    };
    (!span.is_empty()).then_some(span)
}

pub fn expand_selection(syntax: &Syntax, text: RopeSlice, selection: Selection) -> Selection {
    let cursor = &mut syntax.walk();

    selection.transform(|range| {
        let Some(span) = object_byte_range(text, range) else {
            return range;
        };
        if syntax
            .reset_cursor_to_byte_span(cursor, span.clone())
            .is_none()
        {
            return range;
        }

        let byte_range = span.start as u32..span.end as u32;

        while !range.is_empty() && cursor.node().byte_range() == byte_range {
            if !cursor.goto_parent() {
                break;
            }
        }

        let node = cursor.node();
        let from = text.byte_to_char_idx(node.start_byte() as usize);
        let to = text.byte_to_char_idx(node.end_byte() as usize);

        Range::new(to, from).with_direction(range.direction())
    })
}

pub fn shrink_selection(syntax: &Syntax, text: RopeSlice, selection: Selection) -> Selection {
    select_node_impl(
        syntax,
        text,
        selection,
        |cursor| {
            cursor.goto_first_child();
        },
        None,
    )
}

pub fn select_next_sibling(syntax: &Syntax, text: RopeSlice, selection: Selection) -> Selection {
    select_sibling(syntax, text, selection, Direction::Forward, Movement::Move)
}

/// Selects a sibling's natural range, or extends to its arrival edge in Select mode.
pub fn select_sibling(
    syntax: &Syntax,
    text: RopeSlice,
    selection: Selection,
    direction: Direction,
    movement: Movement,
) -> Selection {
    let mut cursor = syntax.walk();
    selection.transform(|range| {
        let Some(span) = object_byte_range(text, range) else {
            return range;
        };
        if syntax
            .reset_cursor_to_byte_span(&mut cursor, span)
            .is_none()
        {
            return range;
        }
        loop {
            let found = match direction {
                Direction::Forward => cursor.goto_next_sibling(),
                Direction::Backward => cursor.goto_previous_sibling(),
            };
            if found {
                let target = range_from_node(cursor.node(), text, direction);
                return TargetSelection::directional(target, direction).apply(range, movement);
            }
            if !cursor.goto_parent() {
                return range;
            }
        }
    })
}

pub fn select_all_siblings(syntax: &Syntax, text: RopeSlice, selection: Selection) -> Selection {
    let mut cursor = syntax.walk();
    selection.transform_iter(move |range| {
        let Some(span) = object_byte_range(text, range) else {
            return vec![range].into_iter();
        };
        if syntax
            .reset_cursor_to_byte_span(&mut cursor, span)
            .is_none()
        {
            return vec![range].into_iter();
        }

        if !cursor.goto_parent_with(|parent| parent.named_child_count() > 1) {
            return vec![range].into_iter();
        }

        select_children(&mut cursor, text, range).into_iter()
    })
}

pub fn select_all_children(syntax: &Syntax, text: RopeSlice, selection: Selection) -> Selection {
    let mut cursor = syntax.walk();
    selection.transform_iter(move |range| {
        let Some(span) = object_byte_range(text, range) else {
            return vec![range].into_iter();
        };
        if syntax
            .reset_cursor_to_byte_span(&mut cursor, span)
            .is_none()
        {
            return vec![range].into_iter();
        }
        select_children(&mut cursor, text, range).into_iter()
    })
}

fn select_children(cursor: &mut TreeCursor, text: RopeSlice, range: Range) -> Vec<Range> {
    let children = cursor
        .children()
        .filter(|child| child.is_named())
        .map(|child| range_from_node(child, text, range.direction()))
        .collect::<Vec<_>>();

    if !children.is_empty() {
        children
    } else {
        vec![range]
    }
}

pub fn select_prev_sibling(syntax: &Syntax, text: RopeSlice, selection: Selection) -> Selection {
    select_sibling(syntax, text, selection, Direction::Backward, Movement::Move)
}

fn select_node_impl<F>(
    syntax: &Syntax,
    text: RopeSlice,
    selection: Selection,
    motion: F,
    direction: Option<Direction>,
) -> Selection
where
    F: Fn(&mut TreeCursor),
{
    let cursor = &mut syntax.walk();

    selection.transform(|range| {
        let Some(span) = object_byte_range(text, range) else {
            return range;
        };
        if syntax.reset_cursor_to_byte_span(cursor, span).is_none() {
            return range;
        }

        motion(cursor);

        let node = cursor.node();
        let from = text.byte_to_char_idx(node.start_byte() as usize);
        let to = text.byte_to_char_idx(node.end_byte() as usize);

        Range::new(from, to).with_direction(direction.unwrap_or_else(|| range.direction()))
    })
}

pub fn range_from_node(node: Node, text: RopeSlice, direction: Direction) -> Range {
    let from = text.byte_to_char_idx(node.start_byte() as usize);
    let to = text.byte_to_char_idx(node.end_byte() as usize);
    Range::new(from, to).with_direction(direction)
}
