use haetty_cc::workflow::Workflow;
use haetty_core::Cell;

use super::Win;
use crate::keymap::Chord;
use crate::mouse_route::Overlay;
use crate::paneldraw;
use crate::sidebar::Hit;
use crate::ui::Greys;
use crate::workflowgraph::{self, Dir, GraphView};

const NEEDS_PANEL: &str = "the workflow graph needs sidebar-panel = on and the docked sidebar";
const NO_AGENT: &str = "this step has no agent record to open";
const WHEEL_ROWS: i32 = 3;

impl Win {
    fn graph_size(&self) -> (usize, usize) {
        let w = self.grid.cols.saturating_sub(self.panel_cols()).saturating_sub(self.strip_cols());
        let h = self.grid.rows.saturating_sub(self.top() + self.status_rows());
        (usize::from(w), usize::from(h))
    }

    fn graph_workflow(&self) -> Workflow {
        self.panel_data().map(|(s, _)| s.workflow.clone()).unwrap_or_default()
    }

    pub(super) fn graph_beside(&self) -> bool {
        self.graph_view.is_some() && self.panel_cols() > 0 && self.overlay() == Overlay::Graph
    }

    pub(super) fn open_graph(&mut self, at: Option<String>) {
        if !self.panel_on() {
            self.show_hint(NEEDS_PANEL.into());
            return;
        }
        let wf = self.graph_workflow();
        let selected = at.or_else(|| workflowgraph::start(&wf).map(|i| wf.steps[i].id.clone()));
        self.graph_view = Some(GraphView { selected, scroll: 0 });
        self.conn_view = None;
        self.proc_view = None;
        self.fleet_view = None;
        self.host_view = None;
        self.session_view = None;
        self.lesson_view = None;
        self.agent_view = None;
        self.git_view = None;
        self.sidebar_overlay = false;
        self.graph_follow(&wf);
        log::debug!("workflow graph: opened");
        self.full = true;
        self.recompose();
    }

    fn graph_follow(&mut self, wf: &Workflow) {
        let (w, h) = self.graph_size();
        let Some(v) = self.graph_view.as_mut() else { return };
        let step = v.selected.as_deref().and_then(|id| wf.steps.iter().position(|s| s.id == id));
        if let Some(step) = step {
            let layout = workflowgraph::plan(wf, w);
            v.scroll = workflowgraph::keep_visible(&layout, step, v.scroll, h.saturating_sub(3));
        }
        let id = v.selected.clone();
        let at = self.sidebar_hits.iter().position(|(_, hit)| matches!((hit, &id), (Hit::Step(a), Some(b)) if a == b));
        if at.is_some() {
            self.sidebar_sel = at;
        }
    }

    pub(super) fn graph_rows(&self, v: &GraphView, w: usize, h: usize, g: Greys) -> Vec<Vec<Cell>> {
        let empty = Workflow::default();
        let (wf, goal) = match self.panel_data() {
            Some((s, goal)) => (&s.workflow, goal),
            None => (&empty, None),
        };
        let selected = v.selected.as_deref().and_then(|id| wf.steps.iter().position(|s| s.id == id));
        workflowgraph::draw(wf, goal.as_deref(), selected, v.scroll, w, h, g)
    }

    pub(super) fn graph_key(&mut self, chord: &Chord) -> bool {
        let Some(v) = self.graph_view.as_ref() else { return false };
        let wf = self.graph_workflow();
        let (w, _) = self.graph_size();
        let from = v.selected.as_deref().and_then(|id| wf.steps.iter().position(|s| s.id == id));
        let plain = !(chord.ctrl || chord.alt || chord.sup);
        let dir = match chord.key.as_str() {
            _ if !plain => None,
            "up" | "k" => Some(Dir::Up),
            "down" | "j" => Some(Dir::Down),
            "left" | "h" => Some(Dir::Left),
            "right" | "l" => Some(Dir::Right),
            _ => None,
        };
        match chord.key.as_str() {
            "escape" | "q" if plain => {
                self.graph_view = None;
                log::debug!("workflow graph: closed");
            }
            "enter" if plain => {
                let agent = from.and_then(|i| {
                    let id = wf.steps[i].id.as_str();
                    self.panel_data().and_then(|(s, _)| paneldraw::agent_of_step(s, id).map(String::from))
                });
                match agent {
                    Some(a) => self.open_agent(&a),
                    None => self.show_hint(NO_AGENT.into()),
                }
            }
            _ => {
                if let (Some(dir), Some(i)) = (dir, from.or_else(|| workflowgraph::start(&wf))) {
                    let to = workflowgraph::step_move(&workflowgraph::plan(&wf, w), &wf, i, dir);
                    if let Some(v) = self.graph_view.as_mut() {
                        v.selected = Some(wf.steps[to].id.clone());
                    }
                    self.graph_follow(&wf);
                }
            }
        }
        self.full = true;
        self.recompose();
        true
    }

    pub(super) fn graph_wheel(&mut self, n: i32) -> bool {
        if self.overlay() != Overlay::Graph {
            return false;
        }
        let wf = self.graph_workflow();
        let (w, h) = self.graph_size();
        let max = workflowgraph::plan(&wf, w).height.saturating_sub(h.saturating_sub(3));
        if let Some(v) = self.graph_view.as_mut() {
            let to = (v.scroll as i64 - i64::from(n * WHEEL_ROWS)).clamp(0, max as i64) as usize;
            if to != v.scroll {
                v.scroll = to;
                self.recompose();
            }
        }
        true
    }
}
