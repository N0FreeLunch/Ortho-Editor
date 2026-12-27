//! Ortho Editor Core CLI Adapter for applying mutations and inspecting saves.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::exit;

use serde::de::DeserializeOwned;
use serde::Serialize;
use d2r_core::domain::contracts::{
    BatchItemWireDto, CharacterWireDto, FieldViolation, ItemStatOpWireDto, ItemWireDto,
    KeyedItemStatOpWireDto, NumericOp, SaveMutationDto, SaveMutationPipeline, SaveMutationValidator,
    SkillOpWireDto, SkillWireDto, ValidationErrorResponse, WaypointWireDto,
};
use d2r_core::domain::stash::{
    item_footprint, SharedStash, SharedStashPageBody, StashEpistemicSummary,
};
use d2r_core::item::HuffmanTree;
use d2r_core::projection::manufacture::ManufactureItemSpec;
use d2r_core::projection::{EditorSession, ShopSpawnTarget, UiIntent};
use d2r_core::save::Save;

#[derive(Debug, Serialize)]
struct MutationCliReport {
    status: String,
    input_file: String,
    output_file: Option<String>,
    dry_run: bool,
    character_name: Option<String>,
    character_level: Option<u8>,
    strength: Option<u32>,
    dexterity: Option<u32>,
    vitality: Option<u32>,
    energy: Option<u32>,
    stat_points: Option<u32>,
    gold_stash: Option<u32>,
    waypoints_unlocked: Option<bool>,
    skills_mutated: Option<bool>,
    respec_applied: Option<bool>,
    item_mutated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    manufactured_items: Option<usize>,
    batch_operations: Option<Vec<String>>,
    new_checksum: Option<String>,
    error: Option<String>,
}

fn print_usage() {
    eprintln!(
        r#"Ortho Editor CLI - Save and Item Mutation Engine

Usage: ortho <save_file> [OPTIONS]

Payload Option:
    --payload <path|json>  Load entire SaveMutationDto from JSON file or literal JSON string

Character Options:
    --name <string>        Set character name (2-15 chars)
    --level <1-99>         Set character level
    --experience <op>      Set or shift character experience (e.g. 5000000, +1000)
    --strength <1-1023>    Set base strength
    --dexterity <1-1023>   Set base dexterity
    --vitality <1-1023>    Set base vitality
    --energy <1-1023>      Set base energy
    --stat-points <0-1023> Set unspent stat points
    --gold-stash <0-2.5m>  Set private stash gold
    --gold-char <uint>     Set inventory gold

Waypoint Options:
    --unlock-all-wps       Unlock all waypoints for selected or all difficulties
    --difficulty <0-2>     Select difficulty (0: Normal, 1: Nightmare, 2: Hell)
    --activate-wp <name>   Activate a specific waypoint by name

Skill & Respec Options:
    --skill <id:op>        Set/shift skill level (e.g. 54:=20, 64:+1, 36:=0)
    --skill-points <op>    Set/shift unspent skill points (stat 5)
    --respec               Reset all 30 class skills to 0 and refund all spent points

Batch Item Options:
    --repair-all           Fully repair current durability on all items
    --identify-all         Identify all unidentified items
    --socket-all <count>   Add sockets to eligible unsocketed items (up to base/ilvl limit)

Single Item Options:
    --item-index <uint>    Target item by 0-based index
    --item-code <string>   Target item by 3-letter code (e.g. amu, rin, mau)
    --item-slot <string>   Target item by slot (e.g. head, neck, torso)
    --item-defense <val>   Set or shift item defense (e.g. 250, +50, -10)
    --item-durability <v>  Set or shift current durability (e.g. 50, +10)
    --item-max-durability  Set or shift max durability
    --item-quantity <val>  Set or shift item stack quantity
    --item-sockets <0-6>   Set item socket count
    --item-ethereal <bool> Set ethereal status (true/false)
    --item-identified <b>  Set identified status (true/false)
    --item-ed <op>         Set or shift enhanced damage % (e.g. 150, +30)
    --item-min-damage <op> Set or shift flat min damage (e.g. 15, +5)
    --item-max-damage <op> Set or shift flat max damage (e.g. 30, +10)
    --item-rep-dur <op>    Set or shift replenish durability rate (e.g. 3)
    --item-rep-quant <op>  Set or shift replenish quantity rate (e.g. 1)
    --item-indestructible  Set indestructible flag (true/false)
    --item-stat <id:op>    Set/shift stat property (e.g. 9:+20, 127:=2, 31:-5)
    --item-stat-key <id:param:op>  Edit an existing V3 primary property (e.g. 107:245:-1)

Item Manufacturing:
    --manufacture-item <path|json>  Insert a new D2R V3 item into permanent inventory (repeatable)

General Options:
    --out <path>           Output path (default: <input>.mutated.d2s to protect original)
    --force-overwrite      Explicitly allow overwriting input file in-place
    --dry-run              Simulate mutation without writing to disk
    --json                 Output results as JSON
    -h, --help             Show this help message

Shared Stash Subcommand:
    ortho stash <stash_file.d2i> [OPTIONS]
    --inspect                  Inspect stash pages, items, Chronicle, and epistemic summary
    --tab-gold <page:gold>     Set gold on a Normal shared stash tab (repeatable)
    --move-item <from:idx:to[:x,y]>  Move an item between Normal tabs (auto-slot if :x,y omitted)
    --remove-item <page:idx>   Remove an item from a Normal shared stash tab (repeatable)
    --stack-qty <code:qty>     Set Advanced tab stack quantity by item code (repeatable)
    --out <path>               Output path (default: <input>.mutated.d2i)
    --force-overwrite          Explicitly allow overwriting input file in-place
    --dry-run                  Simulate mutation without writing to disk
    --json                     Output results as JSON
    -h, --help                 Show this help message
"#
    );
}

