//! Dialogs for creating, renaming and deleting sections and for placing Spaces.

use super::*;

/// Why a Space is being placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlacementPurpose {
    /// The Space was just created: name it once it has a section.
    New,
    Move,
}

#[derive(Clone, Debug)]
pub(super) struct PlacedSpace {
    workspace_id: String,
    pub(super) label: String,
    pub(super) purpose: PlacementPurpose,
}

#[derive(Debug)]
pub(super) struct Placement {
    pub(super) space: PlacedSpace,
    choices: Vec<SectionChoice>,
    pub(super) selected: usize,
}

#[derive(Debug)]
struct SectionChoice {
    label: String,
    spaces: Vec<String>,
    expanded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Section(usize),
    Create,
    Ungrouped,
}

pub(super) struct ChoiceRow<'a> {
    pub(super) label: &'a str,
    pub(super) disclosure: Option<bool>,
    pub(super) child: bool,
    choice: Choice,
}

impl Placement {
    pub(super) fn rows(&self) -> Vec<ChoiceRow<'_>> {
        let row = |label, disclosure, child, choice| ChoiceRow {
            label,
            disclosure,
            child,
            choice,
        };
        let mut rows = Vec::new();
        for (index, section) in self.choices.iter().enumerate() {
            let choice = Choice::Section(index);
            rows.push(row(&section.label, Some(section.expanded), false, choice));
            if !section.expanded {
                continue;
            }
            if section.spaces.is_empty() {
                rows.push(row("No Spaces yet", None, true, choice));
            }
            rows.extend(
                section
                    .spaces
                    .iter()
                    .map(|label| row(label, None, true, choice)),
            );
        }
        rows.push(row("+ Create a section…", None, false, Choice::Create));
        let ungrouped = match self.space.purpose {
            PlacementPurpose::New => "Leave ungrouped",
            PlacementPurpose::Move => "Ungrouped",
        };
        rows.push(row(ungrouped, None, false, Choice::Ungrouped));
        rows
    }

    fn navigate(&mut self, key: KeyCode) -> bool {
        let rows = self.rows();
        match key {
            KeyCode::Char('j') | KeyCode::Down => {
                self.selected = (self.selected + 1).min(rows.len() - 1);
            }
            KeyCode::Char('k') | KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Char('h' | 'l') | KeyCode::Left | KeyCode::Right => {
                let choice = rows[self.selected].choice;
                let Choice::Section(index) = choice else {
                    return false;
                };
                let expanded = matches!(key, KeyCode::Char('l') | KeyCode::Right);
                if !expanded {
                    // The selected preview row is about to disappear.
                    if let Some(header) = rows.iter().position(|row| row.choice == choice) {
                        self.selected = header;
                    }
                }
                self.choices[index].expanded = expanded;
            }
            _ => return false,
        }
        true
    }
}

#[derive(Debug)]
pub(super) enum Dialog {
    Place(Placement),
    Name {
        /// The section being renamed, or `None` to create one.
        renaming: Option<String>,
        /// The Space that goes into the created section.
        space: Option<PlacedSpace>,
        input: TextEditor,
        error: Option<&'static str>,
    },
    Delete {
        name: String,
    },
}

impl ClientShellState {
    pub(super) fn open_section_name(&mut self) {
        self.open_section_name_for(None);
    }

    fn open_section_name_for(&mut self, space: Option<PlacedSpace>) {
        self.overlay = Some(ClientShellOverlay::Section(Dialog::Name {
            renaming: None,
            space,
            input: TextEditor::default(),
            error: None,
        }));
    }

    pub(super) fn open_section_context_menu(&mut self, index: usize, x: u16, y: u16) {
        let Some(name) = self.sections.name(index).map(str::to_owned) else {
            return;
        };
        self.overlay = Some(ClientShellOverlay::ContextMenu(ClientContextMenuOverlay {
            target: ClientContextMenuTarget::Section {
                name,
                first: index == 0,
                last: index + 1 == self.sections.names.len(),
            },
            x,
            y,
            highlighted: 0,
        }));
    }

