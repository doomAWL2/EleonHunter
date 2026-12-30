//! Saved walking routes (routes.json): a recorded path the hunter can walk in
//! a loop. Recording itself lives in eleon-core; this file keeps the saved
//! routes and the walking choice (pace in the grass, or walk a saved route).

use std::path::Path;

use serde::{Deserialize, Serialize};

use eleon_core::route::{clean_steps, total_seconds, RouteStep};

pub const FILE_NAME: &str = "routes.json";
/// Up to this many routes are kept.
pub const MAX_ROUTES: usize = 30;
/// Longest route name shown in the list.
pub const MAX_NAME: usize = 32;

/// One step as stored in routes.json: seconds, the keys held ("wa", "d", ...)
/// and the camera turn in pixels.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StepData {
    #[serde(default)]
    pub seconds: f32,
    #[serde(default)]
    pub keys: String,
    #[serde(default)]
    pub turn: i32,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SavedRoute {
    pub name: String,
    #[serde(default)]
    pub created: u64,
    /// Seconds of walking in the route (0 when it was not saved yet).
    #[serde(default)]
    pub seconds: f32,
    #[serde(default)]
    pub steps: Vec<StepData>,
}

fn default_mode() -> String {
    "grass".to_string()
}

/// The whole routes.json file.
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RoutesFile {
    /// "grass" (pace in the grass) or "route" (walk the selected route).
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Name of the selected route.
    #[serde(default)]
    pub selected: String,
    #[serde(default)]
    pub routes: Vec<SavedRoute>,
}

impl Default for RoutesFile {
    fn default() -> Self {
        RoutesFile {
            mode: default_mode(),
            selected: String::new(),
            routes: Vec::new(),
        }
    }
}

/// What the Hunter page shows: names and lengths, without the step lists.
#[derive(Clone, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RouteSummary {
    pub name: String,
    pub created: u64,
    pub seconds: f32,
    pub steps: usize,
}

#[derive(Clone, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RoutesView {
    pub mode: String,
    pub selected: String,
    pub routes: Vec<RouteSummary>,
}

impl RoutesFile {
    pub fn view(&self) -> RoutesView {
        RoutesView {
            mode: self.mode.clone(),
            selected: self.selected.clone(),
            routes: self
                .routes
                .iter()
                .map(|r| RouteSummary {
                    name: r.name.clone(),
                    created: r.created,
                    seconds: r.seconds,
                    steps: r.steps.len(),
                })
                .collect(),
        }
    }

    /// Steps the hunter walks when the walking mode is "Saved route" (empty
    /// while the mode is "In the grass" or no route is picked).
    pub fn selected_steps(&self) -> Vec<RouteStep> {
        if self.mode != "route" {
            return Vec::new();
        }
        self.route_steps(&self.selected)
    }

    /// The steps of one saved route, cleaned and ready for the hunter.
    pub fn route_steps(&self, name: &str) -> Vec<RouteStep> {
        let Some(route) = self.routes.iter().find(|r| r.name.eq_ignore_ascii_case(name.trim())) else {
            return Vec::new();
        };
        let steps: Vec<RouteStep> = route
            .steps
            .iter()
            .map(|s| RouteStep {
                seconds: s.seconds,
                keys: s.keys.chars().collect(),
                turn: s.turn,
            })
            .collect();
        clean_steps(&steps)
    }
}

/// A safe route name: letters, numbers, spaces, - and _, up to 32 characters.
pub fn clean_name(raw: &str) -> String {
    let name: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .take(MAX_NAME)
        .collect();
    name.trim().to_string()
}

fn to_route_steps(steps: &[RouteStep]) -> Vec<StepData> {
    steps
        .iter()
        .map(|s| StepData {
            seconds: s.seconds,
            keys: s.keys.iter().collect(),
            turn: s.turn,
        })
        .collect()
}

