use crate::domain::item::{Item, ItemBuilder, ItemHeader, entity::D2rV3AuxiliaryData};
use crate::item::HuffmanTree;
use d2r_macros::{invariant_test, settled_contract_test};
use serde_json::json;

struct Recipe {
    code: &'static str,
    flags: u32,
    mode: u8,
    x: u8,
    y: u8,
    stored: u8,
    quantity: Option<u8>,
}

struct Case {
    recipe: Recipe,
    range: (usize, usize),
    padding: usize,
}

const CASES: [Case; 3] = [
    Case {
        recipe: Recipe {
            code: "gfb ",
            flags: 10493968,
            mode: 6,
            x: 0,
            y: 0,
            stored: 0,
            quantity: Some(0),
        },
        range: (11680, 11760),
        padding: 0,
    },
    Case {
        recipe: Recipe {
            code: "tsc ",
            flags: 10485776,
            mode: 0,
            x: 9,
            y: 3,
            stored: 1,
            quantity: None,
        },
        range: (8760, 8832),
        padding: 1,
    },
    Case {
        recipe: Recipe {
            code: "isc ",
            flags: 10485776,
            mode: 0,
            x: 6,
            y: 1,
            stored: 1,
            quantity: None,
        },
        range: (10096, 10176),
        padding: 7,
    },
];

fn auxiliary(recipe: &Recipe) -> D2rV3AuxiliaryData {
    D2rV3AuxiliaryData {
        save_version: 105,
        stored_in: Some(recipe.stored),
        advanced_stash_quantity: recipe.quantity,
        ..Default::default()
    }
}

fn fresh(recipe: &Recipe) -> Item {
    ItemBuilder::new()
        .header(ItemHeader {
            flags: recipe.flags,
            version: 101,
            is_compact: true,
            is_identified: true,
            ..Default::default()
        })
        .code(recipe.code)
        .placement(recipe.mode, 0, recipe.x, recipe.y, 0)
        .d2r_v3_auxiliary(auxiliary(recipe))
        .build()
}

fn captured(recipe: &Recipe, padding: Vec<bool>) -> Item {
    let mut auxiliary = auxiliary(recipe);
    auxiliary.alignment_padding = Some(padding);
    ItemBuilder::with_item(fresh(recipe))
        .d2r_v3_auxiliary(auxiliary)
        .build()
}

fn source() -> Vec<u8> {
    let _ = dotenvy::dotenv();
    let root = std::env::var_os("D2R_CORE_PATH")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    std::fs::read(root.join("tests/fixtures/savegames/gameplay/normal/act1/TESTASSASSIN_Act1_BloodRavenKilled_PreKashya.d2s")).unwrap()
}

fn expected(bytes: &[u8], case: &Case) -> Vec<bool> {
    (case.range.0..case.range.1)
        .map(|p| bytes[p / 8] & (1 << (p % 8)) != 0)
        .collect()
}

#[invariant_test]
fn canonical_compact_items_match_three_real_boundaries_without_source_padding() {
    let bytes = source();
    let huffman = HuffmanTree::new();
    let mut records = Vec::new();
    for case in &CASES {
        let item = fresh(&case.recipe);
        assert!(item.bits.is_empty() && item.body.alpha_code_bits.is_empty());
        assert!(item.modules.is_empty() && item.segments.is_empty());
        assert_eq!((item.range.start, item.range.end), (0, 0));
        assert!(
            item.body
                .d2r_v3_auxiliary
                .as_ref()
                .unwrap()
                .alignment_padding
                .is_none()
        );
        let generated = item.to_bits_d2r_v3_compact(&huffman).unwrap();
        assert_eq!(
            generated,
            expected(&bytes, case),
            "{} full source span",
            case.recipe.code
        );
        records.push(json!({"code":case.recipe.code.trim(),"source_range":[case.range.0,case.range.1],"exact_bits":generated.len(),"generated_padding_bits":case.padding,"source_padding_copied":false}));
    }
    if let Some(directory) = std::env::var_os("ORTHO_COMPACT_CONSTRUCTION_PROOF_DIR") {
        use std::io::Write;
        let directory = std::path::PathBuf::from(directory);
        assert!(directory.is_absolute() && directory.is_dir());
        let proof = json!({"mode":"source-free compact authoring; insertion not measured","records":records,"total_exact_bits":232,"game_confirmation":"unobserved"});
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directory.join("compact-construction-proof.json"))
            .unwrap()
            .write_all(&serde_json::to_vec_pretty(&proof).unwrap())
            .unwrap();
    }
}

#[settled_contract_test]
fn captured_compact_padding_is_preserved_and_bad_length_rejects() {
    let bytes = source();
    let huffman = HuffmanTree::new();
    for case in &CASES {
        let expected = expected(&bytes, case);
        let zeros = captured(&case.recipe, vec![false; case.padding])
            .to_bits_d2r_v3_compact(&huffman)
            .unwrap();
        assert_eq!(zeros, expected);
        let ones = captured(&case.recipe, vec![true; case.padding])
            .to_bits_d2r_v3_compact(&huffman)
            .unwrap();
        assert_eq!(ones.len(), expected.len());
        let prefix = ones.len() - case.padding;
        assert_eq!(&ones[..prefix], &expected[..prefix]);
        assert!(ones[prefix..].iter().all(|bit| *bit));
        let invalid = captured(&case.recipe, vec![false; 8])
            .to_bits_d2r_v3_compact(&huffman)
            .unwrap_err();
        assert_eq!(invalid.kind(), std::io::ErrorKind::InvalidInput);
    }
}
