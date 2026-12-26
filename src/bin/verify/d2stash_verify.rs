// This software is licensed under the PolyForm Noncommercial License 1.0.0.
// Required Notice: Copyright 2026 N0FreeLunch (https://github.com/N0FreeLunch/d2r-core)

//! Verification and diagnostic CLI for D2R Shared Stash (`.d2i`) files.

use d2r_core::domain::item::HuffmanTree;
use d2r_core::domain::stash::{
    try_reconstruct_item_semantic_bits, ChronicleCategory, ChronicleResolvedClue, SharedStash,
    SharedStashPageBody, SharedStashPageType, StashEpistemicSummary, StashEpistemicTier,
};
use serde::Serialize;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;

#[derive(Serialize)]
struct ChronicleSummary {
    version: u16,
    category_counts: [u16; 9],
    record_count: usize,
    trailing_bytes_len: usize,
    pre_jm_opaque_len: usize,
    v105_section_tail_len: usize,
    group_match_counts: [usize; 3],
    anomalies: Vec<ChronicleResolvedClue>,
}

#[derive(Serialize)]
struct PageReport {
    page_index: usize,
    offset: usize,
    page_len: u32,
    body_len: usize,
    format_flag: u32,
    version: u32,
    gold: u32,
    page_type: SharedStashPageType,
    kind: String,
    declared_count: Option<u16>,
    parsed_count: Option<usize>,
    opaque_item_count: Option<usize>,
    advanced_stack_item_count: Option<usize>,
    advanced_stack_total_qty: Option<u64>,
    chronicle_tagged_item_count: Option<usize>,
    semantic_reconstructed_count: Option<usize>,
    semantic_zero_diff_count: Option<usize>,
    semantic_unsupported_codes: Vec<String>,
    consumed_bytes: Option<usize>,
    trailing_bytes_len: Option<usize>,
    parse_error: Option<String>,
    failure_bit_offset: Option<u64>,
    recorded_bits_roundtrip_ok: Option<bool>,
    chronicle: Option<ChronicleSummary>,
    opaque_reason: Option<String>,
    item_codes: Vec<String>,
}

#[derive(Serialize)]
struct StashVerifyReport {
    fixture: String,
    file_bytes: usize,
    page_count: usize,
    roundtrip_diff_bytes: usize,
    first_diff_offset: Option<usize>,
    semantic_full_file_roundtrip_ok: bool,
    semantic_full_file_roundtrip_diff_bytes: Option<usize>,
    semantic_full_file_roundtrip_error: Option<String>,
    total_declared_items: usize,
    total_parsed_items: usize,
    total_opaque_items: usize,
    total_semantic_zero_diff_items: usize,
    epistemic_summary: StashEpistemicSummary,
    pages: Vec<PageReport>,
}

fn parse_args() -> Result<(PathBuf, bool), String> {
    let mut args = env::args().skip(1);
    let mut fixture: Option<PathBuf> = None;
    let mut json_mode = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--fixture" => {
                let val = args
                    .next()
                    .ok_or_else(|| "Missing path after --fixture".to_string())?;
                fixture = Some(PathBuf::from(val));
            }
            "--json" => {
                json_mode = true;
            }
            "--help" | "-h" => {
                eprintln!("Usage: d2stash_verify --fixture <path.d2i> [--json]");
                process::exit(0);
            }
            other => {
                return Err(format!("Unknown argument: {other}"));
            }
        }
    }

    let path = fixture.ok_or_else(|| "Missing required --fixture <path.d2i>".to_string())?;
    Ok((path, json_mode))
}

