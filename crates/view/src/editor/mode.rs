//! Shared mode transitions and their required feature/session effects.

use crate::editing::{
    self,
    insert::{CommentContinuation, LineBoundary, Open},
    EditError,
};
use editor_core::Range;
use stdx::rope::RopeExt as _;

use crate::{document::Mode, events::ModeDidChange, features, Document, Editor, View};

impl Editor {
    /// Change editing mode once, invalidating work from the previous mode before
    /// notifying observers. Frontends retain presentation and input replay behavior.
    pub fn set_mode(&mut self, mode: Mode) {
        self.change_mode(mode, false);
    }

    fn change_mode(&mut self, mode: Mode, collapse_for_insert: bool) {
        if mode == Mode::Insert
            && self
                .tree
                .try_get(self.tree.focus())
                .and_then(|view| self.document(view.doc))
                .is_some_and(Document::is_content_readonly)
        {
            self.set_error(|| "This document is read-only");
            return;
        }
        if self.mode == mode {
            return;
        }
        let old = self.mode;
        self.mode = mode;
        if old == Mode::Insert {
            features::completion::invalidate(self);
        }
        features::inline_completion::mode_changed(self, old);
        features::navigation::mode_changed(self, old);
        features::structural_ranges::mode_changed(self);
        features::linked_editing::mode_changed(self, old);
        let has_document = self
            .tree
            .try_get(self.tree.focus())
            .is_some_and(|view| self.documents.contains_key(&view.doc));
        if old == Mode::Insert && has_document {
            self.finish_insert_mode();
        }
        if has_document && (collapse_for_insert || (old == Mode::Normal && mode == Mode::Select)) {
            let (view, doc) = current!(self);
            let selection = doc
                .selection(view.id)
                .clone()
                .transform(|range| Range::point(range.head));
            doc.set_selection(view.id, selection);
        }
        features::signature_help::mode_changed(self, old);
        for (view, _) in self.tree.views_mut() {
            view.diagnostics_handler.active = mode != Mode::Insert;
        }
        if mode == Mode::Insert && has_document {
            features::completion::trigger_auto_completion(self, false);
        }
        if old == Mode::Insert {
            self.handlers.auto_save.left_insert_mode();
        }
        self.events()
            .clone()
            .dispatch(ModeDidChange {
                editor: self,
                old,
                new: mode,
            })
            .report_to(self.status_sender());
        self.redraw().request();
    }

    /// Switch to Normal without moving the cursor, apart from removing auto-indent on a blank line.
    pub fn enter_normal_mode(&mut self) {
        self.set_mode(Mode::Normal);
    }

    /// Insert at each selection's head, collapsing its extent.
    pub fn enter_insert_mode(&mut self) {
        self.change_mode(Mode::Insert, true);
    }

    /// Append at the same edge as insert mode.
    pub fn enter_append_mode(&mut self) -> Result<(), EditError> {
        let (_, doc) = current!(self);
        if doc.is_readonly() {
            return Err(EditError::ReadOnlyDocument);
        }
        self.enter_insert_mode();
        Ok(())
    }

    /// Enter Select, anchoring new selections at the current cursor positions.
    pub fn enter_select_mode(&mut self) {
        self.set_mode(Mode::Select);
    }

    /// Move to line boundaries, indenting empty lines before entering insert mode.
    pub fn insert_at_line_boundary(&mut self, boundary: LineBoundary) -> Result<(), EditError> {
        let (view, doc) = current!(self);
        editing::insert::insert_at_line_boundary(doc, view.id, boundary)?;
        self.set_mode(Mode::Insert);
        Ok(())
    }

    /// Open indented lines and enter insert mode only after a successful edit.
    pub fn open_lines(
        &mut self,
        open: Open,
        comments: CommentContinuation,
        count: usize,
    ) -> Result<(), EditError> {
        let (view, doc) = current!(self);
        editing::insert::open_lines(doc, view.id, open, comments, count)?;
        self.set_mode(Mode::Insert);
        Ok(())
    }

    fn finish_insert_mode(&mut self) {
        let (view, doc) = current!(self);

        if let Err(error) = try_restore_indent(doc, view) {
            self.set_error(|| error.to_string());
        }
    }
}

fn try_restore_indent(doc: &mut Document, view: &mut View) -> Result<(), EditError> {
    use editor_core::{
        chars::char_is_whitespace,
        line_ending::{line_end_char_index, str_is_line_ending},
        unicode::segmentation::UnicodeSegmentation,
        Operation, Transaction,
    };

    fn inserted_a_new_blank_line(changes: &[Operation], pos: usize, line_end_pos: usize) -> bool {
        if let [Operation::Retain(move_pos), Operation::Insert(inserted_str), Operation::Retain(_)] =
            changes
        {
            let mut graphemes = inserted_str.graphemes(true);
            move_pos + inserted_str.chars().count() == pos
                && graphemes.next().is_some_and(str_is_line_ending)
                && graphemes.all(|g| g.chars().all(char_is_whitespace))
                && pos == line_end_pos // ensure no characters exists after current position
        } else {
            false
        }
    }

    let doc_changes = doc.changes().changes();
    let text = doc.text().slice(..);
    let range = doc.selection(view.id).primary();
    let pos = range.cursor(text);
    let line_end_pos = line_end_char_index(&text, range.cursor_line(text));

    if inserted_a_new_blank_line(doc_changes, pos, line_end_pos) {
        // Removes tailing whitespaces for the primary selection only, preserving existing behavior
        let line_start_pos = text.line_to_char_idx(range.cursor_line(text));
        let transaction =
            Transaction::change(doc.text(), [(line_start_pos, pos, None)].into_iter());
        editing::apply(doc, &transaction, view.id)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
