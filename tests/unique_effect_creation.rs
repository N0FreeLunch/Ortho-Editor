use d2r_core::domain::item::builder::AffixRoll;
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemEditorExt, ItemHeader, ItemQuality};
use d2r_core::domain::stats::semantics::PropertySemantics;
use d2r_core::item::HuffmanTree;
use d2r_core::save::{Save, rebuild_item_section, recalculate_checksum};
use d2r_macros::{invariant_test, settled_contract_test};

const NORD: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/items/NEC_ITEM_Unique_NordsTenderizer_7cl.d2s");
const HELLCAST: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/items/NEC_ITEM_Unique_Hellcast_hxb.d2s");

fn base(code: &str, seed: u32, level: u8, current: u16) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 8_388_624,
            is_identified: true,
            ..Default::default()
        })
        .code(code)
        .version(101)
        .identity(seed, level)
        .placement(0, 0, 0, 0, 4)
        .quality(ItemQuality::Normal)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(5),
            ..Default::default()
        })
        .generated_base_physical(None, Some(current))
        .unwrap()
}

fn roll(values: &[i32]) -> AffixRoll {
    AffixRoll::Values((1..).zip(values.iter().copied()).collect())
}

fn nord_full() -> Item {
    base("7cl ", 3_715_066_916, 80, 27)
        .generated_unique_template(384, &roll(&[302, 4, 25, 12, 176, 10, 205]))
        .unwrap()
        .build()
}

fn read(bytes: &[u8], tree: &HuffmanTree) -> Item {
    let stream = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    let [item] = stream.items.try_into().expect("One V3 primary item");
    item
}

fn bits(bytes: &[u8], item: &Item) -> Vec<bool> {
    (item.range.start..item.range.end)
        .map(|bit| bytes[bit as usize / 8] & (1 << (bit % 8)) != 0)
        .collect()
}

fn profile(item: &Item) -> Vec<(u32, u32, i32)> {
    assert!(item.properties_complete);
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value))
        .collect()
}

fn verify_charges(item: &Item, current: u32) {
    let charged = item.properties.iter().find(|p| p.stat_id == 204).unwrap();
    assert_eq!(charged.param, 3792);
    assert_eq!(charged.raw_value, (12 << 8) + current as i32);
    let Some(PropertySemantics::ChargedSkill {
        skill_id,
        level,
        current_charges,
        max_charges,
        ..
    }) = charged.semantics()
    else {
        panic!("Expected a charged skill property");
    };
    assert_eq!(
        (skill_id, level, current_charges, max_charges),
        (59, 16, current, 12)
    );
}

fn verify_manufacture(original: &[u8], authored: Item, end: u64, name: &str) {
    let tree = HuffmanTree::new();
    let reference = read(original, &tree);
    assert_eq!((reference.range.start, reference.range.end), (7256, end));
    assert!(
        authored.bits.is_empty() && authored.segments.is_empty() && authored.gap_bits.is_empty()
    );
    assert_eq!((authored.range.start, authored.range.end), (0, 0));
    assert_eq!(authored.unique_id, reference.unique_id);
    assert_eq!(authored.code, reference.code);
    assert_eq!(authored.current_durability, reference.current_durability);
    assert_eq!(authored.max_durability, reference.max_durability);
    assert_eq!(profile(&authored), profile(&reference));
    assert_eq!(
        authored.to_bits_d2r_v3(&tree).unwrap(),
        bits(original, &reference)
    );

    let empty = rebuild_item_section(original, &[], &tree, false).unwrap();
    let list_start = reference.range.start as usize / 8 - 4;
    assert_eq!(&empty[list_start..list_start + 4], b"JM\0\0");
    assert!(
        Item::read_counted_list_d2r_v3(&empty, list_start, &tree, 105)
            .unwrap()
            .is_empty()
    );
    let restored = rebuild_item_section(&empty, &[authored], &tree, false).unwrap();
    assert_eq!(restored, original);
    assert_eq!(profile(&read(&restored, &tree)), profile(&reference));
    assert_eq!(
        rebuild_item_section(&restored, &[], &tree, false).unwrap(),
        empty
    );
    assert_eq!(
        Save::from_bytes(&restored).unwrap().header.checksum,
        recalculate_checksum(&restored).unwrap()
    );

    if let Some(directory) = std::env::var_os("ORTHO_UNIQUE_EFFECT_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::PathBuf::from(directory).join(format!("manufactured-{name}.d2s"));
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(&restored)
            .unwrap();
    }
}

