use super::*;

#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
pub(super) struct Sections {
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    membership: HashMap<String, usize>,
    #[serde(default)]
    collapsed_spaces: HashSet<usize>,
    #[serde(default)]
    collapsed_agents: HashSet<usize>,
    #[serde(default)]
    keep_ungrouped: bool,
    #[serde(default)]
    ungrouped_spaces_collapsed: bool,
    #[serde(default)]
    ungrouped_agents_collapsed: bool,
}

impl Sections {
    pub(super) fn is_empty(&self) -> bool {
        self.names.is_empty() && !self.keep_ungrouped
    }

    pub(super) fn bucket(&self, workspace_id: &str) -> usize {
        self.membership
            .get(workspace_id)
            .copied()
            .filter(|&index| index < self.names.len())
            .unwrap_or(self.names.len())
    }

    pub(super) fn label(&self, index: usize) -> &str {
        self.names.get(index).map_or("Ungrouped", String::as_str)
    }

    pub(super) fn collapsed(&self, index: usize, agents: bool) -> bool {
        if index == self.names.len() {
            if agents {
                self.ungrouped_agents_collapsed
            } else {
                self.ungrouped_spaces_collapsed
            }
        } else if agents {
            self.collapsed_agents.contains(&index)
        } else {
            self.collapsed_spaces.contains(&index)
        }
    }

    fn assign(&mut self, workspace_id: String, index: usize) {
        if index < self.names.len() {
            self.membership.insert(workspace_id, index);
            self.collapsed_spaces.remove(&index);
        } else {
            self.membership.remove(&workspace_id);
            self.ungrouped_spaces_collapsed = false;
        }
    }

    fn delete(&mut self, index: usize, snapshot: Option<&ClientShellSnapshot>) {
        if index >= self.names.len() {
            return;
        }
        if let Some(snapshot) = snapshot {
            for (id, bucket) in self.buckets(snapshot) {
                if bucket == index {
                    self.membership.remove(id);
                }
            }
        }
        self.names.remove(index);
        self.keep_ungrouped = true;
        self.membership.retain(|_, bucket| {
            if *bucket == index {
                return false;
            }
            if *bucket > index {
                *bucket -= 1;
            }
            true
        });
        for collapsed in [&mut self.collapsed_spaces, &mut self.collapsed_agents] {
            *collapsed = collapsed
                .drain()
                .filter(|&i| i != index)
                .map(|i| i - usize::from(i > index))
                .collect();
        }
    }

    pub(super) fn buckets<'a>(&self, snapshot: &'a ClientShellSnapshot) -> HashMap<&'a str, usize> {
        // Keep Herdr's Git worktree blocks together. A linked checkout follows
        // its visible parent; standalone checkouts keep their own assignment.
        let mut parents = HashMap::new();
        for workspace in &snapshot.workspaces {
            if let Some(tree) = workspace
                .worktree
                .as_ref()
                .filter(|tree| !tree.is_linked_worktree)
            {
                parents
                    .entry(tree.key.as_str())
                    .or_insert_with(|| self.bucket(&workspace.workspace_id));
            }
        }
        snapshot
            .workspaces
            .iter()
            .map(|workspace| {
                let bucket = workspace
                    .worktree
                    .as_ref()
                    .filter(|tree| tree.is_linked_worktree)
                    .and_then(|tree| parents.get(tree.key.as_str()).copied())
                    .unwrap_or_else(|| self.bucket(&workspace.workspace_id));
                (workspace.workspace_id.as_str(), bucket)
            })
            .collect()
    }
}

pub(super) fn render_heading(
    buffer: &mut Buffer,
    rect: Rect,
    sections: &Sections,
    index: usize,
    agents: bool,
    drop_target: bool,
    palette: &Palette,
) {
    let marker = if sections.collapsed(index, agents) {
        "▸"
    } else {
        "▾"
    };
    let style = if drop_target {
        Style::default()
            .fg(super::panel_contrast_fg(palette))
            .bg(palette.accent)
    } else {
        Style::default().fg(palette.text)
    }
    .add_modifier(Modifier::BOLD);
    if drop_target {
        buffer.set_style(rect, style);
    }
    super::render::put_text(
        buffer,
        rect.x,
        rect.y,
        rect.width,
        &format!(" {marker} {}", sections.label(index)),
        style,
    );
}

#[derive(Debug)]
pub(super) struct Placement {
    workspace_id: String,
    pub(super) label: String,
    choices: Vec<SectionChoice>,
    pub(super) selected: usize,
}

#[derive(Debug)]
struct SectionChoice {
    label: String,
    spaces: Vec<String>,
    expanded: bool,
}

pub(super) struct ChoiceRow<'a> {
    pub(super) label: &'a str,
    pub(super) disclosure: Option<bool>,
    pub(super) child: bool,
    choice: usize,
}

