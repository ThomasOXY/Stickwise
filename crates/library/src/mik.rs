//! Energy levels written by Mixed In Key.
//!
//! Mixed In Key puts its energy (1–10) into plain tags: the comment
//! (`8A - Energy 6`, or `Energy 6 - 8A`), Grouping or Label, depending on the
//! DJ's settings, and a hidden ID3 `TXXX:EnergyLevel` frame with the bare
//! number.

/// The Mixed In Key energy (1..=10) the tags carry, 0 when none does.
/// `energy_level` is the `TXXX:EnergyLevel` value and wins; then the comment,
/// Grouping and Label, first hit wins.
pub fn energy_from_tags(comment: &str, grouping: &str, label: &str, energy_level: &str) -> u8 {
    if let Some(e) = in_range(energy_level.trim().parse().ok()) {
        return e;
    }
    [comment, grouping, label]
        .into_iter()
        .find_map(|s| in_range(after_energy_word(s)))
        .unwrap_or(0)
}

fn in_range(v: Option<u32>) -> Option<u8> {
    v.filter(|v| (1..=10).contains(v)).map(|v| v as u8)
}

/// The number right after the word "energy" (any case, spaces allowed):
/// `Energy 6`, `energy:7`, `ENERGY 10`.
fn after_energy_word(s: &str) -> Option<u32> {
    let lower = s.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find("energy") {
        let rest = &lower[from + at + "energy".len()..];
        let rest = rest.trim_start_matches([' ', ':', '\u{a0}']);
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if !digits.is_empty() {
            // "Energy 105" is not an energy; a digit right after would be.
            return digits.parse().ok();
        }
        from += at + "energy".len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mik_comment_forms() {
        assert_eq!(energy_from_tags("8A - Energy 6", "", "", ""), 6);
        assert_eq!(energy_from_tags("8A – Energy 10", "", "", ""), 10); // en dash
        assert_eq!(energy_from_tags("Energy 7 - 11B", "", "", ""), 7);
        assert_eq!(energy_from_tags("", "Energy 4", "", ""), 4);
        assert_eq!(energy_from_tags("", "", "Energy 3", ""), 3);
        assert_eq!(energy_from_tags("8A - Energy 6", "", "", "9"), 9); // TXXX wins
        assert_eq!(energy_from_tags("", "", "", "5"), 5);
    }

    #[test]
    fn ignores_non_energy() {
        assert_eq!(energy_from_tags("Great track, energy!", "", "", ""), 0);
        assert_eq!(energy_from_tags("8A - Energy 11", "", "", ""), 0); // out of range
        assert_eq!(energy_from_tags("8A - Energy 0", "", "", ""), 0);
        assert_eq!(energy_from_tags("", "Peak", "Toolroom", ""), 0);
        assert_eq!(energy_from_tags("", "", "", "12"), 0);
    }
}