#[derive(Debug, Serialize)]
struct StashCliReport {
    status: String,
    mode: String,
    input_file: String,
    output_file: Option<String>,
    dry_run: bool,
    page_count: usize,
    total_gold: u64,
    total_items: usize,
    chronicle_records: usize,
    epistemic_summary: StashEpistemicSummary,
    applied_operations: Vec<String>,
    roundtrip_verified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

enum StashOp {
    TabGold {
        page: usize,
        gold: u32,
    },
    MoveItem {
        from_page: usize,
        item_index: usize,
        to_page: usize,
        pos: Option<(u8, u8)>,
    },
    RemoveItem {
        page: usize,
        item_index: usize,
    },
    StackQty {
        code: String,
        qty: u8,
    },
}

fn default_mutated_d2i_path(input: &Path) -> PathBuf {
    let file_name = input
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("stash.d2i");
    let stem = file_name.strip_suffix(".d2i").unwrap_or(file_name);
    let out_name = format!("{stem}.mutated.d2i");
    match input.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(out_name),
        _ => PathBuf::from(out_name),
    }
}

fn parse_pair_colon<'a>(raw: &'a str, flag: &str) -> Result<(&'a str, &'a str), String> {
    let mut parts = raw.splitn(2, ':');
    let a = parts
        .next()
        .ok_or_else(|| format!("Invalid {flag} value '{raw}'"))?;
    let b = parts
        .next()
        .ok_or_else(|| format!("Invalid {flag} value '{raw}': expected ':' separator"))?;
    if a.is_empty() || b.is_empty() {
        return Err(format!("Invalid {flag} value '{raw}': empty component"));
    }
    Ok((a, b))
}

fn parse_move_item_spec(raw: &str) -> Result<StashOp, String> {
    let parts: Vec<&str> = raw.split(':').collect();
    if parts.len() != 3 && parts.len() != 4 {
        return Err(format!(
            "Invalid --move-item value '{raw}': expected <from:idx:to[:x,y]>"
        ));
    }
    let from_page = parts[0]
        .parse::<usize>()
        .map_err(|e| format!("Invalid source page '{}': {e}", parts[0]))?;
    let item_index = parts[1]
        .parse::<usize>()
        .map_err(|e| format!("Invalid item index '{}': {e}", parts[1]))?;
    let to_page = parts[2]
        .parse::<usize>()
        .map_err(|e| format!("Invalid destination page '{}': {e}", parts[2]))?;
    let pos = if parts.len() == 4 {
        let mut xy = parts[3].splitn(2, ',');
        let x_str = xy
            .next()
            .ok_or_else(|| format!("Invalid coordinate '{}': expected x,y", parts[3]))?;
        let y_str = xy
            .next()
            .ok_or_else(|| format!("Invalid coordinate '{}': expected x,y", parts[3]))?;
        let x = x_str
            .parse::<u8>()
            .map_err(|e| format!("Invalid x coordinate '{x_str}': {e}"))?;
        let y = y_str
            .parse::<u8>()
            .map_err(|e| format!("Invalid y coordinate '{y_str}': {e}"))?;
        Some((x, y))
    } else {
        None
    };
    Ok(StashOp::MoveItem {
        from_page,
        item_index,
        to_page,
        pos,
    })
}

fn total_stash_items(stash: &SharedStash) -> usize {
    stash
        .pages
        .iter()
        .map(|p| match &p.body {
            SharedStashPageBody::Items { items, .. } => items.len(),
            _ => 0,
        })
        .sum()
}