impl Placement {
    pub(super) fn rows(&self) -> Vec<ChoiceRow<'_>> {
        let mut rows = Vec::new();
        for (choice, section) in self.choices.iter().enumerate() {
            rows.push(ChoiceRow {
                label: &section.label,
                disclosure: Some(section.expanded),
                child: false,
                choice,
            });
            if section.expanded {
                let mut spaces = section.spaces.iter().map(String::as_str).peekable();
                if spaces.peek().is_none() {
                    rows.push(ChoiceRow {
                        label: "No Spaces yet",
                        disclosure: None,
                        child: true,
                        choice,
                    });
                } else {
                    rows.extend(spaces.map(|label| ChoiceRow {
                        label,
                        disclosure: None,
                        child: true,
                        choice,
                    }));
                }
            }
        }
        for (offset, label) in ["+ Create a section…", "Leave ungrouped"]
            .into_iter()
            .enumerate()
        {
            rows.push(ChoiceRow {
                label,
                disclosure: None,
                child: false,
                choice: self.choices.len() + offset,
            });
        }
        rows
    }

    fn navigate(&mut self, key: KeyCode) -> bool {
        let rows = self.rows();
        match key {
            KeyCode::Char('j') | KeyCode::Down => {
                self.selected = (self.selected + 1).min(rows.len() - 1)
            }
            KeyCode::Char('k') | KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Char('h' | 'l') | KeyCode::Left | KeyCode::Right => {
                let choice = rows[self.selected].choice;
                if choice >= self.choices.len() {
                    return false;
                }
                let expanded = matches!(key, KeyCode::Char('l') | KeyCode::Right);
                if !expanded {
                    if let Some(header) = rows.iter().position(|row| row.choice == choice) {
                        self.selected = header;
                    }
                }
                self.choices[choice].expanded = expanded;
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
        workspace: Option<(String, String)>,
        rename_index: Option<usize>,
        input: TextEditor,
        error: Option<&'static str>,
    },
    Delete {
        index: usize,
        name: String,
    },
}

impl ClientShellState {
    pub(super) fn open_section_name(&mut self, workspace: Option<(String, String)>) {
        self.overlay = Some(ClientShellOverlay::Section(Dialog::Name {
            workspace,
            rename_index: None,
            input: TextEditor::default(),
            error: None,
        }));
    }

    pub(super) fn open_section_context_menu(&mut self, index: usize, x: u16, y: u16) {
        self.overlay = Some(ClientShellOverlay::ContextMenu(ClientContextMenuOverlay {
            target: ClientContextMenuTarget::Section { index },
            x,
            y,
            highlighted: 0,
        }));
    }

    pub(super) fn edit_section(&mut self, index: usize, action: ClientContextMenuAction) {
        let Some(name) = self.sections.names.get(index) else {
            return;
        };
        let dialog = match action {
            ClientContextMenuAction::Rename => Dialog::Name {
                workspace: None,
                rename_index: Some(index),
                input: TextEditor::new(name, false),
                error: None,
            },
            ClientContextMenuAction::Close => Dialog::Delete {
                index,
                name: name.clone(),
            },
            _ => return,
        };
        self.overlay = Some(ClientShellOverlay::Section(dialog));
    }

    pub(super) fn confirm_section_dialog(&mut self, outcome: &mut ClientShellInput) {
        if let Some(ClientShellOverlay::Section(Dialog::Delete { index, .. })) =
            self.overlay.as_ref()
        {
            self.sections.delete(*index, self.snapshot.as_deref());
            self.overlay = None;
            self.reveal_focused_workspace = true;
            outcome.repaint = true;
            self.persist_chrome_preferences(outcome);
        } else {
            self.save_section_name(outcome);
        }
    }

    pub(super) fn uses_space_sections(&self) -> bool {
        self.endpoints.len() == 1
            && self.active_endpoint_id.is_local()
            && !self.mobile_layout_active()
    }

    pub(super) fn prompt_workspace_section(
        &mut self,
        workspace_id: String,
        label: String,
        source_workspace: Option<&str>,
    ) {
        if self.uses_space_sections() && self.overlay.is_none() {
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
            let mut selected = 0;
            if let Some(snapshot) = self.snapshot.as_deref() {
                let buckets = self.sections.buckets(snapshot);
                if let Some(index) = source_workspace
                    .and_then(|id| buckets.get(id))
                    .filter(|&&index| index < choices.len())
                {
                    selected = *index;
                }
                for workspace in &snapshot.workspaces {
                    if workspace.workspace_id != workspace_id {
                        if let Some(choice) =
                            choices.get_mut(buckets[workspace.workspace_id.as_str()])
                        {
                            choice.spaces.push(workspace.label.clone());
                        }
                    }
                }
            }
            self.overlay = Some(ClientShellOverlay::Section(Dialog::Place(Placement {
                workspace_id,
                label,
                choices,
                selected,
            })));
        }
    }

    fn prompt_new_space_rename(&mut self, workspace_id: String, label: String) {
        self.overlay = Some(ClientShellOverlay::Rename(ClientRenameOverlay {
            title: "Name your new Space",
            input: TextEditor::new(&label, true),
            target: ClientRenameTarget::Workspace { workspace_id },
        }));
    }

    pub(super) fn assign_section(
        &mut self,
        workspace_id: String,
        index: usize,
        outcome: &mut ClientShellInput,
    ) {
        self.reveal_focused_workspace |= self.snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.focused_workspace_id.as_deref() == Some(workspace_id.as_str())
        });
        self.sections.assign(workspace_id, index);
        outcome.repaint = true;
        self.persist_chrome_preferences(outcome);
    }

    pub(super) fn toggle_section(
        &mut self,
        index: usize,
        agents: bool,
        outcome: &mut ClientShellInput,
    ) {
        if index > self.sections.names.len() {
            return;
        }
        if index == self.sections.names.len() {
            let collapsed = if agents {
                &mut self.sections.ungrouped_agents_collapsed
            } else {
                &mut self.sections.ungrouped_spaces_collapsed
            };
            *collapsed = !*collapsed;
        } else {
            let collapsed = if agents {
                &mut self.sections.collapsed_agents
            } else {
                &mut self.sections.collapsed_spaces
            };
            if !collapsed.remove(&index) {
                collapsed.insert(index);
            }
        }
        outcome.repaint = true;
        self.persist_chrome_preferences(outcome);
    }

    pub(super) fn section_choice(&mut self, index: usize, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::Section(Dialog::Place(placement))) = self.overlay.as_ref()
        else {
            return;
        };
        let Some(choice) = placement.rows().get(index).map(|row| row.choice) else {
            return;
        };
        let count = placement.choices.len();
        let workspace_id = placement.workspace_id.clone();
        let label = placement.label.clone();
        if choice < count {
            self.assign_section(workspace_id.clone(), choice, outcome);
            self.prompt_new_space_rename(workspace_id, label);
        } else if choice == count {
            self.open_section_name(Some((workspace_id, label)));
        } else {
            self.prompt_new_space_rename(workspace_id, label);
        }
        outcome.repaint = true;
    }

    pub(super) fn save_section_name(&mut self, outcome: &mut ClientShellInput) {
        let Some(ClientShellOverlay::Section(Dialog::Name {
            workspace,
            rename_index,
            input,
            error,
        })) = self.overlay.as_mut()
        else {
            return;
        };
        let name = input.trim();
        *error = if name.is_empty() {
            Some("Enter a section name")
        } else if name.eq_ignore_ascii_case("Ungrouped")
            || self
                .sections
                .names
                .iter()
                .enumerate()
                .any(|(index, other)| {
                    Some(index) != *rename_index && other.eq_ignore_ascii_case(name)
                })
        {
            Some("That section name is already in use")
        } else {
            None
        };
        outcome.repaint = true;
        if error.is_some() {
            return;
        }
        let index = if let Some(index) = *rename_index {
            if let Some(current) = self.sections.names.get_mut(index) {
                *current = name.to_owned();
            }
            index
        } else {
            let index = self.sections.names.len();
            self.sections.names.push(name.to_owned());
            index
        };
        let workspace = workspace.take();
        self.overlay = None;
        if let Some((workspace_id, label)) = workspace {
            self.assign_section(workspace_id.clone(), index, outcome);
            self.prompt_new_space_rename(workspace_id, label);
        } else {
            self.persist_chrome_preferences(outcome);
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
        match self.overlay.as_mut() {
            Some(ClientShellOverlay::Section(Dialog::Place(placement))) => {
                if key.code == KeyCode::Enter {
                    let index = placement.selected;
                    self.section_choice(index, outcome);
                } else {
                    outcome.repaint |= placement.navigate(key.code);
                }
            }
            Some(ClientShellOverlay::Section(Dialog::Name { input, error, .. })) => {
                if key.code == KeyCode::Enter {
                    self.confirm_section_dialog(outcome);
                } else if input.handle_key(key).is_some() {
                    *error = None;
                    outcome.repaint = true;
                }
            }
            Some(ClientShellOverlay::Section(Dialog::Delete { .. }))
                if key.code == KeyCode::Enter =>
            {
                self.confirm_section_dialog(outcome);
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
            Dialog::Place(placement) if text.len() == 1 => {
                if let Some(key) = text.chars().next() {
                    placement.navigate(KeyCode::Char(key));
                }
            }
            _ => {}
        }
    }
}
