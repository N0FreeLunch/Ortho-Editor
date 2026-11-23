use d2r_core::data::generated::layout_policy::D2rV3ExtendedPayloadWidths;
use d2r_core::domain::contracts::{
    ItemTarget, ItemWireDto, NumericOp, SaveMutationDto, SaveMutationPipeline,
    SaveMutationValidator,
};
use d2r_core::domain::item::builder::AffixRoll;
use d2r_core::domain::item::entity::D2rV3AuxiliaryData;
use d2r_core::domain::item::stream::{ItemStreamDialect, PlayerItemStream};
use d2r_core::domain::item::{Item, ItemBuilder, ItemHeader, ItemQuality};
use d2r_core::item::HuffmanTree;
use d2r_core::save::{Save, rebuild_item_section, recalculate_checksum};
use d2r_macros::{invariant_test, settled_contract_test};

const DEATHBIT: &[u8] = include_bytes!(
    "fixtures/savegames/gameplay/items/verified_passed/NEC_ITEM_Unique_Deathbit_9tk.d2s"
);

fn base(code: &str) -> ItemBuilder {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: 0x0080_0010,
            is_identified: true,
            ..Default::default()
        })
        .code(code)
        .version(101)
        .identity(3_811_080_718, 55)
        .placement(0, 0, 0, 0, 4)
        .quality(ItemQuality::Normal)
        .d2r_v3_auxiliary(D2rV3AuxiliaryData {
            save_version: 105,
            stored_in: Some(5),
            ..Default::default()
        })
}

fn manufacture_deathbit(builder: ItemBuilder) -> Item {
    builder
        .generated_unique_template(
            291,
            &AffixRoll::Values((1..).zip([40, 174, 293, 7, 5, 25]).collect()),
        )
        .unwrap()
        .build()
}

fn read_one(bytes: &[u8], tree: &HuffmanTree) -> Item {
    let stream = PlayerItemStream::read(bytes, tree).unwrap();
    assert_eq!(stream.dialect, ItemStreamDialect::D2rV3);
    let [item] = stream.items.try_into().expect("Expected one Deathbit");
    item
}

fn assert_stack(item: &Item, quantity: u32) {
    assert!(!item.header.is_ethereal);
    assert_eq!(item.quantity, Some(quantity));
    assert_eq!(item.body.quantity, item.quantity);
    assert!(item.body.d2r_v3_auxiliary.as_ref().unwrap().has_quantity);
    assert_eq!(item.current_durability, Some(5));
    assert_eq!(item.max_durability, Some(6));
    assert_eq!(item.body.current_durability, item.current_durability);
    assert_eq!(item.body.max_durability, item.max_durability);
}

fn profile(item: &Item) -> Vec<(u32, u32, i32)> {
    assert!(item.properties_complete);
    item.properties
        .iter()
        .map(|p| (p.stat_id, p.param, p.value))
        .collect()
}

fn bit(bytes: &[u8], index: u64) -> bool {
    bytes[index as usize / 8] & (1 << (index % 8)) != 0
}

