//! Eleon name helpers: normalising OCR text and comparing it with the target.

/// Keep ASCII letters only and lowercase them.
pub fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Longest common subsequence length of two slices.
fn lcs_len(a: &[u8], b: &[u8]) -> usize {
    let mut prev = vec![0usize; b.len() + 1];
    let mut cur = vec![0usize; b.len() + 1];
    for &ca in a {
        cur[0] = 0;
        for (j, &cb) in b.iter().enumerate() {
            cur[j + 1] = if ca == cb {
                prev[j] + 1
            } else {
                prev[j + 1].max(cur[j])
            };
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Similarity between two names from 0.0 to 1.0 (close to Python's
/// difflib.SequenceMatcher.ratio for short strings).
pub fn similarity(a: &str, b: &str) -> f64 {
    let a = normalize(a);
    let b = normalize(b);
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let common = lcs_len(a.as_bytes(), b.as_bytes());
    2.0 * common as f64 / (a.len() + b.len()) as f64
}

/// Does the name read from the battle box belong to the target?
pub fn is_match(read: &str, target: &str) -> bool {
    let read = normalize(read);
    let target = normalize(target);
    if target.is_empty() || read.is_empty() {
        return false;
    }
    read.contains(&target) || similarity(&read, &target) >= 0.6
}

/// Pull the Eleon name out of the "Run away from ...?" box text.
/// Returns an empty string when the wording was not recognised.
pub fn name_from_prompt(text: &str) -> String {
    let letters = normalize(text);
    match letters.rsplit_once("from") {
        Some((_, name)) => name.to_string(),
        None => String::new(),
    }
}

/// A name that looks this much like a target, but not enough to count as a
/// match, pauses the hunt when no other Eleon explains the read.
pub const UNCLEAR_LEVEL: f64 = 0.45;
/// A read that is this many letter changes from a target may be a misread.
pub const CLOSE_LETTERS: usize = 2;

/// How many letter changes turn one name into the other (Levenshtein).
pub fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = normalize(a).chars().collect();
    let b: Vec<char> = normalize(b).chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let old = row[j + 1];
            row[j + 1] = if ca == cb {
                prev
            } else {
                1 + prev.min(row[j]).min(row[j + 1])
            };
            prev = old;
        }
    }
    row[b.len()]
}

/// What a name read from the battle box most likely is.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    /// Matches a target: stop and play the chime.
    Target(String),
    /// Close to a target but not a match: pause so the player can look.
    Unclear { closest: String, score: f64 },
    /// Another Eleon from the list (the name is empty when it is only clear
    /// that it is not a target): run away.
    Other(String),
}

/// The name that looks most like `read`, with its score and letter distance.
fn best_of(read: &str, names: &[String]) -> Option<(String, f64, usize)> {
    let mut best: Option<(String, f64, usize)> = None;
    for name in names {
        let sim = similarity(read, name);
        let dist = distance(read, name);
        let better = match &best {
            None => true,
            Some((_, b_sim, b_dist)) => sim > *b_sim || (sim == *b_sim && dist < *b_dist),
        };
        if better {
            best = Some((name.clone(), sim, dist));
        }
    }
    best
}

/// Decide what a name read from the battle box is. `known` holds the names of
/// all Eleons that can be caught. It lets another Eleon that looks a bit like
/// a target (for example Merringe and Serrukey) count as "not a target"
/// instead of an unclear read. Without `known`, any read that is at least
/// 45% like a target pauses the hunt.
pub fn classify(read: &str, targets: &[String], known: &[String]) -> Reading {
    let read = normalize(read);
    let targets_n: Vec<String> = targets
        .iter()
        .map(|t| normalize(t))
        .filter(|t| !t.is_empty())
        .collect();
    let mut known_n: Vec<String> = Vec::new();
    for k in known {
        let k = normalize(k);
        if !k.is_empty() && !targets_n.contains(&k) && !known_n.contains(&k) {
            known_n.push(k);
        }
    }
    let target_best = best_of(&read, &targets_n);
    let known_best = best_of(&read, &known_n);
    let Some((t_name, t_sim, t_dist)) = target_best else {
        return Reading::Other(known_best.map(|(k, _, _)| k).unwrap_or_default());
    };
    if read.is_empty() {
        return Reading::Unclear {
            closest: t_name,
            score: 0.0,
        };
    }
    if is_match(&read, &t_name) {
        if let Some((k_name, k_sim, _)) = &known_best {
            if *k_sim > t_sim + 1e-9 {
                // A known Eleon fits the read better than the target does.
                return Reading::Other(k_name.clone());
            }
            if (*k_sim - t_sim).abs() <= 1e-9 {
                // The read fits the target and another Eleon equally well.
                return Reading::Unclear {
                    closest: t_name,
                    score: t_sim,
                };
            }
        }
        return Reading::Target(t_name);
    }
    if let Some((k_name, k_sim, k_dist)) = &known_best {
        if (is_match(&read, k_name) || *k_dist <= CLOSE_LETTERS) && *k_sim >= t_sim {
            return Reading::Other(k_name.clone());
        }
    }
    if read.chars().count() <= 2 || t_sim >= UNCLEAR_LEVEL || t_dist <= CLOSE_LETTERS {
        return Reading::Unclear {
            closest: t_name,
            score: t_sim,
        };
    }
    Reading::Other(String::new())
}

