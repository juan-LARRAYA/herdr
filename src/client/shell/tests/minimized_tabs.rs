use super::*;

fn agent(number: usize) -> crate::protocol::ClientShellAgent {
    crate::protocol::ClientShellAgent {
        pane_id: format!("pane_{number}"),
        workspace_id: "ws_1".into(),
        tab_id: format!("tab_{number}"),
        name: None,
        display_agent: None,
        agent: Some("claude".into()),
        title: None,
        terminal_title: None,
        terminal_title_stripped: Some(format!("chat {number}")),
        agent_status: AgentStatus::Idle,
        state_change_seq: 0,
        state_labels: Vec::new(),
        tokens: Vec::new(),
        focused: number == 1,
    }
}

fn three_tabs() -> ClientShellState {
    let mut projected = snapshot();
    for number in 2..=3 {
        let mut tab = projected.tabs[0].clone();
        tab.tab_id = format!("tab_{number}");
        tab.number = number;
        tab.label = format!("label {number}");
        tab.focused = false;
        projected.tabs.push(tab);
        let mut pane = projected.panes[0].clone();
        pane.pane_id = format!("pane_{number}");
        pane.tab_id = format!("tab_{number}");
        pane.focused = false;
        projected.panes.push(pane);
    }
    projected.agents = (1..=3).map(agent).collect();
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    state.set_snapshot(Box::new(projected));
    state.set_pane_surface(surface());
    state.tick_minimized_tabs(&mut ClientShellInput::default());
    state
}

fn focus(state: &mut ClientShellState, tab_id: &str) {
    let mut update = state.snapshot.as_deref().expect("snapshot").clone();
    update.focused_tab_id = Some(tab_id.into());
    for tab in &mut update.tabs {
        tab.focused = tab.tab_id == tab_id;
    }
    state.snapshot = Some(Box::new(update));
    state.tick_minimized_tabs(&mut ClientShellInput::default());
}

fn requested(outcome: &ClientShellInput) -> String {
    format!("{:?}", outcome.actions)
}

fn mouse(state: &mut ClientShellState, kind: MouseEventKind, rect: Rect) -> ClientShellInput {
    state.handle_raw_events(vec![RawInputEvent::Mouse(crossterm::event::MouseEvent {
        kind,
        column: rect.x + 1,
        row: rect.y,
        modifiers: KeyModifiers::empty(),
    })])
}

fn tab_rect(state: &ClientShellState, tab_id: &str) -> Rect {
    state
        .hits
        .tabs
        .iter()
        .find(|(_, id)| id == tab_id)
        .expect("tab")
        .0
}

fn target_rect(state: &ClientShellState, agent_row: bool) -> Rect {
    if agent_row {
        state.hits.agents[1].0
    } else {
        tab_rect(state, "tab_2")
    }
}

fn menu_labels(state: &ClientShellState) -> Vec<&'static str> {
    match &state.overlay {
        Some(ClientShellOverlay::ContextMenu(menu)) => {
            menu.items().iter().map(|item| item.label).collect()
        }
        _ => Vec::new(),
    }
}

#[test]
fn minimized_tab_shrinks_to_its_number_and_its_agent_to_one_row() {
    let mut state = three_tabs();
    state.compose(120, 30).expect("frame");
    let full = tab_rect(&state, "tab_2").width;
    let tall = state.hits.agents[1].0.height;
    state.minimize_tab("tab_2".into(), &mut ClientShellInput::default());
    let frame = state.compose(120, 30).expect("frame");
    assert_eq!(tab_rect(&state, "tab_2").width, 3);
    assert!(full > 3);
    assert!(tall > 1);
    assert_eq!(state.hits.agents[1].0.height, 1);
    let rows = frame_rows(&frame);
    assert!(rows.iter().any(|row| row.contains("2. chat 2")), "{rows:?}");
}

#[test]
fn clicks_on_minimized_targets_offer_restore_without_focusing() {
    let mut state = three_tabs();
    state.minimize_tab("tab_2".into(), &mut ClientShellInput::default());
    for agent_row in [false, true] {
        state.compose(120, 30).expect("frame");
        let rect = target_rect(&state, agent_row);
        let down = mouse(&mut state, MouseEventKind::Down(MouseButton::Left), rect);
        let up = mouse(&mut state, MouseEventKind::Up(MouseButton::Left), rect);
        assert!(down.actions.is_empty() && up.actions.is_empty());
        assert_eq!(menu_labels(&state), ["Restore", "Close"]);
        state.overlay = None;
    }
    state.open_tab_context_menu("tab_2".into(), 0, 0);
    let mut restore = ClientShellInput::default();
    state.activate_context_menu_item(0, &mut restore);
    assert!(!state.tab_is_minimized("tab_2"));
    assert!(requested(&restore).contains("tab_2"));
}

