//! Blinking highlight for tabs and agent rows that finished or need an answer.

use super::*;
use crate::api::schema::AgentStatus;

const BLINK_PHASE: std::time::Duration = std::time::Duration::from_millis(600);
const SPINNER_PHASE: std::time::Duration = std::time::Duration::from_millis(120);
const SPINNER_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

pub(super) fn working_spinner_glyph(frame: u8) -> &'static str {
    SPINNER_FRAMES[(frame as usize) % SPINNER_FRAMES.len()]
}

/// Presentation phase read by the chrome renderers. Only the client timer changes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct AttentionHighlight {
    lit: bool,
    host_unfocused: bool,
}

impl AttentionHighlight {
    /// The focused tab only blinks while the user is looking at another window.
    fn wants(self, status: AgentStatus, focused: bool) -> bool {
        matches!(status, AgentStatus::Blocked | AgentStatus::Done)
            && (!focused || self.host_unfocused)
    }

    pub(super) fn style(
        self,
        status: AgentStatus,
        focused: bool,
        palette: &Palette,
    ) -> Option<Style> {
        (self.lit && self.wants(status, focused)).then(|| {
            Style::default()
                .fg(panel_contrast_fg(palette))
                .bg(status_color(status, palette))
                .add_modifier(Modifier::BOLD)
                .remove_modifier(Modifier::DIM)
        })
    }
}

impl ClientShellState {
    /// Advances the blink and reports whether the chrome must be repainted.
    /// Without pending attention it stays off and requests nothing.
    pub(crate) fn tick_attention_blink(&mut self, now: std::time::Instant) -> bool {
        let previous = self.config.attention;
        let mut next = AttentionHighlight {
            lit: previous.lit,
            host_unfocused: self.outer_focused == Some(false),
        };
        if !self.config.attention_blink || !self.attention_pending(next) {
            next.lit = false;
            self.attention_blink_deadline = None;
        } else if self
            .attention_blink_deadline
            .is_none_or(|deadline| now >= deadline)
        {
            next.lit = !previous.lit;
            self.attention_blink_deadline = Some(now + BLINK_PHASE);
        }
        self.config.attention = next;
        next.lit != previous.lit || (next.lit && next != previous)
    }

    fn attention_pending(&self, highlight: AttentionHighlight) -> bool {
        let pending = |snapshot: &ClientShellSnapshot| {
            snapshot
                .agents
                .iter()
                .any(|agent| {
                    highlight.wants(agent.agent_status, agent.focused)
                        && !self.config.minimized.contains(snapshot, &agent.tab_id)
                })
                || snapshot
                    .tabs
                    .iter()
                    .any(|tab| {
                        highlight.wants(tab.agent_status, tab.focused)
                            && !self.config.minimized.contains(snapshot, &tab.tab_id)
                    })
        };
        self.snapshot.as_deref().is_some_and(pending)
            || (self.endpoints.len() > 1
                && self
                    .endpoints
                    .iter()
                    .filter_map(|endpoint| endpoint.snapshot.as_deref())
                    .any(pending))
    }

    pub(crate) fn tick_working_spinner(&mut self, now: std::time::Instant) -> bool {
        if !self.any_agent_working() {
            self.working_spinner_deadline = None;
            return false;
        }
        if self
            .working_spinner_deadline
            .is_none_or(|deadline| now >= deadline)
        {
            self.config.working_spinner_frame =
                self.config.working_spinner_frame.wrapping_add(1) % (SPINNER_FRAMES.len() as u8);
            self.working_spinner_deadline = Some(now + SPINNER_PHASE);
            return true;
        }
        false
    }

    fn any_agent_working(&self) -> bool {
        let working = |snapshot: &ClientShellSnapshot| {
            snapshot
                .agents
                .iter()
                .any(|agent| agent.agent_status == AgentStatus::Working)
        };
        self.snapshot.as_deref().is_some_and(working)
            || (self.endpoints.len() > 1
                && self
                    .endpoints
                    .iter()
                    .filter_map(|endpoint| endpoint.snapshot.as_deref())
                    .any(working))
    }
}
