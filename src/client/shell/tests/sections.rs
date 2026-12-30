use super::*;

fn shell() -> ClientShellState {
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&config()));
    state.set_snapshot(Box::new(snapshot()));
    state.set_pane_surface(surface());
    state
}

fn config() -> Config {
    Config {
        onboarding: Some(false),
        ..Config::default()
    }
}

fn mouse(state: &mut ClientShellState, kind: MouseEventKind, rect: Rect) -> ClientShellInput {
    state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
        kind,
        column: rect.x + rect.width / 2,
        row: rect.y,
        modifiers: KeyModifiers::empty(),
    })])
}

#[test]
fn picker_supports_jk_then_types_them_as_section_name() {
    let mut state = shell();
    state.sections.names = vec!["Work".into(), "Personal".into()];
    state.place_new_workspace("ws_1".into(), "client-shell".into(), None);
    state.handle_input_bytes(b"jjk\r");
    assert_eq!(state.sections.bucket("ws_1"), 1);
    assert!(matches!(state.overlay, Some(ClientShellOverlay::Rename(_))));
    state.handle_input_bytes(b"\x1b");
    state.place_new_workspace("ws_1".into(), "client-shell".into(), None);
    state.handle_input_bytes(b"jj\rjk\r");
    assert_eq!(state.sections.names, ["Work", "Personal", "jk"]);
    assert_eq!(state.sections.bucket("ws_1"), 2);
    let rename = state.handle_input_bytes(b"new-name\r");
    assert!(
        matches!(&rename.actions[..], [ClientShellAction::Endpoint { request, .. }]
        if matches!(&request.method, crate::api::schema::Method::WorkspaceRename(params)
            if params.workspace_id == "ws_1" && params.label == "new-name"))
    );
}

#[test]
fn picker_previews_existing_spaces_without_assigning_and_pads_its_title() {
    let mut state = shell();
    state.sections.names.push("Work".into());
    state.assign_section(
        "ws_1".into(),
        Some("Work"),
        &mut ClientShellInput::default(),
    );
    state.place_new_workspace("new".into(), "New".into(), None);
    let frame = state.compose(106, 34).expect("picker");
    let first = usize::from(state.hits.section_choices[0].0.y);
    let rows = frame_rows(&frame);
    let rect = state.hits.section_choices[0].0;
    assert!(rows[first - 2].contains("Add “New” to a section"));
    let blank: String = rows[first - 1]
        .chars()
        .skip(rect.x.into())
        .take(rect.width.into())
        .collect();
    assert!(blank.trim().is_empty());
    state.handle_input_bytes(b"l");
    let expanded = state.compose(106, 34).expect("expanded picker");
    let preview = state.hits.section_choices[1].0;
    assert!(frame_rows(&expanded)[usize::from(preview.y)].contains("client-shell"));
    assert_eq!(state.sections.bucket("new"), 1);
    state.handle_input_bytes(b"jh");
    state.compose(106, 34).expect("collapsed picker");
    assert_eq!(state.hits.section_choices.len(), 3);
    state.handle_input_bytes(b"\r");
    assert_eq!(state.sections.bucket("new"), 0);
    assert!(matches!(state.overlay, Some(ClientShellOverlay::Rename(_))));
    let renamed = state.compose(106, 34).expect("rename popup");
    let rows = frame_rows(&renamed);
    let title = rows
        .iter()
        .position(|row| row.contains("Name your new Space"))
        .unwrap();
    assert!(!rows[title + 1].contains("New"));
    assert!(rows[title + 2].contains("New"));
}

