//! User-defined sections of the local sidebar.
//!
//! Sections are presentation state: the server never sees them. A section is
//! addressed by its position in [`Sections::names`]; the position one past the
//! end is the implicit "Ungrouped" bucket. Positions are only meaningful for one
//! revision of the data, so anything that outlives a frame (dialogs, menus)
//! refers to a section by name, which is unique ignoring case.

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::api::schema::AgentStatus;

const UNGROUPED: &str = "Ungrouped";

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub(super) struct Sections {
    pub(super) names: Vec<String>,
    membership: BTreeMap<String, usize>,
    collapsed_spaces: BTreeSet<usize>,
    collapsed_agents: BTreeSet<usize>,
    /// Keeps the Ungrouped heading after the last named section is deleted.
    keep_ungrouped: bool,
    ungrouped_spaces_collapsed: bool,
    ungrouped_agents_collapsed: bool,
}

impl Sections {
    pub(super) fn is_empty(&self) -> bool {
        self.names.is_empty() && !self.keep_ungrouped
    }

    /// Drops references to sections that do not exist, so a damaged file cannot
    /// make Spaces jump into a section that is created later.
    pub(super) fn repair(&mut self) {
        let count = self.names.len();
        self.membership.retain(|_, index| *index < count);
        self.collapsed_spaces.retain(|index| *index < count);
        self.collapsed_agents.retain(|index| *index < count);
    }

    pub(super) fn bucket(&self, workspace_id: &str) -> usize {
        self.membership
            .get(workspace_id)
            .copied()
            .unwrap_or(self.names.len())
    }

    /// The section's name, or `None` for Ungrouped.
    pub(super) fn name(&self, index: usize) -> Option<&str> {
        self.names.get(index).map(String::as_str)
    }

    pub(super) fn position(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.names
            .iter()
            .position(|other| other.to_lowercase() == name)
    }

    /// Inverse of [`Self::name`]. Fails when a named section no longer exists.
    fn resolve(&self, name: Option<&str>) -> Option<usize> {
        name.map_or(Some(self.names.len()), |name| self.position(name))
    }

    pub(super) fn push(&mut self, name: String) {
        self.names.push(name);
    }

    /// Why `name` cannot be used, ignoring the section currently called `current`.
    pub(super) fn name_error(&self, name: &str, current: Option<&str>) -> Option<&'static str> {
        if name.is_empty() {
            return Some("Enter a section name");
        }
        let taken = self.position(name);
        let own = current.and_then(|current| self.position(current));
        (name.to_lowercase() == UNGROUPED.to_lowercase() || (taken.is_some() && taken != own))
            .then_some("That section name is already in use")
    }

    pub(super) fn collapsed(&self, index: usize, agents: bool) -> bool {
        match (index < self.names.len(), agents) {
            (true, true) => self.collapsed_agents.contains(&index),
            (true, false) => self.collapsed_spaces.contains(&index),
            (false, true) => self.ungrouped_agents_collapsed,
            (false, false) => self.ungrouped_spaces_collapsed,
        }
    }

    fn set_collapsed(&mut self, index: usize, agents: bool, collapsed: bool) {
        if index < self.names.len() {
            let set = if agents {
                &mut self.collapsed_agents
            } else {
                &mut self.collapsed_spaces
            };
            if collapsed {
                set.insert(index);
            } else {
                set.remove(&index);
            }
        } else if agents {
            self.ungrouped_agents_collapsed = collapsed;
        } else {
            self.ungrouped_spaces_collapsed = collapsed;
        }
    }

    /// Moves a Space and expands the destination so it stays visible.
    fn assign(&mut self, workspace_id: String, index: usize) {
        if index < self.names.len() {
            self.membership.insert(workspace_id, index);
        } else {
            self.membership.remove(&workspace_id);
        }
        self.set_collapsed(index, false, false);
    }

    /// Rewrites every stored position. `None` drops whatever referred to it.
    fn reindex(&mut self, position: impl Fn(usize) -> Option<usize>) {
        self.membership = std::mem::take(&mut self.membership)
            .into_iter()
            .filter_map(|(id, index)| Some((id, position(index)?)))
            .collect();
        for set in [&mut self.collapsed_spaces, &mut self.collapsed_agents] {
            *set = std::mem::take(set)
                .into_iter()
                .filter_map(&position)
                .collect();
        }
    }

    fn delete(&mut self, index: usize) {
        if index >= self.names.len() {
            return;
        }
        self.names.remove(index);
        self.keep_ungrouped = true;
        self.reindex(|i| match i.cmp(&index) {
            std::cmp::Ordering::Less => Some(i),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(i - 1),
        });
    }

    fn swap(&mut self, a: usize, b: usize) {
        if a.max(b) >= self.names.len() {
            return;
        }
        self.names.swap(a, b);
        self.reindex(|i| {
            Some(if i == a {
                b
            } else if i == b {
                a
            } else {
                i
            })
        });
    }

    /// Forgets Spaces that no longer exist. Herdr hands out the ID of a closed
    /// Space again after a server restart, and the new Space must not inherit
    /// the old one's section.
    fn retain_spaces(&mut self, exists: impl Fn(&str) -> bool) -> bool {
        let before = self.membership.len();
        self.membership.retain(|id, _| exists(id));
        self.membership.len() != before
    }

    /// The section of every Space, keeping Herdr's Git worktree blocks together:
    /// a linked checkout follows its visible parent, while a checkout without one
    /// keeps its own assignment.
    pub(super) fn buckets<'a>(&self, snapshot: &'a ClientShellSnapshot) -> HashMap<&'a str, usize> {
        let mut parents = HashMap::new();
        for (worktree, id) in snapshot.workspaces.iter().filter_map(parent_checkout) {
            parents.entry(worktree).or_insert_with(|| self.bucket(id));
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

    /// Splits sidebar entries by section, in display order. The last group is
    /// always Ungrouped.
    pub(super) fn arrange(
        &self,
        snapshot: &ClientShellSnapshot,
        entries: Vec<WorkspaceEntry>,
    ) -> Vec<Vec<WorkspaceEntry>> {
        let buckets = self.buckets(snapshot);
        let mut groups = Vec::new();
        groups.resize_with(self.names.len() + 1, Vec::new);
        for entry in entries {
            let id = snapshot.workspaces[entry.index].workspace_id.as_str();
            groups[buckets[id]].push(entry);
        }
        groups
    }
}

