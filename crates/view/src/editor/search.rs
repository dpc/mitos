//! Buffer search coordination without prompts or status messages.

use crate::features::buffer_search::{Highlight, SearchAction};
use crate::Editor;
use editor_core::{
    movement::{Direction, Movement, TargetSelection},
    search, Range,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchOutcome {
    Found { wrapped: bool },
    NotFound,
}

impl Editor {
    /// Search repeatedly, updating the primary selection or adding matches. Stop
    /// at the first missing match and center the final cursor once.
    pub fn search_buffer(
        &mut self,
        highlight: Highlight,
        movement: Movement,
        direction: Direction,
        count: usize,
        wrap: bool,
    ) -> SearchOutcome {
        let action = match movement {
            Movement::Move => SearchAction::Motion(Movement::Move),
            Movement::Extend => SearchAction::Add,
        };
        self.search_buffer_with_action(highlight, action, direction, count, wrap)
    }

    /// Search with an explicit selection action, including in-place extension.
    pub fn search_buffer_with_action(
        &mut self,
        highlight: Highlight,
        action: SearchAction,
        direction: Direction,
        count: usize,
        wrap: bool,
    ) -> SearchOutcome {
        let config = self.config();
        let padding = config.scroll.padding;
        let handler = self.handlers.buffer_search.clone();
        let (view, doc) = current!(self);
        let query = highlight.query();
        let mut outcome = SearchOutcome::NotFound;
        let mut wrapped = false;
        let mut last_target = None;
        for _ in 0..count {
            let selection = doc.selection(view.id);
            let primary = selection.primary();
            let origin = last_target.unwrap_or_else(|| match action {
                SearchAction::Motion(Movement::Extend) if !primary.is_empty() => {
                    Range::point(primary.head)
                }
                _ => primary,
            });
            let text = doc.text().slice(..);
            let Some(found) = search::find_regex(text, origin, query.regex(), direction, wrap)
            else {
                outcome = SearchOutcome::NotFound;
                break;
            };
            let target_range = found.range.grapheme_aligned(text);
            let target = TargetSelection::directional(target_range, direction);
            let selection = match action {
                SearchAction::Add => selection
                    .clone()
                    .push(target.apply(primary, Movement::Move)),
                SearchAction::Motion(movement) => selection
                    .clone()
                    .replace(selection.primary_index(), target.apply(primary, movement)),
            };
            doc.set_selection(view.id, selection);
            last_target = Some(target_range);
            wrapped |= found.wrapped;
            outcome = SearchOutcome::Found { wrapped };
        }
        if last_target.is_some() {
            view.ensure_cursor_in_view_center(doc, padding);
        }
        if let Some(range) = last_target.filter(|_| config.statusline.shows_search_position()) {
            handler.request(doc, view.id, query, range, config.search.match_limit());
        } else if let Some(state) = doc.search_state_mut(view.id) {
            state.clear_position();
        }
        doc.set_search_highlight(view.id, Some(highlight));
        outcome
    }
}

mod replacement;
pub use replacement::{
    PendingReplacement, ReplacementOutcome, ReplacementPlan, WorkspaceReplacement,
};
