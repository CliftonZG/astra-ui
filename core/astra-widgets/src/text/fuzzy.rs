//! Fast subsequence fuzzy matcher and ranked command-palette scoring engine.

/// Match result containing total ranking score and matched UTF-8 character indices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuzzyMatch {
    pub score: i32,
    pub indices: Vec<usize>,
}

/// Scores `query` as a case-insensitive subsequence against `candidate`.
///
/// Bonuses reward consecutive character runs, start-of-string matches, and word boundaries
/// (`' '`, `'_'`, `'-'`, `'/'`, `'.'`, and camelCase transitions).
#[must_use]
pub fn fuzzy_match(query: &str, candidate: &str) -> Option<FuzzyMatch> {
    let q_chars: Vec<char> = query.chars().collect();
    if q_chars.is_empty() {
        return Some(FuzzyMatch {
            score: 0,
            indices: Vec::new(),
        });
    }
    let c_chars: Vec<char> = candidate.chars().collect();
    let mut indices = Vec::with_capacity(q_chars.len());
    let mut score = 0i32;
    let mut qi = 0usize;
    let mut last_match: Option<usize> = None;

    for (ci, &cc) in c_chars.iter().enumerate() {
        let qc = q_chars[qi];
        if !cc.eq_ignore_ascii_case(&qc) {
            continue;
        }
        let mut pts = 10;
        if ci == 0 {
            pts += 15;
        } else {
            let prev = c_chars[ci - 1];
            let is_boundary = matches!(prev, ' ' | '_' | '-' | '/' | '.')
                || (prev.is_ascii_lowercase() && cc.is_ascii_uppercase());
            if is_boundary {
                pts += 12;
            }
        }
        if last_match == Some(ci.saturating_sub(1)) && ci > 0 {
            pts += 14;
        }
        if cc == qc {
            pts += 2;
        }
        score += pts;
        indices.push(ci);
        last_match = Some(ci);
        qi += 1;
        if qi == q_chars.len() {
            score -= (c_chars.len() as i32 - q_chars.len() as i32).max(0);
            return Some(FuzzyMatch { score, indices });
        }
    }
    None
}

/// Returns matching items sorted highest-score first, preserving input index on ties.
#[must_use]
pub fn rank_fuzzy<'a>(query: &str, items: &'a [&str]) -> Vec<(&'a str, FuzzyMatch)> {
    let mut hits: Vec<(usize, &'a str, FuzzyMatch)> = items
        .iter()
        .enumerate()
        .filter_map(|(idx, &item)| fuzzy_match(query, item).map(|m| (idx, item, m)))
        .collect();
    hits.sort_by(|a, b| b.2.score.cmp(&a.2.score).then_with(|| a.0.cmp(&b.0)));
    hits.into_iter().map(|(_, item, m)| (item, m)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundary_and_consecutive_matches_outrank_scattered() {
        let items = ["some_random_file", "Open Settings", "on_save"];
        let ranked = rank_fuzzy("os", &items);
        // Both boundary matches outrank the scattered match; shorter exact-case "on_save" ranks first.
        assert_eq!(ranked[0].0, "on_save");
        assert_eq!(ranked[1].0, "Open Settings");
        assert!(ranked.iter().all(|(s, _)| *s != "some_random_file"));
    }

    #[test]
    fn non_subsequence_returns_none() {
        assert_eq!(fuzzy_match("xyz", "astra-ui"), None);
        assert_eq!(fuzzy_match("", "astra-ui").unwrap().score, 0);
    }
}
