//! Client-owned minimized tabs: still running, but out of the way of accidental focus.

use super::*;
use crate::api::schema::{Method, TabTarget};

/// Tab IDs are only unique within one server, so the set is bound to the local boot.
#[derive(Clone, Debug, Default)]
pub(super) struct MinimizedTabs {
    boot_id: Option<String>,
    tabs: HashSet<String>,
}

impl MinimizedTabs {
    pub(super) fn from_preferences(tabs: Vec<String>) -> Self {
        Self {
            boot_id: None,
            tabs: tabs.into_iter().collect(),
        }
    }

    pub(super) fn to_preferences(&self) -> Vec<String> {
        let mut tabs = self.tabs.iter().cloned().collect::<Vec<_>>();
        tabs.sort();
        tabs
    }

    pub(super) fn contains(&self, snapshot: &ClientShellSnapshot, tab_id: &str) -> bool {
        self.boot_id.as_deref() == Some(snapshot.boot_id.as_str()) && self.tabs.contains(tab_id)
    }

    pub(super) fn contains_pane(&self, snapshot: &ClientShellSnapshot, pane_id: &str) -> bool {
        !self.tabs.is_empty()
            && snapshot
                .panes
                .iter()
                .find(|pane| pane.pane_id == pane_id)
                .is_some_and(|pane| self.contains(snapshot, &pane.tab_id))
    }

    /// First tab to show when entering a workspace, or `None` when all are minimized.
    pub(super) fn workspace_entry_tab<'a>(
        &self,
        snapshot: &'a ClientShellSnapshot,
        workspace: &'a ClientShellWorkspace,
    ) -> Option<&'a str> {
        if !self.contains(snapshot, &workspace.active_tab_id) {
            return Some(&workspace.active_tab_id);
        }
        snapshot
            .tabs
            .iter()
            .filter(|tab| tab.workspace_id == workspace.workspace_id)
            .map(|tab| tab.tab_id.as_str())
            .find(|tab_id| !self.contains(snapshot, tab_id))
    }
}

impl ClientShellState {
    /// Focusing a minimized tab by any explicit route restores it.
    pub(crate) fn tick_minimized_tabs(&mut self, outcome: &mut ClientShellInput) {
        if !self.active_endpoint_id.is_local() {
            return;
        }
        let Some(snapshot) = self.snapshot.as_deref() else {
            return;
        };
        let minimized = &mut self.config.minimized;
        if minimized.boot_id.as_deref() != Some(snapshot.boot_id.as_str()) {
            minimized.boot_id = Some(snapshot.boot_id.clone());
            outcome.repaint |= !minimized.tabs.is_empty();
        }
        let before = minimized.tabs.len();
        minimized
            .tabs
            .retain(|tab_id| snapshot.tabs.iter().any(|tab| &tab.tab_id == tab_id));
        if self.minimized_last_focus != snapshot.focused_tab_id {
            self.minimized_last_focus = snapshot.focused_tab_id.clone();
            if let Some(tab_id) = snapshot.focused_tab_id.as_ref() {
                minimized.tabs.remove(tab_id);
            }
        }
        if minimized.tabs.len() != before {
            outcome.repaint = true;
            self.persist_chrome_preferences(outcome);
        }
    }

    pub(super) fn tab_is_minimized(&self, tab_id: &str) -> bool {
        self.snapshot
            .as_deref()
            .is_some_and(|snapshot| self.config.minimized.contains(snapshot, tab_id))
    }

    pub(super) fn minimize_tab(&mut self, tab_id: String, outcome: &mut ClientShellInput) {
        self.tick_minimized_tabs(outcome);
        let was_focused = self
            .snapshot
            .as_deref()
            .is_some_and(|snapshot| snapshot.focused_tab_id.as_deref() == Some(tab_id.as_str()));
        self.config.minimized.tabs.insert(tab_id.clone());
        self.persist_chrome_preferences(outcome);
        outcome.repaint = true;
        if was_focused {
            if let Some(tab_id) = self.focus_after_minimizing(&tab_id) {
                self.push_endpoint_method(Method::TabFocus(TabTarget { tab_id }), outcome);
            }
        }
    }

    pub(super) fn restore_tab(&mut self, tab_id: &str, outcome: &mut ClientShellInput) {
        if self.config.minimized.tabs.remove(tab_id) {
            self.persist_chrome_preferences(outcome);
            outcome.repaint = true;
        }
    }

    /// Next visible tab of the workspace, then the nearest previous one, then any other.
    fn focus_after_minimizing(&self, tab_id: &str) -> Option<String> {
        let snapshot = self.snapshot.as_deref()?;
        let position = snapshot.tabs.iter().position(|tab| tab.tab_id == tab_id)?;
        let workspace_id = &snapshot.tabs[position].workspace_id;
        let visible =
            |tab: &&ClientShellTab| !self.config.minimized.contains(snapshot, &tab.tab_id);
        let sibling = |tab: &&ClientShellTab| &tab.workspace_id == workspace_id;
        let (before, after) = snapshot.tabs.split_at(position);
        after
            .iter()
            .filter(sibling)
            .find(visible)
            .or_else(|| before.iter().rev().filter(sibling).find(visible))
            .or_else(|| snapshot.tabs.iter().find(visible))
            .map(|tab| tab.tab_id.clone())
    }

    /// Tab behind an agent row of the active endpoint.
    pub(super) fn agent_tab_at(&self, point: (u16, u16)) -> Option<String> {
        let pane_id = self
            .hits
            .agents
            .iter()
            .find(|(rect, _)| super::contains(*rect, point))
            .map(|(_, pane_id)| pane_id)
            .or_else(|| {
                self.hits
                    .endpoint_agents
                    .iter()
                    .find(|(rect, endpoint_id, _)| {
                        super::contains(*rect, point) && endpoint_id == &self.active_endpoint_id
                    })
                    .map(|(_, _, pane_id)| pane_id)
            })?;
        self.snapshot
            .as_deref()?
            .agents
            .iter()
            .find(|agent| &agent.pane_id == pane_id)
            .map(|agent| agent.tab_id.clone())
    }
}