    pub(super) fn activate_section_context_action(
        &mut self,
        name: String,
        action: ClientContextMenuAction,
        outcome: &mut ClientShellInput,
    ) {
        match action {
            ClientContextMenuAction::Rename => {
                self.overlay = Some(ClientShellOverlay::Section(Dialog::Name {
                    input: TextEditor::new(&name, false),
                    renaming: Some(name),
                    space: None,
                    error: None,
                }));
            }
            ClientContextMenuAction::Close => {
                self.overlay = Some(ClientShellOverlay::Section(Dialog::Delete { name }));
            }
            ClientContextMenuAction::MoveSectionUp => self.move_section(&name, true, outcome),
            ClientContextMenuAction::MoveSectionDown => self.move_section(&name, false, outcome),
            _ => {}
        }
    }

    /// Asks where a Space the user just created belongs.
    pub(super) fn place_new_workspace(
        &mut self,
        workspace_id: String,
        label: String,
        source_workspace: Option<&str>,
    ) {
        if !self.uses_space_sections() {
            return;
        }
        // The server may have handed out the ID of a Space closed earlier.
        self.forget_spaces(&HashSet::from([workspace_id.clone()]));
        if self.overlay.is_some() {
            return;
        }
        let section = source_workspace.and_then(|id| self.section_of(id));
        self.open_placement(
            PlacedSpace {
                workspace_id,
                label,
                purpose: PlacementPurpose::New,
            },
            section.unwrap_or(0),
        );
    }

    /// Opens the section picker for an existing Space.
    pub(super) fn open_move_to_section(&mut self, workspace_id: &str) {
        if !self.uses_space_sections() {
            return;
        }
        let Some(space) = self.snapshot.as_deref().and_then(|snapshot| {
            let owner = super::sections::section_owner(snapshot, workspace_id);
            let workspace = snapshot
                .workspaces
                .iter()
                .find(|workspace| workspace.workspace_id == owner)?;
            Some(PlacedSpace {
                workspace_id: owner.to_owned(),
                label: workspace.label.clone(),
                purpose: PlacementPurpose::Move,
            })
        }) else {
            return;
        };
        self.reload_sections();
        // Without a section the "Ungrouped" row, one below "Create", is current.
        let current = self
            .section_of(&space.workspace_id)
            .unwrap_or(self.sections.names.len() + 1);
        self.open_placement(space, current);
    }

    fn section_of(&self, workspace_id: &str) -> Option<usize> {
        let buckets = self.sections.buckets(self.snapshot.as_deref()?);
        buckets
            .get(workspace_id)
            .copied()
            .filter(|index| *index < self.sections.names.len())
    }

    fn open_placement(&mut self, space: PlacedSpace, selected: usize) {
        let mut choices = self
            .sections
            .names
            .iter()
            .map(|name| SectionChoice {
                label: name.clone(),
                spaces: Vec::new(),
                expanded: false,
            })
            .collect::<Vec<_>>();
        if let Some(snapshot) = self.snapshot.as_deref() {
            let buckets = self.sections.buckets(snapshot);
            for workspace in &snapshot.workspaces {
                if workspace.workspace_id == space.workspace_id {
                    continue;
                }
                if let Some(choice) = choices.get_mut(buckets[workspace.workspace_id.as_str()]) {
                    choice.spaces.push(workspace.label.clone());
                }
            }
        }
        self.overlay = Some(ClientShellOverlay::Section(Dialog::Place(Placement {
            space,
            choices,
            selected,
        })));
    }