#[test]
fn active_section_collapses_fully_without_an_extra_gap_before_next_header() {
    let mut state = shell();
    state.config.spaces.row_gap = 1;
    state.sections.names = vec!["Work".into(), "Personal".into()];
    state.assign_section(
        "ws_1".into(),
        Some("Work"),
        &mut ClientShellInput::default(),
    );
    state.compose(106, 34).expect("expanded active section");
    let heading = state.hits.space_sections[0].0;
    assert_eq!(
        state.hits.workspaces[0].rect.bottom(),
        state.hits.space_sections[1].0.y
    );
    let collapse = mouse(&mut state, MouseEventKind::Down(MouseButton::Left), heading);
    assert!(collapse.actions.is_empty());
    let frame = state.compose(106, 34).expect("collapsed active section");
    assert!(state.hits.workspaces.is_empty());
    assert!(frame_rows(&frame)[usize::from(heading.y)].contains("▸ Work"));
    assert_eq!(
        state
            .snapshot
            .as_ref()
            .unwrap()
            .focused_workspace_id
            .as_deref(),
        Some("ws_1")
    );
}

#[test]
fn drag_to_header_changes_display_group_without_server_action() {
    let mut state = shell();
    state.sections.names.push("Work".into());
    state.compose(106, 34).expect("sectioned workspace sidebar");
    let workspace = state.hits.workspaces[0].rect;
    let work = state.hits.space_sections[0].0;
    mouse(
        &mut state,
        MouseEventKind::Down(MouseButton::Left),
        workspace,
    );
    mouse(&mut state, MouseEventKind::Drag(MouseButton::Left), work);
    assert_eq!(state.hovered_section, Some(0));
    let drop = mouse(&mut state, MouseEventKind::Up(MouseButton::Left), work);
    assert!(drop.actions.is_empty());
    assert_eq!(state.sections.bucket("ws_1"), 0);

    state.compose(106, 34).expect("grouped workspace");
    let workspace = state.hits.workspaces[0].rect;
    let ungrouped = state.hits.space_sections[1].0;
    mouse(
        &mut state,
        MouseEventKind::Down(MouseButton::Left),
        workspace,
    );
    mouse(
        &mut state,
        MouseEventKind::Drag(MouseButton::Left),
        ungrouped,
    );
    mouse(&mut state, MouseEventKind::Up(MouseButton::Left), ungrouped);
    assert_eq!(state.sections.bucket("ws_1"), 1);
}

#[test]
fn escape_skips_placement_and_the_picker_is_centered() {
    let mut state = shell();
    state.place_new_workspace("ws_1".into(), "client-shell".into(), None);
    state.compose(100, 34).expect("workspace picker");
    let first = state.hits.section_choices[0].0;
    assert_eq!(first.x * 2 + first.width, 100);
    assert!((first.y as i32 - 17).abs() <= 3);
    state.handle_input_bytes(b"\x1b");
    assert!(state.overlay.is_none());
    assert!(state.sections.is_empty());
}

#[test]
fn agents_follow_workspace_assignment_and_have_independent_collapse() {
    let mut state = shell();
    let mut projected = snapshot();
    projected.agents.push(ClientShellAgent {
        pane_id: "pane_1".into(),
        workspace_id: "ws_1".into(),
        tab_id: "tab_1".into(),
        name: Some("Example agent".into()),
        display_agent: None,
        agent: None,
        title: None,
        terminal_title: None,
        terminal_title_stripped: None,
        agent_status: AgentStatus::Idle,
        state_change_seq: 0,
        state_labels: Vec::new(),
        tokens: Vec::new(),
        focused: false,
    });
    state.set_snapshot(Box::new(projected));
    state.set_pane_surface(surface());
    state.sections.names = vec!["Work".into(), "Personal".into()];
    let mut outcome = ClientShellInput::default();
    state.assign_section("ws_1".into(), Some("Personal"), &mut outcome);
    state.compose(106, 34).expect("sectioned agent sidebar");
    assert_eq!(state.hits.agent_sections.len(), 1);
    assert_eq!(state.hits.agent_sections[0].1, 1);
    assert_eq!(state.hits.agents.len(), 1);
    state.toggle_section(1, true, &mut outcome);
    state.compose(106, 34).expect("collapsed agents");
    assert!(state.hits.agents.is_empty());
    assert!(!state.sections.collapsed(1, false));
    assert_eq!(state.hits.workspaces.len(), 1);
}

