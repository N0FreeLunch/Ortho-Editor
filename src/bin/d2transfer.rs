//! Public CLI adapter for Ortho Editor deep-link item transfer bundles and import plans.
//! Uses only the public `d2r_core::domain::transfer` gateway without exposing codec internals.

use rayon::prelude::*;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use d2r_core::domain::transfer::{
    TransferDiffSummary, TransferGameVersion, TransferImportPlan, TransferImportPreview,
    TransferItem, TransferPlacement, TransferStat, TransferVersionCompatibility,
    default_transfer_codec, diff_transfer_items, export_items_to_bundle,
    plan_incoming_transfer_json, preview_incoming_transfer_json, project_item,
    reconstruct_core_items, verify_semantic_parity,
};
use d2r_core::item::{HuffmanTree, Item};

fn print_usage() {
    println!(
        "d2transfer - Ortho Editor Deep-Link Transfer CLI\n\
         \n\
         USAGE:\n\
           d2transfer list --save <path.d2s> [--code <csv>] [--json]\n\
           d2transfer export (--save <path.d2s> | --from-json <path.json> [--version <ver>]) [--no-pos] [--key <session_key>] [--code <csv>] [--index <csv>] [--out-uri <path>] [--out-clipboard <path>] [--json]\n\
           d2transfer plan --uri <ortho://..._or_@path> [--clipboard-json <raw_or_@path>] [--target-version <ver>] [--summary]\n\
           d2transfer reconstruct --uri <ortho://..._or_@path> [--clipboard-json <raw_or_@path>] [--target-version <ver>] [--allow-cross-alpha]\n\
           d2transfer inspect --uri <ortho://..._or_@path> [--clipboard-json <raw_or_@path>] [--json]\n\
           d2transfer diff --left <uri_or_@path_or_save.d2s> --right <uri_or_@path_or_save.d2s> [--left-clipboard-json <raw_or_@path>] [--right-clipboard-json <raw_or_@path>] [--no-pos] [--check] [--json]\n\
           d2transfer verify --save <path.d2s> [--no-pos] [--code <csv>] [--index <csv>] [--json]\n\
           d2transfer verify --dir <dir> [--recursive] [--no-pos] [--json]\n\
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

fn load_transfer_items_from_json(
    path: &str,
    version_override: Option<TransferGameVersion>,
    include_pos: bool,
) -> Result<(TransferGameVersion, Vec<TransferItem>), String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    let (version, mut items) = if let Ok(plan) = serde_json::from_str::<TransferImportPlan>(&raw) {
        (
            version_override.unwrap_or(plan.preview.summary.game_version),
            plan.preview.items,
        )
    } else if let Ok(preview) = serde_json::from_str::<TransferImportPreview>(&raw) {
        (
            version_override.unwrap_or(preview.summary.game_version),
            preview.items,
        )
    } else if let Ok(items) = serde_json::from_str::<Vec<TransferItem>>(&raw) {
        (
            version_override.unwrap_or(TransferGameVersion::D2RV3RotW),
            items,
        )
    } else {
        return Err(format!(
            "unsupported JSON transfer input in {path}: expected TransferImportPlan, TransferImportPreview, or Vec<TransferItem>"
        ));
    };

    if !include_pos {
        for item in &mut items {
            item.placement = None;
        }
    }
    if items.is_empty() {
        return Err(format!("no transfer items found in {path}"));
    }
    Ok((version, items))
}

fn run_export(args: &[String]) -> Result<(), String> {
    let mut save_path: Option<String> = None;
    let mut from_json_path: Option<String> = None;
    let mut version_override: Option<TransferGameVersion> = None;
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
            "--from-json" => from_json_path = Some(next_arg(args, &mut i, "--from-json")?),
            "--version" => {
                let raw = next_arg(args, &mut i, "--version")?;
                version_override = Some(parse_target_version(&raw)?);
            }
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

    let (game_version, projected) = match (save_path, from_json_path) {
        (Some(_), Some(_)) => {
            return Err("export accepts either --save or --from-json, not both".to_string());
        }
        (Some(path), None) => {
            if version_override.is_some() {
                return Err("--version is only supported with --from-json".to_string());
            }
            load_save_projected_items(&path, include_pos)?
        }
        (None, Some(json_path)) => {
            load_transfer_items_from_json(&json_path, version_override, include_pos)?
        }
        (None, None) => {
            return Err("export requires --save <path.d2s> or --from-json <path.json>".to_string());
        }
    };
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

fn resolve_at_file_arg(raw: String, trim_nonempty_label: Option<&str>) -> Result<String, String> {
    match raw.strip_prefix('@') {
        Some(path) => {
            let content =
                fs::read_to_string(path).map_err(|e| format!("failed to read {path}: {e}"))?;
            if let Some(label) = trim_nonempty_label {
                let trimmed = content.trim().to_string();
                if trimmed.is_empty() {
                    return Err(format!("{label} file is empty: {path}"));
                }
                Ok(trimmed)
            } else {
                Ok(content)
            }
        }
        None => Ok(raw),
    }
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
    let incoming_uri = resolve_at_file_arg(incoming_uri_raw, Some("URI"))?;
    let clipboard_json = clipboard_arg
        .map(|raw| resolve_at_file_arg(raw, None))
        .transpose()?;

    Ok(Some(ImportArgs {
        incoming_uri,
        clipboard_json,
        target_version,
        allow_cross_alpha,
        summary,
    }))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InspectArgs {
    incoming_uri: String,
    clipboard_json: Option<String>,
    json_out: bool,
}

fn parse_inspect_args(args: &[String]) -> Result<Option<InspectArgs>, String> {
    let mut uri: Option<String> = None;
    let mut clipboard_arg: Option<String> = None;
    let mut json_out = false;

    let mut i = 0_usize;
    while i < args.len() {
        match args[i].as_str() {
            "--uri" => uri = Some(next_arg(args, &mut i, "--uri")?),
            "--clipboard-json" => {
                clipboard_arg = Some(next_arg(args, &mut i, "--clipboard-json")?)
            }
            "--json" => json_out = true,
            "--help" | "-h" => {
                print_usage();
                return Ok(None);
            }
            other => return Err(format!("unknown inspect argument: {other}")),
        }
        i += 1;
    }

    let incoming_uri_raw = uri.ok_or_else(|| "inspect requires --uri <ortho://...>".to_string())?;
    let incoming_uri = resolve_at_file_arg(incoming_uri_raw, Some("URI"))?;
    let clipboard_json = clipboard_arg
        .map(|raw| resolve_at_file_arg(raw, None))
        .transpose()?;

    Ok(Some(InspectArgs {
        incoming_uri,
        clipboard_json,
        json_out,
    }))
}

fn format_inspect_lines(preview: &TransferImportPreview) -> Vec<String> {
    let s = &preview.summary;
    let mut lines = vec![format!(
        "version={:?} items={} compact={} extended={} opaque_stats={} used_clipboard={}",
        s.game_version,
        s.item_count,
        s.compact_count,
        s.extended_count,
        s.opaque_stat_count,
        preview.used_clipboard
    )];

    for (idx, item) in preview.items.iter().enumerate() {
        let mut flags = Vec::new();
        if item.is_compact {
            flags.push("compact");
        }
        if item.is_identified {
            flags.push("id");
        }
        if item.is_ethereal {
            flags.push("eth");
        }
        if item.is_socketed {
            flags.push("sock");
        }
        if item.is_runeword {
            flags.push("rw");
        }
        if item.is_personalized {
            flags.push("pers");
        }
        let mut parts = vec![
            format!("[{idx}]"),
            item.code.trim().to_string(),
            format!("q={}", item.quality),
            format!("flags=[{}]", flags.join(",")),
        ];
        if let Some(lvl) = item.level {
            parts.push(format!("lvl={lvl}"));
        }
        if let Some(def) = item.defense {
            parts.push(format!("def={def}"));
        }
        if let (Some(cur), Some(max)) = (item.current_durability, item.max_durability) {
            parts.push(format!("dur={cur}/{max}"));
        } else if let Some(max) = item.max_durability {
            parts.push(format!("max_dur={max}"));
        }
        if let Some(qty) = item.quantity {
            parts.push(format!("qty={qty}"));
        }
        if let Some(sockets) = item.sockets {
            parts.push(format!("sockets={sockets}"));
        }
        if let Some(ref pos) = item.placement {
            parts.push(format!(
                "pos={}/{}/{},{}/{}",
                pos.mode, pos.location, pos.x, pos.y, pos.page
            ));
        }
        lines.push(parts.join(" "));

        for st in &item.properties {
            match st {
                TransferStat::Decoded {
                    stat_id,
                    param,
                    value,
                } => {
                    lines.push(format!("  stat id={stat_id} param={param} value={value}"));
                }
                TransferStat::Opaque { stat_id, raw_bits } => {
                    lines.push(format!(
                        "  opaque id={stat_id} bits={}",
                        raw_bits.len()
                    ));
                }
            }
        }
        if !item.runeword_attributes.is_empty() {
            lines.push(format!(
                "  runeword_props={}",
                item.runeword_attributes.len()
            ));
        }
        if !item.set_attributes.is_empty() {
            let total_set: usize = item.set_attributes.iter().map(Vec::len).sum();
            lines.push(format!(
                "  set_groups={} set_props={total_set}",
                item.set_attributes.len()
            ));
        }
        if !item.socketed_items.is_empty() {
            let child_codes: Vec<String> = item
                .socketed_items
                .iter()
                .map(|c| c.code.trim().to_string())
                .collect();
            lines.push(format!("  socketed=[{}]", child_codes.join(",")));
        }
    }
    lines
}

fn run_inspect(args: &[String]) -> Result<(), String> {
    let Some(parsed) = parse_inspect_args(args)? else {
        return Ok(());
    };
    let preview = preview_incoming_transfer_json(
        &default_transfer_codec(),
        &parsed.incoming_uri,
        parsed.clipboard_json.as_deref(),
    )
    .map_err(|e| e.to_string())?;
    if parsed.json_out {
        let json = serde_json::to_string_pretty(&preview).map_err(|e| e.to_string())?;
        println!("{json}");
    } else {
        for line in format_inspect_lines(&preview) {
            println!("{line}");
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DiffArgs {
    left: String,
    right: String,
    left_clipboard_json: Option<String>,
    right_clipboard_json: Option<String>,
    include_pos: bool,
    check: bool,
    json_out: bool,
}

fn parse_diff_args(args: &[String]) -> Result<Option<DiffArgs>, String> {
    let mut left: Option<String> = None;
    let mut right: Option<String> = None;
    let mut left_clip: Option<String> = None;
    let mut right_clip: Option<String> = None;
    let mut include_pos = true;
    let mut check = false;
    let mut json_out = false;

    let mut i = 0_usize;
    while i < args.len() {
        match args[i].as_str() {
            "--left" => left = Some(next_arg(args, &mut i, "--left")?),
            "--right" => right = Some(next_arg(args, &mut i, "--right")?),
            "--left-clipboard-json" => {
                left_clip = Some(next_arg(args, &mut i, "--left-clipboard-json")?)
            }
            "--right-clipboard-json" => {
                right_clip = Some(next_arg(args, &mut i, "--right-clipboard-json")?)
            }
            "--no-pos" => include_pos = false,
            "--check" => check = true,
            "--json" => json_out = true,
            "--help" | "-h" => {
                print_usage();
                return Ok(None);
            }
            other => return Err(format!("unknown diff argument: {other}")),
        }
        i += 1;
    }

    let left = left.ok_or_else(|| "diff requires --left <uri_or_@path_or_save.d2s>".to_string())?;
    let right =
        right.ok_or_else(|| "diff requires --right <uri_or_@path_or_save.d2s>".to_string())?;
    let left_clipboard_json = left_clip
        .map(|raw| resolve_at_file_arg(raw, None))
        .transpose()?;
    let right_clipboard_json = right_clip
        .map(|raw| resolve_at_file_arg(raw, None))
        .transpose()?;

    Ok(Some(DiffArgs {
        left,
        right,
        left_clipboard_json,
        right_clipboard_json,
        include_pos,
        check,
        json_out,
    }))
}

fn load_diff_source(
    raw: &str,
    clipboard_json: Option<&str>,
    include_pos: bool,
) -> Result<Vec<TransferItem>, String> {
    if raw.starts_with("ortho://") || raw.starts_with('@') {
        let uri = resolve_at_file_arg(raw.to_string(), Some("URI"))?;
        let mut preview =
            preview_incoming_transfer_json(&default_transfer_codec(), &uri, clipboard_json)
                .map_err(|e| e.to_string())?;
        if !include_pos {
            for item in &mut preview.items {
                item.placement = None;
            }
        }
        Ok(preview.items)
    } else {
        load_save_projected_items(raw, include_pos).map(|(_, items)| items)
    }
}

fn format_diff_lines(summary: &TransferDiffSummary) -> Vec<String> {
    let mut lines = vec![format!(
        "identical={} left={} right={} matched={} changed={} left_only={} right_only={}",
        summary.identical,
        summary.left_count,
        summary.right_count,
        summary.matched_count,
        summary.changed_count,
        summary.left_only_count,
        summary.right_only_count
    )];
    for entry in &summary.entries {
        lines.push(format!(
            "[{}] left={} right={} fields=[{}]",
            entry.index,
            entry.left_code.as_deref().unwrap_or("-"),
            entry.right_code.as_deref().unwrap_or("-"),
            entry.changed_fields.join(",")
        ));
    }
    lines
}

fn run_diff(args: &[String]) -> Result<(), String> {
    let Some(parsed) = parse_diff_args(args)? else {
        return Ok(());
    };
    let left_items = load_diff_source(
        &parsed.left,
        parsed.left_clipboard_json.as_deref(),
        parsed.include_pos,
    )?;
    let right_items = load_diff_source(
        &parsed.right,
        parsed.right_clipboard_json.as_deref(),
        parsed.include_pos,
    )?;
    let summary = diff_transfer_items(&left_items, &right_items);
    if parsed.json_out {
        let json = serde_json::to_string_pretty(&summary).map_err(|e| e.to_string())?;
        println!("{json}");
    } else {
        for line in format_diff_lines(&summary) {
            println!("{line}");
        }
    }
    if parsed.check && !summary.identical {
        return Err(format!(
            "transfer diff detected differences (changed={}, left_only={}, right_only={})",
            summary.changed_count, summary.left_only_count, summary.right_only_count
        ));
    }
    Ok(())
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

#[derive(serde::Serialize)]
struct VerifyDirFailure {
    file: String,
    stage: String,
    error: String,
}

#[derive(serde::Serialize)]
struct VerifyDirReport {
    dir: String,
    files_total: usize,
    files_verified: usize,
    files_empty: usize,
    files_failed: usize,
    items_verified: usize,
    direct_uri_count: usize,
    clipboard_count: usize,
    max_uri_len: usize,
    all_passed: bool,
    failures: Vec<VerifyDirFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum VerifyTarget {
    Save(String),
    Dir(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct VerifyArgs {
    target: VerifyTarget,
    recursive: bool,
    include_pos: bool,
    code_filter: Option<Vec<String>>,
    index_filter: Option<Vec<usize>>,
    json_out: bool,
}

fn parse_verify_args(args: &[String]) -> Result<Option<VerifyArgs>, String> {
    let mut save_path: Option<String> = None;
    let mut dir_path: Option<String> = None;
    let mut recursive = false;
    let mut include_pos = true;
    let mut code_filter: Option<Vec<String>> = None;
    let mut index_filter: Option<Vec<usize>> = None;
    let mut json_out = false;

    let mut i = 0_usize;
    while i < args.len() {
        match args[i].as_str() {
            "--save" => save_path = Some(next_arg(args, &mut i, "--save")?),
            "--dir" => dir_path = Some(next_arg(args, &mut i, "--dir")?),
            "--recursive" | "-r" => recursive = true,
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
                return Ok(None);
            }
            other => return Err(format!("unknown verify argument: {other}")),
        }
        i += 1;
    }

    let target = match (save_path, dir_path) {
        (Some(_), Some(_)) => {
            return Err("verify accepts either --save or --dir, not both".to_string());
        }
        (Some(save), None) => {
            if recursive {
                return Err("--recursive is only supported with --dir".to_string());
            }
            VerifyTarget::Save(save)
        }
        (None, Some(dir)) => {
            if code_filter.is_some() || index_filter.is_some() {
                return Err("--code and --index filters are only supported with --save".to_string());
            }
            VerifyTarget::Dir(dir)
        }
        (None, None) => {
            return Err("verify requires --save <path.d2s> or --dir <dir>".to_string());
        }
    };

    Ok(Some(VerifyArgs {
        target,
        recursive,
        include_pos,
        code_filter,
        index_filter,
        json_out,
    }))
}

fn collect_d2s_files_inner(
    dir: &Path,
    recursive: bool,
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("failed to read directory {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("failed to read entry in {}: {e}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            if recursive {
                collect_d2s_files_inner(&path, true, out)?;
            }
        } else if path.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("d2s"))
        {
            out.push(path);
        }
    }
    Ok(())
}

fn collect_d2s_files(dir: &Path, recursive: bool) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    collect_d2s_files_inner(dir, recursive, &mut files)?;
    files.sort();
    if files.is_empty() {
        return Err(format!("no .d2s files found in {}", dir.display()));
    }
    Ok(files)
}

fn verify_item_slice(
    codec: &impl d2r_core::domain::transfer::ItemTransferCodec,
    game_version: TransferGameVersion,
    originals: &[Item],
    projected: &[TransferItem],
    include_pos: bool,
) -> Result<VerifyReport, (String, String)> {
    let bundle = export_items_to_bundle(codec, projected, game_version, include_pos, None)
        .map_err(|e| ("export".to_string(), e.to_string()))?;
    let plan = plan_incoming_transfer_json(
        codec,
        &bundle.uri,
        bundle.clipboard_json.as_deref(),
        game_version,
    )
    .map_err(|e| ("plan".to_string(), e.to_string()))?;
    let rebuilt = reconstruct_core_items(&plan.preview, Some(game_version.is_alpha()));
    if rebuilt.len() != originals.len() {
        return Err((
            "reconstruct".to_string(),
            format!(
                "reconstructed item count mismatch: expected {}, got {}",
                originals.len(),
                rebuilt.len()
            ),
        ));
    }
    for (idx, (orig, dec)) in originals.iter().zip(rebuilt.iter()).enumerate() {
        verify_semantic_parity(orig, dec).map_err(|e| {
            (
                "parity".to_string(),
                format!("semantic parity mismatch at item index {idx}: {e}"),
            )
        })?;
    }
    Ok(VerifyReport {
        item_count: originals.len(),
        verified_count: originals.len(),
        all_passed: true,
        uri_len: bundle.uri.len(),
        used_clipboard: bundle.used_clipboard,
        compatibility: plan.compatibility,
    })
}

fn run_verify(args: &[String]) -> Result<(), String> {
    let Some(parsed) = parse_verify_args(args)? else {
        return Ok(());
    };
    let codec = default_transfer_codec();
    match parsed.target {
        VerifyTarget::Save(path) => {
            let (game_version, originals, projected) =
                load_save_items_with_projection(&path, parsed.include_pos)?;
            let pairs: Vec<(Item, TransferItem)> =
                originals.into_iter().zip(projected).collect();
            let selected = filter_item_pairs(
                pairs,
                parsed.code_filter.as_deref(),
                parsed.index_filter.as_deref(),
            )?;
            let (selected_originals, selected_projected): (Vec<Item>, Vec<TransferItem>) =
                selected.into_iter().unzip();
            let report = verify_item_slice(
                &codec,
                game_version,
                &selected_originals,
                &selected_projected,
                parsed.include_pos,
            )
            .map_err(|(_, msg)| msg)?;
            if parsed.json_out {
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
        VerifyTarget::Dir(dir) => {
            enum DirVerifyOutcome {
                Verified {
                    items: usize,
                    used_clipboard: bool,
                    uri_len: usize,
                },
                Empty,
                Failed(VerifyDirFailure),
            }

            let files = collect_d2s_files(Path::new(&dir), parsed.recursive)?;
            let include_pos = parsed.include_pos;
            let outcomes: Vec<DirVerifyOutcome> = files
                .par_iter()
                .map(|file| {
                    let file_str = file.to_string_lossy().into_owned();
                    let worker_codec = default_transfer_codec();
                    let (game_version, originals, projected) =
                        match load_save_items_with_projection(&file_str, include_pos) {
                            Ok(data) => data,
                            Err(err) => {
                                return DirVerifyOutcome::Failed(VerifyDirFailure {
                                    file: file_str,
                                    stage: "load".to_string(),
                                    error: err,
                                });
                            }
                        };
                    if originals.is_empty() {
                        return DirVerifyOutcome::Empty;
                    }
                    match verify_item_slice(
                        &worker_codec,
                        game_version,
                        &originals,
                        &projected,
                        include_pos,
                    ) {
                        Ok(report) => DirVerifyOutcome::Verified {
                            items: report.verified_count,
                            used_clipboard: report.used_clipboard,
                            uri_len: report.uri_len,
                        },
                        Err((stage, error)) => DirVerifyOutcome::Failed(VerifyDirFailure {
                            file: file_str,
                            stage,
                            error,
                        }),
                    }
                })
                .collect();

            let mut files_verified = 0_usize;
            let mut files_empty = 0_usize;
            let mut items_verified = 0_usize;
            let mut direct_uri_count = 0_usize;
            let mut clipboard_count = 0_usize;
            let mut max_uri_len = 0_usize;
            let mut failures = Vec::new();

            for outcome in outcomes {
                match outcome {
                    DirVerifyOutcome::Verified {
                        items,
                        used_clipboard,
                        uri_len,
                    } => {
                        files_verified += 1;
                        items_verified += items;
                        if used_clipboard {
                            clipboard_count += 1;
                        } else {
                            direct_uri_count += 1;
                        }
                        max_uri_len = max_uri_len.max(uri_len);
                    }
                    DirVerifyOutcome::Empty => {
                        files_empty += 1;
                    }
                    DirVerifyOutcome::Failed(fail) => {
                        failures.push(fail);
                    }
                }
            }

            let files_failed = failures.len();
            let all_passed = files_failed == 0;
            let report = VerifyDirReport {
                dir,
                files_total: files.len(),
                files_verified,
                files_empty,
                files_failed,
                items_verified,
                direct_uri_count,
                clipboard_count,
                max_uri_len,
                all_passed,
                failures,
            };
            if parsed.json_out {
                let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
                println!("{json}");
            } else {
                println!(
                    "dir={} files_verified={}/{} empty={} failed={} items={} direct_uri={} clipboard={} max_uri_len={} all_passed={}",
                    report.dir,
                    report.files_verified,
                    report.files_total,
                    report.files_empty,
                    report.files_failed,
                    report.items_verified,
                    report.direct_uri_count,
                    report.clipboard_count,
                    report.max_uri_len,
                    report.all_passed
                );
                for fail in &report.failures {
                    println!("FAIL [{}] {}: {}", fail.stage, fail.file, fail.error);
                }
            }
            if !all_passed {
                return Err(format!("{files_failed} save file(s) failed verification"));
            }
            Ok(())
        }
    }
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
        Some("inspect") => run_inspect(&args[1..]),
        Some("diff") => run_diff(&args[1..]),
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

    #[test]
    fn parse_verify_args_validates_dir_and_save_flags() {
        let dir_parsed = parse_verify_args(&[
            "--dir".to_string(),
            "some/dir".to_string(),
            "--recursive".to_string(),
            "--no-pos".to_string(),
            "--json".to_string(),
        ])
        .unwrap()
        .expect("should parse --dir");
        assert_eq!(dir_parsed.target, VerifyTarget::Dir("some/dir".to_string()));
        assert!(dir_parsed.recursive);
        assert!(!dir_parsed.include_pos);
        assert!(dir_parsed.json_out);

        assert!(parse_verify_args(&[
            "--save".to_string(),
            "a.d2s".to_string(),
            "--recursive".to_string(),
        ])
        .is_err());
        assert!(parse_verify_args(&[
            "--save".to_string(),
            "a.d2s".to_string(),
            "--dir".to_string(),
            "some/dir".to_string(),
        ])
        .is_err());
        assert!(parse_verify_args(&[
            "--dir".to_string(),
            "some/dir".to_string(),
            "--code".to_string(),
            "xrs".to_string(),
        ])
        .is_err());
        assert!(parse_verify_args(&[]).is_err());
    }

    #[test]
    fn collect_d2s_files_filters_and_sorts_d2s_entries() {
        let tmp_dir = env::temp_dir().join("d2transfer_test_collect_dir");
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(tmp_dir.join("nested")).unwrap();
        fs::write(tmp_dir.join("b.d2s"), b"b").unwrap();
        fs::write(tmp_dir.join("a.D2S"), b"a").unwrap();
        fs::write(tmp_dir.join("nested").join("c.d2s"), b"c").unwrap();
        fs::write(tmp_dir.join("ignore.txt"), b"txt").unwrap();

        let flat_files = collect_d2s_files(&tmp_dir, false).unwrap();
        let flat_names: Vec<String> = flat_files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(flat_names, vec!["a.D2S".to_string(), "b.d2s".to_string()]);

        let rec_files = collect_d2s_files(&tmp_dir, true).unwrap();
        let rec_names: Vec<String> = rec_files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        let _ = fs::remove_dir_all(&tmp_dir);
        assert_eq!(
            rec_names,
            vec!["a.D2S".to_string(), "b.d2s".to_string(), "c.d2s".to_string()]
        );
    }

    #[test]
    fn parse_inspect_args_reads_at_uri_file() {
        let tmp_path = env::temp_dir().join("d2transfer_test_inspect_uri.txt");
        fs::write(&tmp_path, " ortho://import?p=xyz789 \n").unwrap();
        let at_arg = format!("@{}", tmp_path.display());
        let parsed = parse_inspect_args(&[
            "--uri".to_string(),
            at_arg,
            "--json".to_string(),
        ])
        .unwrap()
        .expect("should parse inspect args");
        let _ = fs::remove_file(&tmp_path);
        assert_eq!(parsed.incoming_uri, "ortho://import?p=xyz789");
        assert!(parsed.json_out);
        assert!(parsed.clipboard_json.is_none());
        assert!(parse_inspect_args(&[]).is_err());
    }

    #[test]
    fn format_inspect_lines_renders_item_stats_and_flags() {
        use d2r_core::domain::transfer::build_preflight_summary;

        let mut item = Item::empty_for_tests();
        item.code = "xrs".to_string();
        item.is_runeword = true;
        let mut projected = project_item(&item, false);
        projected.properties.push(TransferStat::Decoded {
            stat_id: 16,
            param: 0,
            value: 150,
        });
        projected.properties.push(TransferStat::Opaque {
            stat_id: 320,
            raw_bits: vec![true, false, true],
        });
        let summary = build_preflight_summary(
            TransferGameVersion::D2RAlphaV105,
            std::slice::from_ref(&projected),
        );
        let preview = TransferImportPreview {
            summary,
            items: vec![projected],
            used_clipboard: false,
        };
        let lines = format_inspect_lines(&preview);
        assert!(lines[0].contains("version=D2RAlphaV105"));
        assert!(lines[0].contains("items=1"));
        assert!(lines[0].contains("opaque_stats=1"));
        assert!(lines[1].contains("[0] xrs"));
        assert!(lines[1].contains("flags=[rw]"));
        assert!(lines[2].contains("stat id=16 param=0 value=150"));
        assert!(lines[3].contains("opaque id=320 bits=3"));
    }

    #[test]
    fn load_transfer_items_from_json_supports_preview_plan_and_vec() {
        use d2r_core::domain::transfer::build_preflight_summary;

        let mut item = Item::empty_for_tests();
        item.code = "xrs".to_string();
        item.is_runeword = true;
        let projected = project_item(&item, true);
        let summary = build_preflight_summary(
            TransferGameVersion::D2RAlphaV105,
            std::slice::from_ref(&projected),
        );
        let preview = TransferImportPreview {
            summary,
            items: vec![projected.clone()],
            used_clipboard: false,
        };
        let plan = TransferImportPlan {
            preview: preview.clone(),
            compatibility: TransferVersionCompatibility::ExactMatch,
            requires_confirmation: false,
        };

        let tmp_dir = env::temp_dir().join("d2transfer_test_from_json");
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();

        let p_plan = tmp_dir.join("plan.json");
        fs::write(&p_plan, serde_json::to_string(&plan).unwrap()).unwrap();
        let (v1, items1) =
            load_transfer_items_from_json(&p_plan.to_string_lossy(), None, true).unwrap();
        assert_eq!(v1, TransferGameVersion::D2RAlphaV105);
        assert_eq!(items1.len(), 1);
        assert!(items1[0].placement.is_some());

        let p_preview = tmp_dir.join("preview.json");
        fs::write(&p_preview, serde_json::to_string(&preview).unwrap()).unwrap();
        let (v2, items2) = load_transfer_items_from_json(
            &p_preview.to_string_lossy(),
            Some(TransferGameVersion::D2RV3RotW),
            false,
        )
        .unwrap();
        assert_eq!(v2, TransferGameVersion::D2RV3RotW);
        assert!(items2[0].placement.is_none());

        let p_vec = tmp_dir.join("vec.json");
        fs::write(&p_vec, serde_json::to_string(&vec![projected]).unwrap()).unwrap();
        let (v3, items3) =
            load_transfer_items_from_json(&p_vec.to_string_lossy(), None, true).unwrap();
        assert_eq!(v3, TransferGameVersion::D2RV3RotW);
        assert_eq!(items3[0].code, "xrs");

        let p_empty = tmp_dir.join("empty.json");
        fs::write(&p_empty, "[]").unwrap();
        assert!(load_transfer_items_from_json(&p_empty.to_string_lossy(), None, true).is_err());

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn parse_diff_args_validates_required_flags() {
        let parsed = parse_diff_args(&[
            "--left".to_string(),
            "a.d2s".to_string(),
            "--right".to_string(),
            "ortho://import?p=abc".to_string(),
            "--no-pos".to_string(),
            "--check".to_string(),
            "--json".to_string(),
        ])
        .unwrap()
        .expect("should parse diff args");
        assert_eq!(parsed.left, "a.d2s");
        assert_eq!(parsed.right, "ortho://import?p=abc");
        assert!(!parsed.include_pos);
        assert!(parsed.check);
        assert!(parsed.json_out);

        assert!(parse_diff_args(&["--left".to_string(), "a.d2s".to_string()]).is_err());
        assert!(parse_diff_args(&["--right".to_string(), "b.d2s".to_string()]).is_err());
        assert!(parse_diff_args(&[]).is_err());
    }

    #[test]
    fn format_diff_lines_renders_summary_and_entries() {
        let mut a = Item::empty_for_tests();
        a.code = "xrs".to_string();
        let left_item = project_item(&a, false);
        let mut right_item = left_item.clone();
        right_item.defense = Some(500);
        let summary = diff_transfer_items(&[left_item.clone(), left_item], &[right_item]);
        let lines = format_diff_lines(&summary);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("identical=false left=2 right=1"));
        assert!(lines[1].contains("[0] left=xrs right=xrs fields=[defense]"));
        assert!(lines[2].contains("[1] left=xrs right=- fields=[left_only]"));
    }
}
