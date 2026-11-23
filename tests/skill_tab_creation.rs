use d2r_core::data::generated::layout_policy::LEGACY_PROPERTY_STREAM_POLICY;
use d2r_core::domain::item::builder::{AffixChoice, AffixRoll};
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemHeader};
use d2r_core::domain::stats::semantics::PropertySemantics;
use d2r_core::item::HuffmanTree;
use d2r_core::save::{Save, rebuild_item_section, recalculate_checksum};
use d2r_macros::invariant_test;

const KUKO_SAVE: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/items/NEC_ITEM_Unique_KukoShakaku_8lb.d2s");
const CHARM_SEED: u32 = 0x36ab_1188;

fn read_bits(bytes: &[u8], start: u64, width: u32) -> u32 {
    (0..width).fold(0, |value, offset| {
        let index = start + u64::from(offset);
        let bit = (bytes[index as usize / 8] >> (index % 8)) & 1;
        value | (u32::from(bit) << offset)
    })
}

fn item_bits(bytes: &[u8], item: &Item) -> Vec<u32> {
    (item.range.start..item.range.end)
        .map(|bit| read_bits(bytes, bit, 1))
        .collect()
}

#[invariant_test]
fn graverobbers_charm_preserves_packed_skill_tab_and_vita_on_save_roundtrip() {
    let tree = HuffmanTree::new();
    let authored = ItemBuilder::new()
        .header(ItemHeader {
            flags: 0x0080_0010,
            is_identified: true,
            ..ItemHeader::default()
        })
        .code("cm3 ")
        .version(101)
        .identity(CHARM_SEED, 85)
        .placement(0, 0, 0, 0, 0)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(1),
            ..Default::default()
        })
        .generated_magic_affixes(
            Some(AffixChoice {
                id: 456,
                roll: AffixRoll::Minimum,
            }),
            Some(AffixChoice {
                id: 338,
                roll: AffixRoll::Maximum,
            }),
        )
        .unwrap()
        .build();
    assert!(authored.bits.is_empty());

    let mut original = PlayerItemStream::read(KUKO_SAVE, &tree).unwrap();
    assert_eq!(original.dialect, ItemStreamDialect::D2rV3);
    let [kuko] = original.items.as_slice() else {
        panic!("Expected a single Kuko control")
    };
    let original_kuko = item_bits(KUKO_SAVE, kuko);
    original.items.push(authored);
    let inserted = rebuild_item_section(KUKO_SAVE, &original.items, &tree, false).unwrap();
    let mut reopened = PlayerItemStream::read(&inserted, &tree).unwrap();
    assert_eq!(reopened.dialect, ItemStreamDialect::D2rV3);
    let charm = reopened.items.pop().unwrap();
    let [kuko] = reopened.items.as_slice() else {
        panic!("Expected the remaining Kuko")
    };
    assert_eq!(item_bits(&inserted, kuko), original_kuko);
    assert_eq!(charm.header.id, Some(CHARM_SEED));
    assert_eq!(
        (charm.magic_prefix, charm.magic_suffix),
        (Some(456), Some(338))
    );
    let values: Vec<_> = charm
        .properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value))
        .collect();
    assert_eq!(values, [(7, 0, 40), (188, 18, 1), (511, 0, 0)]);
    let tab = &charm.properties[1];
    assert!(matches!(
        tab.semantics(),
        Some(PropertySemantics::SkillTab {
            class_id: 2,
            tab_index: 2,
            level: 1,
            ..
        })
    ));
    let id_width = u32::from(LEGACY_PROPERTY_STREAM_POLICY.stat_id_bits);
    assert_eq!(read_bits(&inserted, tab.range.start, id_width), 188);
    assert_eq!(
        read_bits(&inserted, tab.range.start + u64::from(id_width), 16),
        18
    );
    assert_eq!(
        Save::from_bytes(&inserted).unwrap().header.checksum,
        recalculate_checksum(&inserted).unwrap()
    );
    assert_eq!(
        rebuild_item_section(&inserted, &reopened.items, &tree, false).unwrap(),
        KUKO_SAVE
    );

    if let Some(path) = std::env::var_os("ORTHO_SKILL_TAB_PROOF_FILE") {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(&inserted)
            .unwrap();
    }
}
