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
"#
    );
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