fn run_stash_cli(args: &[String]) {
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print_usage();
        return;
    }

    let mut input_file: Option<PathBuf> = None;
    let mut out_file: Option<PathBuf> = None;
    let mut inspect_only = false;
    let mut dry_run = false;
    let mut json_mode = false;
    let mut force_overwrite = false;
    let mut ops: Vec<StashOp> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--inspect" => inspect_only = true,
            "--dry-run" => dry_run = true,
            "--json" => json_mode = true,
            "--force-overwrite" => force_overwrite = true,
            "--out" => {
                out_file = Some(PathBuf::from(take_flag_value(args, &mut i, "--out")));
            }
            "--tab-gold" => {
                let raw = take_flag_value(args, &mut i, "--tab-gold");
                let (p_str, g_str) = parse_pair_colon(raw, "--tab-gold").unwrap_or_else(|e| {
                    eprintln!("{e}");
                    exit(1);
                });
                let page = p_str.parse::<usize>().unwrap_or_else(|e| {
                    eprintln!("Invalid --tab-gold page '{p_str}': {e}");
                    exit(1);
                });
                let gold = g_str.parse::<u32>().unwrap_or_else(|e| {
                    eprintln!("Invalid --tab-gold value '{g_str}': {e}");
                    exit(1);
                });
                ops.push(StashOp::TabGold { page, gold });
            }
            "--move-item" => {
                let raw = take_flag_value(args, &mut i, "--move-item");
                let op = parse_move_item_spec(raw).unwrap_or_else(|e| {
                    eprintln!("{e}");
                    exit(1);
                });
                ops.push(op);
            }
            "--remove-item" => {
                let raw = take_flag_value(args, &mut i, "--remove-item");
                let (p_str, idx_str) =
                    parse_pair_colon(raw, "--remove-item").unwrap_or_else(|e| {
                        eprintln!("{e}");
                        exit(1);
                    });
                let page = p_str.parse::<usize>().unwrap_or_else(|e| {
                    eprintln!("Invalid --remove-item page '{p_str}': {e}");
                    exit(1);
                });
                let item_index = idx_str.parse::<usize>().unwrap_or_else(|e| {
                    eprintln!("Invalid --remove-item index '{idx_str}': {e}");
                    exit(1);
                });
                ops.push(StashOp::RemoveItem { page, item_index });
            }
            "--stack-qty" => {
                let raw = take_flag_value(args, &mut i, "--stack-qty");
                let (code, q_str) = parse_pair_colon(raw, "--stack-qty").unwrap_or_else(|e| {
                    eprintln!("{e}");
                    exit(1);
                });
                let qty = q_str.parse::<u8>().unwrap_or_else(|e| {
                    eprintln!("Invalid --stack-qty value '{q_str}': {e}");
                    exit(1);
                });
                ops.push(StashOp::StackQty {
                    code: code.to_string(),
                    qty,
                });
            }
            other if other.starts_with('-') => {
                eprintln!("Unknown stash option: {other}");
                exit(1);
            }
            other => {
                if input_file.is_some() {
                    eprintln!("Unexpected extra positional argument: {other}");
                    exit(1);
                }
                input_file = Some(PathBuf::from(other));
            }
        }
        i += 1;
    }

    let input_path = match input_file {
        Some(p) => p,
        None => {
            eprintln!("Missing shared stash .d2i file path");
            exit(1);
        }
    };

    let bytes = match fs::read(&input_path) {
        Ok(b) => b,
        Err(err) => {
            eprintln!(
                "Failed to read shared stash file '{}': {err}",
                input_path.display()
            );
            exit(1);
        }
    };

    let huffman = HuffmanTree::new();
    let mut stash = match SharedStash::from_bytes(&bytes, &huffman) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("Failed to parse shared stash: {}", err.error);
            exit(1);
        }
    };

    let mutating = !ops.is_empty() && !inspect_only;
    if inspect_only && !ops.is_empty() {
        eprintln!("Warning: --inspect specified; ignoring mutation options.");
    }

    let target_out_path = if mutating {
        let candidate = out_file.unwrap_or_else(|| default_mutated_d2i_path(&input_path));
        if candidate == input_path && !force_overwrite {
            eprintln!(
                "Refusing to overwrite '{}' in-place without --force-overwrite",
                input_path.display()
            );
            exit(1);
        }
        Some(candidate)
    } else {
        None
    };

    let mut applied_operations = Vec::new();
    if mutating {
        for op in ops {
            let result = match op {
                StashOp::TabGold { page, gold } => stash
                    .set_tab_gold(page, gold)
                    .map(|prev| format!("tab_gold(page={page}: {prev}->{gold})")),
                StashOp::MoveItem {
                    from_page,
                    item_index,
                    to_page,
                    pos,
                } => {
                    let resolved_pos = match pos {
                        Some(p) => Ok(p),
                        None => {
                            let footprint = stash
                                .tab_items(from_page)
                                .and_then(|items| items.get(item_index))
                                .map(|it| item_footprint(&it.code));
                            match footprint {
                                Some((w, h)) => stash
                                    .find_free_slot(to_page, w, h)
                                    .and_then(|opt| {
                                        opt.ok_or_else(|| {
                                            format!("No free {w}x{h} slot on page {to_page}")
                                        })
                                    }),
                                None => Err(format!(
                                    "Item index {item_index} out of bounds on page {from_page}"
                                )),
                            }
                        }
                    };
                    resolved_pos.and_then(|dest| {
                        stash
                            .move_item_between_tabs(from_page, item_index, to_page, Some(dest))
                            .map(|code| {
                                format!(
                                    "move_item({code}: page {from_page}[{item_index}] -> page {to_page}@{},{})",
                                    dest.0, dest.1
                                )
                            })
                    })
                }
                StashOp::RemoveItem { page, item_index } => stash
                    .remove_item(page, item_index)
                    .map(|it| format!("remove_item(page {page}[{item_index}]={})", it.code.trim())),
                StashOp::StackQty { code, qty } => stash
                    .set_advanced_stack_quantity(&code, qty)
                    .map(|prev| format!("stack_qty({code}: {prev}->{qty})")),
            };

            match result {
                Ok(desc) => applied_operations.push(desc),
                Err(err) => {
                    if json_mode {
                        let report = StashCliReport {
                            status: "error".to_string(),
                            mode: "mutate".to_string(),
                            input_file: input_path.display().to_string(),
                            output_file: target_out_path.as_ref().map(|p| p.display().to_string()),
                            dry_run,
                            page_count: stash.pages.len(),
                            total_gold: stash.total_gold(),
                            total_items: total_stash_items(&stash),
                            chronicle_records: stash.chronicle().map_or(0, |c| c.records.len()),
                            epistemic_summary: stash.epistemic_byte_summary(),
                            applied_operations,
                            roundtrip_verified: false,
                            error: Some(err),
                        };
                        println!("{}", serde_json::to_string_pretty(&report).unwrap());
                    } else {
                        eprintln!("Stash mutation error: {err}");
                    }
                    exit(1);
                }
            }
        }
    }

    let (final_stash, roundtrip_verified) = if mutating {
        let mutated_bytes = match stash.to_bytes_semantic(&huffman) {
            Ok(b) => b,
            Err(err) => {
                eprintln!("Failed to semantically serialize shared stash: {err}");
                exit(1);
            }
        };
        let reparsed = match SharedStash::from_bytes(&mutated_bytes, &huffman) {
            Ok(s) => s,
            Err(err) => {
                eprintln!("Corrupted shared stash generated: {}", err.error);
                exit(1);
            }
        };
        if !dry_run {
            let out_path = target_out_path.as_ref().unwrap();
            if let Err(err) = fs::write(out_path, &mutated_bytes) {
                eprintln!(
                    "Failed to write shared stash to '{}': {err}",
                    out_path.display()
                );
                exit(1);
            }
        }
        (reparsed, true)
    } else {
        let verified = stash
            .to_bytes_semantic(&huffman)
            .is_ok_and(|rebuilt| rebuilt == bytes);
        (stash, verified)
    };

    let report = StashCliReport {
        status: "success".to_string(),
        mode: if mutating {
            "mutate".to_string()
        } else {
            "inspect".to_string()
        },
        input_file: input_path.display().to_string(),
        output_file: target_out_path.as_ref().map(|p| p.display().to_string()),
        dry_run,
        page_count: final_stash.pages.len(),
        total_gold: final_stash.total_gold(),
        total_items: total_stash_items(&final_stash),
        chronicle_records: final_stash.chronicle().map_or(0, |c| c.records.len()),
        epistemic_summary: final_stash.epistemic_byte_summary(),
        applied_operations,
        roundtrip_verified,
        error: None,
    };

    if json_mode {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    } else {
        println!(
            "Shared stash {} succeeded: {}",
            report.mode, report.input_file
        );
        println!(
            "  Pages: {}, Gold: {}, Items: {}, Chronicle: {}",
            report.page_count, report.total_gold, report.total_items, report.chronicle_records
        );
        println!(
            "  Epistemic bytes: verified={}, hypothesis={}, opaque={}, total={}",
            report.epistemic_summary.verified_bytes,
            report.epistemic_summary.hypothesis_bytes,
            report.epistemic_summary.opaque_bytes,
            report.epistemic_summary.total_bytes
        );
        println!("  Roundtrip verified: {}", report.roundtrip_verified);
        for op in &report.applied_operations {
            println!("  Op: {op}");
        }
        if let Some(out) = &report.output_file {
            if dry_run {
                println!("  [DRY-RUN] Target output: {out} (no bytes written)");
            } else {
                println!("  Output: {out}");
            }
        }
    }
}

