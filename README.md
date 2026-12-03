# Ortho Editor — d2r-core

A bit-level save file engine for Diablo II: Resurrected, powering **Ortho Editor**. It parses, validates, and rewrites `.d2s` saves for the modern DLC track and Alpha v105 while preserving data it cannot yet interpret.

[Overview](#overview) · [Capabilities](#capabilities) · [Architecture](#architecture) · [Getting Started](#getting-started) · [Methodology](#methodology) · [Tooling](#tooling) · [Transparency & Data Boundary](#transparency--data-boundary) · [License](#license)

## Overview

Diablo II saves are variable-width bitstreams with no field delimiters. `d2r-core` is the core engine for **Ortho Editor**, reconstructing them into typed domain models (character, skills, progression, items) and writing them back with integrity checks, so that parsing results can be inspected, verified, and edited safely.

![Ortho Editor — Stash, Equipped Gear, Inventory, Item Shop & Mercenary Station](./docs/images/items.png)
*Ortho Editor workspace (`frontend/`) showing Stash, Equipped Gear, Inventory, Utility Dock, Item Shop, and Mercenary Station in SVG item mode.*

## Compatibility & Status

- **Modern/DLC Track**: Includes support for the current DLC-oriented spec track used by this repository.
- **Retro-Archaeology**: Includes Alpha v105 (`0x69` / 105) save parsing and forensic bitstream reconstruction.
- **State**: Core parsing, verification tooling, and the Ortho Editor UI are in place; the project is now in a polishing phase.
- **Parsing**: `.d2s` saves in the D2R V3, Alpha v105 (`0x69`), and legacy dialects.
- **Export**: Binary `.d2s` export currently supports save version 105 only; other versions open read-only.
- **Shared Stash**: The `Shared 1-3` tabs are preview placeholders; standalone `.d2i` editing is not wired into the editor yet (CLI tools only).

## Capabilities

> The screenshot above is captured from the Ortho Editor Elm front end (`frontend/`). In SVG mode it prefers vector item art and falls back to local item images or text when none is available; no game assets are distributed.

### Character Status Editing

Modify core character attributes and skills with full integrity validation.

- **Level & Experience**: Patch character level (1-99) and synchronize header/stat values.
- **Attributes**: Surgical modification of Strength, Dexterity, Vitality, Energy, and Stat points, with Legit/Free modes.
- **Skills**: Edit skill points on a class skill tree with prerequisite, synergy, and damage breakdowns.
- **Mercenary**: Edit mercenary act, subtype, name, level, and gear, with staging for replaced items.
- **Integrity**: Automatically updates file sizes and recalculates the checksum after any change.

### Inventory & Item Editing

A comprehensive suite for managing items and storage.

- **Inventory Mapping**: Classify and map items across Inventory, Personal Stash, Horadric Cube, Belt, and Equipment (including weapon swap).
- **Item Shop & Forge**: Spawn, reroll, and dispose items; the Item Forge Studio edits quality, affixes, sockets, and stats.
- **Item Modification**: Modify item flags (Ethereal, Socketed, Personalize), IDs, and raw bit-properties.
- **Socketing Engine**: Manage socketed items and their children with recursive bitstream reconstruction.
- **Huffman Engine**: Full support for original Huffman compression of item codes.

### Progression & World Editing

Unlock world features and progression markers.

- **Waypoints**: Activate or deactivate waypoints across all acts and difficulties (Normal, NM, Hell).
- **Quests**: Modify quest completion flags and semantic triggers (e.g., unlocking the Act 3 Durance gate), with marquee painting.
- **NPC Status**: Track and modify NPC interaction flags and world state markers.

### Editor Experience

- Rust-backed Undo/Redo, keyboard shortcuts, Dark/Light themes, SVG/Text item views, and English/Korean localization.

### Core Parsing & Reconstruction

Standalone features that do not require external game data assets.

- **Save Integrity**: Validate magic numbers, update file sizes, and recalculate the 32-bit rolling checksum.
- **Bitstream Engine**: Advanced bit-level reading/writing for variable-width Diablo II bitstreams.
- **Section Splicing**: Dynamically rebuild save sections (`gf`, `if`, `JM`) while preserving unknown data anchors.

### Data-Integrated Features (Requires `d2r-data`)

These features use data schemas and models designed to interface with the sibling `d2r-data` module to provide semantic context.

> [!NOTE]
> To strictly respect intellectual property and protect proprietary game assets, the actual game data tables (`d2r-data`) are **not publicly distributed**. This project provides only the structural schemas, Rust structs, and data gateway interfaces. To utilize semantic features, users must supply and populate the private game values into these structures locally.

- **Human-Readable Names**: Resolve internal codes and affix IDs to localized strings.
- **Advanced Stat Resolution**: Interpret complex item properties using game-specific cost tables.
- **Legitimacy Verification**: Validate item base stats, runeword eligibility, and level requirements.

## Architecture

- **Rust-as-Store + Elm**: `src/projection/` (`EditorSession`, `UiIntent`, `SessionView`) holds all state; `gen_elm_protocol` generates `frontend/src/Generated/Protocol.elm`, and the Elm front end in `frontend/` only renders and dispatches intents.
- **Hosts**: A browser host (`d2save_dashboard_server`, served at `/elm`) and a Tauri-shaped stdio JSON-lines bridge (`ortho_host_bridge`).
- **CLI**: `ortho` applies contract-validated mutations; see [docs/api/MUTATION_API.md](docs/api/MUTATION_API.md).

## Getting Started

```bash
# Build the Elm UI and start the local web editor at http://127.0.0.1:8765/elm
cd frontend && npm install && npm run build:main
cd .. && cargo run --bin d2save_dashboard_server

# Regenerate the Elm protocol and run the frontend tests
cargo run --bin gen_elm_protocol
cd frontend && npm test
```

## Methodology

Where the format is undocumented, parsing rules are established through reverse-engineering practice and then enforced by verification, not assumed.

1. **Constraint-based tiling**: Property lists are decoded as a search over candidate field widths that must land exactly on the list terminator, rather than by guessing lengths.
2. **Sequence alignment**: Mutated and reference item bitstreams are aligned to locate desynchronization points and infer unknown field widths.
3. **Domain invariants**: Results only count as valid when they satisfy in-game rules (for example, equipped items must be identified), which filters out structurally plausible but impossible parses.
4. **Non-destructive isolation**: Bits that cannot be interpreted are preserved in opaque segments with a recorded reason, keeping round-trips bit-exact instead of discarding data.

## Tooling

Verification and forensic CLI binaries are indexed in [NAVIGATOR.md](NAVIGATOR.md).

## Transparency & Data Boundary

This project enforces a strict **Data Boundary** between the parsing engine's structural logic and the game's proprietary content.

1.  **Structural Disclosure (The Schema)**: We expose the **Rust structs and parsing logic** to prove the engine's integrity and ensure "No Malice." By revealing the *format* of the data, we provide full transparency into how the editor operates without distributing the *content*.
2.  **No Obligation for Data Content**: This repository provides the "vessel" (the code), but is under no obligation to disclose, and does not provide, the actual internal game data or extracted tables. Actual game values are treated as external dependencies to be handled privately by the user.

This approach ensures that while the technical mechanics are open for research and verification, the proprietary assets of the game creators are strictly respected and excluded from the public domain.

## License

This project is licensed under the **PolyForm Noncommercial License 1.0.0**. This means the software is free for personal and noncommercial use, but commercial use is strictly prohibited.

**Rationale**: This noncommercial restriction is established to prevent unauthorized commercial exploitation of reverse-engineered game data structures and to ensure the project remains a tool for research and personal use only.

See the [LICENSE](LICENSE) file for the full license text and [NOTICE](NOTICE) for trademark disclaimers.

### Disclaimer

This project is not affiliated with, authorized by, or endorsed by Blizzard Entertainment. Diablo II: Resurrected is a trademark of Blizzard Entertainment. This repository contains only original source code for the parsing engine and does not distribute any copyrighted game assets.