/// Pull the Eleon name out of the OCR words of the "Are you sure you want to
/// run away from ...?" box. Also works when "from" is misread or missing:
/// then it takes the words after "away" and skips a misread of "from".
pub fn name_from_words(words: &[&str]) -> String {
    let text = words.join(" ");
    let name = name_from_prompt(&text);
    if !name.is_empty() {
        return name;
    }
    let mut after: Option<usize> = None;
    for (i, word) in words.iter().enumerate() {
        if normalize(word).contains("away") {
            after = Some(i + 1);
        }
    }
    let Some(start) = after else {
        return String::new();
    };
    let rest = &words[start.min(words.len())..];
    // Drop a leading misread of "from" ("frem", "form", ...) when a name follows.
    let rest = if rest.len() >= 2 { &rest[1..] } else { rest };
    let name = normalize(&rest.join(" "));
    if name.len() < 3 || is_match(&name, "from") {
        return String::new();
    }
    name
}

/// Pick the Eleon name from the words of the top-right battle panel
/// ("Lv.14", "Cocoonome", "HP", "42/42"). Returns an empty string when
/// there is not exactly one clear name.
pub fn name_from_panel(words: &[&str]) -> String {
    let mut found: Vec<String> = Vec::new();
    for word in words {
        let n = normalize(word);
        // Short bits like "lv", "lvl", "hp" or a split-off part of a name
        // must not count as the Eleon name.
        if n.len() < 4 || matches!(n.as_str(), "enraged" | "shiny" | "level" | "wild") {
            continue;
        }
        if !found.contains(&n) {
            found.push(n);
        }
    }
    if found.len() == 1 {
        found.remove(0)
    } else {
        String::new()
    }
}

/// True when the OCR text of the top-right panel says the Eleon is enraged.
pub fn says_enraged(text: &str) -> bool {
    normalize(text).contains("enrage")
}

/// True when the OCR text says the Eleon is shiny.
pub fn says_shiny(text: &str) -> bool {
    normalize(text).contains("shiny")
}