#[test]
fn new_workspace_defaults_to_the_source_section() {
    let mut state = shell();
    state.sections.names = vec!["Work".into(), "Personal".into()];
    state.assign_section(
        "ws_1".into(),
        Some("Personal"),
        &mut ClientShellInput::default(),
    );
    state.place_new_workspace("new".into(), "New".into(), Some("ws_1"));
    state.handle_input_bytes(b"\r");
    assert_eq!(state.sections.bucket("new"), 1);
}

#[test]
fn right_click_renames_and_deletes_without_closing_spaces() {
    let mut state = shell();
    state.sections.names = vec!["Work".into(), "Personal".into()];
    let mut outcome = ClientShellInput::default();
    state.assign_section("ws_1".into(), Some("Work"), &mut outcome);
    state.assign_section("other".into(), Some("Personal"), &mut outcome);
    state.toggle_section(1, true, &mut outcome);
    state.compose(106, 34).expect("group headings");
    let heading = state.hits.space_sections[0].0;
    mouse(
        &mut state,
        MouseEventKind::Down(MouseButton::Right),
        heading,
    );
    state.handle_input_bytes(b"\r");
    state.handle_input_bytes(b" stuff\r");
    assert_eq!(state.sections.names[0], "Work stuff");
    assert_eq!(state.sections.bucket("ws_1"), 0);

    mouse(
        &mut state,
        MouseEventKind::Down(MouseButton::Right),
        heading,
    );
    state.handle_input_bytes(b"\x1b[B\x1b[B\r");
    let confirmed = state.handle_input_bytes(b"\r");
    assert!(confirmed.actions.is_empty());
    assert_eq!(state.sections.names, ["Personal"]);
    assert_eq!(state.sections.bucket("ws_1"), 1);
    assert_eq!(state.sections.bucket("other"), 0);
    assert!(state.sections.collapsed(0, true));

    state.activate_section_context_action(
        "Personal".into(),
        ClientContextMenuAction::Close,
        &mut outcome,
    );
    state.handle_input_bytes(b"\r");
    state.compose(106, 34).expect("Ungrouped after last delete");
    let ungrouped = state.hits.space_sections[0].0;
    mouse(
        &mut state,
        MouseEventKind::Down(MouseButton::Left),
        ungrouped,
    );
    state.compose(106, 34).expect("collapsed Ungrouped");
    assert!(state.hits.workspaces.is_empty());
    assert!(!state.sections.collapsed(0, true));
}

fn workspace(id: &str, status: AgentStatus) -> ClientShellWorkspace {
    ClientShellWorkspace {
        workspace_id: id.into(),
        label: id.into(),
        agent_status: status,
        focused: false,
        worktree: None,
        ..snapshot().workspaces.remove(0)
    }
}

fn checkout(id: &str, linked: bool) -> ClientShellWorkspace {
    let mut workspace = workspace(id, AgentStatus::Idle);
    workspace.worktree = Some(ClientShellWorktree {
        key: "/repo".into(),
        label: "repo".into(),
        is_linked_worktree: linked,
    });
    workspace
}

fn show(state: &mut ClientShellState, extra: Vec<ClientShellWorkspace>) {
    let mut projected = snapshot();
    projected.workspaces.extend(extra);
    state.set_snapshot(Box::new(projected));
    state.set_pane_surface(surface());
}

fn drag(state: &mut ClientShellState, from: Rect, to: Rect) -> ClientShellInput {
    mouse(state, MouseEventKind::Down(MouseButton::Left), from);
    mouse(state, MouseEventKind::Drag(MouseButton::Left), to);
    mouse(state, MouseEventKind::Up(MouseButton::Left), to)
}

struct PreferencesFile(std::path::PathBuf);

impl PreferencesFile {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "herdr-shell-sections-{name}-{}.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        Self(path)
    }

    fn client(&self) -> ClientShellState {
        let config =
            ClientShellConfig::from_config(&config()).with_preferences_path(self.0.clone());
        let mut state = ClientShellState::new(config);
        show(&mut state, Vec::new());
        state
    }
}