fn main() {
    let (fixture_path, json_mode) = match parse_args() {
        Ok(v) => v,
        Err(msg) => {
            eprintln!("error: {msg}");
            process::exit(64);
        }
    };

    let raw = match fs::read(&fixture_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: failed to read {}: {e}", fixture_path.display());
            process::exit(1);
        }
    };

    let huffman = HuffmanTree::new();
    let stash = match SharedStash::from_bytes(&raw, &huffman) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("error: container parse failed: {}", err.error);
            process::exit(2);
        }
    };

    let reconstructed = stash.to_bytes();
    let max_len = raw.len().max(reconstructed.len());
    let mut diff_bytes = 0usize;
    let mut first_diff_offset = None;
    for i in 0..max_len {
        if raw.get(i) != reconstructed.get(i) {
            if first_diff_offset.is_none() {
                first_diff_offset = Some(i);
            }
            diff_bytes += 1;
        }
    }

    let (
        semantic_full_file_roundtrip_ok,
        semantic_full_file_roundtrip_diff_bytes,
        semantic_full_file_roundtrip_error,
    ) = match stash.to_bytes_semantic(&huffman) {
        Ok(semantic_bytes) => {
            let sem_max = raw.len().max(semantic_bytes.len());
            let mut sem_diff = 0usize;
            for i in 0..sem_max {
                if raw.get(i) != semantic_bytes.get(i) {
                    sem_diff += 1;
                }
            }
            (sem_diff == 0, Some(sem_diff), None)
        }
        Err(err) => (false, None, Some(err)),
    };

    let mut total_declared_items = 0usize;
    let mut total_parsed_items = 0usize;
    let mut total_opaque_items = 0usize;
    let mut total_semantic_zero_diff_items = 0usize;
    let mut pages = Vec::with_capacity(stash.pages.len());

    for (idx, page) in stash.pages.iter().enumerate() {
        let body_len = page.body.body_len();
        match &page.body {
            SharedStashPageBody::Items {
                declared_count,
                items,
                raw_body,
                consumed_bytes,
                trailing_bytes,
                parse_error,
                failure_bit_offset,
            } => {
                total_declared_items += *declared_count as usize;
                total_parsed_items += items.len();
                let opaque_count = items.iter().filter(|it| it.is_opaque()).count();
                total_opaque_items += opaque_count;

                let mut adv_count = 0usize;
                let mut adv_qty_sum = 0u64;
                let mut chronicle_tagged = 0usize;
                let mut sem_reconstructed = 0usize;
                let mut sem_zero_diff = 0usize;
                let mut sem_unsupported = Vec::new();

                for it in items {
                    if let Some(aux) = it.body.d2r_v3_auxiliary.as_ref() {
                        if let Some(qty) = aux.advanced_stash_quantity {
                            adv_count += 1;
                            adv_qty_sum += qty as u64;
                        }
                        if aux.chronicle.is_some() {
                            chronicle_tagged += 1;
                        }
                    }
                    if let Some(rebuilt_bits) = try_reconstruct_item_semantic_bits(it, &huffman) {
                        sem_reconstructed += 1;
                        let orig_bits: Vec<bool> = it.bits.iter().map(|b| b.bit).collect();
                        if rebuilt_bits == orig_bits {
                            sem_zero_diff += 1;
                        } else {
                            sem_unsupported.push(format!("{}(bit_diff)", it.code.trim()));
                        }
                    } else {
                        let diag = if it.header.is_compact {
                            format!(
                                "{}(compact err={:?})",
                                it.code.trim(),
                                it.to_bits_d2r_v3_compact(&huffman).err().map(|e| e.to_string())
                            )
                        } else {
                            format!(
                                "{}(noncompact flags=0x{:08X} q={:?} stored_misc_err={:?})",
                                it.code.trim(),
                                it.header.flags,
                                it.header.quality,
                                it.to_bits_d2r_v3_stored_misc(&huffman)
                                    .err()
                                    .map(|e| e.to_string())
                            )
                        };
                        sem_unsupported.push(diag);
                    }
                }
                total_semantic_zero_diff_items += sem_zero_diff;

                let recorded_bits_roundtrip_ok = page
                    .reconstruct_jm_body_from_recorded_bits()
                    .map(|rebuilt| rebuilt == *raw_body);
                let item_codes = items
                    .iter()
                    .map(|it| {
                        let c = it.code.trim();
                        if let Some(qty) = it
                            .body
                            .d2r_v3_auxiliary
                            .as_ref()
                            .and_then(|a| a.advanced_stash_quantity)
                        {
                            format!("{c}x{qty}")
                        } else if !it.socketed_items.is_empty() {
                            format!("{c}[+{}]", it.socketed_items.len())
                        } else {
                            c.to_string()
                        }
                    })
                    .collect();

                pages.push(PageReport {
                    page_index: idx,
                    offset: page.offset,
                    page_len: page.header.page_len,
                    body_len,
                    format_flag: page.header.format_flag,
                    version: page.header.version,
                    gold: page.header.gold,
                    page_type: page.header.page_type,
                    kind: "items".to_string(),
                    declared_count: Some(*declared_count),
                    parsed_count: Some(items.len()),
                    opaque_item_count: Some(opaque_count),
                    advanced_stack_item_count: Some(adv_count),
                    advanced_stack_total_qty: Some(adv_qty_sum),
                    chronicle_tagged_item_count: Some(chronicle_tagged),
                    semantic_reconstructed_count: Some(sem_reconstructed),
                    semantic_zero_diff_count: Some(sem_zero_diff),
                    semantic_unsupported_codes: sem_unsupported,
                    consumed_bytes: Some(*consumed_bytes),
                    trailing_bytes_len: Some(trailing_bytes.len()),
                    parse_error: parse_error.clone(),
                    failure_bit_offset: *failure_bit_offset,
                    recorded_bits_roundtrip_ok,
                    chronicle: None,
                    opaque_reason: None,
                    item_codes,
                });
            }
            SharedStashPageBody::Chronicle(chronicle) => {
                let clues = chronicle.resolve_clues();
                let mut group_match_counts = [0usize; 3];
                let mut anomalies = Vec::new();
                for clue in clues {
                    if clue.tier == StashEpistemicTier::Hypothesis {
                        match clue.category {
                            ChronicleCategory::SetItems => group_match_counts[0] += 1,
                            ChronicleCategory::UniqueItems => group_match_counts[1] += 1,
                            ChronicleCategory::Runewords => group_match_counts[2] += 1,
                            ChronicleCategory::Other(_) => {}
                        }
                    } else {
                        anomalies.push(clue);
                    }
                }
                let trailing_len = chronicle.trailing_bytes_len();
                pages.push(PageReport {
                    page_index: idx,
                    offset: page.offset,
                    page_len: page.header.page_len,
                    body_len,
                    format_flag: page.header.format_flag,
                    version: page.header.version,
                    gold: page.header.gold,
                    page_type: page.header.page_type,
                    kind: "chronicle".to_string(),
                    declared_count: None,
                    parsed_count: None,
                    opaque_item_count: None,
                    advanced_stack_item_count: None,
                    advanced_stack_total_qty: None,
                    chronicle_tagged_item_count: None,
                    semantic_reconstructed_count: None,
                    semantic_zero_diff_count: None,
                    semantic_unsupported_codes: Vec::new(),
                    consumed_bytes: Some(body_len - trailing_len),
                    trailing_bytes_len: Some(trailing_len),
                    parse_error: None,
                    failure_bit_offset: None,
                    recorded_bits_roundtrip_ok: None,
                    chronicle: Some(ChronicleSummary {
                        version: chronicle.version,
                        category_counts: chronicle.category_counts,
                        record_count: chronicle.records.len(),
                        trailing_bytes_len: trailing_len,
                        pre_jm_opaque_len: chronicle.trailer.pre_jm_opaque.len(),
                        v105_section_tail_len: chronicle.trailer.v105_section_tail.len(),
                        group_match_counts,
                        anomalies,
                    }),
                    opaque_reason: None,
                    item_codes: Vec::new(),
                });
            }
            SharedStashPageBody::Opaque { reason, .. } => {
                pages.push(PageReport {
                    page_index: idx,
                    offset: page.offset,
                    page_len: page.header.page_len,
                    body_len,
                    format_flag: page.header.format_flag,
                    version: page.header.version,
                    gold: page.header.gold,
                    page_type: page.header.page_type,
                    kind: "opaque".to_string(),
                    declared_count: None,
                    parsed_count: None,
                    opaque_item_count: None,
                    advanced_stack_item_count: None,
                    advanced_stack_total_qty: None,
                    chronicle_tagged_item_count: None,
                    semantic_reconstructed_count: None,
                    semantic_zero_diff_count: None,
                    semantic_unsupported_codes: Vec::new(),
                    consumed_bytes: None,
                    trailing_bytes_len: None,
                    parse_error: None,
                    failure_bit_offset: None,
                    recorded_bits_roundtrip_ok: None,
                    chronicle: None,
                    opaque_reason: Some(reason.clone()),
                    item_codes: Vec::new(),
                });
            }
        }
    }

    let epistemic_summary = stash.epistemic_byte_summary();
    let report = StashVerifyReport {
        fixture: fixture_path.display().to_string(),
        file_bytes: raw.len(),
        page_count: stash.pages.len(),
        roundtrip_diff_bytes: diff_bytes,
        first_diff_offset,
        semantic_full_file_roundtrip_ok,
        semantic_full_file_roundtrip_diff_bytes,
        semantic_full_file_roundtrip_error,
        total_declared_items,
        total_parsed_items,
        total_opaque_items,
        total_semantic_zero_diff_items,
        epistemic_summary,
        pages,
    };

    if json_mode {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    } else {
        println!(
            "SharedStash: {} ({} bytes, {} pages, roundtrip_diff={}, sem_full_ok={}, sem_full_diff={:?}, items={}/{}, opaque={}, semantic_0diff={}/{}, epistemic=[verified={}B, hypothesis={}B, opaque={}B])",
            report.fixture,
            report.file_bytes,
            report.page_count,
            report.roundtrip_diff_bytes,
            report.semantic_full_file_roundtrip_ok,
            report.semantic_full_file_roundtrip_diff_bytes,
            report.total_parsed_items,
            report.total_declared_items,
            report.total_opaque_items,
            report.total_semantic_zero_diff_items,
            report.total_parsed_items,
            report.epistemic_summary.verified_bytes,
            report.epistemic_summary.hypothesis_bytes,
            report.epistemic_summary.opaque_bytes
        );
        for p in &report.pages {
            println!(
                "  P{} @0x{:X} len={} type={:?} kind={} gold={} items={:?}/{:?} sem0diff={:?} adv_stack={:?} consumed={:?}/{} err={:?}",
                p.page_index + 1,
                p.offset,
                p.page_len,
                p.page_type,
                p.kind,
                p.gold,
                p.parsed_count,
                p.declared_count,
                p.semantic_zero_diff_count,
                p.advanced_stack_item_count,
                p.consumed_bytes,
                p.body_len,
                p.parse_error
            );
        }
    }

    if diff_bytes != 0 {
        process::exit(3);
    }
}
