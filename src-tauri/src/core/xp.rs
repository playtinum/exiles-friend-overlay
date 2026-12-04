//! XP Penalty math (spec 0001, "Domain rules > XP math").
//!
//! Source: mobalytics guide by GuyThatDies, formula fitted for PoE2. The guide
//! states it is valid up to Character Level 65. Above 65 the same formula is
//! used, but that is UNVERIFIED. Level 95+ extra penalties are not modelled.

/// Highest Character Level.
pub const MAX_CHARACTER_LEVEL: u32 = 100;

/// Levels the Area Level may differ from the Character Level before an XP
/// Penalty applies: `3 + floor(L / 16)`.
pub fn penalty_threshold(character_level: u32) -> u32 {
    3 + character_level / 16
}

/// Levels the Character Level lies outside the Safe Zone; zero inside it.
pub fn effective_difference(character_level: u32, area_level: u32) -> u32 {
    character_level
        .abs_diff(area_level)
        .saturating_sub(penalty_threshold(character_level))
}

/// Fraction of base experience received, in `0.01..=1.0`. The penalty applies
/// in both directions (below and above the Area Level).
///
/// Unverified above Character Level 65 (see module docs).
pub fn xp_multiplier(character_level: u32, area_level: u32) -> f64 {
    let l = f64::from(character_level);
    let ed = f64::from(effective_difference(character_level, area_level));
    let m = ((l + 5.0) / (l + 5.0 + ed.powf(2.5))).powf(1.3);
    m.max(0.01)
}

/// The Safe Zone for an Area Level: the lowest and highest Character Level in
/// `1..=100` that receives full experience (`|L - A| <= PenaltyThreshold(L)`).
///
/// For Area Levels beyond what any Character Level can reach without penalty
/// (above 109, which the game does not have), returns `(100, 100)`.
pub fn safe_zone(area_level: u32) -> (u32, u32) {
    let mut safe = (1..=MAX_CHARACTER_LEVEL)
        .filter(|&l| l.abs_diff(area_level) <= penalty_threshold(l));
    match safe.next() {
        Some(min) => (min, safe.last().unwrap_or(min)),
        None => (MAX_CHARACTER_LEVEL, MAX_CHARACTER_LEVEL),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn percent_one_decimal(m: f64) -> f64 {
        (m * 1000.0).round() / 10.0
    }

    #[test]
    fn reference_xp_multipliers() {
        let cases = [
            (7, 7, 100.0),
            (5, 9, 88.3),
            (10, 15, 66.0),
            (24, 30, 79.3),
            (20, 12, 34.3),
            (40, 46, 97.2),
            (1, 10, 2.8),
        ];
        for (character_level, area_level, expected) in cases {
            let got = percent_one_decimal(xp_multiplier(character_level, area_level));
            assert_eq!(
                got, expected,
                "Character Level {character_level}, Area Level {area_level}"
            );
        }
    }

    #[test]
    fn reference_safe_zones() {
        let cases = [
            (1, (1, 4)),
            (7, (4, 10)),
            (9, (6, 12)),
            (16, (13, 20)),
            (30, (26, 35)),
            (46, (41, 52)),
            (65, (59, 72)),
        ];
        for (area_level, expected) in cases {
            assert_eq!(safe_zone(area_level), expected, "Area Level {area_level}");
        }
    }

    #[test]
    fn penalty_threshold_steps_every_16_levels() {
        assert_eq!(penalty_threshold(1), 3);
        assert_eq!(penalty_threshold(15), 3);
        assert_eq!(penalty_threshold(16), 4);
        assert_eq!(penalty_threshold(32), 5);
        assert_eq!(penalty_threshold(100), 9);
    }

    #[test]
    fn effective_difference_is_zero_inside_safe_zone() {
        assert_eq!(effective_difference(7, 10), 0);
        assert_eq!(effective_difference(7, 4), 0);
        assert_eq!(effective_difference(5, 9), 1);
        assert_eq!(effective_difference(20, 12), 4);
    }

    #[test]
    fn multiplier_is_exactly_one_inside_safe_zone() {
        assert_eq!(xp_multiplier(7, 10), 1.0);
        assert_eq!(xp_multiplier(7, 4), 1.0);
    }

    #[test]
    fn multiplier_floors_at_one_percent() {
        assert_eq!(xp_multiplier(1, 80), 0.01);
        assert_eq!(xp_multiplier(90, 1), 0.01);
    }
}