    /// Accepts the row at `index` of the section picker.
    pub(super) fn section_choice(&mut self, index: usize, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::Section(Dialog::Place(placement))) = self.overlay.as_ref()
        else {
            return;
        };
        let Some(choice) = placement.rows().get(index).map(|row| row.choice) else {
            return;
        };
        let space = placement.space.clone();
        let section = match choice {
            Choice::Section(index) => Some(placement.choices[index].label.clone()),
            Choice::Ungrouped => None,
            Choice::Create => {
                self.open_section_name_for(Some(space));
                outcome.repaint = true;
                return;
            }
        };
        self.finish_placement(space, section.as_deref(), outcome);
    }

    fn finish_placement(
        &mut self,
        space: PlacedSpace,
        section: Option<&str>,
        outcome: &mut ClientShellInput,
    ) {
        self.overlay = None;
        if section.is_some() || space.purpose == PlacementPurpose::Move {
            self.assign_section(space.workspace_id.clone(), section, outcome);
        }
        if space.purpose == PlacementPurpose::New {
            self.overlay = Some(ClientShellOverlay::Rename(ClientRenameOverlay {
                title: "Name your new Space",
                input: TextEditor::new(&space.label, true),
                target: ClientRenameTarget::Workspace {
                    workspace_id: space.workspace_id,
                },
            }));
        }
        outcome.repaint = true;
    }

    /// Accepts the name or delete dialog.
    pub(super) fn confirm_section_dialog(&mut self, outcome: &mut ClientShellInput) {
        match self.overlay.take() {
            Some(ClientShellOverlay::Section(Dialog::Delete { name })) => {
                self.delete_section(&name, outcome);
            }
            Some(ClientShellOverlay::Section(Dialog::Name {
                renaming,
                space,
                input,
                ..
            })) => self.save_section_name(renaming, space, input, outcome),
            other => self.overlay = other,
        }
    }

    fn save_section_name(
        &mut self,
        renaming: Option<String>,
        space: Option<PlacedSpace>,
        input: TextEditor,
        outcome: &mut ClientShellInput,
    ) {
        self.reload_sections();
        outcome.repaint = true;
        let name = input.trim().to_owned();
        let error = self.sections.name_error(&name, renaming.as_deref());
        if error.is_some() {
            self.overlay = Some(ClientShellOverlay::Section(Dialog::Name {
                renaming,
                space,
                input,
                error,
            }));
            return;
        }
        match renaming {
            Some(current) => {
                if let Some(index) = self.sections.position(&current) {
                    self.sections.names[index] = name.clone();
                }
            }
            None => self.sections.push(name.clone()),
        }
        self.store_sections(outcome);
        if let Some(space) = space {
            self.finish_placement(space, Some(&name), outcome);
        }
    }

    pub(super) fn handle_section_key(
        &mut self,
        key: &crate::input::TerminalKey,
        outcome: &mut ClientShellInput,
    ) {
        if key.code == KeyCode::Esc {
            self.overlay = None;
            outcome.repaint = true;
            return;
        }
        let enter = key.code == KeyCode::Enter;
        match self.overlay.as_mut() {
            Some(ClientShellOverlay::Section(Dialog::Place(placement))) => {
                if enter {
                    let index = placement.selected;
                    self.section_choice(index, outcome);
                } else {
                    outcome.repaint |= placement.navigate(key.code);
                }
            }
            Some(ClientShellOverlay::Section(_)) if enter => self.confirm_section_dialog(outcome),
            Some(ClientShellOverlay::Section(Dialog::Name { input, error, .. })) => {
                if input.handle_key(key).is_some() {
                    *error = None;
                    outcome.repaint = true;
                }
            }
            _ => {}
        }
    }

    pub(super) fn insert_section_text(dialog: &mut Dialog, text: &str) {
        match dialog {
            Dialog::Name { input, error, .. } => {
                input.insert(text);
                *error = None;
            }
            // Some terminals deliver a typed letter as text rather than a key.
            Dialog::Place(placement) => {
                let mut chars = text.chars();
                if let (Some(key), None) = (chars.next(), chars.next()) {
                    placement.navigate(KeyCode::Char(key));
                }
            }
            Dialog::Delete { .. } => {}
        }
    }
}