/// Strip the "Enraged" and "Shiny" labels from a name read from the battle
/// box or panel. Returns `(name, shiny, enraged)`.
pub fn strip_labels(read: &str) -> (String, bool, bool) {
    let norm = normalize(read);
    let shiny = norm.contains("shiny");
    let enraged = norm.contains("enrage");
    let mut name = norm;
    for label in ["enraged", "enrage", "shiny"] {
        if name.contains(label) {
            name = name.replace(label, "");
        }
    }
    (name, shiny, enraged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_to_letters() {
        assert_eq!(normalize("Run away from Puppetear?!"), "runawayfrompuppetear");
        assert_eq!(normalize("  Mr. Mime-2 "), "mrmime");
    }

    #[test]
    fn extracts_name_from_prompt() {
        assert_eq!(name_from_prompt("Run away from Puppetear?"), "puppetear");
        assert_eq!(
            name_from_prompt("Run away from Enraged Scoraptor?"),
            "enragedscoraptor"
        );
        assert_eq!(name_from_prompt("Yes No"), "");
    }

    #[test]
    fn matches_close_names() {
        assert!(is_match("puppetear", "puppetear"));
        assert!(is_match("pupetear", "puppetear"));
        assert!(is_match("enragedpuppetear", "puppetear"));
        assert!(!is_match("vinuki", "puppetear"));
        assert!(!is_match("", "puppetear"));
    }

    #[test]
    fn similarity_bounds() {
        assert_eq!(similarity("puppetear", "puppetear"), 1.0);
        assert_eq!(similarity("", "abc"), 0.0);
        let s = similarity("vinuki", "puppetear");
        assert!(s < 0.4, "score was {s}");
    }

    #[test]
    fn extracts_name_from_longer_prompt() {
        assert_eq!(
            name_from_prompt("Are you sure you want to run away from Cocoonome?"),
            "cocoonome"
        );
        assert_eq!(name_from_prompt("Are you sure you want to run away"), "");
    }

    #[test]
    fn distance_counts_letter_changes() {
        assert_eq!(distance("Puppetear", "puppetear"), 0);
        assert_eq!(distance("puppeteer", "puppetear"), 1);
        assert_eq!(distance("merringe", "serrukey"), 5);
    }

    #[test]
    fn merringe_is_not_a_serrukey_misread() {
        let targets: Vec<String> = ["Swordvereign", "Victrious", "Serrukey", "Puppetear"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let known: Vec<String> = ["Merringe", "Cocoonome", "Squirumpit", "Squirumptious"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            classify("merringe", &targets, &known),
            Reading::Other("merringe".to_string())
        );
        // An OCR slip on Merringe still points at Merringe, not Serrukey.
        assert_eq!(
            classify("serringe", &targets, &known),
            Reading::Other("merringe".to_string())
        );
        // Without the known list the old pause rule still applies.
        assert!(matches!(
            classify("merringe", &targets, &[]),
            Reading::Unclear { .. }
        ));
    }

    #[test]
    fn classifies_targets_and_unclear_reads() {
        let targets: Vec<String> = ["Serrukey", "Squirumpit"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let known: Vec<String> = ["Squirumpit", "Squirumptious", "Merringe"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            classify("Serrukey", &targets, &known),
            Reading::Target("serrukey".to_string())
        );
        assert_eq!(
            classify("serruke", &targets, &known),
            Reading::Target("serrukey".to_string())
        );
        // Squirumptious looks like Squirumpit, but it is its own Eleon.
        assert_eq!(
            classify("squirumptious", &targets, &known),
            Reading::Other("squirumptious".to_string())
        );
        assert_eq!(
            classify("Squirumpit", &targets, &known),
            Reading::Target("squirumpit".to_string())
        );
        // A cut-off target name pauses the hunt.
        assert!(matches!(
            classify("ser", &targets, &known),
            Reading::Unclear { .. }
        ));
        assert!(matches!(
            classify("", &targets, &known),
            Reading::Unclear { .. }
        ));
        // A read that is nothing like any Eleon is run from.
        assert_eq!(
            classify("blahblah", &targets, &known),
            Reading::Other(String::new())
        );
    }

    #[test]
    fn extracts_name_from_words_with_misread_from() {
        assert_eq!(
            name_from_words(&[
                "Are", "you", "sure", "you", "want", "to", "run", "away", "from", "Cocoonome?"
            ]),
            "cocoonome"
        );
        assert_eq!(
            name_from_words(&[
                "Are", "you", "sure", "you", "want", "to", "run", "away", "frem", "Moldarv?"
            ]),
            "moldarv"
        );
        assert_eq!(
            name_from_words(&["Are", "you", "sure", "you", "want", "to", "runaway", "Moldarv?"]),
            "moldarv"
        );
        assert_eq!(
            name_from_words(&["Are", "you", "sure", "you", "want", "to", "run", "away", "from"]),
            ""
        );
        assert_eq!(name_from_words(&["Yes", "No"]), "");
    }

    #[test]
    fn picks_name_from_panel() {
        assert_eq!(
            name_from_panel(&["Lv.14", "Cocoonome", "HP", "42/42"]),
            "cocoonome"
        );
        // Junk words like "Lvl" or a split name must not hide the name.
        assert_eq!(
            name_from_panel(&["Lvl16", "Moldarv", "HP", "44/44"]),
            "moldarv"
        );
        assert_eq!(name_from_panel(&["Lv.14", "Mol", "HP", "9/9"]), "");
        assert_eq!(
            name_from_panel(&["Enraged", "Cocoonome", "Lv.14"]),
            "cocoonome"
        );
        assert_eq!(name_from_panel(&["Lv.14", "HP", "42/42"]), "");
        assert_eq!(name_from_panel(&["Cocoonome", "Other"]), "");
    }

    #[test]
    fn enraged_detection() {
        assert!(says_enraged("Enraged Puppetear Lv 40"));
        assert!(!says_enraged("Puppetear Lv 40"));
    }

    #[test]
    fn shiny_detection_and_labels() {
        assert!(says_shiny("Shiny Puppetear Lv 40"));
        assert!(!says_shiny("Puppetear Lv 40"));
        assert_eq!(
            strip_labels("Shiny Puppetear"),
            ("puppetear".to_string(), true, false)
        );
        assert_eq!(
            strip_labels("Run away from Enraged Shiny Cocoonome?"),
            ("runawayfromcocoonome".to_string(), true, true)
        );
        assert_eq!(
            strip_labels("Cocoonome"),
            ("cocoonome".to_string(), false, false)
        );
        // The panel name must not take "Shiny" as the Eleon name.
        assert_eq!(
            name_from_panel(&["Shiny", "Cocoonome", "Lv.14"]),
            "cocoonome"
        );
    }
}
