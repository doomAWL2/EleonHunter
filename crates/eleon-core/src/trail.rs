//! Movement trail: remembers what the character did since the last real
//! encounter so the hunter can walk back to that spot.

use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub seconds: f32,
    pub keys: Vec<char>,
    pub turn: i32,
}

#[derive(Default)]
pub struct Trail {
    steps: Vec<Step>,
    mark: Option<Instant>,
}

pub fn opposite(key: char) -> char {
    match key {
        'w' => 's',
        's' => 'w',
        'a' => 'd',
        'd' => 'a',
        other => other,
    }
}

impl Trail {
    pub fn new() -> Self {
        Self::default()
    }

    /// Close the current movement step and remember it. `keys` is the set of
    /// held keys and `turn` the number of camera pixels turned.
    pub fn record(&mut self, now: Instant, keys: &[char], turn: i32) {
        if let Some(mark) = self.mark {
            let seconds = now.saturating_duration_since(mark).as_secs_f32();
            if !keys.is_empty() || turn != 0 {
                self.steps.push(Step {
                    seconds,
                    keys: keys.to_vec(),
                    turn,
                });
            }
        }
        self.mark = Some(now);
    }

    /// Forget everything walked so far (a new "home" spot).
    pub fn clear(&mut self, now: Instant) {
        self.steps.clear();
        self.mark = Some(now);
    }

    /// Steps to replay, newest first, with keys reversed and turns negated.
    pub fn undo_plan(&self) -> Vec<Step> {
        self.steps
            .iter()
            .rev()
            .map(|step| Step {
                seconds: step.seconds,
                keys: step.keys.iter().map(|k| opposite(*k)).collect(),
                turn: -step.turn,
            })
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn opposite_keys() {
        assert_eq!(opposite('w'), 's');
        assert_eq!(opposite('a'), 'd');
        assert_eq!(opposite('d'), 'a');
        assert_eq!(opposite('s'), 'w');
    }

    #[test]
    fn records_and_reverses() {
        // record(now, keys, turn) closes the PREVIOUS movement with the keys
        // that were held before the change, exactly like the original hunter.
        let t0 = Instant::now();
        let mut trail = Trail::new();
        trail.record(t0, &[], 0); // start standing still
        let t1 = t0 + Duration::from_millis(500);
        trail.record(t1, &[], 0); // start walking forward (nothing to record yet)
        let t2 = t1 + Duration::from_millis(1000);
        trail.record(t2, &['w'], 200); // walked forward for 1s, then turned 200px
        let t3 = t2 + Duration::from_millis(250);
        trail.record(t3, &['w', 'd'], 0); // walked forward-right for 250ms, then stopped

        let plan = trail.undo_plan();
        assert_eq!(plan.len(), 2);
        // newest step first: undo the 250ms diagonal walk
        assert_eq!(plan[0].keys, vec!['s', 'a']);
        assert_eq!(plan[0].turn, 0);
        assert!((plan[0].seconds - 0.25).abs() < 0.01);
        // then the 1s forward walk and the 200px camera turn
        assert_eq!(plan[1].keys, vec!['s']);
        assert_eq!(plan[1].turn, -200);
        assert!((plan[1].seconds - 1.0).abs() < 0.01);
    }

    #[test]
    fn clear_drops_history() {
        let t0 = Instant::now();
        let mut trail = Trail::new();
        trail.record(t0, &[], 0);
        trail.record(t0 + Duration::from_millis(100), &['a'], 0);
        trail.record(t0 + Duration::from_millis(200), &[], 0);
        assert!(!trail.is_empty());
        trail.clear(t0 + Duration::from_millis(300));
        assert!(trail.is_empty());
        assert!(trail.undo_plan().is_empty());
    }
}
