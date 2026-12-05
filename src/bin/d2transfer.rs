//! Public CLI adapter for Ortho Editor deep-link item transfer bundles and import plans.
//! Uses only the public `d2r_core::domain::transfer` gateway without exposing codec internals.

use std::env;
use std::fs;
use std::process;

use d2r_core::domain::transfer::{
    TransferGameVersion, TransferImportPlan, TransferItem, TransferPlacement,
    TransferVersionCompatibility, default_transfer_codec, export_items_to_bundle,
    plan_incoming_transfer_json, project_item, reconstruct_core_items, verify_semantic_parity,
};
use d2r_core::item::{HuffmanTree, Item};

fn print_usage() {
    println!(
        "d2transfer - Ortho Editor Deep-Link Transfer CLI\n\
         \n\
         USAGE:\n\
           d2transfer list --save <path.d2s> [--code <csv>] [--json]\n\
           d2transfer export --save <path.d2s> [--no-pos] [--key <session_key>] [--code <csv>] [--index <csv>] [--out-uri <path>] [--out-clipboard <path>] [--json]\n\
           d2transfer plan --uri <ortho://..._or_@path> [--clipboard-json <raw_or_@path>] [--target-version <ver>] [--summary]\n\
           d2transfer reconstruct --uri <ortho://..._or_@path> [--clipboard-json <raw_or_@path>] [--target-version <ver>] [--allow-cross-alpha]\n\
           d2transfer verify --save <path.d2s> [--no-pos] [--code <csv>] [--index <csv>] [--json]\n\
           d2transfer --help\n\
         \n\
         TARGET VERSIONS:\n\
           v3 (default), alpha, lod, 20, 24, 25, unspecified"
    );
}

fn parse_target_version(raw: &str) -> Result<TransferGameVersion, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "v3" | "rotw" | "105" => Ok(TransferGameVersion::D2RV3RotW),
        "alpha" | "v105" | "alpha_v105" => Ok(TransferGameVersion::D2RAlphaV105),
        "lod" | "114d" | "96" => Ok(TransferGameVersion::D2LoD114d),
        "20" | "2.0" | "97" => Ok(TransferGameVersion::D2R20to23),
        "24" | "2.4" | "98" => Ok(TransferGameVersion::D2R24),
        "25" | "2.5" | "27" | "99" => Ok(TransferGameVersion::D2R25to27),
        "unspecified" | "none" => Ok(TransferGameVersion::Unspecified),
        other => Err(format!("unsupported --target-version value: {other}")),
    }
}

fn next_arg(args: &[String], idx: &mut usize, flag: &str) -> Result<String, String> {
    if *idx + 1 >= args.len() {
        return Err(format!("missing value for {flag}"));
    }
    *idx += 1;
    Ok(args[*idx].clone())
}

fn parse_csv_codes(raw: &str) -> Result<Vec<String>, String> {
    let list: Vec<String> = raw
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if list.is_empty() {
        return Err("--code requires at least one item code".to_string());
    }
    Ok(list)
}

fn parse_csv_indices(raw: &str) -> Result<Vec<usize>, String> {
    let mut list = Vec::new();
    for part in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let idx = part
            .parse::<usize>()
            .map_err(|_| format!("invalid --index value: {part}"))?;
        list.push(idx);
    }
    if list.is_empty() {
        return Err("--index requires at least one zero-based index".to_string());
    }
    Ok(list)
}

fn filter_item_pairs<T>(
    pairs: Vec<(T, TransferItem)>,
    codes: Option<&[String]>,
    indices: Option<&[usize]>,
) -> Result<Vec<(T, TransferItem)>, String> {
    let selected: Vec<(T, TransferItem)> = pairs
        .into_iter()
        .enumerate()
        .filter(|(idx, (_, it))| {
            let idx_ok = indices.is_none_or(|list| list.contains(idx));
            let code_ok = codes.is_none_or(|list| {
                let norm = it.code.trim().to_ascii_lowercase();
                list.iter().any(|c| c == &norm)
            });
            idx_ok && code_ok
        })
        .map(|(_, pair)| pair)
        .collect();
    if selected.is_empty() {
        return Err("no items matched the given --code / --index filter".to_string());
    }
    Ok(selected)
}

