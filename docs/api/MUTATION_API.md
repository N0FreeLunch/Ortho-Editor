# Ortho Editor Mutation API Specification

This document provides the authoritative reference for all payload structures, operations, and validation rules supported by the Ortho Editor mutation pipeline.

## 1. Top-Level Payload: `SaveMutationDto`

The top-level payload unites multiple mutation domains into a single atomic transaction.

```json
{
  "character": { ... },
  "waypoints": { ... },
  "skills": { ... },
  "items": [ ... ],
  "batch_items": { ... }
}
```

### Fields

| Field | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `character` | [`CharacterWireDto`](#2-character-mutations-characterwiredto) | No | Level, base attributes, experience, and gold. |
| `waypoints` | [`WaypointWireDto`](#3-waypoint-mutations-waypointwiredto) | No | Difficulty and waypoint activation. |
| `skills` | [`SkillWireDto`](#4-skill-mutations-skillwiredto) | No | Skill points, individual skill allocations, and full respec. |
| `items` | Array of [`ItemWireDto`](#5-item-mutations-itemwiredto) | No | Targeted item modifications (defense, sockets, durability, stats). |
| `batch_items` | [`BatchItemWireDto`](#6-batch-item-operations-batchitemwiredto) | No | Bulk inventory convenience operations (repair all, identify all). |

---

## 2. Numeric Mutation Operators (`NumericOp<T>`)

Most numeric fields accept a flexible `NumericOp` object or CLI shorthand:

| JSON Syntax | Shorthand | Operation | Behavior |
| :--- | :--- | :--- | :--- |
| `{"op": "Set", "value": 90}` | `=90` or `90` | Absolute Assignment | Directly sets the value to 90. |
| `{"op": "Add", "value": 5}` | `+5` | Relative Addition | Increments the current value by 5. |
| `{"op": "Sub", "value": 10}` | `-10` | Relative Subtraction | Decrements the current value by 10. |

All operations are validated against domain boundaries and underflow/overflow rules prior to execution.

---

## 3. Character Mutations: `CharacterWireDto`

Modifies character attributes, stats, and progression.

```json
{
  "name": "Aragorn",
  "level": { "op": "Set", "value": 99 },
  "strength": { "op": "Add", "value": 50 },
  "dexterity": { "op": "Set", "value": 200 },
  "vitality": { "op": "Set", "value": 400 },
  "energy": { "op": "Set", "value": 50 },
  "stat_points": { "op": "Set", "value": 0 },
  "gold_character": { "op": "Set", "value": 1000000 },
  "gold_stash": { "op": "Set", "value": 2500000 }
}
```

### Constraints
- `name`: 2 to 15 characters, alphanumeric.
- `level`: 1 to 99.
- `strength`, `dexterity`, `vitality`, `energy`: 1 to 1023.
- `gold_character`: 0 to `level * 10,000`.
- `gold_stash`: 0 to 2,500,000.

---

## 4. Item Mutations: `ItemWireDto`

Modifies individual items identified by slot, code, or index.

```json
{
  "target": {
    "slot": "head"
  },
  "defense": { "op": "Set", "value": 500 },
  "durability": { "op": "Set", "value": 100 },
  "max_durability": { "op": "Set", "value": 100 },
  "sockets": 2,
  "is_ethereal": false,
  "is_identified": true,
  "is_indestructible": false,
  "stats": [
    { "stat_id": 127, "op": { "op": "Add", "value": 1 } }
  ]
}
```

### Target Selection (`ItemTarget`)
- `slot`: Semantic equipment slot (`"head"`, `"neck"`, `"torso"`, `"right_arm"`, `"left_arm"`, `"right_ring"`, `"left_ring"`, `"belt"`, `"feet"`, `"gloves"`).
- `code`: 3-letter item code (e.g. `"amu"`, `"rin"`, `"wa2"`, `"xrs"`).
- `index`: 0-based index in player item stream.

### Parameterized property values

Use `keyed_stats` to change a uniquely identified, writable primary property on an identified V3 item. Each entry selects the existing `(stat_id, param)` pair. The values follow the saved field bounds. Repeated operations see the previous operation on the same key and run after the named and ID-only stats.

For example, `--item-index 17 --item-stat-key 107:245:-1` decrements the row for skill `245`. The equivalent item payload is:

```json
{
  "target": { "index": 17 },
  "keyed_stats": [
    { "stat_id": 107, "param": 245, "op": { "op": "Sub", "value": 1 } }
  ]
}
```

### Boundary Rules
- `sockets`: Must not exceed the item type's maximum allowed sockets (`max_sockets`).
- `is_indestructible`: If true, durability values cannot be modified to contradictory values.

---

## 5. Batch Item Operations: `BatchItemWireDto`

Performs bulk convenience operations across player items.

```json
{
  "repair_all": true,
  "identify_all": true,
  "socket_all": 6
}
```

- `repair_all`: Restores durability to maximum on all repairable items.
- `identify_all`: Sets identified flag on all unidentified items.
- `socket_all`: Sockets all unsocketed items up to their base item maximum (or capped at count).

---

## 6. Skill Mutations: `SkillWireDto`

```json
{
  "respec": false,
  "skill_points": { "op": "Set", "value": 5 },
  "skills": [
    { "skill_id": 54, "op": { "op": "Set", "value": 20 } }
  ]
}
```

- `respec`: If `true`, resets all allocated skills to 0 and refunds spent points to `skill_points`.
- `skills`: Class-specific skill level modifications (0..=20).

---

## 7. Waypoint Mutations: `WaypointWireDto`

```json
{
  "difficulty": 0,
  "unlock_all": true,
  "activate_waypoints": ["Act 1 - Town", "Act 2 - Town"]
}
```

- `difficulty`: 0 = Normal, 1 = Nightmare, 2 = Hell. If omitted, applies to all difficulties.
- `unlock_all`: Unlocks all 39 game waypoints in the target difficulty.

---

## 8. Validation & Error Handling (RFC 7807 Problem Details)

When a mutation payload violates domain boundaries or invariants, the system rejects the transaction and emits a 422 Unprocessable Entity `ValidationErrorResponse`:

```json
{
  "status": "error",
  "code": 422,
  "message": "Validation failed for 1 field(s).",
  "errors": {
    "level": [
      {
        "code": "invalid_range",
        "message": "Character level 105 is outside the allowable range.",
        "hint": "Level must be an integer between 1 and 99.",
        "rejected_value": 105,
        "constraint": {
          "min": 1,
          "max": 99
        }
      }
    ]
  }
}
```
---

## 9. CLI Item Manufacturing

Pass a source-free `ManufactureItemSpec` as a recipe file or inline JSON. This is the same recipe used by the editor's `ManufactureItem` intent.

```json
{
  "code": "amu",
  "kind": { "ManufactureMagic": { "prefix_id": 570, "suffix_id": 313 } },
  "roll": "RollMaximum",
  "item_level": 85
}
```

```text
ortho save.d2s --manufacture-item recipe.json --out crafted.d2s --json
```

Repeat the flag to apply recipes in order after the regular save mutations. The CLI places items in the persistent player inventory of a D2R V3 save. Use `--dry-run` to evaluate placement and export without writing a file. A failed recipe returns a 422 error under `manufacture_items[index]` and prevents all output writes. Successful JSON reports include `manufactured_items`.

Extended items accept the optional `graphics` integer. For example, `"graphics": 0` stores a present graphic index of zero. Missing or null leaves generation to the existing recipe. The checked V3 writer validates the saved field width. Compact items reject an explicit graphic index.

Unique templates accept `"roll": {"RollUnique": {"values": [[1, 40], [2, 15], [3, 15], [4, 30], [5, 10], [6, 10], [7, 161]]}}`. This example selects every source modifier slot for Coldkill (Unique template 129). Provide each modifier slot exactly once, including fixed values. The template encoder rejects missing, duplicate, out-of-range or inconsistent values before insertion. Other optional generated sources use their minimum rolls with this policy.

For selected Magic, Rare or Crafted affixes, use `"roll": {"RollAffixes": {"maximum": false, "slots": [{"slot": 0, "values": [[1, 27]]}]}}` to choose a source modifier value. Each entry contains an affix slot and all of that affix's source modifier slot/value pairs in values. Magic uses prefix slot 0 and suffix slot 1. Rare and Crafted alternate prefix slots 0/2/4 and suffix slots 1/3/5 in recipe order. Unlisted affixes and template effects use the minimum when `maximum` is false and the maximum when true. Duplicate or unselected slots, incomplete modifier lists and values outside source bounds are rejected before insertion.

Set templates accept `"roll": {"RollSet": {"primary": [[1,15],[2,15]], "bonuses": [[[1,22]],[[1,25]],[],[],[]]}}`. This example creates Set template 0 with independently selected mana 22 and poison resistance 25. Supply exactly five bonus lists in source group order 1 through 5; use an empty list only for an empty source group. Each primary or bonus list contains every source modifier slot/value pair exactly once, including fixed values. Existing template validation rejects missing, duplicate, unknown or out-of-range selections before insertion. This policy requires Set quality. It does not supply missing source operands; ambiguous templates retain their explicit source rejection.

Runeword templates accept `"roll": {"RollRuneword": {"values": [[1, 5], [2, 77], [3, 15], [4, 50], [5, 1]]}}`. This example selects every source modifier slot for Cure (Runeword template 176) with interior rolls 77 and 50. Provide each modifier slot exactly once, including fixed values. Existing Runeword validation rejects missing, duplicate, unknown, out-of-range values, wrong quality, ineligible hosts, and unmapped saved IDs before insertion.

Crafted recipes accept `"roll": {"RollCrafted": {"fixed": [[1, 2], [2, 15], [3, 4]], "maximum": false, "slots": [{"slot": 0, "values": [[1, 27]]}]}}`. `fixed` selects every source modifier slot/value pair for the Crafted recipe's fixed effects, while `slots` selects per-affix rolls (`0`/`2`/`4` prefixes and `1`/`3`/`5` suffixes) with unlisted affixes falling back to `maximum`. Existing validation rejects wrong quality, duplicate or unauthored affix slots, incomplete modifier lists, and out-of-range rolls before insertion.

Superior items accept `"roll": {"RollSuperior": {"values": [[1, 13], [2, 12]]}}`. Supply every modifier slot for the selected Superior subtype (`0..=7`, matching 1 or 2 slots in `QUALITY_ITEMS`). Existing Superior validation rejects wrong quality, inapplicable equipment categories, missing or extra slots, and out-of-range values before insertion.