impl Drop for PreferencesFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn collapsed_heading_counts_spaces_and_shows_the_most_urgent_status() {
    let mut state = shell();
    show(
        &mut state,
        vec![
            workspace("busy", AgentStatus::Working),
            workspace("stuck", AgentStatus::Blocked),
        ],
    );
    state.sections.names = vec!["Work".into()];
    let mut outcome = ClientShellInput::default();
    state.assign_section("busy".into(), Some("Work"), &mut outcome);
    state.assign_section("stuck".into(), Some("Work"), &mut outcome);
    state.toggle_section(0, false, &mut outcome);
    let frame = state.compose(106, 34).expect("collapsed section");
    let heading = state.hits.space_sections[0].0;
    let row = &frame_rows(&frame)[usize::from(heading.y)];
    let row: String = row.chars().take(heading.right().into()).collect();
    assert!(row.contains("▸ Work"), "{row}");
    assert!(row.trim_end().ends_with("2 ●"), "{row}");
}

#[test]
fn dropping_a_space_between_others_joins_their_section() {
    let mut state = shell();
    show(
        &mut state,
        vec![
            workspace("a", AgentStatus::Idle),
            workspace("b", AgentStatus::Idle),
        ],
    );
    state.sections.names = vec!["Work".into()];
    let mut outcome = ClientShellInput::default();
    state.assign_section("a".into(), Some("Work"), &mut outcome);
    state.assign_section("b".into(), Some("Work"), &mut outcome);
    state.compose(106, 40).expect("sectioned sidebar");
    let rect_of = |state: &ClientShellState, id: &str| {
        let hit = state.hits.workspaces.iter();
        hit.clone().find(|hit| hit.workspace_id == id).unwrap().rect
    };
    let (from, to) = (rect_of(&state, "ws_1"), rect_of(&state, "b"));
    let drop = drag(&mut state, from, to);
    assert_eq!(state.sections.bucket("ws_1"), 0);
    assert_eq!(drop.actions.len(), 1, "the Space is also reordered");

    // The slot below the last Space belongs to the last visible section.
    state.compose(106, 40).expect("everything in Work");
    state.assign_section("ws_1".into(), None, &mut outcome);
    state.compose(106, 40).expect("ws_1 ungrouped");
    let (from, last) = (rect_of(&state, "a"), rect_of(&state, "ws_1"));
    drag(
        &mut state,
        from,
        Rect::new(last.x, last.bottom(), last.width, 1),
    );
    assert_eq!(state.sections.bucket("a"), 1);
}

#[test]
fn moving_a_linked_worktree_moves_its_whole_checkout_group() {
    let mut state = shell();
    show(
        &mut state,
        vec![checkout("main", false), checkout("topic", true)],
    );
    state.sections.names = vec!["Work".into()];
    state.open_move_to_section("topic");
    let Some(ClientShellOverlay::Section(section_dialogs::Dialog::Place(placement))) =
        &state.overlay
    else {
        panic!("move dialog");
    };
    assert_eq!(placement.space.label, "main");
    assert_eq!(placement.selected, 2, "Ungrouped is preselected");
    state.handle_input_bytes(b"kk\r");
    assert!(state.overlay.is_none(), "moving does not ask for a name");
    let buckets = state.sections.buckets(state.snapshot.as_deref().unwrap());
    assert_eq!((buckets["main"], buckets["topic"]), (0, 0));
}

#[test]
fn sections_can_be_reordered_with_their_spaces() {
    let mut state = shell();
    state.sections.names = vec!["Work".into(), "Personal".into(), "Ops".into()];
    let mut outcome = ClientShellInput::default();
    state.assign_section("ws_1".into(), Some("Personal"), &mut outcome);
    state.toggle_section(1, false, &mut outcome);
    state.move_section("Personal", true, &mut outcome);
    assert_eq!(state.sections.names, ["Personal", "Work", "Ops"]);
    assert_eq!(state.sections.bucket("ws_1"), 0);
    assert!(state.sections.collapsed(0, false));
    assert!(!state.sections.collapsed(1, false));
    state.move_section("Personal", true, &mut outcome);
    state.move_section("Ops", false, &mut outcome);
    assert_eq!(state.sections.names, ["Personal", "Work", "Ops"]);
}

