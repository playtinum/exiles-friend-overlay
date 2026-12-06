//! Recommended Level lookup by Area ID, from the curated data file
//! `data/recommended-levels.json` (embedded at compile time).

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

const DATA: &str = include_str!("../../../data/recommended-levels.json");

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    /// For human readers of the data file only.
    #[allow(dead_code)]
    area_name: String,
    recommended_level: f64,
}

fn table() -> &'static HashMap<String, Entry> {
    static TABLE: OnceLock<HashMap<String, Entry>> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(DATA).expect("data/recommended-levels.json is valid")
    })
}

/// The Recommended Level for an Area, if the curated data has one. May be
/// fractional (e.g. `15.5`).
pub fn recommended_level(area_id: &str) -> Option<f64> {
    table().get(area_id).map(|e| e.recommended_level)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_file_has_all_spec_entries() {
        assert_eq!(table().len(), 46);
    }

    #[test]
    fn lookups() {
        assert_eq!(recommended_level("G1_4"), Some(2.0));
        assert_eq!(recommended_level("G1_7"), Some(5.0));
        assert_eq!(recommended_level("G2_10_2"), Some(15.5));
        assert_eq!(recommended_level("G2_4_1"), Some(19.5));
        assert_eq!(recommended_level("G2_3a"), Some(17.0));
        assert_eq!(recommended_level("G3_1"), Some(28.5));
        assert_eq!(recommended_level("G4_1_2"), Some(41.0));
        assert_eq!(recommended_level("G2_12"), Some(26.0));
        assert_eq!(recommended_level("G4_7"), Some(43.0));
        assert_eq!(recommended_level("G4_11_2"), Some(47.0));
    }

    #[test]
    fn unknown_area_has_none() {
        assert_eq!(recommended_level("G1_1"), None);
        assert_eq!(recommended_level("G1_town"), None);
        assert_eq!(recommended_level(""), None);
    }
}