fn take_flag_value<'a>(args: &'a [String], i: &mut usize, flag: &str) -> &'a str {
    *i += 1;
    if *i >= args.len() {
        eprintln!("Missing value for {flag}");
        exit(1);
    }
    args[*i].as_str()
}

fn parse_flag_value<T: std::str::FromStr>(args: &[String], i: &mut usize, flag: &str) -> T
where
    T::Err: std::fmt::Display,
{
    let raw = take_flag_value(args, i, flag);
    match raw.parse::<T>() {
        Ok(val) => val,
        Err(err) => {
            eprintln!("Invalid {flag} parameter '{raw}': {err}");
            exit(1);
        }
    }
}

fn read_json_argument<T: DeserializeOwned>(
    argument: &str,
    label: &str,
    schema: &str,
) -> Result<T, String> {
    let content = if Path::new(argument).is_file() {
        fs::read_to_string(argument)
            .map_err(|err| format!("Failed to read {label} file '{argument}': {err}"))?
    } else {
        argument.to_owned()
    };
    serde_json::from_str(&content)
        .map_err(|err| format!("Failed to parse {label} as {schema} JSON: {err}"))
}

fn apply_manufacture_recipes(
    bytes: &[u8],
    input_path: &Path,
    recipes: &[&str],
) -> Result<Vec<u8>, ValidationErrorResponse> {
    let mut session = EditorSession::from_bytes(bytes, input_path.to_string_lossy()).map_err(|err| {
        ValidationErrorResponse::single(
            "save",
            FieldViolation::new("manufacture_load_failed", err, "Use a readable D2R V3 save."),
        )
    })?;
    for (index, recipe) in recipes.iter().enumerate() {
        let field = format!("manufacture_items[{index}]");
        let spec = read_json_argument::<ManufactureItemSpec>(recipe, "recipe", "ManufactureItemSpec")
            .map_err(|err| {
                ValidationErrorResponse::single(
                    &field,
                    FieldViolation::new("invalid_manufacture_recipe", err, "Provide a recipe file or JSON object."),
                )
            })?;
        let result = session.apply_intent(UiIntent::ManufactureItem {
            spec,
            target_container: ShopSpawnTarget::SpawnInventory,
        });
        if !result.ok {
            let (code, message) = result.rejection.map(|rejection| (rejection.raw_code, rejection.message))
                .unwrap_or_else(|| ("manufacture_rejected".into(), "The editor rejected the recipe.".into()));
            let hint = if code == "no_free_slot" {
                "Free enough inventory space for this recipe."
            } else {
                "Check the recipe against the base item and its supported effects."
            };
            return Err(ValidationErrorResponse::single(field, FieldViolation::new(code, message, hint)));
        }
    }
    session.to_save_bytes().map_err(|err| {
        ValidationErrorResponse::single(
            "save",
            FieldViolation::new("manufacture_export_failed", err, "Use a save with an exportable item stream."),
        )
    })
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("stash") {
        run_stash_cli(&args[2..]);
        return;
    }
    if args.len() < 2 || args.contains(&"-h".to_string()) || args.contains(&"--help".to_string()) {
        print_usage();
        return;
    }

    let mut input_file: Option<PathBuf> = None;
    let mut out_file: Option<PathBuf> = None;
    let mut payload_arg: Option<String> = None;
    let mut manufacture_recipes = Vec::new();
    let mut dry_run = false;
    let mut json_mode = false;
    let mut force_overwrite = false;

    let mut wire_dto = CharacterWireDto::default();
    let mut mutate_character = false;

    let mut wp_dto = WaypointWireDto::default();
    let mut mutate_waypoints = false;

    let mut skill_dto = SkillWireDto::default();
    let mut mutate_skills = false;

    let mut batch_dto = BatchItemWireDto::default();
    let mut mutate_batch = false;

    let mut item_dto = ItemWireDto::default();
    let mut mutate_item = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--dry-run" => dry_run = true,
            "--json" => json_mode = true,
            "--force-overwrite" => force_overwrite = true,
            "--payload" => {
                payload_arg = Some(take_flag_value(&args, &mut i, "--payload").to_string());
            }
            "--manufacture-item" => {
                manufacture_recipes.push(take_flag_value(&args, &mut i, "--manufacture-item"));
            }
            // Waypoints
            "--unlock-all-wps" => {
                wp_dto.unlock_all = true;
                mutate_waypoints = true;
            }
            "--difficulty" => {
                wp_dto.difficulty = Some(parse_flag_value::<u8>(&args, &mut i, "--difficulty"));
                mutate_waypoints = true;
            }
            "--activate-wp" => {
                wp_dto.activate_waypoints.push(take_flag_value(&args, &mut i, "--activate-wp").to_string());
                mutate_waypoints = true;
            }
            // Skills & Respec
            "--skill" => {
                let raw = take_flag_value(&args, &mut i, "--skill");
                match raw.parse::<SkillOpWireDto>() {
                    Ok(op_dto) => {
                        skill_dto.skills.push(op_dto);
                        mutate_skills = true;
                    }
                    Err(err) => {
                        eprintln!("Invalid --skill parameter: {}", err);
                        exit(1);
                    }
                }
            }
            "--skill-points" => {
                skill_dto.skill_points = Some(parse_flag_value::<NumericOp<u8>>(&args, &mut i, "--skill-points"));
                mutate_skills = true;
            }
            "--respec" => {
                skill_dto.respec = Some(true);
                mutate_skills = true;
            }
            // Batch Item Operations
            "--repair-all" => {
                batch_dto.repair_all = Some(true);
                mutate_batch = true;
            }
            "--identify-all" => {
                batch_dto.identify_all = Some(true);
                mutate_batch = true;
            }
            "--socket-all" => {
                batch_dto.socket_all = Some(parse_flag_value::<u8>(&args, &mut i, "--socket-all"));
                mutate_batch = true;
            }
            // Single Item Operations
            "--item-index" => {
                item_dto.target.index = Some(parse_flag_value::<usize>(&args, &mut i, "--item-index"));
                mutate_item = true;
            }
            "--item-code" => {
                item_dto.target.code = Some(take_flag_value(&args, &mut i, "--item-code").to_string());
                mutate_item = true;
            }
            "--item-slot" => {
                item_dto.target.slot = Some(take_flag_value(&args, &mut i, "--item-slot").to_string());
                mutate_item = true;
            }
            "--item-defense" => {
                item_dto.defense = Some(parse_flag_value::<NumericOp<u32>>(&args, &mut i, "--item-defense"));
                mutate_item = true;
            }
            "--item-durability" => {
                item_dto.durability = Some(parse_flag_value::<NumericOp<u32>>(&args, &mut i, "--item-durability"));
                mutate_item = true;
            }
            "--item-max-durability" => {
                item_dto.max_durability = Some(parse_flag_value::<NumericOp<u32>>(&args, &mut i, "--item-max-durability"));
                mutate_item = true;
            }
            "--item-quantity" => {
                item_dto.quantity = Some(parse_flag_value::<NumericOp<u32>>(&args, &mut i, "--item-quantity"));
                mutate_item = true;
            }
            "--item-sockets" => {
                item_dto.sockets = Some(parse_flag_value::<u8>(&args, &mut i, "--item-sockets"));
                mutate_item = true;
            }
            "--item-ethereal" => {
                item_dto.is_ethereal = Some(parse_flag_value::<bool>(&args, &mut i, "--item-ethereal"));
                mutate_item = true;
            }
            "--item-identified" => {
                item_dto.is_identified = Some(parse_flag_value::<bool>(&args, &mut i, "--item-identified"));
                mutate_item = true;
            }
            "--item-ed" | "--item-enhanced-damage" => {
                item_dto.enhanced_damage = Some(parse_flag_value::<NumericOp<i32>>(&args, &mut i, "--item-ed"));
                mutate_item = true;
            }
            "--item-min-damage" => {
                item_dto.min_damage = Some(parse_flag_value::<NumericOp<i32>>(&args, &mut i, "--item-min-damage"));
                mutate_item = true;
            }
            "--item-max-damage" => {
                item_dto.max_damage = Some(parse_flag_value::<NumericOp<i32>>(&args, &mut i, "--item-max-damage"));
                mutate_item = true;
            }
            "--item-rep-dur" | "--item-replenish-durability" => {
                item_dto.replenish_durability = Some(parse_flag_value::<NumericOp<i32>>(&args, &mut i, "--item-rep-dur"));
                mutate_item = true;
            }
            "--item-rep-quant" | "--item-replenish-quantity" => {
                item_dto.replenish_quantity = Some(parse_flag_value::<NumericOp<i32>>(&args, &mut i, "--item-rep-quant"));
                mutate_item = true;
            }
            "--item-indestructible" => {
                item_dto.is_indestructible = Some(parse_flag_value::<bool>(&args, &mut i, "--item-indestructible"));
                mutate_item = true;
            }
            "--item-stat" => {
                let raw = take_flag_value(&args, &mut i, "--item-stat");
                match raw.parse::<ItemStatOpWireDto>() {
                    Ok(op_dto) => {
                        item_dto.stats.push(op_dto);
                        mutate_item = true;
                    }
                    Err(err) => {
                        eprintln!("Invalid --item-stat parameter: {}", err);
                        exit(1);
                    }
                }
            }
            "--item-stat-key" => {
                item_dto.keyed_stats.push(parse_flag_value::<KeyedItemStatOpWireDto>(
                    &args, &mut i, "--item-stat-key",
                ));
                mutate_item = true;
            }
            "--out" => {
                out_file = Some(PathBuf::from(take_flag_value(&args, &mut i, "--out")));
            }
            "--name" => {
                wire_dto.name = Some(take_flag_value(&args, &mut i, "--name").to_string());
                mutate_character = true;
            }
            "--level" => {
                wire_dto.level = Some(parse_flag_value::<NumericOp<u8>>(&args, &mut i, "--level"));
                mutate_character = true;
            }
            "--experience" => {
                wire_dto.experience = Some(parse_flag_value::<NumericOp<u32>>(&args, &mut i, "--experience"));
                mutate_character = true;
            }
            "--strength" => {
                wire_dto.strength = Some(parse_flag_value::<NumericOp<u32>>(&args, &mut i, "--strength"));
                mutate_character = true;
            }
            "--dexterity" => {
                wire_dto.dexterity = Some(parse_flag_value::<NumericOp<u32>>(&args, &mut i, "--dexterity"));
                mutate_character = true;
            }
            "--vitality" => {
                wire_dto.vitality = Some(parse_flag_value::<NumericOp<u32>>(&args, &mut i, "--vitality"));
                mutate_character = true;
            }
            "--energy" => {
                wire_dto.energy = Some(parse_flag_value::<NumericOp<u32>>(&args, &mut i, "--energy"));
                mutate_character = true;
            }
            "--stat-points" => {
                wire_dto.stat_points = Some(parse_flag_value::<NumericOp<u32>>(&args, &mut i, "--stat-points"));
                mutate_character = true;
            }
            "--gold-stash" => {
                wire_dto.gold_stash = Some(parse_flag_value::<NumericOp<u32>>(&args, &mut i, "--gold-stash"));
                mutate_character = true;
            }
            "--gold-char" => {
                wire_dto.gold_character = Some(parse_flag_value::<NumericOp<u32>>(&args, &mut i, "--gold-char"));
                mutate_character = true;
            }
            arg if !arg.starts_with("--") && input_file.is_none() => {
                input_file = Some(PathBuf::from(arg));
            }
            other => {
                eprintln!("Unknown argument: {}", other);
                exit(1);
            }
        }
        i += 1;
    }

    let input_path = match input_file {
        Some(p) => p,
        None => {
            eprintln!("Error: input save file path is required");
            exit(1);
        }
    };

    let target_out_path = match out_file {
        Some(p) => p,
        None => {
            // Default: generate a safe non-destructive output path to protect original files
            let stem = input_path.file_stem().and_then(|s| s.to_str()).unwrap_or("save");
            let parent = input_path.parent().unwrap_or_else(|| Path::new("."));
            parent.join(format!("{}.mutated.d2s", stem))
        }
    };

    if target_out_path == input_path && !force_overwrite && !dry_run {
        eprintln!(
            "Error: Target output path is identical to input path ('{}').\n\
            To protect version-controlled original saves, specify an output file via --out <path>,\n\
            or explicitly pass --force-overwrite to modify the file in-place.",
            input_path.display()
        );
        exit(1);
    }

    // 1. Build root SaveMutationDto from payload and/or CLI flags
    let mut root_dto = if let Some(ref payload) = payload_arg {
        read_json_argument::<SaveMutationDto>(payload, "payload", "SaveMutationDto").unwrap_or_else(|e| {
            eprintln!("{e}");
            exit(1);
        })
    } else {
        SaveMutationDto::default()
    };

    // Merge CLI flags field-by-field into root_dto (CLI overrides augment payload sections).
    if mutate_character {
        let target = root_dto.character.get_or_insert_with(CharacterWireDto::default);
        if wire_dto.name.is_some() {
            target.name = wire_dto.name;
        }
        if wire_dto.level.is_some() {
            target.level = wire_dto.level;
        }
        if wire_dto.experience.is_some() {
            target.experience = wire_dto.experience;
        }
        if wire_dto.strength.is_some() {
            target.strength = wire_dto.strength;
        }
        if wire_dto.dexterity.is_some() {
            target.dexterity = wire_dto.dexterity;
        }
        if wire_dto.vitality.is_some() {
            target.vitality = wire_dto.vitality;
        }
        if wire_dto.energy.is_some() {
            target.energy = wire_dto.energy;
        }
        if wire_dto.stat_points.is_some() {
            target.stat_points = wire_dto.stat_points;
        }
        if wire_dto.gold_character.is_some() {
            target.gold_character = wire_dto.gold_character;
        }
        if wire_dto.gold_stash.is_some() {
            target.gold_stash = wire_dto.gold_stash;
        }
    }
    if mutate_waypoints {
        let target = root_dto.waypoints.get_or_insert_with(WaypointWireDto::default);
        if wp_dto.unlock_all {
            target.unlock_all = true;
        }
        if wp_dto.difficulty.is_some() {
            target.difficulty = wp_dto.difficulty;
        }
        target.activate_waypoints.extend(wp_dto.activate_waypoints);
    }
    if mutate_skills {
        let target = root_dto.skills.get_or_insert_with(SkillWireDto::default);
        target.skills.extend(skill_dto.skills);
        if skill_dto.skill_points.is_some() {
            target.skill_points = skill_dto.skill_points;
        }
        if skill_dto.respec.is_some() {
            target.respec = skill_dto.respec;
        }
    }
    if mutate_batch {
        let target = root_dto.batch_items.get_or_insert_with(BatchItemWireDto::default);
        if batch_dto.repair_all.is_some() {
            target.repair_all = batch_dto.repair_all;
        }
        if batch_dto.identify_all.is_some() {
            target.identify_all = batch_dto.identify_all;
        }
        if batch_dto.socket_all.is_some() {
            target.socket_all = batch_dto.socket_all;
        }
    }
    if mutate_item {
        root_dto.items.push(item_dto);
    }

    // 2. Read source save file
    let save_bytes = match fs::read(&input_path) {
        Ok(b) => b,
        Err(err) => {
            eprintln!("Failed to read input file '{}': {}", input_path.display(), err);
            exit(1);
        }
    };

    let huffman = HuffmanTree::new();

    // 3. Validate root SaveMutationDto across all domains simultaneously
    let validated_contract = match SaveMutationValidator::validate(&root_dto, &save_bytes, &huffman) {
        Ok(c) => c,
        Err(err_resp) => {
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&err_resp).unwrap());
            } else {
                eprintln!("Validation error (HTTP 422): {}", err_resp.message);
                for (field, violations) in &err_resp.errors {
                    for v in violations {
                        eprintln!("  - [{}]: {} ({})", field, v.message, v.hint);
                    }
                }
            }
            exit(1);
        }
    };

    // 4. Apply mutations atomically via SaveMutationPipeline
    let mutated_bytes = match SaveMutationPipeline::execute(&save_bytes, &validated_contract, &huffman) {
        Ok(b) => b,
        Err(err_resp) => {
            if json_mode {
                println!("{}", serde_json::to_string_pretty(&err_resp).unwrap());
            } else {
                eprintln!("Pipeline execution error: {}", err_resp.message);
                for (field, violations) in &err_resp.errors {
                    for v in violations {
                        eprintln!("  - [{}]: {}", field, v.message);
                    }
                }
            }
            exit(1);
        }
    };

    let mutated_bytes = if manufacture_recipes.is_empty() {
        mutated_bytes
    } else {
        match apply_manufacture_recipes(&mutated_bytes, &input_path, &manufacture_recipes) {
            Ok(bytes) => bytes,
            Err(response) => {
                if json_mode {
                    println!("{}", serde_json::to_string_pretty(&response).unwrap());
                } else {
                    for (field, violations) in response.errors {
                        for violation in violations {
                            eprintln!("Manufacture error [{field}]: {} ({})", violation.message, violation.hint);
                        }
                    }
                }
                exit(1);
            }
        }
    };

    // 5. Parse modified save for reporting and verification
    let modified_save = match Save::from_bytes(&mutated_bytes) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("Corrupted save generated: {}", err);
            exit(1);
        }
    };

    // 6. Write to output if not in dry-run mode
    if !dry_run {
        if let Err(err) = fs::write(&target_out_path, &mutated_bytes) {
            eprintln!("Failed to write mutated save to '{}': {}", target_out_path.display(), err);
            exit(1);
        }
    }

    // 7. Output report
    if json_mode {
        let map = d2r_core::save::map_core_sections(&mutated_bytes).ok();
        let attrs = map.and_then(|m| d2r_core::domain::stats::AttributeSection::parse(&mutated_bytes, m.gf_pos, m.if_pos).ok());
        let version = u32::from_le_bytes(mutated_bytes[4..8].try_into().unwrap_or([0; 4]));
        let is_alpha = version == 105;

        let final_str = attrs.as_ref().and_then(|a| a.actual_value(0, is_alpha)).map(|v| v as u32);
        let final_dex = attrs.as_ref().and_then(|a| a.actual_value(2, is_alpha)).map(|v| v as u32);
        let final_vit = attrs.as_ref().and_then(|a| a.actual_value(3, is_alpha)).map(|v| v as u32);
        let final_enr = attrs.as_ref().and_then(|a| a.actual_value(1, is_alpha)).map(|v| v as u32);
        let final_pts = attrs.as_ref().and_then(|a| a.actual_value(4, is_alpha)).map(|v| v as u32);
        let final_gold_stash = attrs.as_ref().and_then(|a| a.actual_value(15, is_alpha)).map(|v| v as u32);

        let report = MutationCliReport {
            status: "success".to_string(),
            input_file: input_path.display().to_string(),
            output_file: Some(target_out_path.display().to_string()),
            dry_run,
            character_name: Some(modified_save.header.char_name),
            character_level: Some(modified_save.header.char_level),
            strength: final_str,
            dexterity: final_dex,
            vitality: final_vit,
            energy: final_enr,
            stat_points: final_pts,
            gold_stash: final_gold_stash,
            waypoints_unlocked: if mutate_waypoints || root_dto.waypoints.is_some() { Some(true) } else { None },
            skills_mutated: if mutate_skills || root_dto.skills.is_some() { Some(true) } else { None },
            respec_applied: root_dto.skills.as_ref().map(|s| s.respec.unwrap_or(false)),
            item_mutated: if mutate_item || !root_dto.items.is_empty() || !manufacture_recipes.is_empty() { Some(true) } else { None },
            manufactured_items: (!manufacture_recipes.is_empty()).then_some(manufacture_recipes.len()),
            batch_operations: root_dto.batch_items.as_ref().map(|b| {
                let mut ops = Vec::new();
                if b.repair_all.unwrap_or(false) { ops.push("repair_all".to_string()); }
                if b.identify_all.unwrap_or(false) { ops.push("identify_all".to_string()); }
                if let Some(sock) = b.socket_all { ops.push(format!("socket_all({})", sock)); }
                ops
            }),
            new_checksum: Some(format!("{:#010X}", modified_save.header.checksum)),
            error: None,
        };
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    } else {
        println!("Mutation successfully applied!");
        println!("  File: {}", target_out_path.display());
        println!("  Name: {}", modified_save.header.char_name);
        println!("  Level: {}", modified_save.header.char_level);
        println!("  Checksum: {:#010X}", modified_save.header.checksum);
        if dry_run {
            println!("  [DRY-RUN] No bytes written to disk.");
        }
    }
}