#[test]
fn section_names_are_unique_ignoring_case() {
    let mut state = shell();
    state.sections.names = vec!["Écoute".into()];
    for (typed, valid) in [
        ("écoute", false),
        ("  ungrouped ", false),
        (" ", false),
        ("Other", true),
    ] {
        state.open_section_name();
        state.handle_input_bytes(format!("{typed}\r").as_bytes());
        assert_eq!(state.overlay.is_none(), valid, "{typed:?}");
        state.overlay = None;
    }
    assert_eq!(state.sections.names, ["Écoute", "Other"]);
    // A section may change the case of its own name.
    state.activate_section_context_action(
        "Other".into(),
        ClientContextMenuAction::Rename,
        &mut ClientShellInput::default(),
    );
    state.handle_input_bytes(b"\x15OTHER\r");
    assert_eq!(state.sections.names, ["Écoute", "OTHER"]);
}

#[test]
fn clients_of_one_session_keep_each_others_sections() {
    let file = PreferencesFile::new("shared");
    let (mut first, mut second) = (file.client(), file.client());
    first.open_section_name();
    first.handle_input_bytes(b"First\r");
    // Saving an unrelated preference must not drop what the other client saved.
    second.persist_chrome_preferences(&mut ClientShellInput::default());
    second.open_section_name();
    second.handle_input_bytes(b"Second\r");
    assert_eq!(second.sections.names, ["First", "Second"]);
    first.assign_section(
        "ws_1".into(),
        Some("Second"),
        &mut ClientShellInput::default(),
    );
    let restored = file.client();
    assert_eq!(restored.sections.names, ["First", "Second"]);
    assert_eq!(restored.sections.bucket("ws_1"), 1);
}

#[test]
fn a_reused_space_id_does_not_inherit_the_closed_spaces_section() {
    let file = PreferencesFile::new("reused");
    let mut state = file.client();
    let mut outcome = ClientShellInput::default();
    state.sections.names = vec!["Work".into()];
    state.store_sections(&mut outcome);
    show(&mut state, vec![workspace("w9", AgentStatus::Idle)]);
    state.assign_section("w9".into(), Some("Work"), &mut outcome);
    show(&mut state, Vec::new());
    assert_eq!(state.sections.bucket("w9"), 1, "closed while attached");
    assert_eq!(file.client().sections.bucket("w9"), 1, "and on disk");

    // Closed while no client was watching.
    state.assign_section("w9".into(), Some("Work"), &mut outcome);
    let mut later = file.client();
    assert_eq!(later.sections.bucket("w9"), 0);
    later.place_new_workspace("w9".into(), "w9".into(), None);
    later.handle_input_bytes(b"\x1b");
    assert_eq!(later.sections.bucket("w9"), 1);
}

#[test]
fn sections_saved_by_earlier_builds_still_load() {
    let file = PreferencesFile::new("legacy");
    std::fs::write(
        &file.0,
        r#"{"sections":{"names":["Work","Personal"],"membership":{"ws_1":1,"bad":7},
            "collapsed_spaces":[1],"collapsed_agents":[9],"keep_ungrouped":false,
            "ungrouped_spaces_collapsed":true,"ungrouped_agents_collapsed":false}}"#,
    )
    .unwrap();
    let mut state = file.client();
    assert_eq!(state.sections.names, ["Work", "Personal"]);
    assert_eq!(state.sections.bucket("ws_1"), 1);
    assert!(state.sections.collapsed(1, false));
    assert!(state.sections.collapsed(2, false));
    // A position past the end must not turn into the next section created.
    state.open_section_name();
    state.handle_input_bytes(b"Third\r");
    assert!(!state.sections.collapsed(2, true));
    assert_eq!(state.sections.bucket("bad"), 3);
}