/// Fix a hand-edited or old routes.json: clean step lists, drop routes with no
/// steps or a bad name (and duplicate names), keep the selected route on a
/// route that exists and the mode on something that can be walked.
pub fn sanitize(mut file: RoutesFile) -> RoutesFile {
    let mut routes: Vec<SavedRoute> = Vec::new();
    for route in file.routes.into_iter() {
        if routes.len() >= MAX_ROUTES {
            break;
        }
        let name = clean_name(&route.name);
        if name.is_empty() || routes.iter().any(|r| r.name.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let raw: Vec<RouteStep> = route
            .steps
            .iter()
            .map(|s| RouteStep {
                seconds: s.seconds,
                keys: s.keys.chars().collect(),
                turn: s.turn,
            })
            .collect();
        let steps = clean_steps(&raw);
        if steps.is_empty() {
            continue;
        }
        let seconds = total_seconds(&steps);
        routes.push(SavedRoute {
            name,
            created: route.created,
            seconds: (seconds * 10.0).round() / 10.0,
            steps: to_route_steps(&steps),
        });
    }
    file.routes = routes;
    if !file.mode.eq_ignore_ascii_case("route") {
        file.mode = "grass".to_string();
    } else {
        file.mode = "route".to_string();
    }
    match file
        .routes
        .iter()
        .find(|r| r.name.eq_ignore_ascii_case(file.selected.trim()))
    {
        Some(route) => file.selected = route.name.clone(),
        None => {
            file.selected = file.routes.first().map(|r| r.name.clone()).unwrap_or_default()
        }
    }
    if file.mode == "route" && file.selected.is_empty() {
        file.mode = "grass".to_string();
    }
    file
}

/// Add a recorded route (or replace one with the same name), pick it and
/// switch the walking mode to the saved route.
pub fn add_route(file: &RoutesFile, name: &str, steps: &[RouteStep], created: u64) -> Result<RoutesFile, String> {
    let name = clean_name(name);
    if name.is_empty() {
        return Err(
            "Give the route a name first (letters, numbers, spaces, - and _; up to 32 characters)."
                .to_string(),
        );
    }
    let steps = clean_steps(steps);
    if steps.is_empty() || total_seconds(&steps) < 0.2 {
        return Err(
            "Nothing was recorded. Press the Start key (Record), walk in Roblox (hold the right mouse button to turn the camera), then press the Stop key.".to_string(),
        );
    }
    let mut next = file.clone();
    next.routes.retain(|r| !r.name.eq_ignore_ascii_case(&name));
    let seconds = total_seconds(&steps);
    let saved = SavedRoute {
        name: name.clone(),
        created,
        seconds: (seconds * 10.0).round() / 10.0,
        steps: to_route_steps(&steps),
    };
    next.routes.insert(0, saved);
    next.routes.truncate(MAX_ROUTES);
    next.selected = name;
    next.mode = "route".to_string();
    Ok(sanitize(next))
}

/// Remove a saved route. If it was the selected one, the first route left is
/// selected instead, and with no routes left the walking mode goes back to
/// the grass.
pub fn remove_route(file: &RoutesFile, name: &str) -> RoutesFile {
    let mut next = file.clone();
    next.routes.retain(|r| !r.name.eq_ignore_ascii_case(name.trim()));
    sanitize(next)
}

/// Pick the walking mode ("grass" or "route") and, when given, the route.
pub fn select(file: &RoutesFile, mode: &str, name: &str) -> Result<RoutesFile, String> {
    let mut next = file.clone();
    let wanted = name.trim();
    if !wanted.is_empty() {
        match next.routes.iter().find(|r| r.name.eq_ignore_ascii_case(wanted)) {
            Some(route) => next.selected = route.name.clone(),
            None => return Err("That saved route is not in the list.".to_string()),
        }
    }
    if mode.trim().eq_ignore_ascii_case("route") {
        if next.selected.is_empty() || !next.routes.iter().any(|r| r.name == next.selected) {
            return Err("Record a route first, then pick Saved route.".to_string());
        }
        next.mode = "route".to_string();
    } else {
        next.mode = "grass".to_string();
    }
    Ok(sanitize(next))
}

/// Read routes.json. A missing or broken file gives the defaults (grass
/// pacing, no routes).
pub fn load(path: &Path) -> RoutesFile {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<RoutesFile>(&text).ok())
        .map(sanitize)
        .unwrap_or_default()
}