fn parent_checkout(workspace: &ClientShellWorkspace) -> Option<(&str, &str)> {
    workspace
        .worktree
        .as_ref()
        .filter(|tree| !tree.is_linked_worktree)
        .map(|tree| (tree.key.as_str(), workspace.workspace_id.as_str()))
}

/// The Space whose assignment decides where `workspace_id` is shown.
pub(super) fn section_owner<'a>(
    snapshot: &'a ClientShellSnapshot,
    workspace_id: &'a str,
) -> &'a str {
    snapshot
        .workspaces
        .iter()
        .find(|workspace| workspace.workspace_id == workspace_id)
        .and_then(|workspace| workspace.worktree.as_ref())
        .filter(|tree| tree.is_linked_worktree)
        .and_then(|tree| {
            snapshot
                .workspaces
                .iter()
                .filter_map(parent_checkout)
                .find_map(|(key, id)| (key == tree.key).then_some(id))
        })
        .unwrap_or(workspace_id)
}

/// What a collapsed heading still tells about the rows it hides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct HiddenRows {
    count: usize,
    status: Option<AgentStatus>,
}

impl FromIterator<AgentStatus> for HiddenRows {
    fn from_iter<T: IntoIterator<Item = AgentStatus>>(statuses: T) -> Self {
        statuses
            .into_iter()
            .fold(Self::default(), |hidden, status| Self {
                count: hidden.count + 1,
                status: hidden
                    .status
                    .into_iter()
                    .chain([status])
                    .max_by_key(|status| status_priority(*status)),
            })
    }
}

pub(super) struct Heading<'a> {
    pub(super) sections: &'a Sections,
    pub(super) index: usize,
    /// Present exactly when the section is collapsed.
    pub(super) hidden: Option<HiddenRows>,
    pub(super) drop_target: bool,
}

impl Heading<'_> {
    pub(super) fn render(&self, buffer: &mut Buffer, rect: Rect, config: &ClientShellConfig) {
        let palette = &config.palette;
        let style = if self.drop_target {
            Style::default()
                .fg(super::panel_contrast_fg(palette))
                .bg(palette.accent)
        } else {
            Style::default().fg(palette.text)
        }
        .add_modifier(Modifier::BOLD);
        if self.drop_target {
            buffer.set_style(rect, style);
        }
        let mut label_width = rect.width;
        if let Some(hidden) = self.hidden.filter(|hidden| hidden.count > 0) {
            // A collapsed section must not hide that an agent needs attention.
            let status = hidden
                .status
                .filter(|status| !matches!(status, AgentStatus::Idle | AgentStatus::Unknown));
            let count = hidden.count.to_string();
            // The count, then a space and the status, then a blank last cell.
            let width = count.len() as u16 + if status.is_some() { 3 } else { 1 };
            if rect.width > width + 6 {
                label_width = rect.width - width - 1;
                let on_accent = |other: Style| if self.drop_target { style } else { other };
                super::render::put_text(
                    buffer,
                    rect.right() - width,
                    rect.y,
                    count.len() as u16,
                    &count,
                    on_accent(Style::default().fg(palette.overlay0)),
                );
                if let Some(status) = status {
                    super::render::put_text(
                        buffer,
                        rect.right() - 2,
                        rect.y,
                        1,
                        status_icon(status, config.status_indicators),
                        on_accent(Style::default().fg(status_color(status, palette))),
                    );
                }
            }
        }
        let marker = if self.hidden.is_some() { "▸" } else { "▾" };
        let name = self.sections.name(self.index).unwrap_or(UNGROUPED);
        super::render::put_text(
            buffer,
            rect.x,
            rect.y,
            label_width,
            &format!(" {marker} {name}"),
            style,
        );
    }
}