#[test]
fn right_click_on_tab_or_agent_can_minimize_without_focusing_it() {
    for agent_row in [false, true] {
        let mut state = three_tabs();
        state.compose(120, 30).expect("frame");
        let rect = target_rect(&state, agent_row);
        mouse(&mut state, MouseEventKind::Down(MouseButton::Right), rect);
        let index = menu_labels(&state)
            .iter()
            .position(|label| *label == "Minimize")
            .expect("minimize item");
        let mut outcome = ClientShellInput::default();
        state.activate_context_menu_item(index, &mut outcome);
        assert!(state.tab_is_minimized("tab_2"));
        assert!(outcome.actions.is_empty());
    }
}

#[test]
fn relative_navigation_skips_minimized_tabs_and_agents() {
    use crate::input::KeybindAction;
    for (action, expected) in [
        (KeybindAction::NextTab, "tab_3"),
        (KeybindAction::PreviousTab, "tab_3"),
        (KeybindAction::NextAgent, "pane_3"),
        (KeybindAction::SwitchTab(1), "tab_2"),
    ] {
        let mut state = three_tabs();
        state.minimize_tab("tab_2".into(), &mut ClientShellInput::default());
        let mut outcome = ClientShellInput::default();
        state.record_binding(crate::input::KeybindMatch::Action(action), &mut outcome);
        assert!(requested(&outcome).contains(expected), "{expected}");
    }
}

#[test]
fn minimizing_the_focused_tab_moves_on_and_returning_restores_it() {
    let mut state = three_tabs();
    let mut outcome = ClientShellInput::default();
    state.minimize_tab("tab_1".into(), &mut outcome);
    assert!(requested(&outcome).contains("tab_2"));
    state.tick_minimized_tabs(&mut ClientShellInput::default());
    assert!(state.tab_is_minimized("tab_1"));
    focus(&mut state, "tab_2");
    assert!(state.tab_is_minimized("tab_1"));
    focus(&mut state, "tab_1");
    assert!(!state.tab_is_minimized("tab_1"));
}

#[test]
fn minimized_tabs_do_not_blink_and_closed_ones_are_forgotten() {
    let mut state = three_tabs();
    state.config.attention_blink = true;
    state.minimize_tab("tab_2".into(), &mut ClientShellInput::default());
    let mut update = state.snapshot.as_deref().expect("snapshot").clone();
    update.tabs[1].agent_status = AgentStatus::Blocked;
    update.agents[1].agent_status = AgentStatus::Blocked;
    state.snapshot = Some(Box::new(update.clone()));
    let now = std::time::Instant::now();
    assert!(!state.tick_attention_blink(now));
    state.restore_tab("tab_2", &mut ClientShellInput::default());
    assert!(state.tick_attention_blink(now));

    state.minimize_tab("tab_2".into(), &mut ClientShellInput::default());
    update.tabs.remove(1);
    state.snapshot = Some(Box::new(update));
    state.tick_minimized_tabs(&mut ClientShellInput::default());
    assert!(state.config.minimized.to_preferences().is_empty());
}

#[test]
fn workspace_navigation_skips_fully_minimized_workspaces() {
    let mut state = three_tabs();
    let mut update = state.snapshot.as_deref().expect("snapshot").clone();
    for number in 2..=3 {
        let mut workspace = update.workspaces[0].clone();
        workspace.workspace_id = format!("ws_{number}");
        workspace.active_tab_id = format!("tab_{number}");
        workspace.number = number;
        workspace.focused = false;
        update.workspaces.push(workspace);
        update.tabs[number - 1].workspace_id = format!("ws_{number}");
    }
    state.set_snapshot(Box::new(update));
    state.minimize_tab("tab_2".into(), &mut ClientShellInput::default());
    let mut outcome = ClientShellInput::default();
    state.record_binding(
        crate::input::KeybindMatch::Action(crate::input::KeybindAction::NextWorkspace),
        &mut outcome,
    );
    assert!(requested(&outcome).contains("ws_3"));
}

#[test]
fn another_server_with_the_same_tab_ids_is_unaffected() {
    let mut state = three_tabs();
    state.minimize_tab("tab_2".into(), &mut ClientShellInput::default());
    let mut other = state.snapshot.as_deref().expect("snapshot").clone();
    assert!(state.config.minimized.contains(&other, "tab_2"));
    other.boot_id = "another".into();
    assert!(!state.config.minimized.contains(&other, "tab_2"));
}

#[test]
fn minimized_tabs_survive_reopening_the_client() {
    let dir = std::env::temp_dir().join(format!("herdr-minimized-{}", std::process::id()));
    let path = dir.join("prefs.json");
    let mut state = three_tabs();
    state.config.preferences_path = Some(path.clone());
    state.minimize_tab("tab_2".into(), &mut ClientShellInput::default());
    let saved = super::super::preferences::load(&path).expect("saved preferences");
    let _ = std::fs::remove_dir_all(&dir);

    let mut config = ClientShellConfig::from_config(&Config::default());
    config.preferences = saved;
    let mut reopened = ClientShellState::new(config);
    reopened.snapshot = state.snapshot.clone();
    reopened.tick_minimized_tabs(&mut ClientShellInput::default());
    assert!(reopened.tab_is_minimized("tab_2"));
}
