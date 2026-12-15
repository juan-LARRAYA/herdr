use super::*;

fn attention_state(enabled: bool, status: AgentStatus) -> ClientShellState {
    let mut projected = snapshot();
    projected.tabs.push(ClientShellTab {
        tab_id: "tab_2".into(),
        workspace_id: "ws_1".into(),
        number: 2,
        label: "other".into(),
        custom_label: false,
        zoomed: false,
        focused: false,
        agent_status: status,
    });
    let mut config = Config::default();
    config.ui.attention_blink = enabled;
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&config));
    state.set_snapshot(Box::new(projected));
    state.set_pane_surface(surface());
    // Pin the statuses under test; completion projection has its own coverage.
    let mut pinned = state.snapshot.as_deref().expect("snapshot").clone();
    pinned.tabs[1].agent_status = status;
    state.snapshot = Some(Box::new(pinned));
    state
}

fn tab_background(state: &mut ClientShellState, tab_id: &str) -> u32 {
    let frame = state.compose(80, 20).expect("frame");
    let rect = state
        .hits
        .tabs
        .iter()
        .find(|(_, id)| id == tab_id)
        .expect("tab")
        .0;
    frame.cells[usize::from(rect.y) * usize::from(frame.width) + usize::from(rect.x)].bg
}

#[test]
fn finished_and_blocked_tabs_alternate_their_background() {
    for status in [AgentStatus::Done, AgentStatus::Blocked] {
        let mut state = attention_state(true, status);
        let now = std::time::Instant::now();
        let ms = std::time::Duration::from_millis;
        let plain = tab_background(&mut state, "tab_2");
        let focused = tab_background(&mut state, "tab_1");

        assert!(state.tick_attention_blink(now));
        assert_ne!(tab_background(&mut state, "tab_2"), plain);
        assert_eq!(tab_background(&mut state, "tab_1"), focused);
        assert!(!state.tick_attention_blink(now + ms(100)));
        assert!(state.tick_attention_blink(now + ms(600)));
        assert_eq!(tab_background(&mut state, "tab_2"), plain);
        assert!(state.tick_attention_blink(now + ms(1200)));
        assert_ne!(tab_background(&mut state, "tab_2"), plain);
    }
}

#[test]
fn quiet_tabs_and_disabled_config_never_request_repaints() {
    let now = std::time::Instant::now();
    for (enabled, status) in [
        (true, AgentStatus::Idle),
        (true, AgentStatus::Working),
        (false, AgentStatus::Done),
    ] {
        let mut state = attention_state(enabled, status);
        for step in 0..20 {
            assert!(!state.tick_attention_blink(now + std::time::Duration::from_millis(step * 100)));
        }
    }
}

#[test]
fn highlight_clears_once_attention_is_resolved() {
    let mut state = attention_state(true, AgentStatus::Blocked);
    let now = std::time::Instant::now();
    assert!(state.tick_attention_blink(now));

    let mut resolved = state.snapshot.as_deref().expect("snapshot").clone();
    resolved.tabs[1].agent_status = AgentStatus::Working;
    state.snapshot = Some(Box::new(resolved));
    assert!(state.tick_attention_blink(now));
    assert!(!state.tick_attention_blink(now));
}

#[test]
fn focused_tab_blinks_only_while_the_host_window_is_unfocused() {
    let mut state = attention_state(true, AgentStatus::Idle);
    let mut blocked = state.snapshot.as_deref().expect("snapshot").clone();
    blocked.tabs[0].agent_status = AgentStatus::Blocked;
    state.snapshot = Some(Box::new(blocked));
    let now = std::time::Instant::now();

    assert!(!state.tick_attention_blink(now));
    state.outer_focused = Some(false);
    assert!(state.tick_attention_blink(now));
    state.outer_focused = Some(true);
    assert!(state.tick_attention_blink(now));
    assert!(!state.tick_attention_blink(now));
}

#[test]
fn agent_rows_use_the_highlight_across_their_full_height() {
    let mut state = attention_state(true, AgentStatus::Blocked);
    assert!(state.tick_attention_blink(std::time::Instant::now()));
    let row = super::super::agent_sidebar::AgentRow {
        pane_id: "pane_2".into(),
        status: AgentStatus::Blocked,
        focused: false,
        minimized: false,
        rows: Vec::new(),
    };
    let area = Rect::new(0, 0, 12, 3);
    let mut buffer = Buffer::empty(area);
    super::super::agent_sidebar::highlight_agent_row(&mut buffer, area, &row, &state.config);
    assert!(buffer
        .content
        .iter()
        .all(|cell| cell.bg == state.config.palette.red));
}
