#[path = "../../d2r-data/mod.rs"]
pub mod generated;
pub use generated::{
    affix_construction, affix_creation_policy, automagic_construction, crafted_construction,
    intrinsics, runeword_construction, set_construction, unique_construction,
};

pub mod bit_cursor;
pub mod repository;
pub mod alignment_oracle;
pub mod mercenary;
pub mod stat_schema;

#[cfg(test)]
mod alignment_oracle_test;

pub use bit_cursor::BitCursor;
pub use repository::DataRepository;
pub use stat_schema::{StatRule, VersionStatSchema, StatSchemaRegistry};

pub use generated::{
    advanced_stash, affixes, item_codes, item_specs, item_types, localization, merc_names, merc_subtypes, monsters, property_map,
    runewords, set_items, sets, rare_names, skills, skill_tree_meta, stat_costs, unique_items,
    legitimacy, char_stats, char_base_stats, experience, waypoints, quests, runes, quality_items, gems, properties,
    potions, shields, weapons,
};


