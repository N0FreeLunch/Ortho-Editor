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
const DJINN: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/items/NEC_ITEM_Unique_DjinnSlayer_9tw.d2s");
const KUKO: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/items/NEC_ITEM_Unique_KukoShakaku_8lb.d2s");
const BLASTBARK: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/items/verified_passed/NEC_ITEM_Unique_Blastbark_lwb.d2s"
);
const IRON_JANG_BONG: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/items/verified_passed/NEC_ITEM_Unique_TheIronJangBong_wst.d2s"
);
const RUSTHANDLE: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/items/verified_passed/NEC_ITEM_Unique_Rusthandle_gsc.d2s"
);
const LIGHTSABRE: &[u8] =
    include_bytes!("fixtures/savegames/gameplay/items/NEC_ITEM_Unique_Lightsabre_7cr.d2s");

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

fn djinn_base() -> ItemBuilder {
    base("7sm ", 3_252_736_570, 82, 11)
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

fn changed_bits_outside_checksum(before: &[u8], after: &[u8]) -> Vec<u64> {
    assert_eq!(before.len(), after.len());
    before
        .iter()
        .zip(after)
        .enumerate()
        .flat_map(|(index, (a, b))| {
            let xor = a ^ b;
            (0..8).filter_map(move |bit| (xor & (1 << bit) != 0).then_some(index as u64 * 8 + bit))
        })
        .filter(|bit| !(96..128).contains(bit))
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
    let authored_bits = if authored.header.is_socketed {
        authored.to_bits_d2r_v3_socket_host(&tree)
    } else {
        authored.to_bits_d2r_v3(&tree)
    };
    assert_eq!(authored_bits.unwrap(), bits(original, &reference));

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

    write_proof(&format!("manufactured-{name}.d2s"), &restored);
}

fn write_proof(name: &str, bytes: &[u8]) {
    if let Some(directory) = std::env::var_os("ORTHO_UNIQUE_EFFECT_PROOF_DIR") {
        use std::io::Write;
        let path = std::path::PathBuf::from(directory).join(name);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .unwrap()
            .write_all(bytes)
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
fn natural_unique_skill_sources_restore_full_item_boundaries() {
    let cases = [
        (
            "blastbark",
            BLASTBARK,
            7512,
            66,
            "lwb ",
            2_590_532_954,
            38,
            53,
            &[121, 5, 1, 3, 2][..],
        ),
        (
            "kuko",
            KUKO,
            7552,
            190,
            "8lb ",
            4_139_897_087,
            49,
            19,
            &[3, 7, 158, 50, 40, 3][..],
        ),
        (
            "iron-jang-bong",
            IRON_JANG_BONG,
            7576,
            58,
            "wst ",
            3_177_031_577,
            38,
            44,
            &[30, 20, 100, 50, 2, 2, 3, 2][..],
        ),
    ];
    for (name, original, end, id, code, seed, level, wear, values) in cases {
        let authored = base(code, seed, level, wear)
            .generated_unique_template(id, &roll(values))
            .unwrap_or_else(|error| panic!("{name}: {error:?}"))
            .build();
        verify_manufacture(original, authored, end, name);
    }
}

#[invariant_test]
fn native_single_skill_edit_changes_only_the_selected_occurrence() {
    let tree = HuffmanTree::new();
    let mut item = read(IRON_JANG_BONG, &tree);
    let mut expected = profile(&item);
    let index = expected
        .iter()
        .position(|&(id, param, _)| (id, param) == (107, 46))
        .unwrap();
    let width = d2r_core::domain::stats::stat_save_bits(107).unwrap();
    let value_bit = item.properties[index].range.end - u64::from(width);
    assert_eq!(expected[index], (107, 46, 2));
    expected[index].2 = 3;
    item.edit().set_primary_single_skill_bonus(46, 3).unwrap();
    let changed = rebuild_item_section(IRON_JANG_BONG, &[item], &tree, false).unwrap();
    assert_eq!(
        changed_bits_outside_checksum(IRON_JANG_BONG, &changed),
        [value_bit]
    );
    let mut reopened = read(&changed, &tree);
    assert_eq!(profile(&reopened), expected);
    reopened
        .edit()
        .set_primary_single_skill_bonus(46, 3)
        .unwrap();
    assert_eq!(
        rebuild_item_section(&changed, &[reopened.clone()], &tree, false).unwrap(),
        changed
    );
    reopened
        .edit()
        .set_primary_single_skill_bonus(46, 2)
        .unwrap();
    assert_eq!(
        rebuild_item_section(&changed, &[reopened], &tree, false).unwrap(),
        IRON_JANG_BONG
    );
    write_proof("edited-iron-jang-bong-skill-46.d2s", &changed);
}

#[settled_contract_test]
fn single_skill_edit_refuses_missing_ambiguous_and_invalid_occurrences() {
    let tree = HuffmanTree::new();
    let mut item = read(IRON_JANG_BONG, &tree);
    let before = profile(&item);
    for (skill, bonus) in [(45, 3), (46, 0), (46, 8)] {
        assert!(
            item.edit()
                .set_primary_single_skill_bonus(skill, bonus)
                .is_err()
        );
        assert_eq!(profile(&item), before);
    }
    let mut ambiguous = item.clone();
    let duplicate = ambiguous
        .properties
        .iter()
        .find(|p| (p.stat_id, p.param) == (107, 46))
        .unwrap()
        .clone();
    ambiguous.properties.insert(0, duplicate);
    ambiguous.stats.properties = ambiguous.properties.clone();
    assert!(
        ambiguous
            .edit()
            .set_primary_single_skill_bonus(46, 3)
            .is_err()
    );
    item.edit().set_identified(false);
    assert!(item.edit().set_primary_single_skill_bonus(46, 3).is_err());
}

fn assert_empty_socket_layout(item: &Item, capacity: u8) {
    assert!(item.header.is_socketed);
    assert_eq!(item.sockets, Some(capacity));
    assert_eq!(item.num_socketed_items, 0);
    assert_eq!(
        item.body.d2r_v3_auxiliary.as_ref().unwrap().filled_sockets,
        0
    );
    assert!(item.socketed_items.is_empty());
    assert!(
        item.properties
            .iter()
            .all(|property| property.stat_id != 194)
    );
}

#[invariant_test]
fn natural_djinn_restores_structural_capacity_and_fire_channels() {
    let authored = djinn_base()
        .generated_unique_template(290, &roll(&[214, 250, 131, 295, 4, 5, 1]))
        .unwrap()
        .build();
    assert_empty_socket_layout(&authored, 1);
    assert_empty_socket_layout(&read(DJINN, &HuffmanTree::new()), 1);
    verify_manufacture(DJINN, authored, 7544, "djinn");
}

#[invariant_test]
fn natural_djinn_capacity_edit_is_local_and_reversible() {
    let tree = HuffmanTree::new();
    let mut item = read(DJINN, &tree);
    let properties = profile(&item);
    let property_start = item.properties[0].range.start;
    let capacity_start =
        property_start - u64::from(d2r_core::domain::stats::stat_save_bits(194).unwrap());
    item.edit().set_sockets(2);
    let expanded = rebuild_item_section(DJINN, &[item], &tree, false).unwrap();
    let mut reopened = read(&expanded, &tree);
    assert_empty_socket_layout(&reopened, 2);
    assert_eq!(profile(&reopened), properties);
    assert_eq!(
        changed_bits_outside_checksum(DJINN, &expanded),
        [capacity_start, capacity_start + 1]
    );
    reopened.edit().set_sockets(2);
    assert_eq!(
        rebuild_item_section(&expanded, &[reopened.clone()], &tree, false).unwrap(),
        expanded
    );
    reopened.edit().set_sockets(1);
    assert_eq!(
        rebuild_item_section(&expanded, &[reopened], &tree, false).unwrap(),
        DJINN
    );
    write_proof("edited-djinn-capacity-two.d2s", &expanded);
}

#[settled_contract_test]
fn unique_socket_source_roll_rejects_incompatible_hosts_and_invalid_counts() {
    let mut host = djinn_base().build();
    host.edit().set_sockets(2);
    assert_eq!(
        ItemBuilder::with_item(host.clone())
            .generated_unique_template(290, &AffixRoll::Minimum)
            .unwrap_err()
            .code,
        "unique_socket_capacity"
    );
    let authored = ItemBuilder::with_item(host.clone())
        .generated_unique_template(290, &AffixRoll::Maximum)
        .unwrap()
        .build();
    assert_empty_socket_layout(&authored, 2);
    host.num_socketed_items = 1;
    assert_eq!(
        ItemBuilder::with_item(host)
            .generated_unique_template(290, &AffixRoll::Maximum)
            .unwrap_err()
            .code,
        "unique_socket_capacity"
    );
    for count in [0, 3] {
        assert_eq!(
            djinn_base()
                .generated_unique_template(290, &roll(&[214, 250, 131, 295, 4, 5, count]))
                .unwrap_err()
                .code,
            "roll_out_of_range"
        );
    }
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
    assert_eq!(
        changed_bits_outside_checksum(NORD, &edited),
        [property_range.end - 16]
    );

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

#[invariant_test]
fn natural_remaining_uniques_restore_full_item_boundaries() {
    let rusthandle = base("gsc ", 3_058_495_286, 28, 52)
        .generated_unique_template(16, &roll(&[1, 3, 1, 8, 52, 58, 3, 3]))
        .unwrap()
        .build();
    verify_manufacture(RUSTHANDLE, rusthandle, 7584, "rusthandle");

    let lightsabre = ItemBuilder::new()
        .header(ItemHeader {
            flags: 8_388_624,
            is_identified: true,
            ..Default::default()
        })
        .code("7cr ")
        .version(101)
        .identity(2_131_536_636, 83)
        .placement(0, 0, 0, 0, 4)
        .quality(ItemQuality::Normal)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(5),
            ..Default::default()
        })
        .generated_base_physical(None, None)
        .unwrap()
        .generated_unique_template(259, &roll(&[7, 17, 1, 25, 20, 60, 1, 5, 162, 10]))
        .unwrap()
        .build();
    verify_manufacture(LIGHTSABRE, lightsabre, 7624, "lightsabre");
}

#[settled_contract_test]
fn all_thirteen_selected_unique_witnesses_admit_without_rejection() {
    let tree = HuffmanTree::new();
    let fixtures: &[(&str, &[u8])] = &[
        (
            "Coldkill",
            include_bytes!("fixtures/savegames/gameplay/items/NEC_ITEM_Unique_Coldkill_9ha.d2s"),
        ),
        ("DjinnSlayer", DJINN),
        ("Hellcast", HELLCAST),
        ("KukoShakaku", KUKO),
        ("Lightsabre", LIGHTSABRE),
        ("NordsTenderizer", NORD),
        ("Blastbark", BLASTBARK),
        (
            "Bonesnap",
            include_bytes!(
                "fixtures/savegames/gameplay/items/verified_passed/NEC_ITEM_Unique_Bonesnap_mau.d2s"
            ),
        ),
        (
            "Deathbit",
            include_bytes!(
                "fixtures/savegames/gameplay/items/verified_passed/NEC_ITEM_Unique_Deathbit_9tk.d2s"
            ),
        ),
        (
            "Iceblink",
            include_bytes!(
                "fixtures/savegames/gameplay/items/verified_passed/NEC_ITEM_Unique_Iceblink_spl.d2s"
            ),
        ),
        ("Rusthandle", RUSTHANDLE),
        ("TheIronJangBong", IRON_JANG_BONG),
        (
            "ThePluckeye",
            include_bytes!(
                "fixtures/savegames/gameplay/items/verified_passed/NEC_ITEM_Unique_ThePluckeye_sbw.d2s"
            ),
        ),
    ];
    for &(name, bytes) in fixtures {
        let reference = read(bytes, &tree);
        let unique_id = reference.unique_id.expect(name);
        let seed = reference.id.unwrap_or(0);
        let item_level = reference.level.unwrap_or(1);
        let builder = if (reference.max_durability == Some(0)
            && reference.current_durability.is_none())
            || reference.quantity.is_some()
        {
            ItemBuilder::new()
                .header(ItemHeader {
                    flags: 8_388_624,
                    is_identified: true,
                    ..Default::default()
                })
                .code(&reference.code)
                .version(101)
                .identity(seed, item_level)
                .placement(0, 0, 0, 0, 4)
                .quality(ItemQuality::Normal)
                .d2r_v3_auxiliary(D2rV3AuxiliaryData {
                    save_version: 105,
                    stored_in: Some(5),
                    ..Default::default()
                })
        } else {
            base(
                &reference.code,
                seed,
                item_level,
                u16::try_from(reference.current_durability.unwrap_or(0)).unwrap(),
            )
        };
        let built = builder
            .generated_unique_template(unique_id, &AffixRoll::Minimum)
            .unwrap_or_else(|err| panic!("{name} (id {unique_id}) rejected: {err:?}"))
            .build();
        assert_eq!(built.unique_id, Some(unique_id), "{name}");
    }
}