fn filter_projected_items(
    items: Vec<TransferItem>,
    codes: Option<&[String]>,
    indices: Option<&[usize]>,
) -> Result<Vec<TransferItem>, String> {
    let pairs: Vec<((), TransferItem)> = items.into_iter().map(|it| ((), it)).collect();
    Ok(filter_item_pairs(pairs, codes, indices)?
        .into_iter()
        .map(|(_, it)| it)
        .collect())
}

fn load_save_items_with_projection(
    path: &str,
    include_pos: bool,
) -> Result<(TransferGameVersion, Vec<Item>, Vec<TransferItem>), String> {
    let bytes = fs::read(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    if bytes.len() < 8 {
        return Err(format!("save file too short: {path}"));
    }
    let version_le = u32::from_le_bytes(bytes[4..8].try_into().unwrap_or([0; 4]));
    let is_alpha = version_le == 6 || version_le == 105;
    let game_version = TransferGameVersion::from_save_header(version_le, is_alpha);
    let tree = HuffmanTree::new();
    let parsed_items = Item::read_player_items(&bytes, &tree, is_alpha)
        .map_err(|e| format!("failed to parse save items in {path}: {e:?}"))?;
    let originals: Vec<Item> = parsed_items
        .into_iter()
        .filter(|it| !it.is_residue())
        .collect();
    let projected: Vec<TransferItem> = originals
        .iter()
        .map(|it| project_item(it, include_pos))
        .collect();
    Ok((game_version, originals, projected))
}

fn load_save_projected_items(
    path: &str,
    include_pos: bool,
) -> Result<(TransferGameVersion, Vec<TransferItem>), String> {
    let (game_version, _originals, projected) =
        load_save_items_with_projection(path, include_pos)?;
    Ok((game_version, projected))
}

#[derive(serde::Serialize)]
struct ListedItemSummary {
    index: usize,
    code: String,
    quality: u8,
    level: Option<u8>,
    is_runeword: bool,
    is_socketed: bool,
    properties_count: usize,
    placement: Option<TransferPlacement>,
}

fn summarize_listed_items(items: &[TransferItem]) -> Vec<ListedItemSummary> {
    items
        .iter()
        .enumerate()
        .map(|(index, item)| ListedItemSummary {
            index,
            code: item.code.trim().to_string(),
            quality: item.quality,
            level: item.level,
            is_runeword: item.is_runeword,
            is_socketed: item.is_socketed,
            properties_count: item.properties.len(),
            placement: item.placement.clone(),
        })
        .collect()
}

fn filter_listed_items(
    rows: Vec<ListedItemSummary>,
    codes: Option<&[String]>,
) -> Vec<ListedItemSummary> {
    rows.into_iter()
        .filter(|row| {
            codes.is_none_or(|list| {
                let norm = row.code.trim().to_ascii_lowercase();
                list.iter().any(|c| c == &norm)
            })
        })
        .collect()
}

fn run_list(args: &[String]) -> Result<(), String> {
    let mut save_path: Option<String> = None;
    let mut code_filter: Option<Vec<String>> = None;
    let mut json_out = false;

    let mut i = 0_usize;
    while i < args.len() {
        match args[i].as_str() {
            "--save" => save_path = Some(next_arg(args, &mut i, "--save")?),
            "--code" => {
                let raw = next_arg(args, &mut i, "--code")?;
                code_filter = Some(parse_csv_codes(&raw)?);
            }
            "--json" => json_out = true,
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("unknown list argument: {other}")),
        }
        i += 1;
    }

    let path = save_path.ok_or_else(|| "list requires --save <path.d2s>".to_string())?;
    let (_game_version, projected) = load_save_projected_items(&path, true)?;
    let rows = filter_listed_items(summarize_listed_items(&projected), code_filter.as_deref());
    if json_out {
        let json = serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())?;
        println!("{json}");
    } else {
        for row in &rows {
            println!(
                "{}\t{}\tq={}\tprops={}",
                row.index, row.code, row.quality, row.properties_count
            );
        }
    }
    Ok(())
}

