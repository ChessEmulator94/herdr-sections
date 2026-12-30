use super::*;

fn shell() -> ClientShellState {
    let mut config = Config::default();
    config.onboarding = Some(false);
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
    state.set_snapshot(Box::new(snapshot()));
    state.set_pane_surface(surface());
    state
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
    state.prompt_workspace_section("ws_1".into(), "client-shell".into(), None);
    state.handle_input_bytes(b"jjk\r");
    assert_eq!(state.sections.bucket("ws_1"), 1);
    assert!(matches!(state.overlay, Some(ClientShellOverlay::Rename(_))));
    state.handle_input_bytes(b"\x1b");
    state.prompt_workspace_section("ws_1".into(), "client-shell".into(), None);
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
    state.assign_section("ws_1".into(), 0, &mut ClientShellInput::default());
    state.prompt_workspace_section("new".into(), "New".into(), None);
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
    state.assign_section("ws_1".into(), 0, &mut ClientShellInput::default());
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
    state.prompt_workspace_section("ws_1".into(), "client-shell".into(), None);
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
    state.assign_section("ws_1".into(), 1, &mut outcome);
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
    state.assign_section("ws_1".into(), 1, &mut ClientShellInput::default());
    state.prompt_workspace_section("new".into(), "New".into(), Some("ws_1"));
    state.handle_input_bytes(b"\r");
    assert_eq!(state.sections.bucket("new"), 1);
}

#[test]
fn right_click_renames_and_deletes_without_closing_spaces() {
    let mut state = shell();
    state.sections.names = vec!["Work".into(), "Personal".into()];
    let mut outcome = ClientShellInput::default();
    state.assign_section("ws_1".into(), 0, &mut outcome);
    state.assign_section("other".into(), 1, &mut outcome);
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
    state.handle_input_bytes(b"\x1b[B\r");
    let confirmed = state.handle_input_bytes(b"\r");
    assert!(confirmed.actions.is_empty());
    assert_eq!(state.sections.names, ["Personal"]);
    assert_eq!(state.sections.bucket("ws_1"), 1);
    assert_eq!(state.sections.bucket("other"), 0);
    assert!(state.sections.collapsed(0, true));

    state.edit_section(0, ClientContextMenuAction::Close);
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