fn proof(name: &str, bytes: &[u8]) {
    if let Some(directory) = std::env::var_os("ORTHO_STACK_PROOF_DIR") {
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
fn natural_deathbit_manufacture_restores_quantity_durability_and_save() {
    let tree = HuffmanTree::new();
    let source = read_one(DEATHBIT, &tree);
    assert_eq!((source.range.start, source.range.end), (7256, 7536));
    let authored =
        manufacture_deathbit(base("9tk ").generated_base_physical(None, Some(5)).unwrap());
    assert!(
        authored.bits.is_empty() && authored.segments.is_empty() && authored.gap_bits.is_empty()
    );
    assert_stack(&authored, 240);
    assert_eq!(profile(&authored), profile(&source));
    let target: Vec<_> = (source.range.start..source.range.end)
        .map(|index| bit(DEATHBIT, index))
        .collect();
    assert_eq!(authored.to_bits_d2r_v3(&tree).unwrap(), target);

    let empty = rebuild_item_section(DEATHBIT, &[], &tree, false).unwrap();
    let start = source.range.start as usize / 8 - 4;
    assert_eq!(&empty[start..start + 4], b"JM\0\0");
    assert!(
        Item::read_counted_list_d2r_v3(&empty, start, &tree, 105)
            .unwrap()
            .is_empty()
    );
    let restored = rebuild_item_section(&empty, &[authored], &tree, false).unwrap();
    assert_eq!(restored, DEATHBIT);
    assert_stack(&read_one(&restored, &tree), 240);
    assert_eq!(
        rebuild_item_section(&restored, &[], &tree, false).unwrap(),
        empty
    );
    proof("manufactured-deathbit.d2s", &restored);
}

#[invariant_test]
fn deathbit_quantity_edit_is_local_and_reversible() {
    let tree = HuffmanTree::new();
    let apply = |bytes, value| {
        let dto = SaveMutationDto {
            items: vec![ItemWireDto {
                target: ItemTarget::by_index(0),
                quantity: Some(NumericOp::Set(value)),
                ..Default::default()
            }],
            ..Default::default()
        };
        let contract = SaveMutationValidator::validate(&dto, bytes, &tree).unwrap();
        SaveMutationPipeline::execute(bytes, &contract, &tree).unwrap()
    };
    let edited = apply(DEATHBIT, 239);
    assert_eq!(edited.len(), DEATHBIT.len());
    let source = read_one(DEATHBIT, &tree);
    let changed = read_one(&edited, &tree);
    assert_stack(&changed, 239);
    assert_eq!(profile(&changed), profile(&source));
    let quantity_start =
        source.properties[0].range.start - u64::from(D2rV3ExtendedPayloadWidths::QUANTITY);
    let changed_bits: Vec<_> = (0..DEATHBIT.len() as u64 * 8)
        .filter(|&index| !(96..128).contains(&index) && bit(DEATHBIT, index) != bit(&edited, index))
        .collect();
    assert_eq!(
        changed_bits,
        (quantity_start..quantity_start + 5).collect::<Vec<_>>()
    );
    assert_eq!(
        Save::from_bytes(&edited).unwrap().header.checksum,
        recalculate_checksum(&edited).unwrap()
    );
    assert_eq!(apply(&edited, 239), edited);
    assert_eq!(apply(&edited, 240), DEATHBIT);
    proof("deathbit-quantity-239.d2s", &edited);
}

#[settled_contract_test]
fn ordinary_stack_generation_checks_capacity_and_preserves_zero_presence() {
    let tree = HuffmanTree::new();
    for quantity in [0, 240] {
        let item = manufacture_deathbit(
            base("9tk ")
                .generated_base_physical_with_quantity(None, Some(5), Some(quantity))
                .unwrap(),
        );
        assert_stack(&item, quantity);
        let rebuilt = rebuild_item_section(DEATHBIT, &[item], &tree, false).unwrap();
        assert_stack(&read_one(&rebuilt, &tree), quantity);
        if quantity == 240 {
            assert_eq!(rebuilt, DEATHBIT);
        }
    }
    for quantity in [241, 512, u32::MAX] {
        assert_eq!(
            base("9tk ")
                .generated_base_physical_with_quantity(None, None, Some(quantity))
                .unwrap_err(),
            "Quantity exceeds the base stack limit"
        );
    }
    assert_eq!(
        base("cap ")
            .generated_base_physical_with_quantity(None, None, Some(0))
            .unwrap_err(),
        "Expected a stackable base for quantity"
    );
    let mut conflicting = base("9tk ").build();
    conflicting
        .body
        .d2r_v3_auxiliary
        .as_mut()
        .unwrap()
        .has_quantity = true;
    assert_eq!(
        ItemBuilder::with_item(conflicting)
            .generated_base_physical(None, None)
            .unwrap_err(),
        "Expected an unaugmented stackable base"
    );
}
