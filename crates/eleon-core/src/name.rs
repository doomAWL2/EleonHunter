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

/// Pick the Eleon name from the words of the top-right battle panel
/// ("Lv.14", "Cocoonome", "HP", "42/42"). Returns an empty string when
/// there is not exactly one clear name.
pub fn name_from_panel(words: &[&str]) -> String {
    let mut found: Vec<String> = Vec::new();
    for word in words {
        let n = normalize(word);
        if n.len() < 3 || matches!(n.as_str(), "enraged" | "level" | "wild") {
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
    fn picks_name_from_panel() {
        assert_eq!(
            name_from_panel(&["Lv.14", "Cocoonome", "HP", "42/42"]),
            "cocoonome"
        );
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
}
