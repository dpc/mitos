//! Movement through syntax nodes and query-defined text objects.
use crate::{syntax, tree_sitter::Node, Syntax};
use editor_core::{
    movement::{DestinationMotion, Direction, Movement, TargetSelection},
    selection::byte_range_at_edge,
    textobject::TextObject,
    Range, RopeSlice, Selection,
};
use std::{borrow::Cow, cmp::Reverse};

/// Finds the range of the next or previous textobject in the syntax tree.
/// The head is at the arrival edge in the direction of travel.
pub fn goto_treesitter_object(
    slice: RopeSlice,
    range: Range,
    object_name: &str,
    dir: Direction,
    syntax: &Syntax,
    loader: &syntax::Loader,
    count: usize,
) -> Range {
    let get_range = move |range: Range| -> Option<Range> {
        let span = byte_range_at_edge(slice, range.head).ok()?;
        let byte_pos = span.start;
        let capture_names = [TextObject::Movement, TextObject::Around, TextObject::Inside]
            .map(|text_object| format!("{object_name}.{text_object}"));
        let capture_names = capture_names.each_ref().map(String::as_str);

        // Search all layers at the cursor, from the injected language through its
        // enclosing languages. The innermost layer may not have a matching query or
        // any more matching objects, while an enclosing layer still has candidates.
        let layers = if span.is_empty() {
            vec![syntax.root_layer()]
        } else {
            syntax.layers_for_byte_span(span).collect()
        };
        let (start_byte, end_byte) = layers.into_iter().rev().find_map(|layer| {
            let layer = syntax.layer(layer);
            let tree = layer.tree()?.root_node();
            let query = loader.textobject_query(layer.language)?;
            let nodes = query
                .capture_nodes_any(&capture_names, &tree, slice)?
                .map(|node| (node.start_byte(), node.end_byte()));
            match dir {
                Direction::Forward => nodes
                    .filter(|&(start, _)| start > byte_pos)
                    .min_by_key(|&(start, end)| (start, Reverse(end))),
                Direction::Backward => nodes
                    .filter(|&(_, end)| end <= byte_pos)
                    .max_by_key(|&(start, end)| (end, Reverse(start))),
            }
        })?;

        let len = slice.len();
        if start_byte > end_byte || end_byte > len {
            return None;
        }

        let target = crate::textobject::capture_range(slice, object_name, start_byte, end_byte)
            .grapheme_aligned(slice);
        Some(TargetSelection::directional(target, dir).apply(range, Movement::Move))
    };
    let mut last_range = range;
    for _ in 0..count {
        match get_range(last_range) {
            Some(r) if r.head != last_range.head => last_range = r,
            _ => break,
        }
    }
    last_range
}

fn find_parent_start<'tree>(
    node: &Node<'tree>,
    root_kind: crate::syntax::TreeRootKind,
) -> Option<Node<'tree>> {
    let start = node.start_byte();
    let mut node = Cow::Borrowed(node);

    while node.start_byte() >= start || !node.is_named() {
        let parent = node.parent()?;
        if root_kind == crate::syntax::TreeRootKind::SyntheticInjection && parent.parent().is_none()
        {
            return Some(node.into_owned());
        }
        node = Cow::Owned(parent);
    }

    Some(node.into_owned())
}

pub fn move_parent_node_end(
    syntax: &Syntax,
    text: RopeSlice,
    selection: Selection,
    dir: Direction,
    movement: Movement,
) -> Selection {
    selection.transform(|range| {
        let span = if range.is_empty() {
            let Ok(span) = byte_range_at_edge(text, range.head) else {
                return range;
            };
            span
        } else {
            text.char_to_byte_idx(range.from())..text.char_to_byte_idx(range.to())
        };
        if span.is_empty() {
            return range;
        }
        let Some(descendant) = syntax.descendant_in_layer_for_byte_span(span) else {
            return range;
        };
        let (mut node, root_kind) = descendant.into_parts();
        let head_byte = text.char_to_byte_idx(range.head);
        let destination = match dir {
            Direction::Forward => {
                while node.end_byte() as usize == head_byte {
                    let Some(parent) = node.parent() else { break };
                    if root_kind == crate::syntax::TreeRootKind::SyntheticInjection
                        && parent.parent().is_none()
                    {
                        break;
                    }
                    node = parent;
                }
                text.byte_to_char_idx(node.end_byte() as usize)
            }
            Direction::Backward => {
                if node.start_byte() as usize == head_byte {
                    node = find_parent_start(&node, root_kind).unwrap_or(node);
                }
                text.byte_to_char_idx(node.start_byte() as usize)
            }
        };
        DestinationMotion::LinearSelecting.apply(range, destination, movement)
    })
}
