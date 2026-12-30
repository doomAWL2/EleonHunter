//! Saved walking routes: short steps of held keys and camera turns that the
//! hunter can follow in a loop ("Saved route" walking mode).

/// Up to this many steps are kept in a saved route.
pub const MAX_ROUTE_STEPS: usize = 4000;
/// Longest single step kept (seconds). Longer holds are cut to this.
pub const MAX_ROUTE_STEP_SECONDS: f32 = 10.0;
/// Longest saved route (seconds of walking, not counting rests).
pub const MAX_ROUTE_SECONDS: f32 = 900.0;
/// Camera turn of one step is clamped to this many pixels.
pub const MAX_ROUTE_TURN: i32 = 3000;

#[derive(Clone, Debug, PartialEq)]
pub struct RouteStep {
    pub seconds: f32,
    pub keys: Vec<char>,
    pub turn: i32,
}

impl RouteStep {
    pub fn new(seconds: f32, keys: &[char], turn: i32) -> Self {
        RouteStep {
            seconds,
            keys: keys.to_vec(),
            turn,
        }
    }
}

/// What the route recorder is doing right now (shown in the Hunter page).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RecStatus {
    pub recording: bool,
    pub seconds: f32,
    pub steps: u32,
}

/// Clean a recorded route before it is saved or walked: only WASD keys, each
/// step at most 10 s, turns and total length capped, steps that do nothing
/// dropped, times rounded to milliseconds. Keeps the order of the steps.
pub fn clean_steps(steps: &[RouteStep]) -> Vec<RouteStep> {
    let mut out: Vec<RouteStep> = Vec::new();
    let mut total: f32 = 0.0;
    for step in steps {
        if out.len() >= MAX_ROUTE_STEPS || total >= MAX_ROUTE_SECONDS {
            break;
        }
        let mut keys: Vec<char> = Vec::new();
        for key in &step.keys {
            let k = key.to_ascii_lowercase();
            if matches!(k, 'w' | 'a' | 's' | 'd') && !keys.contains(&k) {
                keys.push(k);
            }
        }
        keys.sort_unstable();
        let turn = step.turn.clamp(-MAX_ROUTE_TURN, MAX_ROUTE_TURN);
        let seconds = if step.seconds.is_finite() {
            (step.seconds.clamp(0.0, MAX_ROUTE_STEP_SECONDS) * 1000.0).round() / 1000.0
        } else {
            0.0
        };
        if keys.is_empty() && turn == 0 {
            continue;
        }
        if seconds <= 0.0 && turn == 0 {
            // Keys held for no time do nothing.
            continue;
        }
        let seconds = seconds.min(MAX_ROUTE_SECONDS - total);
        total += seconds;
        out.push(RouteStep {
            seconds,
            keys,
            turn,
        });
    }
    out
}

/// Seconds of walking in the route.
pub fn total_seconds(steps: &[RouteStep]) -> f32 {
    steps.iter().map(|s| s.seconds).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_keys_and_drops_empty_steps() {
        let steps = vec![
            RouteStep::new(0.5, &['w'], 0),
            RouteStep::new(0.2, &[], 0),
            RouteStep::new(0.3, &['x', 'D', 'd'], 0),
            RouteStep::new(0.0, &['a'], 0),
            RouteStep::new(0.0, &[], 120),
            RouteStep::new(-3.0, &['s'], 0),
        ];
        let clean = clean_steps(&steps);
        assert_eq!(clean.len(), 3);
        assert_eq!(clean[0], RouteStep::new(0.5, &['w'], 0));
        assert_eq!(clean[1], RouteStep::new(0.3, &['d'], 0));
        assert_eq!(clean[2], RouteStep::new(0.0, &[], 120));
    }

    #[test]
    fn clamps_long_steps_and_caps_total() {
        let mut steps = Vec::new();
        for _ in 0..200 {
            steps.push(RouteStep::new(60.0, &['w'], 0));
        }
        let clean = clean_steps(&steps);
        assert!(clean.len() < 200);
        assert!(total_seconds(&clean) <= MAX_ROUTE_SECONDS + 0.001);
        assert!(clean.iter().all(|s| s.seconds <= MAX_ROUTE_STEP_SECONDS));
        // A turn that is far too big is clamped.
        let one = clean_steps(&[RouteStep::new(0.1, &[], -999_999)]);
        assert_eq!(one[0].turn, -MAX_ROUTE_TURN);
        // Not-a-number times do not break a route.
        let bad = clean_steps(&[RouteStep::new(f32::NAN, &['w'], 0), RouteStep::new(0.4, &['s'], 0)]);
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0], RouteStep::new(0.4, &['s'], 0));
    }
}