fn run_export(args: &[String]) -> Result<(), String> {
    let mut save_path: Option<String> = None;
    let mut include_pos = true;
    let mut session_key: Option<String> = None;
    let mut code_filter: Option<Vec<String>> = None;
    let mut index_filter: Option<Vec<usize>> = None;
    let mut out_uri: Option<String> = None;
    let mut out_clipboard: Option<String> = None;
    let mut json_out = false;

    let mut i = 0_usize;
    while i < args.len() {
        match args[i].as_str() {
            "--save" => save_path = Some(next_arg(args, &mut i, "--save")?),
            "--no-pos" => include_pos = false,
            "--key" => session_key = Some(next_arg(args, &mut i, "--key")?),
            "--code" => {
                let raw = next_arg(args, &mut i, "--code")?;
                code_filter = Some(parse_csv_codes(&raw)?);
            }
            "--index" => {
                let raw = next_arg(args, &mut i, "--index")?;
                index_filter = Some(parse_csv_indices(&raw)?);
            }
            "--out-uri" => out_uri = Some(next_arg(args, &mut i, "--out-uri")?),
            "--out-clipboard" => out_clipboard = Some(next_arg(args, &mut i, "--out-clipboard")?),
            "--json" => json_out = true,
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("unknown export argument: {other}")),
        }
        i += 1;
    }

    let path = save_path.ok_or_else(|| "export requires --save <path.d2s>".to_string())?;
    let (game_version, projected) = load_save_projected_items(&path, include_pos)?;
    let selected = filter_projected_items(projected, code_filter.as_deref(), index_filter.as_deref())?;

    let bundle = export_items_to_bundle(
        &default_transfer_codec(),
        &selected,
        game_version,
        include_pos,
        session_key.as_deref(),
    )
    .map_err(|e| e.to_string())?;

    if let Some(uri_path) = out_uri.as_deref() {
        fs::write(uri_path, &bundle.uri)
            .map_err(|e| format!("failed to write {uri_path}: {e}"))?;
    }
    if let (Some(clip_path), Some(clip)) = (out_clipboard.as_deref(), bundle.clipboard_json.as_deref()) {
        fs::write(clip_path, clip).map_err(|e| format!("failed to write {clip_path}: {e}"))?;
    }

    if json_out {
        let json = serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?;
        println!("{json}");
    } else if let Some(clip) = bundle.clipboard_json {
        println!("{}", bundle.uri);
        if out_clipboard.is_none() {
            println!("{clip}");
        }
    } else {
        println!("{}", bundle.uri);
    }
    Ok(())
}

struct ImportArgs {
    incoming_uri: String,
    clipboard_json: Option<String>,
    target_version: TransferGameVersion,
    allow_cross_alpha: bool,
    summary: bool,
}

