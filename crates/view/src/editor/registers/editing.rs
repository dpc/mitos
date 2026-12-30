//! Register-backed edits coordinated by the editor that owns both resources.

use stdx::rope::RopeExt as _;

use crate::{
    document::Mode,
    editing::{
        self,
        insert::{CommentContinuation, Open},
    },
    Editor,
};
use anyhow::Result;
use editor_core::{
    selection::{active_stored_selection, effective_char_range, effective_char_selection},
    transform::PastePosition,
    Transaction,
};
use std::borrow::Cow;

/// [`editing::paste`] or [`editing::paste_all`].
type PasteFn = fn(
    &mut crate::Document,
    crate::ViewId,
    &[String],
    PastePosition,
    usize,
    crate::document::Mode,
) -> Result<bool, editing::EditError>;

impl Editor {
    /// Copy each selection into a register, returning the number of copied ranges.
    pub fn yank_selections(&mut self, register: char) -> Result<usize> {
        let (view, doc) = current_ref!(self);
        let text = doc.text().slice(..);
        let values: Vec<_> = doc
            .selection(view.id)
            .iter()
            .map(|range| {
                effective_char_range(text, *range)
                    .map(|operand| operand.fragment(text).into_owned())
            })
            .collect();
        if values.iter().all(Option::is_none) {
            return Ok(0);
        }
        let values: Vec<_> = values.into_iter().map(Option::unwrap_or_default).collect();
        let count = values.len();
        self.registers.write(register, values)?;
        Ok(count)
    }

    /// Copy all character operands into one value, omitting points without an operand.
    pub fn yank_joined_selections(&mut self, register: char, separator: &str) -> Result<usize> {
        let (view, doc) = current_ref!(self);
        let text = doc.text().slice(..);
        let mut joined = String::new();
        let mut count = 0;
        for range in doc.selection(view.id) {
            if let Some(operand) = effective_char_range(text, *range) {
                if count != 0 {
                    joined.push_str(separator);
                }
                joined.push_str(&operand.fragment(text));
                count += 1;
            }
        }
        if count != 0 {
            self.registers.write(register, vec![joined])?;
        }
        Ok(count)
    }

    /// Copy the primary character operand, or return false if the cursor is at EOF.
    pub fn yank_primary_selection(&mut self, register: char) -> Result<bool> {
        let (view, doc) = current_ref!(self);
        let text = doc.text().slice(..);
        let Some(operand) = effective_char_range(text, doc.selection(view.id).primary()) else {
            return Ok(false);
        };
        self.registers
            .write(register, vec![operand.fragment(text).into_owned()])?;
        Ok(true)
    }

    /// Delete selections, optionally yanking first. Rejected edits leave registers and mode alone.
    pub fn delete_selections(&mut self, register: Option<char>) -> Result<()> {
        if self.remove_selected_text(register, false)?.is_some() && self.mode() == Mode::Select {
            self.set_mode(Mode::Normal);
        }
        Ok(())
    }

    /// Change selections into insertion points, preserving linewise change behavior.
    pub fn change_selections(&mut self, register: Option<char>, count: usize) -> Result<()> {
        let Some(linewise) = self.remove_selected_text(register, true)? else {
            return Ok(());
        };
        if linewise {
            let (view, doc) = current!(self);
            editing::insert::open_lines(
                doc,
                view.id,
                Open::Above,
                CommentContinuation::Disabled,
                count,
            )?;
        }
        self.set_mode(Mode::Insert);
        Ok(())
    }

    /// Validate text mutation before invoking an external clipboard provider or changing registers.
    fn remove_selected_text(
        &mut self,
        register: Option<char>,
        change: bool,
    ) -> Result<Option<bool>> {
        let (view, doc) = current!(self);
        let text = doc.text();
        let selection = doc.selection(view.id);
        let slice = text.slice(..);
        let Some(operands) = effective_char_selection(slice, selection) else {
            return Ok(None);
        };
        let linewise = operands.iter().all(|range| {
            if range.slice(slice).len_lines(stdx::rope::LINE_TYPE) < 2 {
                return false;
            }
            let (start, end) = range.line_range(slice);
            range.from() == slice.line_to_char_idx(start)
                && range.to()
                    == slice.line_to_char_idx((end + 1).min(slice.len_lines(stdx::rope::LINE_TYPE)))
        });
        let transaction = Transaction::delete(
            text,
            operands.iter().map(|range| (range.from(), range.to())),
        );
        doc.validate_changes(transaction.changes())?;
        if let Some(register) = register.filter(|&name| name != '_') {
            let values = selection
                .iter()
                .map(|range| {
                    effective_char_range(slice, *range)
                        .map(|operand| operand.fragment(slice).into_owned())
                        .unwrap_or_default()
                })
                .collect();
            self.registers.write(register, values)?;
        }
        let transaction = if change {
            let active =
                active_stored_selection(slice, selection).expect("there are active operands");
            let mapped = active.map_no_normalize(transaction.changes());
            transaction.with_selection(mapped)
        } else {
            transaction
        };
        editing::apply(doc, &transaction, view.id)?;
        Ok(Some(linewise))
    }

    /// Paste saved, contextual, or clipboard values using the current editing mode.
    /// Missing registers or empty value lists return `false` without committing an undo group.
    pub fn paste_register(
        &mut self,
        register: char,
        position: PastePosition,
        count: usize,
    ) -> Result<bool> {
        self.paste_register_with(register, position, count, editing::paste)
    }

    /// Paste every value of a register at each selection as one undo group,
    /// selecting each pasted value separately.
    pub fn paste_register_all(
        &mut self,
        register: char,
        position: PastePosition,
        count: usize,
    ) -> Result<bool> {
        self.paste_register_with(register, position, count, editing::paste_all)
    }

    fn paste_register_with(
        &mut self,
        register: char,
        position: PastePosition,
        count: usize,
        paste: PasteFn,
    ) -> Result<bool> {
        let Some(values) = self.read_register(register) else {
            return Ok(false);
        };
        let values: Vec<_> = values.map(Cow::into_owned).collect();
        let mode = self.mode();
        let (view, doc) = current!(self);
        let changed = paste(doc, view.id, &values, position, count, mode)?;
        if changed {
            view.sync_changes(doc);
        }
        Ok(changed)
    }

    /// Replace selected contents from a register as one undo group.
    pub fn replace_from_register(&mut self, register: char, count: usize) -> Result<bool> {
        let Some(values) = self.read_register(register) else {
            return Ok(false);
        };
        let values: Vec<_> = values.map(Cow::into_owned).collect();
        let (view, doc) = current!(self);
        let changed = editing::replace_selection_contents(doc, view.id, &values, count)?;
        if changed {
            view.sync_changes(doc);
        }
        Ok(changed)
    }
}
