//! Shared snippet insertion and tabstop navigation.

use crate::{
    document::Mode,
    editing::{self, EditError},
    Editor,
};
use editor_core::movement::Direction;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnippetNavigation {
    Moved,
    Finished,
    AtStart,
    Inactive,
}

impl Editor {
    /// Replace the exact ranges or insert at points and start or nest the rendered snippet session.
    pub fn insert_snippet(&mut self, snippet: &snippets::Snippet) -> Result<(), EditError> {
        let mut context = {
            let (view, doc) = current_ref!(self);
            self.snippet_context(doc, doc.text(), doc.selection(view.id), snippet)
        };
        let (view, doc) = current!(self);
        let (transaction, selection, rendered) = snippet.render(
            doc.text(),
            doc.selection(view.id),
            |range| (range.from(), range.to()),
            &mut context,
        );
        let selection = rendered.first_selection(Direction::Forward, selection.primary_index());
        doc.linked_editing.clear();
        editing::apply(doc, &transaction.with_selection(selection), view.id)?;
        doc.install_snippet(view.id, rendered);
        self.set_mode(Mode::Insert);
        Ok(())
    }

    pub fn cycle_snippet_choice(&mut self, direction: Direction) -> Result<bool, EditError> {
        let (view, doc) = current!(self);
        let Some(transaction) = doc.snippet_choice_transaction(view.id, direction) else {
            return Ok(false);
        };
        editing::apply(doc, &transaction, view.id)?;
        Ok(true)
    }

    pub fn move_snippet_tabstop(&mut self, direction: Direction) -> SnippetNavigation {
        let (view, doc) = current!(self);
        doc.move_snippet_tabstop(view.id, direction)
    }
}