fn parse_import_args(args: &[String], cmd: &str, accept_cross_flag: bool) -> Result<Option<ImportArgs>, String> {
    let mut uri: Option<String> = None;
    let mut clipboard_arg: Option<String> = None;
    let mut target_version = TransferGameVersion::D2RV3RotW;
    let mut allow_cross_alpha = false;
    let mut summary = false;

    let mut i = 0_usize;
    while i < args.len() {
        match args[i].as_str() {
            "--uri" => uri = Some(next_arg(args, &mut i, "--uri")?),
            "--clipboard-json" => {
                clipboard_arg = Some(next_arg(args, &mut i, "--clipboard-json")?)
            }
            "--target-version" => {
                let raw = next_arg(args, &mut i, "--target-version")?;
                target_version = parse_target_version(&raw)?;
            }
            "--allow-cross-alpha" if accept_cross_flag => allow_cross_alpha = true,
            "--summary" if !accept_cross_flag => summary = true,
            "--help" | "-h" => {
                print_usage();
                return Ok(None);
            }
            other => return Err(format!("unknown {cmd} argument: {other}")),
        }
        i += 1;
    }

    let incoming_uri_raw = uri.ok_or_else(|| format!("{cmd} requires --uri <ortho://...>"))?;
    let incoming_uri = match incoming_uri_raw.strip_prefix('@') {
        Some(path) => {
            let content =
                fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
            let trimmed = content.trim().to_string();
            if trimmed.is_empty() {
                return Err(format!("URI file is empty: {path}"));
            }
            trimmed
        }
        None => incoming_uri_raw,
    };
    let clipboard_json = match clipboard_arg {
        Some(raw) if raw.starts_with('@') => {
            let path = &raw[1..];
            Some(fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?)
        }
        other => other,
    };

    Ok(Some(ImportArgs {
        incoming_uri,
        clipboard_json,
        target_version,
        allow_cross_alpha,
        summary,
    }))
}

fn format_plan_summary_lines(plan: &TransferImportPlan) -> Vec<String> {
    let mut lines = vec![format!(
        "compat={:?} items={}",
        plan.compatibility,
        plan.preview.items.len()
    )];
    for row in summarize_listed_items(&plan.preview.items) {
        lines.push(format!(
            "{}\t{}\tq={}\tprops={}",
            row.index, row.code, row.quality, row.properties_count
        ));
    }
    lines
}

fn run_plan_internal(parsed: &ImportArgs) -> Result<TransferImportPlan, String> {
    plan_incoming_transfer_json(
        &default_transfer_codec(),
        &parsed.incoming_uri,
        parsed.clipboard_json.as_deref(),
        parsed.target_version,
    )
    .map_err(|e| e.to_string())
}

fn run_plan(args: &[String]) -> Result<(), String> {
    let Some(parsed) = parse_import_args(args, "plan", false)? else {
        return Ok(());
    };
    let plan = run_plan_internal(&parsed)?;
    if parsed.summary {
        for line in format_plan_summary_lines(&plan) {
            println!("{line}");
        }
    } else {
        let json = serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())?;
        println!("{json}");
    }
    Ok(())
}

#[derive(serde::Serialize)]
struct ReconstructReport {
    item_count: usize,
    compatibility: TransferVersionCompatibility,
    alpha_mode: bool,
    reconstructed_codes: Vec<String>,
}

fn ensure_reconstruct_allowed(
    compat: TransferVersionCompatibility,
    allow_cross_alpha: bool,
) -> Result<(), String> {
    if matches!(compat, TransferVersionCompatibility::CrossAlphaBoundary { .. })
        && !allow_cross_alpha
    {
        return Err("refusing cross-alpha reconstruction without --allow-cross-alpha".to_string());
    }
    Ok(())
}

fn run_reconstruct(args: &[String]) -> Result<(), String> {
    let Some(parsed) = parse_import_args(args, "reconstruct", true)? else {
        return Ok(());
    };
    let plan = run_plan_internal(&parsed)?;
    ensure_reconstruct_allowed(plan.compatibility, parsed.allow_cross_alpha)?;
    let alpha_mode = parsed.target_version.is_alpha();
    let rebuilt = reconstruct_core_items(&plan.preview, Some(alpha_mode));
    let report = ReconstructReport {
        item_count: rebuilt.len(),
        compatibility: plan.compatibility,
        alpha_mode,
        reconstructed_codes: rebuilt
            .iter()
            .map(|it| it.code.trim().to_string())
            .collect(),
    };
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    println!("{json}");
    Ok(())
}

#[derive(serde::Serialize)]
struct VerifyReport {
    item_count: usize,
    verified_count: usize,
    all_passed: bool,
    uri_len: usize,
    used_clipboard: bool,
    compatibility: TransferVersionCompatibility,
}

