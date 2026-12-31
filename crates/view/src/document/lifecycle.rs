//! Mandatory document invariants established before notifying observers.

use super::Document;
use crate::ViewId;
use editor_core::Selection;
use language_config::LanguageConfiguration;

impl Document {
    /// Cancel language-dependent work before installing a new language configuration.
    pub(super) fn invalidate_language_features(&mut self, next: Option<&LanguageConfiguration>) {
        // A config refresh (including workspace trust) replaces the loader even
        // when the language is unchanged. Keep each view's closed and open folds.
        fn identity(config: &LanguageConfiguration) -> (&str, &str) {
            let name = config.language_id.as_str();
            (name, config.grammar.as_deref().unwrap_or(name))
        }
        let language_changed = self.language.as_deref().map(identity) != next.map(identity);
        self.plugin_features.clear();
        for state in self.view_states.values_mut() {
            state.expansion_history.clear();
            state.structural_request.cancel();
            state.structural_repeat = None;
            if language_changed {
                state.folds = Default::default();
                state.folds_initialized = false;
            }
        }
        self.cancel_view_position_requests();
        self.rename.cancel();
        self.linked_editing.clear();
        self.cancel_view_requests(|state| &mut state.code_actions);
        self.workspace_symbols.cancel();
        self.reset_all_inlay_hints();
        self.inline_completions.clear();
        self.accepted_completions.cancel();
        self.document_colors.invalidate();
        self.document_links.invalidate();
        self.code_lenses.clear();
        self.semantic_tokens.invalidate();
        self.folding_ranges.invalidate();
        self.invalidate_document_symbols();
        self.clear_all_document_highlights();
        self.clear_all_code_action_hints();
        self.pull_diagnostics.clear();
    }

    pub(super) fn update_selection(&mut self, view: ViewId, selection: Selection) {
        self.try_update_selection(view, selection)
            .expect("internal selections must use valid document edges");
    }

    /// Align and install a selection before notifying observers.
    pub(super) fn try_update_selection(
        &mut self,
        view: ViewId,
        selection: Selection,
    ) -> Result<(), editor_core::selection::SelectionBoundsError> {
        let selection = selection.try_ensure_invariants(self.buffer.text().slice(..))?;
        let changed = self
            .try_selection(view)
            .is_none_or(|current| current != &selection);
        match self.view_states.entry(view) {
            std::collections::hash_map::Entry::Occupied(mut state) => {
                let state = state.get_mut();
                state.search.clear_position();
                if state.selection != selection {
                    state.expansion_history.clear();
                }
                state.folds.reveal(&selection, self.buffer.text().slice(..));
                let previous = std::mem::replace(&mut state.selection, selection);
                if previous != state.selection && state.selection_shown {
                    state.selection_undo.record(previous);
                }
                state.selection_shown = true;
            }
            std::collections::hash_map::Entry::Vacant(state) => {
                state.insert(super::DocumentViewState::new(selection));
            }
        }
        self.validate_snippet_selection(view, changed);
        Ok(())
    }
}
