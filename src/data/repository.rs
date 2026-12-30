use crate::data::generated::layout_policy::legacy_item_template_code_alias;
use crate::data::item_codes::ItemTemplate;
use crate::data::item_specs::Runeword;
use crate::data::runes::RuneData;
use crate::data::{item_codes, runewords, runes};

/// A central repository for accessing static game data.
/// This provides a clean interface for domain slices to retrieve templates,
/// stats, and other metadata without direct dependency on the generated modules.
pub struct DataRepository;

impl DataRepository {
    /// Returns the item template for the given item code.
    pub fn get_item_template(code: &str) -> Option<&'static ItemTemplate> {
        item_codes::ITEM_TEMPLATES.iter().find(|t| t.code == code)
    }

    /// Returns the runeword data for the given runeword ID or name.
    /// This uses the `runewords::RUNEWORDS` list.
    pub fn get_runeword(name: &str) -> Option<&'static Runeword> {
        runewords::RUNEWORDS.iter().find(|rw| rw.name == name)
    }

    /// Returns the rune mapping data for a given runeword name from `runes::RUNES`.
    /// Note: In the current data structure, `runes::RUNES` often contains the
    /// sequence of runes (r01, r02...) for a runeword.
    pub fn get_runeword_runes(name: &str) -> Option<&'static RuneData> {
        runes::RUNES.iter().find(|r| r.name == name)
    }
}

/// Returns a template using the preserved legacy normalization policy.
/// Exact callers can use DataRepository::get_item_template without normalization.
pub fn legacy_item_template(code: &str) -> Option<&'static ItemTemplate> {
    let trimmed = code.trim();
    let normalized = legacy_item_template_code_alias(trimmed).unwrap_or(trimmed);
    DataRepository::get_item_template(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_lookup_resolves_warlock_grimoire_wa2_without_legacy_alias_shadowing() {
        let template = DataRepository::get_item_template("wa2")
            .expect("exact lookup must resolve Warlock grimoire 'wa2'");
        assert_eq!(template.code, "wa2");
        assert_eq!(template.name, "Tome");
        assert!(template.is_armor);
        assert!(template.has_durability);

        // Verify all Warlock grimoire codes resolve cleanly via exact lookup.
        for code in [
            "wa1", "wa2", "wa3", "wa4", "wa5", "wa6", "wa7", "wa8", "wa9", "waa", "wab", "wac",
            "wad", "wae", "waf",
        ] {
            let grim = DataRepository::get_item_template(code)
                .unwrap_or_else(|| panic!("exact lookup must resolve Warlock grimoire '{code}'"));
            assert_eq!(grim.item_type, Some("grim"));
            assert!(grim.is_armor && grim.has_durability && !grim.is_weapon);
        }

        // Alpha-only malformed alias keys must not leak into exact V3 lookups.
        assert!(DataRepository::get_item_template("us g").is_none());
        assert!(DataRepository::get_item_template("rhd").is_none());

        // Preserve existing Alpha legacy alias behavior ('wa2' -> 'pik ').
        assert!(legacy_item_template("wa2").is_none());
    }
}