fn run_verify(args: &[String]) -> Result<(), String> {
    let mut save_path: Option<String> = None;
    let mut include_pos = true;
    let mut code_filter: Option<Vec<String>> = None;
    let mut index_filter: Option<Vec<usize>> = None;
    let mut json_out = false;

    let mut i = 0_usize;
    while i < args.len() {
        match args[i].as_str() {
            "--save" => save_path = Some(next_arg(args, &mut i, "--save")?),
            "--no-pos" => include_pos = false,
            "--code" => {
                let raw = next_arg(args, &mut i, "--code")?;
                code_filter = Some(parse_csv_codes(&raw)?);
            }
            "--index" => {
                let raw = next_arg(args, &mut i, "--index")?;
                index_filter = Some(parse_csv_indices(&raw)?);
            }
            "--json" => json_out = true,
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            other => return Err(format!("unknown verify argument: {other}")),
        }
        i += 1;
    }

    let path = save_path.ok_or_else(|| "verify requires --save <path.d2s>".to_string())?;
    let (game_version, originals, projected) = load_save_items_with_projection(&path, include_pos)?;
    let pairs: Vec<(Item, TransferItem)> = originals.into_iter().zip(projected).collect();
    let selected = filter_item_pairs(pairs, code_filter.as_deref(), index_filter.as_deref())?;
    let (selected_originals, selected_projected): (Vec<Item>, Vec<TransferItem>) =
        selected.into_iter().unzip();

    let codec = default_transfer_codec();
    let bundle = export_items_to_bundle(&codec, &selected_projected, game_version, include_pos, None)
        .map_err(|e| e.to_string())?;
    let plan = plan_incoming_transfer_json(
        &codec,
        &bundle.uri,
        bundle.clipboard_json.as_deref(),
        game_version,
    )
    .map_err(|e| e.to_string())?;
    let rebuilt = reconstruct_core_items(&plan.preview, Some(game_version.is_alpha()));
    if rebuilt.len() != selected_originals.len() {
        return Err(format!(
            "reconstructed item count mismatch: expected {}, got {}",
            selected_originals.len(),
            rebuilt.len()
        ));
    }

    let mut verified_count = 0_usize;
    for (idx, (orig, dec)) in selected_originals.iter().zip(rebuilt.iter()).enumerate() {
        verify_semantic_parity(orig, dec)
            .map_err(|e| format!("semantic parity mismatch at selected index {idx}: {e}"))?;
        verified_count += 1;
    }

    let report = VerifyReport {
        item_count: selected_originals.len(),
        verified_count,
        all_passed: verified_count == selected_originals.len(),
        uri_len: bundle.uri.len(),
        used_clipboard: bundle.used_clipboard,
        compatibility: plan.compatibility,
    };
    if json_out {
        let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        println!("{json}");
    } else {
        println!(
            "verified={}/{} uri_len={} used_clipboard={} compat={:?}",
            report.verified_count,
            report.item_count,
            report.uri_len,
            report.used_clipboard,
            report.compatibility
        );
    }
    Ok(())
}