impl ClientShellState {
    /// Sections apply to the full sidebar of a single local server.
    pub(super) fn uses_space_sections(&self) -> bool {
        self.endpoints.len() == 1
            && self.active_endpoint_id.is_local()
            && !self.mobile_layout_active()
    }

    /// Whether the expanded sidebar currently shows section headings.
    pub(super) fn shows_space_sections(&self) -> bool {
        self.uses_space_sections() && !self.sidebar_collapsed && !self.sections.is_empty()
    }

    /// Every client of a session shares one preferences file. Start from what is
    /// saved, so an edit here keeps the sections another window created.
    pub(super) fn reload_sections(&mut self) {
        let saved = self
            .config
            .preferences_path
            .as_deref()
            .and_then(preferences::load);
        if let Some(saved) = saved {
            self.sections = saved.sections;
        }
    }

    pub(super) fn store_sections(&mut self, outcome: &mut ClientShellInput) {
        outcome.repaint = true;
        self.store_chrome_preferences(outcome);
    }

    /// Runs before `next` replaces the current snapshot of the active server.
    pub(super) fn forget_closed_spaces(&mut self, next: &ClientShellSnapshot) {
        let Some(previous) = self.snapshot.as_deref().filter(|previous| {
            self.active_endpoint_id.is_local() && previous.boot_id == next.boot_id
        }) else {
            return;
        };
        let closed = previous
            .workspaces
            .iter()
            .map(|workspace| &workspace.workspace_id)
            .filter(|id| {
                self.sections.membership.contains_key(*id)
                    && next.workspaces.iter().all(|open| open.workspace_id != **id)
            })
            .cloned()
            .collect::<HashSet<_>>();
        self.forget_spaces(&closed);
    }

    pub(super) fn forget_spaces(&mut self, closed: &HashSet<String>) {
        if closed.is_empty() {
            return;
        }
        self.reload_sections();
        if self.sections.retain_spaces(|id| !closed.contains(id)) {
            self.store_chrome_preferences(&mut ClientShellInput::default());
        }
    }

    /// Moves a Space to the named section, or to Ungrouped for `None`.
    pub(super) fn assign_section(
        &mut self,
        workspace_id: String,
        section: Option<&str>,
        outcome: &mut ClientShellInput,
    ) {
        let owner = self.snapshot.as_deref().map_or_else(
            || workspace_id.clone(),
            |snapshot| section_owner(snapshot, &workspace_id).to_owned(),
        );
        self.reveal_focused_workspace |= self.snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.focused_workspace_id.as_deref() == Some(workspace_id.as_str())
        });
        self.reload_sections();
        if let Some(index) = self.sections.resolve(section) {
            self.sections.assign(owner, index);
        }
        self.store_sections(outcome);
    }

    pub(super) fn toggle_section(
        &mut self,
        index: usize,
        agents: bool,
        outcome: &mut ClientShellInput,
    ) {
        let name = self.sections.name(index).map(str::to_owned);
        let collapse = !self.sections.collapsed(index, agents);
        self.reload_sections();
        if let Some(index) = self.sections.resolve(name.as_deref()) {
            self.sections.set_collapsed(index, agents, collapse);
        }
        self.store_sections(outcome);
    }

    pub(super) fn delete_section(&mut self, name: &str, outcome: &mut ClientShellInput) {
        self.reload_sections();
        if let Some(index) = self.sections.position(name) {
            self.sections.delete(index);
        }
        self.reveal_focused_workspace = true;
        self.store_sections(outcome);
    }

    pub(super) fn move_section(&mut self, name: &str, up: bool, outcome: &mut ClientShellInput) {
        self.reload_sections();
        if let Some(index) = self.sections.position(name) {
            if up && index > 0 {
                self.sections.swap(index, index - 1);
            } else if !up {
                self.sections.swap(index, index + 1);
            }
        }
        self.store_sections(outcome);
    }
}
