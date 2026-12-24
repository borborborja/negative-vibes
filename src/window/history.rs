//! Undo history of one frame: the parameters after each edit and where that
//! edit went (the roll or the frame). Undoing a roll-wide edit puts the roll
//! back, whichever scope is selected at the time.

use nv_process::{Orientation, ProcessParams};
use serde::{Deserialize, Serialize};

/// Where inspector edits go: the roll's defaults or the frame's overrides.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scope {
    Roll,
    #[default]
    Frame,
}

/// Longest history kept per frame.
const MAX_STEPS: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Step {
    params: ProcessParams,
    scope: Scope,
    /// Orientation-only edits do not change either set of processing parameters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    turn: Option<[Orientation; 2]>,
}

pub enum Change {
    Adjust(Box<ProcessParams>, Scope),
    Turn(Orientation),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct History {
    steps: Vec<Step>,
    /// The step that is current.
    at: usize,
}

impl History {
    pub fn new(params: ProcessParams, scope: Scope) -> Self {
        Self { steps: vec![Step { params, scope, turn: None }], at: 0 }
    }

    pub fn current(&self) -> Option<&ProcessParams> {
        self.steps.get(self.at).map(|s| &s.params)
    }

    /// The last `n` steps, for saving: history that outlives the session
    /// need not outgrow `roll.json`.
    pub fn trimmed(&self, n: usize) -> History {
        let n = n.max(1);
        let from = self.steps.len().saturating_sub(n).min(self.at);
        History { steps: self.steps[from..].to_vec(), at: self.at - from }
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Record an edit made in `scope`. Anything that could have been redone is gone.
    pub fn push(&mut self, params: ProcessParams, scope: Scope) {
        if !self.steps.is_empty() {
            self.steps.truncate(self.at + 1);
        }
        self.steps.push(Step { params, scope, turn: None });
        if self.steps.len() > MAX_STEPS {
            self.steps.remove(0);
        }
        self.at = self.steps.len() - 1;
    }

    pub fn has_turn(&self) -> bool {
        self.steps.iter().any(|s| s.turn.is_some())
    }

    pub fn push_turn(&mut self, before: Orientation, after: Orientation) {
        let Some(params) = self.current().cloned() else { return };
        self.push(params, Scope::Frame);
        self.steps[self.at].turn = Some([before, after]);
    }

    /// Make `params` current, as an edit in `scope` unless it already is.
    pub fn ensure_current(&mut self, params: &ProcessParams, scope: Scope) {
        if self.current() == Some(params) {
            return;
        }
        if self.steps.get(self.at).is_some_and(|s| s.turn.is_some()) {
            // Loading the finished scan replaces measurements from the
            // preview. Rebase the turn on that picture so a single Undo
            // takes it back, including after saving and reopening a roll.
            for step in self.steps[..=self.at].iter_mut().rev() {
                step.params = params.clone();
                if step.turn.is_none() {
                    break;
                }
            }
        } else {
            self.push(params.clone(), scope);
        }
    }

    pub fn undo(&mut self) -> Option<Change> {
        if self.at == 0 || self.at >= self.steps.len() {
            return None;
        }
        let undone = &self.steps[self.at];
        self.at -= 1;
        Some(match undone.turn {
            Some([before, _]) => Change::Turn(before),
            None => Change::Adjust(Box::new(self.steps[self.at].params.clone()), undone.scope),
        })
    }

    pub fn redo(&mut self) -> Option<Change> {
        if self.at >= self.steps.len().saturating_sub(1) {
            return None;
        }
        self.at += 1;
        let step = &self.steps[self.at];
        Some(match step.turn {
            Some([_, after]) => Change::Turn(after),
            None => Change::Adjust(Box::new(step.params.clone()), step.scope),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nv_process::default_params_for;

    fn p(exposure: f32) -> ProcessParams {
        let mut p = default_params_for(&nv_film::builtin_profiles()[0]);
        p.conversion.exposure = exposure;
        p
    }

    fn settings(change: Change) -> (f32, Scope) {
        let Change::Adjust(p, scope) = change else { panic!("expected an adjustment") };
        (p.conversion.exposure, scope)
    }

    #[test]
    fn turn_survives_reload_and_does_not_change_the_roll_look() {
        let upright = Orientation { rotation: 3, ..Orientation::IDENTITY };
        let mut h = History::new(p(0.0), Scope::Roll);
        h.push_turn(Orientation::IDENTITY, upright);
        let mut scan = p(0.0);
        scan.deconv.px_per_mm = Some(56.0);
        h.ensure_current(&scan, Scope::Frame);
        h.push(p(0.5), Scope::Roll);
        let mut h: History = serde_json::from_slice(&serde_json::to_vec(&h).unwrap()).unwrap();
        assert_eq!(h.undo().map(settings), Some((0.0, Scope::Roll)));
        assert!(matches!(h.undo(), Some(Change::Turn(Orientation::IDENTITY))));
        assert_eq!(h.current(), Some(&scan));
        assert!(h.undo().is_none());
        assert!(matches!(h.redo(), Some(Change::Turn(o)) if o == upright));
        assert_eq!(h.redo().map(settings), Some((0.5, Scope::Roll)));
    }

    #[test]
    fn undo_and_redo_walk_the_steps_and_report_the_scope() {
        let mut h = History::new(p(0.0), Scope::Roll);
        h.push(p(1.0), Scope::Frame);
        h.push(p(2.0), Scope::Roll);
        assert_eq!(h.undo().map(settings), Some((1.0, Scope::Roll)));
        assert_eq!(h.undo().map(settings), Some((0.0, Scope::Frame)));
        assert!(h.undo().is_none());
        assert_eq!(h.redo().map(settings), Some((1.0, Scope::Frame)));
        assert_eq!(h.redo().map(settings), Some((2.0, Scope::Roll)));
        assert!(h.redo().is_none());
    }

    #[test]
    fn a_new_edit_drops_the_redo_branch() {
        let mut h = History::new(p(0.0), Scope::Roll);
        h.push(p(1.0), Scope::Roll);
        h.undo();
        h.push(p(5.0), Scope::Roll);
        assert!(h.redo().is_none());
        assert_eq!(h.current().unwrap().conversion.exposure, 5.0);
    }

    #[test]
    fn ensure_current_only_pushes_a_change() {
        let mut h = History::new(p(0.0), Scope::Roll);
        h.ensure_current(&p(0.0), Scope::Roll);
        assert!(h.undo().is_none(), "pushed a duplicate");
        h.ensure_current(&p(3.0), Scope::Roll);
        assert_eq!(h.undo().map(|s| settings(s).0), Some(0.0));
    }

    #[test]
    fn the_history_is_capped() {
        let mut h = History::new(p(0.0), Scope::Roll);
        for i in 1..=MAX_STEPS + 20 {
            h.push(p(i as f32), Scope::Roll);
        }
        let mut n = 0;
        while h.undo().is_some() {
            n += 1;
        }
        assert_eq!(n, MAX_STEPS - 1);
    }

    #[test]
    fn trimming_keeps_the_end_and_the_position() {
        let mut h = History::new(p(0.0), Scope::Roll);
        for i in 1..=10 {
            h.push(p(i as f32), Scope::Roll);
        }
        h.undo();
        h.undo();
        let t = h.trimmed(4);
        assert_eq!(t.current().unwrap().conversion.exposure, 8.0);
        let mut t = t;
        assert_eq!(t.redo().map(|s| settings(s).0), Some(9.0));
        assert_eq!(t.redo().map(|s| settings(s).0), Some(10.0));
        assert!(t.redo().is_none());
        assert_eq!(h.trimmed(1000), h);
    }

    #[test]
    fn it_survives_json() {
        let mut h = History::new(p(0.0), Scope::Roll);
        h.push(p(1.5), Scope::Frame);
        let back: History = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(back, h);
    }
}