fn run_cli(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None | Some("--help" | "-h" | "help") => {
            print_usage();
            Ok(())
        }
        Some("list") => run_list(&args[1..]),
        Some("export") => run_export(&args[1..]),
        Some("plan") => run_plan(&args[1..]),
        Some("reconstruct") => run_reconstruct(&args[1..]),
        Some("verify") => run_verify(&args[1..]),
        Some(other) => Err(format!("unknown subcommand: {other}")),
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Err(err) = run_cli(&args) {
        eprintln!("d2transfer error: {err}");
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_target_version_covers_all_variants() {
        assert_eq!(parse_target_version("v3").unwrap(), TransferGameVersion::D2RV3RotW);
        assert_eq!(parse_target_version("alpha").unwrap(), TransferGameVersion::D2RAlphaV105);
        assert_eq!(parse_target_version("lod").unwrap(), TransferGameVersion::D2LoD114d);
        assert_eq!(parse_target_version("20").unwrap(), TransferGameVersion::D2R20to23);
        assert_eq!(parse_target_version("24").unwrap(), TransferGameVersion::D2R24);
        assert_eq!(parse_target_version("25").unwrap(), TransferGameVersion::D2R25to27);
        assert_eq!(
            parse_target_version("unspecified").unwrap(),
            TransferGameVersion::Unspecified
        );
        assert!(parse_target_version("unknown-ver").is_err());
    }

    #[test]
    fn reconstruct_guard_blocks_cross_alpha_unless_allowed() {
        let cross = TransferVersionCompatibility::CrossAlphaBoundary {
            source: TransferGameVersion::D2RAlphaV105,
            target: TransferGameVersion::D2RV3RotW,
        };
        assert!(ensure_reconstruct_allowed(cross, false).is_err());
        assert!(ensure_reconstruct_allowed(cross, true).is_ok());
        assert!(ensure_reconstruct_allowed(TransferVersionCompatibility::ExactMatch, false).is_ok());
        assert!(
            ensure_reconstruct_allowed(TransferVersionCompatibility::CompatibleSameEra, false)
                .is_ok()
        );
    }

    #[test]
    fn export_item_filter_matches_codes_and_indices() {
        let mut a = Item::empty_for_tests();
        a.code = "hp1 ".to_string();
        let mut b = Item::empty_for_tests();
        b.code = "xrs".to_string();
        let mut c = Item::empty_for_tests();
        c.code = "r30".to_string();
        let items = vec![
            project_item(&a, false),
            project_item(&b, false),
            project_item(&c, false),
        ];

        let codes = parse_csv_codes(" XRS , r30 ").unwrap();
        let by_code = filter_projected_items(items.clone(), Some(&codes), None).unwrap();
        assert_eq!(by_code.len(), 2);
        assert_eq!(by_code[0].code, "xrs");
        assert_eq!(by_code[1].code, "r30");

        let indices = parse_csv_indices("1,2").unwrap();
        let combined = filter_projected_items(items.clone(), Some(&codes), Some(&indices)).unwrap();
        assert_eq!(combined.len(), 2);

        let single_idx = parse_csv_indices("1").unwrap();
        let one = filter_projected_items(items.clone(), None, Some(&single_idx)).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].code, "xrs");

        assert!(parse_csv_codes(" , ").is_err());
        assert!(parse_csv_indices("abc").is_err());
        assert!(filter_projected_items(items, Some(&["nonexistent".to_string()]), None).is_err());
    }

    #[test]
    fn summarize_listed_items_preserves_index_and_code() {
        let mut a = Item::empty_for_tests();
        a.code = "hp1 ".to_string();
        let mut b = Item::empty_for_tests();
        b.code = "xrs".to_string();
        b.is_runeword = true;
        let items = vec![project_item(&a, false), project_item(&b, true)];
        let rows = summarize_listed_items(&items);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].index, 0);
        assert_eq!(rows[0].code, "hp1");
        assert!(!rows[0].is_runeword);
        assert_eq!(rows[1].index, 1);
        assert_eq!(rows[1].code, "xrs");
        assert!(rows[1].is_runeword);
        assert!(rows[1].placement.is_some());
    }

    #[test]
    fn parse_import_args_reads_at_clipboard_file() {
        let tmp_path = env::temp_dir().join("d2transfer_test_clip.json");
        fs::write(&tmp_path, "{\"key\":\"k1\",\"payload\":\"abc\"}").unwrap();
        let at_arg = format!("@{}", tmp_path.display());
        let args = vec![
            "--uri".to_string(),
            "ortho://import?key=k1".to_string(),
            "--clipboard-json".to_string(),
            at_arg,
            "--target-version".to_string(),
            "alpha".to_string(),
            "--allow-cross-alpha".to_string(),
        ];
        let parsed = parse_import_args(&args, "reconstruct", true)
            .unwrap()
            .expect("should parse args");
        let _ = fs::remove_file(&tmp_path);
        assert_eq!(parsed.incoming_uri, "ortho://import?key=k1");
        assert_eq!(
            parsed.clipboard_json.as_deref(),
            Some("{\"key\":\"k1\",\"payload\":\"abc\"}")
        );
        assert_eq!(parsed.target_version, TransferGameVersion::D2RAlphaV105);
        assert!(parsed.allow_cross_alpha);
    }

    #[test]
    fn filter_listed_items_preserves_original_indices() {
        let mut a = Item::empty_for_tests();
        a.code = "hp1 ".to_string();
        let mut b = Item::empty_for_tests();
        b.code = "xrs".to_string();
        let mut c = Item::empty_for_tests();
        c.code = "r30".to_string();
        let items = vec![
            project_item(&a, false),
            project_item(&b, false),
            project_item(&c, false),
        ];
        let rows = summarize_listed_items(&items);
        let codes = parse_csv_codes(" XRS , r30 ").unwrap();
        let filtered = filter_listed_items(rows, Some(&codes));
        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[0].index, 1);
        assert_eq!(filtered[0].code, "xrs");
        assert_eq!(filtered[1].index, 2);
        assert_eq!(filtered[1].code, "r30");
    }

    #[test]
    fn format_plan_summary_lines_includes_header_and_items() {
        use d2r_core::domain::transfer::{TransferImportPreview, build_preflight_summary};

        let mut item = Item::empty_for_tests();
        item.code = "xrs".to_string();
        let projected = project_item(&item, false);
        let summary = build_preflight_summary(
            TransferGameVersion::D2RAlphaV105,
            std::slice::from_ref(&projected),
        );
        let plan = TransferImportPlan {
            preview: TransferImportPreview {
                summary,
                items: vec![projected],
                used_clipboard: false,
            },
            compatibility: TransferVersionCompatibility::ExactMatch,
            requires_confirmation: false,
        };
        let lines = format_plan_summary_lines(&plan);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("ExactMatch"));
        assert!(lines[0].contains("items=1"));
        assert!(lines[1].contains("xrs"));
    }

    #[test]
    fn parse_import_args_reads_at_uri_file() {
        let tmp_path = env::temp_dir().join("d2transfer_test_uri.txt");
        fs::write(&tmp_path, "  ortho://import?p=abc123 \n").unwrap();
        let at_arg = format!("@{}", tmp_path.display());
        let args = vec![
            "--uri".to_string(),
            at_arg,
            "--target-version".to_string(),
            "alpha".to_string(),
            "--summary".to_string(),
        ];
        let parsed = parse_import_args(&args, "plan", false)
            .unwrap()
            .expect("should parse args");
        let _ = fs::remove_file(&tmp_path);
        assert_eq!(parsed.incoming_uri, "ortho://import?p=abc123");
        assert_eq!(parsed.target_version, TransferGameVersion::D2RAlphaV105);
        assert!(parsed.summary);
    }

    #[test]
    fn verify_filtered_pairs_matches_codes_and_indices() {
        let mut a = Item::empty_for_tests();
        a.code = "hp1 ".to_string();
        let mut b = Item::empty_for_tests();
        b.code = "xrs".to_string();
        b.is_runeword = true;
        let originals = vec![a.clone(), b.clone()];
        let projected: Vec<TransferItem> =
            originals.iter().map(|it| project_item(it, false)).collect();
        let pairs: Vec<(Item, TransferItem)> = originals.into_iter().zip(projected).collect();
        let codes = parse_csv_codes("xrs").unwrap();
        let indices = parse_csv_indices("1").unwrap();
        let selected = filter_item_pairs(pairs, Some(&codes), Some(&indices)).unwrap();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].0.code, "xrs");
        assert!(selected[0].1.is_runeword);
        verify_semantic_parity(&selected[0].0, &selected[0].0).unwrap();
    }
}