#[invariant_test]
fn natural_nord_restores_blizzard_charges_and_other_unique_effects() {
    let mut authored = nord_full();
    verify_charges(&authored, 12);
    authored
        .edit()
        .set_primary_skill_charges(59, 16, 6)
        .unwrap();
    verify_charges(&authored, 6);
    assert_eq!(authored.stats.properties, authored.properties);
    verify_manufacture(NORD, authored, 7584, "nord");
}

#[invariant_test]
fn natural_hellcast_restores_unequal_fire_endpoints_and_attack_speed() {
    let authored = base("hxb ", 1_041_889_867, 49, 38)
        .generated_unique_template(69, &roll(&[5, 15, 15, 70, 20, 72, 15]))
        .unwrap()
        .build();
    assert_eq!(
        profile(&authored),
        [
            (17, 0, 72),
            (18, 0, 72),
            (19, 0, 70),
            (39, 0, 15),
            (40, 0, 15),
            (48, 0, 15),
            (49, 0, 35),
            (93, 0, 20),
            (158, 0, 5),
            (511, 0, 0),
        ]
    );
    verify_manufacture(HELLCAST, authored, 7552, "hellcast");
}

#[invariant_test]
fn natural_charge_edit_changes_one_bit_and_preserves_maximum_and_other_properties() {
    let tree = HuffmanTree::new();
    let mut item = read(NORD, &tree);
    verify_charges(&item, 6);
    let before = profile(&item);
    let property_range = item
        .properties
        .iter()
        .find(|p| p.stat_id == 204)
        .unwrap()
        .range;
    item.edit().set_primary_skill_charges(59, 16, 7).unwrap();
    let edited = rebuild_item_section(NORD, &[item], &tree, false).unwrap();
    assert_eq!(edited.len(), NORD.len());
    let region_changes: Vec<_> = NORD
        .iter()
        .zip(&edited)
        .enumerate()
        .flat_map(|(index, (a, b))| {
            let xor = a ^ b;
            (0..8).filter_map(move |bit| (xor & (1 << bit) != 0).then_some(index as u64 * 8 + bit))
        })
        .filter(|bit| !(96..128).contains(bit))
        .collect();
    assert_eq!(region_changes, [property_range.end - 16]);

    let mut reopened = read(&edited, &tree);
    verify_charges(&reopened, 7);
    let unaffected = |values: &[(u32, u32, i32)]| {
        values
            .iter()
            .copied()
            .filter(|p| p.0 != 204)
            .collect::<Vec<_>>()
    };
    assert_eq!(unaffected(&profile(&reopened)), unaffected(&before));
    reopened
        .edit()
        .set_primary_skill_charges(59, 16, 7)
        .unwrap();
    assert_eq!(
        rebuild_item_section(&edited, &[reopened.clone()], &tree, false).unwrap(),
        edited
    );
    reopened
        .edit()
        .set_primary_skill_charges(59, 16, 6)
        .unwrap();
    assert_eq!(
        rebuild_item_section(&edited, &[reopened], &tree, false).unwrap(),
        NORD
    );
}

#[settled_contract_test]
fn typed_charge_edit_refuses_invalid_and_unavailable_primary_state() {
    let mut item = nord_full();
    assert!(item.edit().set_primary_skill_charges(59, 16, 13).is_err());
    assert!(item.edit().set_primary_skill_charges(59, 15, 2).is_err());
    assert!(item.edit().set_primary_skill_charges(59, 64, 2).is_err());
    verify_charges(&item, 12);
    item.edit().set_primary_skill_charges(59, 16, 0).unwrap();
    verify_charges(&item, 0);
    item.edit().set_identified(false);
    assert!(item.edit().set_primary_skill_charges(59, 16, 7).is_err());
}