pub fn save(path: &Path, file: &RoutesFile) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Could not create the app data folder: {e}"))?;
    }
    let text = serde_json::to_string_pretty(file).map_err(|e| format!("Could not write the route: {e}"))?;
    std::fs::write(path, text).map_err(|e| format!("Could not save the route file {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("eleon-routes-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join(FILE_NAME)
    }

    fn sample() -> Vec<RouteStep> {
        vec![
            RouteStep::new(0.4, &['w'], 0),
            RouteStep::new(0.2, &[], 150),
            RouteStep::new(0.3, &['w', 'd'], 0),
            RouteStep::new(0.25, &[], -80),
            RouteStep::new(0.5, &['s'], 0),
        ]
    }

    #[test]
    fn adds_replaces_and_removes_routes() {
        let base = RoutesFile::default();
        let one = add_route(&base, "Flower patch", &sample(), 1000).unwrap();
        assert_eq!(one.mode, "route");
        assert_eq!(one.selected, "Flower patch");
        assert_eq!(one.routes.len(), 1);
        assert_eq!(one.routes[0].seconds, 1.7);
        assert_eq!(one.routes[0].steps.len(), 5);
        assert_eq!(one.routes[0].steps[1].keys, "");
        assert_eq!(one.routes[0].steps[1].turn, 150);

        // The hunter gets the steps back only while the mode is "route".
        let steps = one.selected_steps();
        assert_eq!(steps.len(), 5);
        assert_eq!(steps[2].keys, vec!['d', 'w']);
        let grass = select(&one, "grass", "").unwrap();
        assert!(grass.selected_steps().is_empty());
        assert_eq!(grass.mode, "grass");
        let back = select(&grass, "route", "Flower patch").unwrap();
        assert_eq!(back.selected_steps().len(), 5);

        // Saving another route with the same name replaces it.
        let two = add_route(&one, "flower patch", &[RouteStep::new(1.0, &['a'], 0)], 2000).unwrap();
        assert_eq!(two.routes.len(), 1);
        assert_eq!(two.routes[0].steps.len(), 1);
        assert_eq!(two.routes[0].name, "flower patch");

        // Two routes: removing the selected one picks the other.
        let two = add_route(&two, "Top lawn", &sample(), 3000).unwrap();
        assert_eq!(two.selected, "Top lawn");
        let left = remove_route(&two, "Top lawn");
        assert_eq!(left.routes.len(), 1);
        assert_eq!(left.selected, "flower patch");
        assert_eq!(left.mode, "route");
        let none = remove_route(&left, "flower patch");
        assert!(none.routes.is_empty());
        assert_eq!(none.mode, "grass");
        assert_eq!(none.selected, "");
    }

    #[test]
    fn rejects_bad_names_and_empty_recording() {
        let base = RoutesFile::default();
        assert!(add_route(&base, "   ", &sample(), 0).is_err());
        assert!(add_route(&base, "!!!", &sample(), 0).is_err());
        assert!(add_route(&base, "Empty", &[], 0).is_err());
        // Too short to walk: a single 0.05 s tap is not a route.
        assert!(add_route(&base, "Tap", &[RouteStep::new(0.05, &['w'], 0)], 0).is_err());
        // Names keep only safe characters.
        assert_eq!(clean_name(" My: Route/1? "), "My Route1");
        assert_eq!(clean_name(&"a".repeat(60)).len(), MAX_NAME);
        // Selecting a route that does not exist is an error.
        assert!(select(&base, "route", "Nope").is_err());
        assert!(select(&base, "route", "").is_err());
    }

    #[test]
    fn saves_loads_and_repairs_the_file() {
        let path = temp_file("roundtrip");
        let base = RoutesFile::default();
        let one = add_route(&base, "Patch loop", &sample(), 42).unwrap();
        save(&path, &one).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.mode, "route");
        assert_eq!(loaded.selected, "Patch loop");
        assert_eq!(loaded.selected_steps(), one.selected_steps());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());

        // A hand-edited file with junk in it still loads safely.
        let junk = RoutesFile {
            mode: "route".to_string(),
            selected: "Missing".to_string(),
            routes: vec![
                SavedRoute {
                    name: "  Bad: name! ".to_string(),
                    created: 5,
                    seconds: 0.0,
                    steps: vec![StepData { seconds: 0.5, keys: "wx".to_string(), turn: 0 }],
                },
                SavedRoute {
                    name: "No steps".to_string(),
                    created: 6,
                    seconds: 0.0,
                    steps: vec![],
                },
            ],
        };
        let fixed = sanitize(junk);
        assert_eq!(fixed.routes.len(), 1);
        assert_eq!(fixed.routes[0].name, "Bad name");
        assert_eq!(fixed.routes[0].steps[0].keys, "w");
        assert_eq!(fixed.selected, "Bad name");
        assert_eq!(fixed.mode, "route");

        // Missing file gives grass pacing and no routes.
        let missing = load(&temp_file("missing"));
        assert_eq!(missing.mode, "grass");
        assert!(missing.routes.is_empty());
    }
}
