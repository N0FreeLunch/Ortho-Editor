module FrontendTests exposing (suite)

import Component.CharacterPanel as CharacterPanel
import Component.Containers.Forge.Affixes as ForgeAffixes
import Component.Containers.Shared as ContainersShared
import Component.Workspace as Workspace
import Domain.I18n as I18n exposing (DisplayLanguageMode(..), LocaleCode(..))
import Expect
import Generated.Protocol as Protocol
    exposing
        ( ContainerKind(..)
        , DifficultyMode(..)
        , EditMode(..)
        , ItemEditPolicy(..)
        , ItemQualityKind(..)
        , uiIntentEncoder
        )
import Html.Attributes
import Json.Decode
import Json.Encode
import State.ItemForge as ForgeState exposing (UnidentifyConfirmMode(..))
import State.Progression as ProgressionState exposing (DragKind(..), PaintMode(..))
import State.Spatial as SpatialState exposing (ItemViewMode(..))
import State.UiState exposing (ViewTab(..))
import Test exposing (Test, describe, test)
import Test.Html.Event as Event
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Update exposing (Model, Msg(..), OutMsg(..))


sampleSessionJson : String
sampleSessionJson =
    """
    {
      "ok": true,
      "session": {
        "fixture_label": "TESTDRUID_Quest3_AnyaRescued.d2s",
        "save_version": 105,
        "export_supported": true,
        "export_unsupported_reason": null,
        "item_dialect": "d2r-v3",
        "char_name": "TESTDRUID",
        "char_class": "Druid",
        "char_level": 31,
        "experience": 6105692,
        "original_experience": 6105692,
        "original_level": 31,
        "is_expansion": true,
        "res_difficulty": "Normal",
        "skill_mode": "Legit",
        "stat_mode": "Legit",
        "revision": 1,
        "dirty": false,
        "schema": {
          "name_min_len": 2,
          "name_max_len": 15,
          "level_min": 1,
          "level_max": 99,
          "stat_min": 1,
          "stat_max": 1023,
          "stat_points_min": 0,
          "stat_points_max": 1023,
          "gold_character_max": 310000,
          "gold_stash_max": 2500000,
          "class_base_str": 15,
          "class_base_dex": 20,
          "class_base_vit": 25,
          "class_base_ene": 20,
          "item_defense_max": 2037,
          "item_quantity_max": 511,
          "skill_legit_max": 20,
          "skill_free_max": 20,
          "xp_thresholds": []
        },
        "stats": {
          "strength_base": 60, "strength_bonus": 18,
          "dexterity_base": 20, "dexterity_bonus": 2,
          "vitality_base": 60, "vitality_bonus": 0,
          "energy_base": 20, "energy_bonus": 18,
          "life": 190, "max_life": 230,
          "mana": 80, "max_mana": 126,
          "stamina": 149, "max_stamina": 190,
          "unspent_stat_points": 75,
          "unspent_skill_points": 1,
          "gold_inventory": 229492,
          "gold_stash": 281974,
          "active_skill_count": 11,
          "fcr": 20,
          "fhr": 30,
          "frw": 25,
          "ias": 15,
          "magic_find": 55,
          "all_skills_bonus": 2,
          "stat_points_rule_cap": 155,
          "stat_points_invested": 80,
          "life_pure": 170,
          "life_bonus": 60,
          "mana_pure": 80,
          "mana_bonus": 46,
          "stamina_pure": 149,
          "stamina_bonus": 41
        },
        "resistances": {
          "difficulty": "Normal",
          "fire": 75, "cold": 42, "light": 65, "poison": 90,
          "fire_cap": 75, "cold_cap": 75, "light_cap": 75, "poison_cap": 90,
          "anya_bonus": 0, "difficulty_penalty": 0
        },
        "container_counts": {
          "equipment": 10, "inventory": 17, "belt": 11,
          "stash": 5, "cube": 0, "temp_inventory": 1,
          "unknown": 0, "mercenary": 3
        },
        "merc": {
          "hired": true,
          "act_index": 2,
          "class_name": "Desert Mercenary (Act 2)",
          "subtype_id": 8,
          "subtype_name": "N/A",
          "available_subtypes": [
            { "subtype_id": 8, "label": "Defiance", "label_ko": "인내", "skill": "Defiance Aura", "skill_ko": "인내 오라" },
            { "subtype_id": 11, "label": "Holy Freeze", "label_ko": "신성한 빙결", "skill": "Holy Freeze Aura", "skill_ko": "신성한 빙결 오라" },
            { "subtype_id": 12, "label": "Might", "label_ko": "위력", "skill": "Might Aura", "skill_ko": "위력 오라" }
          ],
          "name_id": 7,
          "name": "Emilio",
          "name_ko": "에밀리오",
          "available_names": [
            { "id": 4, "name": "Chalan", "name_ko": "찰란" },
            { "id": 7, "name": "Emilio", "name_ko": "에밀리오" },
            { "id": 19, "name": "Waheed", "name_ko": "와히드" }
          ],
          "experience": 3357936,
          "stats": {
            "level": 28,
            "base_str": 90, "bonus_str": 12,
            "base_dex": 80, "bonus_dex": 4,
            "base_life": 330, "bonus_life": 40,
            "base_def": 214, "bonus_def": 93,
            "fire_res": 75, "cold_res": 63, "light_res": 63, "poison_res": 63,
            "innate_aura": "Paladin Aura (Act 2)",
            "equipment_auras": ["Aura #120 Lv.15"]
          },
          "equipped_count": 3,
          "persistence_supported": true,
          "preview_only_reason": null,
          "dismissed": null
        },
        "progression": {
          "is_expansion": true,
          "waypoint_mode": "Legit",
          "total_quests_per_difficulty": 27,
          "total_waypoints_per_difficulty": 39,
          "quest_catalog": [
            { "key": "a1q1", "act": 1, "index": 0, "name": "Den of Evil", "name_ko": "덴 오브 이블", "desc_en": "Look for the Den in the wilderness outside the Rogues' Camp.", "desc_ko": "로그 캠프 밖에 있는 덴 오브 이블을 찾으시오." },
            { "key": "a1q2", "act": 1, "index": 1, "name": "Sisters' Burial Grounds", "name_ko": "베리얼 그라운드", "desc_en": "Look for Blood Raven in the Burial Grounds next to the Cold Plains.", "desc_ko": "콜드 플레인 부근 베리얼 그라운드에서 블러드 레이븐을 찾으시오." },
            { "key": "a5q3", "act": 5, "index": 2, "name": "Prison of Ice", "name_ko": "얼음 감옥", "desc_en": "Look for Anya under the Crystalline Passage by the Frozen River.", "desc_ko": "크리스탈라인을 지나 프로즌리버에서 앤야를 찾으시오" }
          ],
          "waypoint_catalog": [
            { "bit": 0, "act": 1, "index": 0, "name": "Rogue Encampment", "name_ko": "로그 캠프" },
            { "bit": 1, "act": 1, "index": 1, "name": "Cold Plains", "name_ko": "콜드 플레인" }
          ],
          "normal_quests_completed": ["a1q1"],
          "nightmare_quests_completed": [],
          "hell_quests_completed": [],
          "normal_quest_states": [
            { "key": "a1q1", "status": "QuestCompleted", "raw_state": 4097 },
            { "key": "a1q2", "status": "QuestRewardPending", "raw_state": 2 },
            { "key": "a5q3", "status": "QuestInProgress", "raw_state": 4 }
          ],
          "nightmare_quest_states": [],
          "hell_quest_states": [],
          "normal_waypoints_active": [0],
          "nightmare_waypoints_active": [],
          "hell_waypoints_active": []
        },
        "items": [
          {
            "index": 0, "code": "rin", "name_en": "Nagelring", "name_ko": "나겔링",
            "quality": "QualityUnique", "container": "Equipment", "slot_label": "Left Finger",
            "x": 0, "y": 0, "width": 1, "height": 1,
            "item_level": 49,
            "affix_level": 49,
            "base_attributes": ["Required Level: 7"],
            "base_attributes_ko": ["요구 레벨: 7"],
            "properties": ["+30% Better Chance of Getting Magic Items"],
            "properties_ko": ["+30% 매직 아이템 발견 확률 증가"],
            "set_name": null, "set_name_ko": null, "set_pieces": [], "set_pieces_ko": [], "piece_set_bonuses": [], "set_bonuses": [],
            "socket_count": 0,
            "socketed_names": [],
            "socketed_items": [],
            "image_url": "/item-vectors/misc/ring/ring.svg",
            "is_belt_consumable": false,
            "detailed_properties": [],
            "defense": null,
            "current_durability": null,
            "max_durability": null,
            "quantity": null,
            "is_ethereal": false,
            "is_identified": true,
            "max_sockets": 0,
            "item_types": [],
            "affix_slots": [],
            "unique_version": null,
            "unique_effects": [],
            "rare_name_1": null,
            "rare_name_2": null,
            "edit_policy": "Editable",
            "allowed_quality_targets": [],
            "allowed_free_quality_targets": [],
            "max_quantity": null,
            "is_socketable_insert": false,
            "matched_runeword_id": null,
            "matched_runeword_name_en": null,
            "matched_runeword_name_ko": null,
            "is_runeword_unapplied": false
          }
        ],
        "merc_items": [
          {
            "index": 0, "code": "vou", "name_en": "Insight", "name_ko": "통찰",
            "quality": "QualityRuneword", "container": "MercEquipment", "slot_label": "Right Hand",
            "x": 0, "y": 0, "width": 2, "height": 4,
            "item_level": 45,
            "affix_level": 45,
            "base_attributes": ["Two-Hand Damage: 24 to 105", "Durability: 25 of 50"],
            "base_attributes_ko": ["양손 피해: 24~105", "내구도: 25/50"],
            "properties": ["Level 15 Meditation Aura When Equipped"],
            "properties_ko": ["장착 시 15레벨 명상 오라 적용"],
            "set_name": null, "set_name_ko": null, "set_pieces": [], "set_pieces_ko": [], "piece_set_bonuses": [], "set_bonuses": [],
            "socket_count": 4,
            "socketed_names": ["Ral Rune", "Tir Rune", "Tal Rune", "Sol Rune"],
            "socketed_items": [
              { "code": "r08", "name_en": "Ral Rune", "name_ko": "랄 룬", "quality": "QualityNormal", "image_url": null, "properties": ["+30% Fire Resist"], "properties_ko": ["화염 저항 +30%"] },
              { "code": "r03", "name_en": "Tir Rune", "name_ko": "티르 룬", "quality": "QualityNormal", "image_url": null, "properties": ["+2 to Mana After Each Kill"], "properties_ko": ["적 처치 시 마나 +2"] },
              { "code": "r07", "name_en": "Tal Rune", "name_ko": "탈 룬", "quality": "QualityNormal", "image_url": null, "properties": ["+30% Poison Resist"], "properties_ko": ["독 저항 +30%"] },
              { "code": "r12", "name_en": "Sol Rune", "name_ko": "솔 룬", "quality": "QualityNormal", "image_url": null, "properties": ["+9 to Minimum Damage"], "properties_ko": ["최소 피해 +9"] }
            ],
            "image_url": null,
            "is_belt_consumable": false,
            "detailed_properties": [],
            "defense": null,
            "current_durability": null,
            "max_durability": null,
            "quantity": null,
            "is_ethereal": false,
            "is_identified": true,
            "max_sockets": 4,
            "item_types": [],
            "affix_slots": [],
            "unique_version": null,
            "unique_effects": [],
            "rare_name_1": null,
            "rare_name_2": null,
            "edit_policy": "Editable",
            "allowed_quality_targets": [],
            "allowed_free_quality_targets": [],
            "max_quantity": null,
            "is_socketable_insert": false,
            "matched_runeword_id": null,
            "matched_runeword_name_en": null,
            "matched_runeword_name_ko": null,
            "is_runeword_unapplied": false
          }
        ],
        "merc_replaced_items": [],
        "temp_items": [
          {
            "index": 0, "code": "r01", "name_en": "El Rune", "name_ko": "엘 룬",
            "quality": "QualityNormal", "container": "TempInventory", "slot_label": null,
            "x": 0, "y": 0, "width": 1, "height": 1,
            "item_level": 1,
            "affix_level": 1,
            "base_attributes": [],
            "base_attributes_ko": [],
            "properties": [],
            "properties_ko": [],
            "set_name": null, "set_name_ko": null, "set_pieces": [], "set_pieces_ko": [], "piece_set_bonuses": [], "set_bonuses": [],
            "socket_count": 0,
            "socketed_names": [],
            "socketed_items": [],
            "image_url": null,
            "is_belt_consumable": false,
            "detailed_properties": [],
            "defense": null,
            "current_durability": null,
            "max_durability": null,
            "quantity": null,
            "is_ethereal": false,
            "is_identified": true,
            "max_sockets": 0,
            "item_types": [],
            "affix_slots": [],
            "unique_version": null,
            "unique_effects": [],
            "rare_name_1": null,
            "rare_name_2": null,
            "edit_policy": "Editable",
            "allowed_quality_targets": [],
            "allowed_free_quality_targets": [],
            "max_quantity": null,
            "is_socketable_insert": true,
            "matched_runeword_id": null,
            "matched_runeword_name_en": null,
            "matched_runeword_name_ko": null,
            "is_runeword_unapplied": false
          }
        ],
        "selected_move_item_index": null,
        "allowed_move_targets": [],
        "belt_move_restricted_reason": null,
        "can_undo": false,
        "can_redo": false,
        "active_weapon_set": 1,
        "skills": [
          {
            "skill_id": 221,
            "slot_index": 0,
            "tree_index": 0,
            "row": 1,
            "col": 1,
            "name_en": "Raven",
            "name_ko": "큰까마귀",
            "req_level": 1,
            "level": 5,
            "bonus_level": 2,
            "desc_en": "Summon ravens to peck at your enemies",
            "desc_ko": "큰까마귀를 소환합니다",
            "prereq_ids": [],
            "synergy_ids": [],
            "unlock_ids": [225],
            "damage": null
          },
          {
            "skill_id": 225,
            "slot_index": 4,
            "tree_index": 0,
            "row": 2,
            "col": 2,
            "name_en": "Firestorm",
            "name_ko": "화염 폭풍",
            "req_level": 1,
            "level": 0,
            "bonus_level": 0,
            "desc_en": "Unleash fiery waves",
            "desc_ko": "불타는 파도",
            "prereq_ids": [221],
            "synergy_ids": [221],
            "unlock_ids": [],
            "damage": {
              "elem_type": "Fire",
              "pure_min": 4,
              "pure_max": 9,
              "synergy_pct": 115,
              "synergy_bonus_min": 4,
              "synergy_bonus_max": 10,
              "gear_bonus_min": 0,
              "gear_bonus_max": 0,
              "mastery_pct": 0,
              "mastery_bonus_min": 0,
              "mastery_bonus_max": 0,
              "item_elem_skill_bonus": 0,
              "item_elem_dmg_pct": 0,
              "item_elem_dmg_bonus_min": 0,
              "item_elem_dmg_bonus_max": 0,
              "total_min": 8,
              "total_max": 19,
              "preview_only": true
            }
          },
          {
            "skill_id": 231,
            "slot_index": 10,
            "tree_index": 1,
            "row": 1,
            "col": 1,
            "name_en": "Werewolf",
            "name_ko": "늑대인간",
            "req_level": 1,
            "level": 3,
            "bonus_level": 2,
            "desc_en": "Transform into a werewolf",
            "desc_ko": "늑대인간으로 변신합니다",
            "prereq_ids": [],
            "synergy_ids": [],
            "unlock_ids": [],
            "damage": null
          }
        ],
        "shop_catalog": [
          {
            "catalog_id": "uniq:345",
            "code": "usk",
            "name_en": "Andariel's Visage",
            "name_ko": "안다리엘의 두개골",
            "quality": "QualityUnique",
            "category": "armor",
            "width": 2,
            "height": 2,
            "image_url": null,
            "summary": "Unique · qlvl 85",
            "properties": [],
            "properties_ko": []
          },
          {
            "catalog_id": "base:r33",
            "code": "r33",
            "name_en": "Zod Rune",
            "name_ko": "조드 룬",
            "quality": "QualityNormal",
            "category": "runes_gems",
            "width": 1,
            "height": 1,
            "image_url": null,
            "summary": "Normal · r33",
            "properties": [],
            "properties_ko": []
          }
        ],
        "stat_catalog": [
          {
            "stat_id": 0,
            "name": "strength",
            "label_ko": "힘",
            "min_value": -32,
            "max_value": 223,
            "param_bits": 0,
            "value_label": "Value",
            "param_label": "Param",
            "param_kind": "ParamNone"
          },
          {
            "stat_id": 105,
            "name": "item_fastercastrate",
            "label_ko": "매우 빠른 시전 속도",
            "min_value": -20,
            "max_value": 235,
            "param_bits": 0,
            "value_label": "Value",
            "param_label": "Param",
            "param_kind": "ParamNone"
          }
        ],
        "param_catalog": {
          "classes": [ { "value": 1, "label": "#1 Sorceress", "label_ko": "#1 소서리스" } ],
          "elements": [ { "value": 0, "label": "#0 Fire", "label_ko": "#0 화염" } ],
          "skill_tabs": [ { "value": 8, "label": "#8 Fire Skills (Sorceress Only)", "label_ko": "#8 화염 스펠 (소서리스 전용)" } ],
          "skills": [ { "value": 54, "label": "#54 Teleport", "label_ko": "#54 텔레포트" } ],
          "monster_types": [ { "value": 1, "label": "#1 Undead", "label_ko": "#1 언데드" }, { "value": 48, "label": "#48 Hell Bovines", "label_ko": "#48 지옥 소" } ],
          "packed_skill": { "stride": 64, "min_level": 1, "max_level": 63 }
        },
        "affix_catalog": [],
        "rare_name_catalog": [],
        "rune_catalog": [],
        "unique_catalog": [
            { "id": 129, "base_code": "rin", "name_en": "Nagelring", "name_ko": "나겔링", "qlvl": 10, "level_req": 7, "version": "d2r-v105" },
            { "id": 248, "base_code": "uap", "name_en": "Harlequin Crest", "name_ko": "할리퀸 관모", "qlvl": 69, "level_req": 62, "version": "d2r-v105" }
        ],
        "runeword_catalog": [],
        "active_item_draft": null,
        "shop_grid": { "width": 10, "height": 6, "cell_px": 40 },
        "shop_ilvl_min": 70,
        "shop_ilvl_max": 90,
        "shop_rolled_items": [],
        "is_hardcore": false,
        "shared_stash": null
      },
      "rejection": null
    }
    """


loadedModel : Model
loadedModel =
    case Json.Decode.decodeString Json.Decode.value sampleSessionJson of
        Ok rawVal ->
            let
                ( nextModel, _ ) =
                    Update.update (ReceiveSessionEnvelope rawVal) Update.init
            in
            nextModel

        Err _ ->
            Update.init


withMercLevel : Int -> Model -> Model
withMercLevel lvl model =
    case model.session of
        Nothing ->
            model

        Just s ->
            let
                merc =
                    s.merc

                stats =
                    merc.stats

                nextStats =
                    { stats | level = lvl }

                nextMerc =
                    { merc | stats = nextStats }
            in
            { model | session = Just { s | merc = nextMerc } }


withMercEditable : Bool -> Model -> Model
withMercEditable editable model =
    case model.session of
        Nothing ->
            model

        Just s ->
            let
                merc =
                    s.merc

                nextMerc =
                    { merc | persistenceSupported = editable }
            in
            { model | session = Just { s | merc = nextMerc } }


withUnsupportedSaveVersion : Int -> String -> Model -> Model
withUnsupportedSaveVersion ver reason model =
    case model.session of
        Nothing ->
            model

        Just s ->
            { model
                | session =
                    Just
                        { s
                            | saveVersion = ver
                            , exportSupported = False
                            , exportUnsupportedReason = Just reason
                        }
            }


withView : ViewTab -> Model -> Model
withView tab model =
    let
        ( nextModel, _ ) =
            Update.update (SwitchView tab) model
    in
    nextModel


testId : String -> Selector.Selector
testId id =
    Selector.attribute (Html.Attributes.attribute "data-testid" id)


suite : Test
suite =
    describe "Ortho Editor Cycle 1 Studio UX & Pure Elm Bridge Suite"
        [ test "decodes SessionEnvelope including Rust-projected quest/waypoint catalogs" <|
            \_ ->
                Expect.all
                    [ \_ ->
                        loadedModel.session
                            |> Maybe.map .charName
                            |> Expect.equal (Just "TESTDRUID")
                    , \_ ->
                        loadedModel.session
                            |> Maybe.map (.progression >> .questCatalog >> List.length)
                            |> Expect.equal (Just 3)
                    , \_ ->
                        loadedModel.session
                            |> Maybe.map (.progression >> .waypointCatalog >> List.length)
                            |> Expect.equal (Just 2)
                    ]
                    ()
        , test "View B Character Resistances obey >=75 gold rule and emit SelectResDifficulty" <|
            \_ ->
                Workspace.view loadedModel
                    |> Query.fromHtml
                    |> Expect.all
                        [ Query.find [ testId "res-card-fire" ]
                            >> Query.has [ Selector.classes [ "res-card", "is-gold-res" ] ]
                        , Query.find [ testId "res-card-cold" ]
                            >> Query.hasNot [ Selector.class "is-gold-res" ]
                        , Query.find [ testId "res-diff-hell" ]
                            >> Event.simulate Event.click
                            >> Event.expect (SelectResDifficulty Hell)
                        ]
        , test "Mercenary Card guards unpersisted controls as read-only and honors 1..98 bounds when enabled" <|
            \_ ->
                Expect.all
                    [ \_ ->
                        Workspace.view (withMercEditable False loadedModel)
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "merc-res-fire" ]
                                    >> Query.has [ Selector.classes [ "res-card", "merc-res-card", "is-gold-res" ] ]
                                , Query.find [ testId "merc-res-cold" ]
                                    >> Query.hasNot [ Selector.class "is-gold-res" ]
                                , Query.find [ testId "merc-auras" ]
                                    >> Query.has [ Selector.text "Defiance Aura", Selector.text "Aura #120 Lv.15", Selector.text "Insight" ]
                                , Query.find [ testId "merc-preview-badge" ]
                                    >> Query.has [ Selector.text "Read-only · Not saved to .d2s" ]
                                , Query.find [ testId "merc-preview-note" ]
                                    >> Query.has [ Selector.text "Read-only: mercenary changes are not saved to .d2s yet." ]
                                , Query.find [ testId "merc-act-5" ]
                                    >> Query.has [ Selector.disabled True ]
                                , Query.find [ testId "merc-lvl-plus5" ]
                                    >> Query.has [ Selector.disabled True ]
                                , Query.find [ testId "merc-level-input" ]
                                    >> Query.has [ Selector.disabled True ]
                                ]
                    , \_ ->
                        Workspace.view (withMercEditable True loadedModel)
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.findAll [ testId "merc-preview-badge" ]
                                    >> Query.count (Expect.equal 0)
                                , Query.find [ testId "merc-persisted-badge" ]
                                    >> Query.has [ Selector.text "Saved to .d2s" ]
                                , Query.find [ testId "merc-act-5" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SelectMercAct 5)
                                , Query.find [ testId "merc-lvl-plus5" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (AdjustMercLevel 5)
                                ]
                    , \_ ->
                        Workspace.view (loadedModel |> withMercEditable True |> withMercLevel 1)
                            |> Query.fromHtml
                            |> Query.find [ testId "merc-lvl-minus" ]
                            >> Query.has [ Selector.disabled True ]
                    , \_ ->
                        Workspace.view (loadedModel |> withMercEditable True |> withMercLevel 98)
                            |> Query.fromHtml
                            |> Query.find [ testId "merc-lvl-plus" ]
                            >> Query.has [ Selector.disabled True ]
                    ]
                    ()
        , test "Progression PaintMode FSM switches click <-> green/red marquee and resets on re-click" <|
            \_ ->
                let
                    ( mAct, oAct ) =
                        Update.update (TogglePaintMode Activate) loadedModel

                    ( mDeact, _ ) =
                        Update.update (TogglePaintMode Deactivate) mAct

                    ( mCancel, _ ) =
                        Update.update (TogglePaintMode Deactivate) mDeact

                    ( _, clickPlain ) =
                        Update.update (ClickQuestTile Normal "a1q1") mCancel

                    ( _, clickPaint ) =
                        Update.update (ClickQuestTile Normal "a1q2") mAct
                in
                Expect.all
                    [ \_ -> Expect.equal (Just Activate) (ProgressionState.paintMode mAct.ui.progression)
                    , \_ -> Expect.equal NoOut oAct
                    , \_ -> Expect.equal (Just Deactivate) (ProgressionState.paintMode mDeact.ui.progression)
                    , \_ -> Expect.equal Nothing (ProgressionState.paintMode mCancel.ui.progression)
                    , \_ -> Expect.equal (EmitIntent (Protocol.ToggleQuest { difficulty = Normal, key = "a1q1" })) clickPlain
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetQuestsBatch { difficulty = Normal, keys = [ "a1q2" ], completed = True }))
                            clickPaint
                    , \_ ->
                        Workspace.view mAct
                            |> Query.fromHtml
                            |> Query.find [ testId "progression-panel" ]
                            |> Query.has [ Selector.classes [ "is-marquee-mode", "mode-activate" ] ]
                    , \_ ->
                        Workspace.view mDeact
                            |> Query.fromHtml
                            |> Query.find [ testId "progression-panel" ]
                            |> Query.has [ Selector.classes [ "is-marquee-mode", "mode-deactivate" ] ]
                    ]
                    ()
        , test "Marquee drag selection emits SetWaypointsBatch on CommitMarquee and excludes All Clear button" <|
            \_ ->
                let
                    ( mPaint, _ ) =
                        Update.update (TogglePaintMode Deactivate) loadedModel

                    ( mDragStart, _ ) =
                        Update.update (BeginMarquee DragWaypoints 10 10 [ "0" ]) mPaint

                    ( mDragMove, _ ) =
                        Update.update (MoveMarquee 120 80 [ "0", "1" ]) mDragStart

                    ( mCommitted, outIntent ) =
                        Update.update (CommitMarquee Nightmare) mDragMove

                    ( _, outAllDiff ) =
                        Update.update ToggleAllDiffQuests loadedModel
                in
                Expect.all
                    [ \_ -> Expect.equal Nothing (ProgressionState.marquee mCommitted.ui.progression)
                    , \_ -> Expect.equal (Just Deactivate) (ProgressionState.paintMode mCommitted.ui.progression)
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetWaypointsBatch { difficulty = Nightmare, bits = [ 0, 1 ], active = False }))
                            outIntent
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetAllDiffQuests { completed = True }))
                            outAllDiff
                    , \_ ->
                        Workspace.view loadedModel
                            |> Query.fromHtml
                            |> Query.findAll [ Selector.text "All Clear" ]
                            |> Query.count (Expect.equal 0)
                    ]
                    ()
        , test "Marquee selection box renders fixed rect coordinates, hit classes, and multi-difficulty quest batch" <|
            \_ ->
                let
                    ( mActivate, _ ) =
                        Update.update (TogglePaintMode Activate) loadedModel

                    ( mQuestStart, _ ) =
                        Update.update (BeginMarquee DragQuests 120 90 []) mActivate

                    ( mQuestMove, _ ) =
                        Update.update (MoveMarquee 40 30 [ "normal:a1q1", "hell:a1q2" ]) mQuestStart

                    ( mQuestCommitted, questOut ) =
                        Update.update (CommitMarquee Normal) mQuestMove

                    ( mDeactivate, _ ) =
                        Update.update (TogglePaintMode Deactivate) loadedModel

                    ( mWpStart, _ ) =
                        Update.update (BeginMarquee DragWaypoints 10 20 []) mDeactivate

                    ( mWpMove, _ ) =
                        Update.update (MoveMarquee 60 80 [ "0", "1" ]) mWpStart
                in
                Expect.all
                    [ \_ ->
                        Workspace.view mQuestMove
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "drag-marquee-box" ]
                                    >> Query.has
                                        [ Selector.class "marquee-selection-box"
                                        , Selector.style "display" "block"
                                        , Selector.style "left" "40px"
                                        , Selector.style "top" "30px"
                                        , Selector.style "width" "80px"
                                        , Selector.style "height" "60px"
                                        ]
                                , Query.find [ testId "quest-tile-a1q1" ]
                                    >> Query.has [ Selector.class "marquee-hit-activate" ]
                                , Query.find [ testId "quest-tile-hell-a1q2" ]
                                    >> Query.has [ Selector.class "marquee-hit-activate" ]
                                ]
                    , \_ -> Expect.equal Nothing (ProgressionState.marquee mQuestCommitted.ui.progression)
                    , \_ ->
                        Expect.equal
                            (EmitIntents
                                [ Protocol.SetQuestsBatch { difficulty = Normal, keys = [ "a1q1" ], completed = True }
                                , Protocol.SetQuestsBatch { difficulty = Hell, keys = [ "a1q2" ], completed = True }
                                ]
                            )
                            questOut
                    , \_ ->
                        Workspace.view mWpMove
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "drag-marquee-box" ]
                                    >> Query.has
                                        [ Selector.class "marquee-selection-box"
                                        , Selector.class "is-deactivate"
                                        , Selector.style "display" "block"
                                        , Selector.style "left" "10px"
                                        , Selector.style "top" "20px"
                                        , Selector.style "width" "50px"
                                        , Selector.style "height" "60px"
                                        ]
                                , Query.find [ testId "wp-tile-0" ]
                                    >> Query.has [ Selector.class "marquee-hit-deactivate" ]
                                , Query.find [ testId "wp-tile-1" ]
                                    >> Query.has [ Selector.class "marquee-hit-deactivate" ]
                                ]
                    ]
                    ()
        , test "View A Temp Inventory provides Clear only and no Move All to Stash button" <|
            \_ ->
                Workspace.view (withView ViewA loadedModel)
                    |> Query.fromHtml
                    |> Expect.all
                        [ Query.find [ testId "temp-inventory-panel" ]
                            >> Query.has [ Selector.text "El Rune", Selector.text "1 / 36 slots occupied" ]
                        , Query.find [ testId "clear-temp-btn" ]
                            >> Event.simulate Event.click
                            >> Event.expect ClearTempInventory
                        , Query.findAll [ Selector.text "Move All to Stash" ]
                            >> Query.count (Expect.equal 0)
                        ]
        , test "Encoded Cycle 1 intents match serde wire JSON" <|
            \_ ->
                Expect.all
                    [ \_ ->
                        uiIntentEncoder Protocol.ClearTempInventory
                            |> Json.Encode.encode 0
                            |> Expect.equal "\"ClearTempInventory\""
                    , \_ ->
                        uiIntentEncoder (Protocol.SelectMercAct { actIndex = 5 })
                            |> Json.Encode.encode 0
                            |> Expect.equal "{\"SelectMercAct\":{\"act_index\":5}}"
                    , \_ ->
                        uiIntentEncoder (Protocol.SetAllDiffQuests { completed = True })
                            |> Json.Encode.encode 0
                            |> Expect.equal "{\"SetAllDiffQuests\":{\"completed\":true}}"
                    ]
                    ()
        , test "Workspace shows Unsaved badge only when session.dirty is True" <|
            \_ ->
                let
                    dirtyModel =
                        case loadedModel.session of
                            Just s ->
                                { loadedModel | session = Just { s | dirty = True } }

                            Nothing ->
                                loadedModel
                in
                Expect.all
                    [ \_ ->
                        Workspace.view (withMercEditable False loadedModel)
                            |> Query.fromHtml
                            |> Query.findAll [ testId "unsaved-badge" ]
                            |> Query.count (Expect.equal 0)
                    , \_ ->
                        Workspace.view dirtyModel
                            |> Query.fromHtml
                            |> Query.find [ testId "unsaved-badge" ]
                            |> Query.has [ Selector.text "Unsaved changes" ]
                    ]
                    ()
        , test "Workspace surfaces v105 export readiness badge and non-v105 warning notice" <|
            \_ ->
                let
                    unsupportedModel =
                        withUnsupportedSaveVersion 96 "Binary .d2s export supports v105 saves only (loaded v96)." loadedModel
                in
                Expect.all
                    [ \_ ->
                        Workspace.view (withMercEditable False loadedModel)
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "export-support-badge" ]
                                    >> Query.has [ Selector.text "v105 · .d2s Export Ready" ]
                                , Query.findAll [ testId "export-unsupported-notice" ]
                                    >> Query.count (Expect.equal 0)
                                ]
                    , \_ ->
                        Workspace.view unsupportedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "export-support-badge" ]
                                    >> Query.has [ Selector.text "Read-only v96 · Export requires v105" ]
                                , Query.find [ testId "export-unsupported-notice" ]
                                    >> Query.has [ Selector.text "Binary .d2s export supports v105 saves only (loaded v96)." ]
                                ]
                    ]
                    ()
        , test "View B focusedInput isolates keystroke drafts as NoOut and commits typed UiIntent" <|
            \_ ->
                let
                    ( focusedModel, focusOut ) =
                        Update.update (FocusField "level" "31") loadedModel

                    ( editingModel, editOut ) =
                        Update.update (EditFocusedInput "50") focusedModel

                    ( cancelledModel, cancelOut ) =
                        Update.update CancelFocusedInput editingModel

                    ( committedModel, commitOut ) =
                        Update.update CommitFocusedInput editingModel

                    ( _, nameCommitOut ) =
                        Update.init
                            |> Update.update (FocusField "char_name" "TESTDRUID")
                            |> Tuple.first
                            |> Update.update (EditFocusedInput "OrthoDruid")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput

                    ( invalidModel, invalidOut ) =
                        Update.update (FocusField "gold_stash" "150000") loadedModel
                            |> Tuple.first
                            |> Update.update (EditFocusedInput "not-a-number")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput
                in
                Expect.all
                    [ \_ -> Expect.equal NoOut focusOut
                    , \_ -> Expect.equal NoOut editOut
                    , \_ -> Expect.equal (Just { key = "level", raw = "50" }) editingModel.ui.focusedInput
                    , \_ -> Expect.equal NoOut cancelOut
                    , \_ -> Expect.equal Nothing cancelledModel.ui.focusedInput
                    , \_ -> Expect.equal Nothing committedModel.ui.focusedInput
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetCharacterField { field = Protocol.Level, value = 50 }))
                            commitOut
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetCharacterName { name = "OrthoDruid" }))
                            nameCommitOut
                    , \_ -> Expect.equal NoOut invalidOut
                    , \_ ->
                        invalidModel.ui.statusBanner
                            |> Maybe.map (String.contains "Invalid integer input")
                            |> Expect.equal (Just True)
                    , \_ ->
                        Workspace.view loadedModel
                            |> Query.fromHtml
                            |> Query.find [ testId "input-char-level" ]
                            |> Event.simulate (Event.input "65")
                            |> Event.expect (EditFocusedInput "65")
                    ]
                    ()
        , test "ProgressionPanel wires real DOM click and mousedown->mouseenter->mouseup pointer drag parity" <|
            \_ ->
                let
                    ( progModel, _ ) =
                        Update.update (SwitchView ViewB) loadedModel

                    ( paintModel, _ ) =
                        Update.update (TogglePaintMode Activate) progModel

                    questDownMsg =
                        BeginMarquee DragQuests 0 0 [ "a1q1" ]

                    questEnterMsg =
                        ExtendMarquee DragQuests "a1q2"

                    questUpMsg =
                        CommitMarquee Normal

                    ( draggingQuest1, _ ) =
                        Update.update questDownMsg paintModel

                    ( draggingQuest2, _ ) =
                        Update.update questEnterMsg draggingQuest1

                    ( committedQuestModel, committedQuestOut ) =
                        Update.update questUpMsg draggingQuest2

                    wpDownMsg =
                        BeginMarquee DragWaypoints 0 0 [ "0" ]

                    wpEnterMsg =
                        ExtendMarquee DragWaypoints "1"

                    wpUpMsg =
                        CommitMarquee Normal

                    ( draggingWp1, _ ) =
                        Update.update wpDownMsg paintModel

                    ( draggingWp2, _ ) =
                        Update.update wpEnterMsg draggingWp1

                    ( committedWpModel, committedWpOut ) =
                        Update.update wpUpMsg draggingWp2
                in
                Expect.all
                    [ \_ ->
                        Workspace.view progModel
                            |> Query.fromHtml
                            |> Query.find [ testId "quest-tile-a1q1" ]
                            |> Event.simulate Event.click
                            |> Event.expect (CycleOrSelectQuest Normal "a1q1")
                    , \_ ->
                        Workspace.view progModel
                            |> Query.fromHtml
                            |> Query.find [ testId "wp-tile-0" ]
                            |> Event.simulate Event.click
                            |> Event.expect (ClickWaypointTile Normal 0)
                    , \_ ->
                        Workspace.view paintModel
                            |> Query.fromHtml
                            |> Query.find [ testId "quest-tile-a1q1" ]
                            |> Event.simulate (Event.custom "mousedown" (Json.Encode.object []))
                            |> Event.expect questDownMsg
                    , \_ ->
                        Workspace.view draggingQuest1
                            |> Query.fromHtml
                            |> Query.find [ testId "quest-tile-a1q2" ]
                            |> Event.simulate (Event.custom "mouseenter" (Json.Encode.object []))
                            |> Event.expect questEnterMsg
                    , \_ ->
                        Workspace.view draggingQuest2
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "quest-tile-a1q1" ]
                                    >> Query.has [ Selector.class "is-marquee-target" ]
                                , Query.find [ testId "quest-tile-a1q2" ]
                                    >> Query.has [ Selector.class "is-marquee-target" ]
                                , Query.find [ testId "quest-tile-a1q2" ]
                                    >> Event.simulate (Event.custom "mouseup" (Json.Encode.object []))
                                    >> Event.expect questUpMsg
                                , Query.find [ testId "progression-panel" ]
                                    >> Event.simulate (Event.custom "mouseup" (Json.Encode.object []))
                                    >> Event.expect questUpMsg
                                , Query.find [ testId "progression-panel" ]
                                    >> Event.simulate (Event.custom "mouseleave" (Json.Encode.object []))
                                    >> Event.expect CancelMarquee
                                , Query.find [ testId "cancel-marquee-btn" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect CancelMarquee
                                ]
                    , \_ -> Expect.equal Nothing (ProgressionState.marquee committedQuestModel.ui.progression)
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetQuestsBatch { difficulty = Normal, keys = [ "a1q1", "a1q2" ], completed = True }))
                            committedQuestOut
                    , \_ ->
                        Workspace.view paintModel
                            |> Query.fromHtml
                            |> Query.find [ testId "wp-tile-0" ]
                            |> Event.simulate (Event.custom "mousedown" (Json.Encode.object []))
                            |> Event.expect wpDownMsg
                    , \_ ->
                        Workspace.view draggingWp1
                            |> Query.fromHtml
                            |> Query.find [ testId "wp-tile-1" ]
                            |> Event.simulate (Event.custom "mouseenter" (Json.Encode.object []))
                            |> Event.expect wpEnterMsg
                    , \_ ->
                        Workspace.view draggingWp2
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "wp-tile-0" ]
                                    >> Query.has [ Selector.class "is-marquee-target" ]
                                , Query.find [ testId "wp-tile-1" ]
                                    >> Query.has [ Selector.class "is-marquee-target" ]
                                , Query.find [ testId "wp-tile-1" ]
                                    >> Event.simulate (Event.custom "mouseup" (Json.Encode.object []))
                                    >> Event.expect wpUpMsg
                                ]
                    , \_ -> Expect.equal Nothing (ProgressionState.marquee committedWpModel.ui.progression)
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetWaypointsBatch { difficulty = Normal, bits = [ 0, 1 ], active = True }))
                            committedWpOut
                    ]
                    ()
        , test "Exhaustive DOM parity across all 9 CharacterPanel inputs, controls, and ContainersPanel" <|
            \_ ->
                let
                    charInputs =
                        [ { tid = "input-char-name", fieldKey = "char_name", rawVal = "TESTDRUID", nextRaw = "OrthoDruid", expectedOut = EmitIntent (Protocol.SetCharacterName { name = "OrthoDruid" }) }
                        , { tid = "input-char-level", fieldKey = "level", rawVal = "31", nextRaw = "65", expectedOut = EmitIntent (Protocol.SetCharacterField { field = Protocol.Level, value = 65 }) }
                        , { tid = "input-stat-strength", fieldKey = "strength", rawVal = "60", nextRaw = "95", expectedOut = EmitIntent (Protocol.SetCharacterField { field = Protocol.Strength, value = 95 }) }
                        , { tid = "input-stat-dexterity", fieldKey = "dexterity", rawVal = "20", nextRaw = "45", expectedOut = EmitIntent (Protocol.SetCharacterField { field = Protocol.Dexterity, value = 45 }) }
                        , { tid = "input-stat-vitality", fieldKey = "vitality", rawVal = "60", nextRaw = "85", expectedOut = EmitIntent (Protocol.SetCharacterField { field = Protocol.Vitality, value = 85 }) }
                        , { tid = "input-stat-energy", fieldKey = "energy", rawVal = "20", nextRaw = "35", expectedOut = EmitIntent (Protocol.SetCharacterField { field = Protocol.Energy, value = 35 }) }
                        , { tid = "input-stat-points", fieldKey = "stat_points", rawVal = "75", nextRaw = "10", expectedOut = EmitIntent (Protocol.SetCharacterField { field = Protocol.StatPoints, value = 10 }) }
                        ]

                    freeStatModel =
                        { loadedModel
                            | session =
                                Maybe.map (\s -> { s | statMode = Protocol.Free }) loadedModel.session
                        }

                    checkCharInput { tid, fieldKey, rawVal, nextRaw, expectedOut } _ =
                        let
                            ( focused, _ ) =
                                Update.update (FocusField fieldKey rawVal) freeStatModel

                            ( edited, _ ) =
                                Update.update (EditFocusedInput nextRaw) focused

                            ( _, commitOut ) =
                                Update.update CommitFocusedInput edited

                            ( cancelled, _ ) =
                                Update.update CancelFocusedInput edited
                        in
                        Expect.all
                            [ \_ ->
                                Workspace.view freeStatModel
                                    |> Query.fromHtml
                                    |> Query.find [ testId tid ]
                                    |> Event.simulate Event.focus
                                    |> Event.expect (FocusField fieldKey rawVal)
                            , \_ ->
                                Workspace.view focused
                                    |> Query.fromHtml
                                    |> Query.find [ testId tid ]
                                    |> Event.simulate (Event.input nextRaw)
                                    |> Event.expect (EditFocusedInput nextRaw)
                            , \_ ->
                                Workspace.view edited
                                    |> Query.fromHtml
                                    |> Query.find [ testId tid ]
                                    |> Event.simulate (Event.custom "keydown" (Json.Encode.object [ ( "key", Json.Encode.string "Enter" ) ]))
                                    |> Event.expect CommitFocusedInput
                            , \_ ->
                                Workspace.view edited
                                    |> Query.fromHtml
                                    |> Query.find [ testId tid ]
                                    |> Event.simulate Event.blur
                                    |> Event.expect CommitFocusedInput
                            , \_ ->
                                Workspace.view edited
                                    |> Query.fromHtml
                                    |> Query.find [ testId tid ]
                                    |> Event.simulate (Event.custom "keydown" (Json.Encode.object [ ( "key", Json.Encode.string "Escape" ) ]))
                                    |> Event.expect CancelFocusedInput
                            , \_ -> Expect.equal expectedOut commitOut
                            , \_ -> Expect.equal Nothing cancelled.ui.focusedInput
                            ]
                            ()

                    ( viewAModel, _ ) =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                in
                Expect.all
                    (List.map checkCharInput charInputs
                        ++ [ \_ ->
                                Workspace.view loadedModel
                                    |> Query.fromHtml
                                    |> Query.find [ testId "res-diff-nightmare" ]
                                    |> Event.simulate Event.click
                                    |> Event.expect (SelectResDifficulty Nightmare)
                           , \_ ->
                                Workspace.view loadedModel
                                    |> Query.fromHtml
                                    |> Query.find [ testId "res-diff-hell" ]
                                    |> Event.simulate Event.click
                                    |> Event.expect (SelectResDifficulty Hell)
                           , \_ ->
                                Workspace.view loadedModel
                                    |> Query.fromHtml
                                    |> Query.find [ testId "skill-mode-free" ]
                                    |> Event.simulate Event.click
                                    |> Event.expect (SelectSkillMode Free)
                           , \_ ->
                                Workspace.view viewAModel
                                    |> Query.fromHtml
                                    |> Query.find [ testId "btn-global-view-text" ]
                                    |> Event.simulate Event.click
                                    |> Event.expect (SetGlobalItemViewMode ItemViewText)
                           , \_ ->
                                Workspace.view viewAModel
                                    |> Query.fromHtml
                                    |> Query.find [ testId "btn-doll-view-text" ]
                                    |> Event.simulate Event.click
                                    |> Event.expect (SetPaperdollItemViewMode ItemViewText)
                           , \_ ->
                                Workspace.view viewAModel
                                    |> Query.fromHtml
                                    |> Query.find [ testId "clear-temp-btn" ]
                                    |> Event.simulate Event.click
                                    |> Event.expect ClearTempInventory
                           , \_ ->
                                Workspace.view viewAModel
                                    |> Query.fromHtml
                                    |> Query.find [ testId "theme-toggle-btn" ]
                                    |> Event.simulate Event.click
                                    |> Event.expect ToggleTheme
                           ]
                    )
                    ()
        , test "Cycle 9 Top-Down Header theme toggle and View A 3-Zone Bento honor preview locks" <|
            \_ ->
                let
                    ( lightViewAModel, _ ) =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update ToggleTheme
                            |> Tuple.first
                            |> Update.update (SelectItem (Just 0))
                in
                Workspace.view lightViewAModel
                    |> Query.fromHtml
                    |> Expect.all
                        [ Query.has [ Selector.class "ortho-shell", Selector.class "theme-light" ]
                        , Query.find [ testId "undo-btn" ]
                            >> Query.has [ Selector.attribute (Html.Attributes.disabled True) ]
                        , Query.find [ testId "weapon-swap-preview-btn" ]
                            >> Query.has [ Selector.text "Swap I / II", Selector.text "Set I" ]
                        , Query.find [ testId "item-shop-preview" ]
                            >> Query.has [ Selector.text "Live Spawn" ]
                        , Query.find [ testId "paperdoll-panel" ]
                            >> Query.has [ Selector.text "Equipped Gear (Zone 2)" ]
                        , Query.find [ testId "gear-breakpoint-bar" ]
                            >> Query.has [ Selector.text "Equip" ]
                        , Query.find [ testId "view-a-merc-panel" ]
                            >> Query.has [ Selector.text "Mercenary Station (Zone 4)" ]
                        , Query.find [ testId "temp-inventory-panel" ]
                            >> Query.has [ Selector.text "El Rune" ]
                        , Query.findAll [ testId "selected-item-inspector" ]
                            >> Query.count (Expect.equal 0)
                        , Query.find [ testId "global-item-view-toggle" ]
                            >> Query.has [ Selector.text "SVG", Selector.text "Text" ]
                        , Query.find [ testId "paperdoll-view-toggle" ]
                            >> Query.has [ Selector.text "SVG", Selector.text "Text" ]
                        , Query.find [ testId "btn-global-view-text" ]
                            >> Event.simulate Event.click
                            >> Event.expect (SetGlobalItemViewMode ItemViewText)
                        ]
        , test "Cycle 10 View B 4-Col .spec-grid renders vitals gauges, skill tree, 3-diff compact quest dots, 5-act waypoints, and combat lab accordion" <|
            \_ ->
                let
                    ( labOpened, _ ) =
                        loadedModel
                            |> Update.update (SelectSkillTreeTab "tree1")
                            |> Tuple.first
                            |> Update.update ToggleCombatLab
                in
                Expect.all
                    [ \_ ->
                        Workspace.view labOpened
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "view-b-workspace" ]
                                    >> Query.has [ Selector.class "spec-grid" ]
                                , Query.find [ testId "vitals-gauges" ]
                                    >> Query.has [ Selector.text "Life", Selector.text "Mana", Selector.text "Stamina" ]
                                , Query.find [ testId "skill-tree-preview" ]
                                    >> Query.has [ Selector.text "Reset Skills", Selector.text "Werewolf" ]
                                , Query.find [ testId "skill-tree-tab-tree1" ]
                                    >> Query.has [ Selector.class "active" ]
                                , Query.find [ testId "quests-panel" ]
                                    >> Query.has [ Selector.text "Normal", Selector.text "Nightmare", Selector.text "Hell" ]
                                , Query.find [ testId "quest-tile-hell-a1q1" ]
                                    >> Query.has [ Selector.class "quest-cell-dot" ]
                                , Query.find [ testId "waypoint-matrix" ]
                                    >> Query.has [ Selector.text "Act 1", Selector.text "Act 5" ]
                                , Query.find [ testId "combat-lab-content" ]
                                    >> Query.has [ Selector.text "Combat Sheet Projection" ]
                                ]
                    , \_ ->
                        Workspace.view loadedModel
                            |> Query.fromHtml
                            |> Query.find [ testId "combat-lab-toggle" ]
                            |> Event.simulate Event.click
                            |> Event.expect ToggleCombatLab
                    , \_ ->
                        Workspace.view loadedModel
                            |> Query.fromHtml
                            |> Query.find [ testId "skill-tree-tab-tree2" ]
                            |> Event.simulate Event.click
                            |> Event.expect (SelectSkillTreeTab "tree2")
                    , \_ ->
                        Workspace.view loadedModel
                            |> Query.fromHtml
                            |> Query.find [ testId "quest-tile-nightmare-a1q1" ]
                            |> Event.simulate Event.click
                            |> Event.expect (CycleOrSelectQuest Nightmare "a1q1")
                    ]
                    ()
        , test "Cycle 11 View A renders item images, bottom-up belt coordinates (y=0 -> top 122px), and hover item tooltip" <|
            \_ ->
                let
                    beltPotion =
                        { index = 900
                        , code = "hp1"
                        , nameEn = "Lesser Healing Potion"
                        , nameKo = "하급 치유 물약"
                        , quality = QualityNormal
                        , container = Belt
                        , slotLabel = Nothing
                        , x = 0
                        , y = 0
                        , width = 1
                        , height = 1
                        , itemLevel = 12
                        , affixLevel = 12
                        , baseAttributes = [ "Defense: 185", "Chance to Block: 42%", "Durability: 20 of 20" ]
                        , baseAttributesKo = []
                        , properties = [ "Restores 45 Life" ]
                        , propertiesKo = []
                        , setName = Just "Sigon's Complete Steel"
                        , setNameKo = Nothing
                        , setPieces = [ "Sigon's Guard" ]
                        , setPiecesKo = []
                        , pieceSetBonuses = [ { active = True, requiredCount = 2, lines = [ "+20% Increased Chance of Blocking" ], linesKo = [] } ]
                        , setBonuses = [ { active = False, requiredCount = 2, lines = [ "10% Life stolen per hit" ], linesKo = [] } ]
                        , socketCount = 1
                        , socketedNames = [ "Perfect Diamond" ]
                        , socketedItems = []
                        , imageUrl = Just "/item-vectors/misc/potion/lesser_healing_potion.svg"
                        , isBeltConsumable = True
                        , detailedProperties = []
                        , defense = Nothing
                        , currentDurability = Nothing
                        , maxDurability = Nothing
                        , quantity = Nothing
                        , isEthereal = False
                        , isIdentified = True
                        , maxSockets = 0
                        , itemTypes = []
                        , affixSlots = [], uniqueVersion = Nothing, uniqueEffects = [], rareName1 = Nothing, rareName2 = Nothing, editPolicy = Editable, allowedQualityTargets = [], allowedFreeQualityTargets = [], maxQuantity = Nothing, isSocketableInsert = False, matchedRunewordId = Nothing, matchedRunewordNameEn = Nothing, matchedRunewordNameKo = Nothing, isRunewordUnapplied = False
                        }

                    viewAModel =
                        let
                            base =
                                loadedModel
                                    |> Update.update (SwitchView ViewA)
                                    |> Tuple.first
                        in
                        { base
                            | session =
                                Maybe.map (\s -> { s | items = beltPotion :: s.items }) base.session
                        }

                    hoveredModel =
                        viewAModel
                            |> Update.update (HoverItem (Just 900))
                            |> Tuple.first
                            |> Update.update (MoveTooltipHover 320 240 1440 900)
                            |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Workspace.view viewAModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "grid-item-900" ]
                                    >> Query.has
                                        [ Selector.style "top" "122px"
                                        , Selector.tag "img"
                                        , Selector.attribute (Html.Attributes.src "/item-vectors/misc/potion/lesser_healing_potion.svg")
                                        ]
                                , Query.find [ testId "grid-item-900" ]
                                    >> Event.simulate Event.mouseEnter
                                    >> Event.expect (HoverItem (Just 900))
                                , Query.find [ testId "grid-item-900" ]
                                    >> Event.simulate Event.mouseLeave
                                    >> Event.expect (HoverItem Nothing)
                                ]
                    , \_ ->
                        Workspace.view hoveredModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "view-a-containers" ]
                                    >> Event.simulate
                                        (Event.custom "mousemove"
                                            (Json.Encode.object
                                                [ ( "clientX", Json.Encode.float 320 )
                                                , ( "clientY", Json.Encode.float 240 )
                                                ]
                                            )
                                        )
                                    >> Event.expect (MoveTooltipHover 320 240 1440 900)
                                , Query.find [ testId "item-hover-tooltip" ]
                                    >> Query.has
                                        [ Selector.style "left" "336px"
                                        , Selector.style "top" "256px"
                                        , Selector.text "Lesser Healing Potion"
                                        , Selector.text "Defense: 185"
                                        , Selector.text "Chance to Block: 42%"
                                        , Selector.text "Durability: 20 of 20"
                                        , Selector.text "Restores 45 Life"
                                        , Selector.text "Sigon's Complete Steel"
                                        , Selector.text "2 ITEMS"
                                        , Selector.text "Active"
                                        , Selector.text "+20% Increased Chance of Blocking"
                                        , Selector.text "2 SET"
                                        , Selector.text "Inactive"
                                        , Selector.text "10% Life stolen per hit"
                                        , Selector.text "Sigon's Guard"
                                        , Selector.text "Socketed: Perfect Diamond"
                                        ]
                                , \_ ->
                                    viewAModel
                                        |> Update.update (HoverItem (Just 900))
                                        |> Tuple.first
                                        |> Update.update (MoveTooltipHover 1380 860 1440 900)
                                        |> Tuple.first
                                        |> Workspace.view
                                        |> Query.fromHtml
                                        |> Query.find [ testId "item-hover-tooltip" ]
                                        |> Query.has
                                            [ Selector.style "right" "76px"
                                            , Selector.style "bottom" "54px"
                                            ]
                                ]
                    ]
                    ()
        , test "Cycle 12 View A renders Rust-projected allowedMoveTargets, belt restriction, MoveItem, and Undo/Redo" <|
            \_ ->
                let
                    nonConsumableModel =
                        let
                            base =
                                loadedModel
                                    |> Update.update (SwitchView ViewA)
                                    |> Tuple.first
                        in
                        { base
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | selectedMoveItemIndex = Just 0
                                            , allowedMoveTargets = [ { container = Stash, x = 5, y = 6 } ]
                                            , beltMoveRestrictedReason = Just "Only 1x1 belt consumables can be placed in the belt."
                                            , canUndo = True
                                            , canRedo = True
                                        }
                                    )
                                    base.session
                        }

                    potionModel =
                        let
                            base =
                                loadedModel
                                    |> Update.update (SwitchView ViewA)
                                    |> Tuple.first

                            potion =
                                { index = 901
                                , code = "hp1"
                                , nameEn = "Minor Healing Potion"
                                , nameKo = "하급 치유 물약"
                                , quality = QualityNormal
                                , container = Inventory
                                , slotLabel = Nothing
                                , x = 0
                                , y = 0
                                , width = 1
                                , height = 1
                                , itemLevel = 1
                                , affixLevel = 1
                                , baseAttributes = []
                                , baseAttributesKo = []
                                , properties = []
                                , propertiesKo = []
                                , setName = Nothing
                                , setNameKo = Nothing
                                , setPieces = []
                                , setPiecesKo = []
                                , pieceSetBonuses = []
                                , setBonuses = []
                                , socketCount = 0
                                , socketedNames = []
                                , socketedItems = []
                                , imageUrl = Nothing
                                , isBeltConsumable = True
                                , detailedProperties = []
                                , defense = Nothing
                                , currentDurability = Nothing
                                , maxDurability = Nothing
                                , quantity = Nothing
                                , isEthereal = False
                                , isIdentified = True
                                , maxSockets = 0
                                , itemTypes = []
                                , affixSlots = [], uniqueVersion = Nothing, uniqueEffects = [], rareName1 = Nothing, rareName2 = Nothing, editPolicy = Editable, allowedQualityTargets = [], allowedFreeQualityTargets = [], maxQuantity = Nothing, isSocketableInsert = False, matchedRunewordId = Nothing, matchedRunewordNameEn = Nothing, matchedRunewordNameKo = Nothing, isRunewordUnapplied = False
                                }
                        in
                        { base
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | runeCatalog =
                                                [ { code = "r01", label = "R01 · El", nameEn = "El Rune", nameKo = "엘 룬", reqLevel = 11 }
                                                , { code = "r08", label = "R08 · Ral", nameEn = "Ral Rune", nameKo = "랄 룬", reqLevel = 19 }
                                                ]
                                            , items = potion :: s.items
                                            , selectedMoveItemIndex = Just 901
                                            , allowedMoveTargets = [ { container = Belt, x = 2, y = 0 } ]
                                            , beltMoveRestrictedReason = Nothing
                                        }
                                    )
                                    base.session
                        }
                in
                Expect.all
                    [ \_ ->
                        Workspace.view nonConsumableModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "belt-restricted-pill" ]
                                    >> Query.has [ Selector.text "Belt restricted (consumables only)" ]
                                , Query.find [ testId "spatial-grid-belt" ]
                                    >> Query.has [ Selector.class "is-restricted" ]
                                , Query.find [ testId "grid-cell-stash-5-6" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (MoveSelectedItemTo Stash 5 6)
                                , Query.find [ testId "grid-cell-belt-0-0" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (MoveSelectedItemTo Belt 0 0)
                                , Query.find [ testId "undo-btn" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect ClickUndo
                                , Query.find [ testId "redo-btn" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect ClickRedo
                                ]
                    , \_ ->
                        nonConsumableModel
                            |> Update.update (MoveTooltipHover 320 240 1440 900)
                            |> Tuple.first
                            |> Workspace.view
                            |> Query.fromHtml
                            |> Query.find [ testId "held-item-ghost" ]
                            |> Query.has
                                [ Selector.style "left" "320px"
                                , Selector.style "top" "240px"
                                ]
                    , \_ ->
                        nonConsumableModel
                            |> Update.update (HoverDropTarget (Just { container = Stash, x = 5, y = 6 }))
                            |> Tuple.first
                            |> Workspace.view
                            |> Query.fromHtml
                            |> Query.find [ testId "grid-footprint-preview-stash" ]
                            |> Query.has [ Selector.class "valid" ]
                    , \_ ->
                        nonConsumableModel
                            |> Update.update (HoverDropTarget (Just { container = Belt, x = 0, y = 0 }))
                            |> Tuple.first
                            |> Workspace.view
                            |> Query.fromHtml
                            |> Query.find [ testId "grid-footprint-preview-belt" ]
                            |> Query.has [ Selector.class "invalid" ]
                    , \_ ->
                        Update.update (SelectItem (Just 0)) nonConsumableModel
                            |> Tuple.second
                            |> Expect.equal (EmitIntent (Protocol.SelectItemForMove { itemIndex = Just 0 }))
                    , \_ ->
                        Update.update (MoveSelectedItemTo Stash 5 6) nonConsumableModel
                            |> Tuple.second
                            |> Expect.equal
                                (EmitIntent
                                    (Protocol.MoveItem
                                        { itemIndex = 0
                                        , targetContainer = Stash
                                        , x = 5
                                        , y = 6
                                        }
                                    )
                                )
                    , \_ ->
                        Update.update ClickUndo nonConsumableModel
                            |> Tuple.second
                            |> Expect.equal (EmitIntent Protocol.Undo)
                    , \_ ->
                        Update.update ClickRedo nonConsumableModel
                            |> Tuple.second
                            |> Expect.equal (EmitIntent Protocol.Redo)
                    , \_ ->
                        Workspace.view potionModel
                            |> Query.fromHtml
                            |> Query.find [ testId "grid-cell-belt-2-0" ]
                            >> Event.simulate Event.click
                            >> Event.expect (MoveSelectedItemTo Belt 2 0)
                    ]
                    ()
        , test "Cycle 13 View A & B render shop sell/dispose, weapon swap I/II, gear breakpoints, and interactive 30-skill tree" <|
            \_ ->
                let
                    holdingViewA =
                        let
                            base =
                                loadedModel
                                    |> Update.update (SwitchView ViewA)
                                    |> Tuple.first
                        in
                        { base
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | selectedMoveItemIndex = Just 0
                                            , allowedMoveTargets = [ { container = TempInventory, x = 2, y = 1 } ]
                                        }
                                    )
                                    base.session
                        }
                            |> Update.update (HoverDropTarget (Just { container = Shop, x = 0, y = 0 }))
                            |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Workspace.view holdingViewA
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shop-dispose-grid" ]
                                    >> Query.has [ Selector.class "shop-sell-drop-active" ]
                                , Query.find [ testId "shop-dispose-grid" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect ClickDisposeHeldItem
                                , Query.find [ testId "weapon-swap-preview-btn" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect ClickToggleWeaponSwap
                                , Query.find [ testId "bp-fcr" ]
                                    >> Query.has [ Selector.text "20%" ]
                                , Query.find [ testId "bp-mf" ]
                                    >> Query.has [ Selector.text "55%" ]
                                , Query.find [ testId "bp-skills" ]
                                    >> Query.has [ Selector.text "+2" ]
                                ]
                    , \_ ->
                        Workspace.view loadedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "skill-node-221" ]
                                    >> Query.has [ Selector.text "Raven", Selector.text "5/20 (+2)" ]
                                , Query.find [ testId "skill-plus-221" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ClickAdjustSkillRank 221 1)
                                , Query.find [ testId "skill-minus-221" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ClickAdjustSkillRank 221 -1)
                                , Query.find [ testId "reset-skills-btn" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect ClickResetSkills
                                ]
                    ]
                    ()
        , test "Equipment item can be picked up and placed back onto the same or another equipment slot" <|
            \_ ->
                let
                    ringItem =
                        { index = 0
                        , code = "rin"
                        , nameEn = "Nagelring"
                        , nameKo = "나겔링"
                        , quality = QualityUnique
                        , container = Equipment
                        , slotLabel = Just "Ring1"
                        , x = 0
                        , y = 0
                        , width = 1
                        , height = 1
                        , itemLevel = 10
                        , affixLevel = 10
                        , baseAttributes = []
                        , baseAttributesKo = []
                        , properties = []
                        , propertiesKo = []
                        , setName = Nothing
                        , setNameKo = Nothing
                        , setPieces = []
                        , setPiecesKo = []
                        , pieceSetBonuses = []
                        , setBonuses = []
                        , socketCount = 0
                        , socketedNames = []
                        , socketedItems = []
                        , imageUrl = Nothing
                        , isBeltConsumable = False
                        , detailedProperties = []
                        , defense = Nothing
                        , currentDurability = Nothing
                        , maxDurability = Nothing
                        , quantity = Nothing
                        , isEthereal = False
                        , isIdentified = True
                        , maxSockets = 0
                        , itemTypes = []
                        , affixSlots = [], uniqueVersion = Nothing, uniqueEffects = [], rareName1 = Nothing, rareName2 = Nothing, editPolicy = Editable, allowedQualityTargets = [], allowedFreeQualityTargets = [], maxQuantity = Nothing, isSocketableInsert = False, matchedRunewordId = Nothing, matchedRunewordNameEn = Nothing, matchedRunewordNameKo = Nothing, isRunewordUnapplied = False
                        }

                    baseViewA =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    withEquip =
                        { baseViewA
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | runeCatalog =
                                                [ { code = "r01", label = "R01 · El", nameEn = "El Rune", nameKo = "엘 룬", reqLevel = 11 }
                                                , { code = "r08", label = "R08 · Ral", nameEn = "Ral Rune", nameKo = "랄 룬", reqLevel = 19 }
                                                ]
                                            , items = [ ringItem ]
                                            , selectedMoveItemIndex = Nothing
                                            , allowedMoveTargets = []
                                        }
                                    )
                                    baseViewA.session
                        }

                    holdingEquip =
                        { withEquip
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | selectedMoveItemIndex = Just 0
                                            , allowedMoveTargets =
                                                [ { container = Equipment, x = 6, y = 0 }
                                                , { container = Equipment, x = 7, y = 0 }
                                                ]
                                        }
                                    )
                                    withEquip.session
                        }
                in
                Expect.all
                    [ \_ ->
                        Workspace.view withEquip
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "move-mode-bar" ]
                                    >> Query.has [ Selector.class "is-idle" ]
                                , Query.find [ testId "equip-slot-6" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (OpenActionPalette 0 240 180)
                                ]
                    , \_ ->
                        let
                            hoveredEquip =
                                holdingEquip
                                    |> Update.update (HoverDropTarget (Just { container = Equipment, x = 6, y = 0 }))
                                    |> Tuple.first
                        in
                        Expect.all
                            [ \_ ->
                                Workspace.view holdingEquip
                                    |> Query.fromHtml
                                    |> Expect.all
                                        [ Query.find [ testId "move-mode-bar" ]
                                            >> Query.hasNot [ Selector.class "is-idle" ]
                                        , Query.find [ testId "equip-slot-6" ]
                                            >> Query.has [ Selector.class "is-held-source" ]
                                        , Query.find [ testId "equip-slot-6" ]
                                            >> Query.hasNot [ Selector.class "footprint-valid" ]
                                        , Query.find [ testId "equip-slot-6" ]
                                            >> Event.simulate Event.click
                                            >> Event.expect (SelectItem Nothing)
                                        , Query.find [ testId "equip-slot-7" ]
                                            >> Event.simulate Event.click
                                            >> Event.expect (MoveSelectedItemTo Equipment 7 0)
                                        ]
                            , \_ ->
                                Workspace.view hoveredEquip
                                    |> Query.fromHtml
                                    |> Query.find [ testId "equip-slot-6" ]
                                    >> Query.has [ Selector.class "is-held-source", Selector.class "footprint-valid" ]
                            ]
                            ()
                    ]
                    ()
        , test "Cycle 14 Item Shop switches quality tabs and emits ClickSpawnShopItem on catalog tile click" <|
            \_ ->
                let
                    viewAModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (SelectShopQualityTab QualityUnique)
                            |> Tuple.first

                    runesGemsTabModel =
                        viewAModel
                            |> Update.update (SelectShopCategory "runes_gems")
                            |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Workspace.view viewAModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shop-item-uniq:345" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ClickSpawnShopItem "uniq:345")
                                , Query.find [ testId "shop-tab-normal" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SelectShopQualityTab QualityNormal)
                                ]
                    , \_ ->
                        Workspace.view runesGemsTabModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shop-tab-runes-gems" ]
                                    >> Query.has [ Selector.class "active" ]
                                , Query.find [ testId "shop-tab-normal" ]
                                    >> Query.hasNot [ Selector.class "active" ]
                                , Query.find [ testId "shop-item-base:r33" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ClickSpawnShopItem "base:r33")
                                ]
                    ]
                    ()
        , test "Cycle 15 revision guard ignores stale responses and preserves cached shopCatalog across intents" <|
            \_ ->
                let
                    decodeEnvelopeJson raw =
                        case Json.Decode.decodeString Json.Decode.value raw of
                            Ok val ->
                                val

                            Err _ ->
                                Json.Encode.null

                    newerEmptyCatalogJson =
                        sampleSessionJson
                            |> String.replace "\"revision\": 1," "\"revision\": 2,"
                            |> String.replace "\"char_level\": 31," "\"char_level\": 99,"
                            |> String.replace "\"catalog_id\": \"uniq:345\"," "\"__unused_marker\": \"x\","

                    newerMinimalJson =
                        sampleSessionJson
                            |> String.replace "\"revision\": 1," "\"revision\": 2,"
                            |> String.replace "\"dirty\": false," "\"dirty\": true,"
                            |> String.replace "\"char_level\": 31," "\"char_level\": 99,"
                            |> (\s ->
                                    case String.indexes "\"shop_catalog\": [" s of
                                        idx :: _ ->
                                            String.left idx s ++ "\"shop_catalog\": [], \"stat_catalog\": [], \"param_catalog\": { \"classes\": [], \"elements\": [], \"skill_tabs\": [], \"skills\": [], \"monster_types\": [], \"packed_skill\": { \"stride\": 64, \"min_level\": 1, \"max_level\": 63 } }, \"affix_catalog\": [], \"rare_name_catalog\": [], \"rune_catalog\": [], \"unique_catalog\": [], \"runeword_catalog\": [], \"active_item_draft\": null, \"shop_grid\": { \"width\": 10, \"height\": 6, \"cell_px\": 40 }, \"shop_ilvl_min\": 70, \"shop_ilvl_max\": 90, \"shop_rolled_items\": [], \"is_hardcore\": false, \"shared_stash\": null }, \"rejection\": null }"

                                        _ ->
                                            s
                               )

                    staleJson =
                        sampleSessionJson
                            |> String.replace "\"revision\": 1," "\"revision\": 1,"
                            |> String.replace "\"dirty\": false," "\"dirty\": true,"
                            |> String.replace "\"char_level\": 31," "\"char_level\": 12,"

                    afterNewer =
                        loadedModel
                            |> Update.update (ReceiveSessionEnvelope (decodeEnvelopeJson newerMinimalJson))
                            |> Tuple.first

                    afterStale =
                        afterNewer
                            |> Update.update (ReceiveSessionEnvelope (decodeEnvelopeJson staleJson))
                            |> Tuple.first

                    _ =
                        newerEmptyCatalogJson
                in
                Expect.all
                    [ \_ ->
                        afterNewer.session
                            |> Maybe.map .charLevel
                            |> Expect.equal (Just 99)
                    , \_ ->
                        afterNewer.session
                            |> Maybe.map (.shopCatalog >> List.length)
                            |> Expect.equal (Just 2)
                    , \_ ->
                        afterStale.session
                            |> Maybe.map .charLevel
                            |> Expect.equal (Just 99)
                    ]
                    ()
        , test "Cycle 18 View A Zone 4 Mercenary Dual Stage emits SelectMercAct, item pickup, and Replaced Staging actions" <|
            \_ ->
                let
                    viewAModel =
                        loadedModel
                            |> Update.update (SwitchView State.UiState.ViewA)
                            |> Tuple.first

                    withDismissedModel =
                        { viewAModel
                            | session =
                                viewAModel.session
                                    |> Maybe.map
                                        (\s ->
                                            let
                                                oldMerc =
                                                    s.merc
                                            in
                                            { s
                                                | merc =
                                                    { oldMerc
                                                        | dismissed =
                                                            Just
                                                                { actIndex = 2
                                                                , className = "Desert Mercenary (Act 2)"
                                                                , subtypeName = "N/A"
                                                                , level = 28
                                                                , remainingItems = 0
                                                                }
                                                    }
                                            }
                                        )
                        }

                    withHoldingMercModel =
                        { viewAModel
                            | session =
                                viewAModel.session
                                    |> Maybe.map
                                        (\s ->
                                            let
                                                mercItem =
                                                    List.head s.mercItems
                                                        |> Maybe.map (\it -> { it | index = 50 })
                                            in
                                            { s
                                                | items = []
                                                , mercItems =
                                                    case mercItem of
                                                        Just it ->
                                                            [ it ]

                                                        Nothing ->
                                                            []
                                                , selectedMoveItemIndex = Just 50
                                                , allowedMoveTargets = [ { container = Stash, x = 0, y = 0 } ]
                                            }
                                        )
                        }
                in
                Expect.all
                    [ \_ ->
                        Workspace.view viewAModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "merc-station-act-2" ]
                                    >> Query.has [ Selector.class "is-active" ]
                                , Query.find [ testId "merc-station-act-1" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SelectMercAct 1)
                                , Query.findAll [ testId "merc-station-subtype-selector" ]
                                    >> Query.count (Expect.equal 0)
                                , Query.find [ testId "merc-slot-4" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (OpenActionPalette 0 240 180)
                                , Query.find [ testId "btn-restore-merc" ]
                                    >> Query.has [ Selector.disabled True ]
                                ]
                    , \_ ->
                        Workspace.view withDismissedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "btn-restore-merc" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect RestoreReplacedMerc
                                , Query.find [ testId "btn-reclaim-merc" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ClearReplacedMerc True)
                                , Query.find [ testId "btn-delete-merc" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ClearReplacedMerc False)
                                ]
                    , \_ ->
                        Workspace.view withHoldingMercModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "grid-cell-stash-0-0" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (MoveSelectedItemTo Stash 0 0)
                                , Query.find [ testId "merc-slot-4" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SelectItem Nothing)
                                ]
                    ]
                    ()
        , test "Cycle 19 Action Palette, Edit/Duplicate/Delete Context Menu, and Hover Keyboard Shortcuts" <|
            \_ ->
                let
                    viewAModel =
                        loadedModel
                            |> Update.update (SwitchView State.UiState.ViewA)
                            |> Tuple.first

                    withInvItem =
                        { viewAModel
                            | session =
                                viewAModel.session
                                    |> Maybe.map
                                        (\s ->
                                            let
                                                invItem =
                                                    { index = 0
                                                    , code = "cm1"
                                                    , nameEn = "Small Charm"
                                                    , nameKo = "작은 부적"
                                                    , quality = QualityMagic
                                                    , container = Inventory
                                                    , slotLabel = Nothing
                                                    , x = 0
                                                    , y = 0
                                                    , width = 1
                                                    , height = 1
                                                    , itemLevel = 10
                                                    , affixLevel = 10
                                                    , baseAttributes = []
                                                    , baseAttributesKo = []
                                                    , properties = []
                                                    , propertiesKo = []
                                                    , setName = Nothing
                                                    , setNameKo = Nothing
                                                    , setPieces = []
                                                    , setPiecesKo = []
                                                    , pieceSetBonuses = []
                                                    , setBonuses = []
                                                    , socketCount = 0
                                                    , socketedNames = []
                                                    , socketedItems = []
                                                    , imageUrl = Nothing
                                                    , isBeltConsumable = False
                                                    , defense = Nothing
                                                    , currentDurability = Nothing
                                                    , maxDurability = Nothing
                                                    , quantity = Nothing
                                                    , isEthereal = False
                                                    , isIdentified = True
                                                    , maxSockets = 0
                                                    , itemTypes = []
                                                    , affixSlots = [], uniqueVersion = Nothing, uniqueEffects = [], rareName1 = Nothing, rareName2 = Nothing, editPolicy = Editable, allowedQualityTargets = [], allowedFreeQualityTargets = [], maxQuantity = Nothing, isSocketableInsert = False, matchedRunewordId = Nothing, matchedRunewordNameEn = Nothing, matchedRunewordNameKo = Nothing, isRunewordUnapplied = False
                                                    , detailedProperties = []
                                                    }
                                            in
                                            { s | items = [ invItem ] }
                                        )
                        }

                    paletteOpened =
                        withInvItem
                            |> Update.update (OpenActionPalette 0 120 140)
                            |> Tuple.first

                    contextOpened =
                        withInvItem
                            |> Update.update (OpenContextMenu 0 160 180)
                            |> Tuple.first

                    hoveredModel =
                        withInvItem
                            |> Update.update (HoverItem (Just 0))
                            |> Tuple.first

                    ( _, spaceOut ) =
                        Update.update
                            (HandleKeyShortcut { key = " ", code = "Space", ctrlKey = False, altKey = False, metaKey = False, isInput = False })
                            hoveredModel

                    ( _, quickStashOut ) =
                        Update.update
                            (HandleKeyShortcut { key = "s", code = "KeyS", ctrlKey = False, altKey = False, metaKey = False, isInput = False })
                            hoveredModel
                in
                Expect.all
                    [ \_ ->
                        Workspace.view withInvItem
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "grid-item-0" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (OpenActionPalette 0 240 180)
                                , Query.find [ testId "grid-item-0" ]
                                    >> Event.simulate (Event.custom "contextmenu" (Json.Encode.object []))
                                    >> Event.expect (OpenContextMenu 0 240 180)
                                ]
                    , \_ ->
                        Workspace.view paletteOpened
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "item-action-palette" ]
                                    >> Query.has [ Selector.text "Quick Actions" ]
                                , Query.find [ testId "palette-action-pick" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SelectItem (Just 0))
                                , Query.find [ testId "palette-action-forge" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ContextEditItem 0)
                                , Query.find [ testId "palette-action-duplicate" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ContextDuplicateItem 0)
                                , Query.find [ testId "palette-action-delete" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ContextDeleteItem 0)
                                , Query.find [ testId "palette-action-stash" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (QuickMoveItem 0 Stash)
                                ]
                    , \_ ->
                        Workspace.view contextOpened
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "item-context-menu" ]
                                    >> Query.has [ Selector.text "Forge Item" ]
                                , Query.find [ testId "context-action-edit" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ContextEditItem 0)
                                , Query.find [ testId "context-action-duplicate" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ContextDuplicateItem 0)
                                , Query.find [ testId "context-action-delete" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ContextDeleteItem 0)
                                ]
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SelectItemForMove { itemIndex = Just 0 }))
                            spaceOut
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.QuickMoveItem { itemIndex = 0, targetContainer = Stash }))
                            quickStashOut
                    ]
                    ()
        , test "Cycle 20 3-Column Item Option Editor Modal opens, filters stat_catalog, emits Add/RemoveItemProperty, and closes on Esc" <|
            \_ ->
                let
                    viewAModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (SelectShopQualityTab QualityUnique)
                            |> Tuple.first

                    modalOpened =
                        viewAModel
                            |> Update.update (ContextEditItem 0)
                            |> Tuple.first
                            |> Update.update (SetItemEditorSearch "faster")
                            |> Tuple.first

                    statSelected =
                        modalOpened
                            |> Update.update (SelectItemEditorInjectStat 105 20)
                            |> Tuple.first

                    ( closedByEsc, _ ) =
                        statSelected
                            |> Update.update
                                (HandleKeyShortcut
                                    { key = "Escape"
                                    , code = "Escape"
                                    , ctrlKey = False
                                    , altKey = False
                                    , metaKey = False
                                    , isInput = False
                                    }
                                )
                in
                Expect.all
                    [ \_ ->
                        Workspace.view statSelected
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "item-editor-modal" ]
                                    >> Query.has [ Selector.text "Item Forge Studio" ]
                                , Query.find [ testId "modal-catalog-stat-105" ]
                                    >> Query.has [ Selector.text "item_fastercastrate" ]
                                , Query.find [ testId "btn-inject-stat" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (AddItemProperty 0 105 20 0)
                                , Query.find [ testId "item-editor-close-btn" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect CloseItemEditorModal
                                ]
                    , \_ ->
                        Expect.equal Nothing (ForgeState.modalIndex closedByEsc.ui.forge)
                    ]
                    ()
        , test "Space drop clamps multi-cell held item to green footprint anchor at grid edge" <|
            \_ ->
                let
                    holdingModel =
                        { loadedModel
                            | session =
                                loadedModel.session
                                    |> Maybe.map
                                        (\baseSession ->
                                            { baseSession
                                                | items =
                                                    List.map
                                                        (\it ->
                                                            if it.index == 0 then
                                                                { it | width = 2, height = 2 }

                                                            else
                                                                it
                                                        )
                                                        baseSession.items
                                                , selectedMoveItemIndex = Just 0
                                            }
                                        )
                        }
                            |> Update.update (HoverDropTarget (Just { container = Inventory, x = 9, y = 3 }))
                            |> Tuple.first

                    ( _, spaceDropOut ) =
                        holdingModel
                            |> Update.update
                                (HandleKeyShortcut
                                    { key = " "
                                    , code = "Space"
                                    , ctrlKey = False
                                    , altKey = False
                                    , metaKey = False
                                    , isInput = False
                                    }
                                )
                in
                Expect.equal
                    (EmitIntent (Protocol.MoveItem { itemIndex = 0, targetContainer = Inventory, x = 8, y = 2 }))
                    spaceDropOut
        , test "Multi-cell 2x2 pocket snaps to valid anchor when hovering middle, right, or bottom cells" <|
            \_ ->
                let
                    pocketModel =
                        { loadedModel
                            | session =
                                loadedModel.session
                                    |> Maybe.map
                                        (\baseSession ->
                                            { baseSession
                                                | items =
                                                    List.map
                                                        (\it ->
                                                            if it.index == 0 then
                                                                { it | width = 2, height = 2 }

                                                            else
                                                                it
                                                        )
                                                        baseSession.items
                                                , selectedMoveItemIndex = Just 0
                                                , allowedMoveTargets = [ { container = Inventory, x = 0, y = 0 } ]
                                            }
                                        )
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    checkPocketCell ( hx, hy, sub ) _ =
                        let
                            hovered =
                                pocketModel
                                    |> Update.update (HoverDropTargetSub (Just { container = Inventory, x = hx, y = hy }) sub)
                                    |> Tuple.first

                            ( _, spaceOut ) =
                                hovered
                                    |> Update.update
                                        (HandleKeyShortcut
                                            { key = " "
                                            , code = "Space"
                                            , ctrlKey = False
                                            , altKey = False
                                            , metaKey = False
                                            , isInput = False
                                            }
                                        )
                        in
                        Expect.all
                            [ \_ ->
                                Workspace.view hovered
                                    |> Query.fromHtml
                                    |> Query.find [ testId "grid-footprint-preview-inventory" ]
                                    |> Query.has [ Selector.class "valid" ]
                            , \_ ->
                                Expect.equal
                                    (EmitIntent (Protocol.MoveItem { itemIndex = 0, targetContainer = Inventory, x = 0, y = 0 }))
                                    spaceOut
                            ]
                            ()
                in
                Expect.all
                    (List.map checkPocketCell
                        [ ( 0, 0, ( 1, 1 ) )
                        , ( 1, 0, ( 0, 1 ) )
                        , ( 0, 1, ( 1, 0 ) )
                        , ( 1, 1, ( 0, 0 ) )
                        ]
                    )
                    ()
        , test "Centered drop anchor aligns 2x3 held ghost item vertically around cursor" <|
            \_ ->
                let
                    openStashTargets =
                        List.concatMap
                            (\y -> List.map (\x -> { container = Stash, x = x, y = y }) (List.range 0 8))
                            (List.range 0 7)
                in
                Expect.equal
                    ( 4, 4 )
                    (State.UiState.resolveGridDropAnchor openStashTargets Stash 2 3 4 5)
        , test "Equipment and MercEquipment body slots keep exact (bodyLoc, 0) without centering y=-1" <|
            \_ ->
                Expect.all
                    [ \_ -> Expect.equal ( 5, 0 ) (State.UiState.resolveGridDropAnchor [] Equipment 2 3 5 0)
                    , \_ -> Expect.equal ( 3, 0 ) (State.UiState.resolveGridDropAnchor [] MercEquipment 2 3 3 0)
                    ]
                    ()
        , test "Space pickup initializes hoveredDropTarget so immediate second Space drops Equipment item back" <|
            \_ ->
                let
                    hoveredEquip =
                        { loadedModel
                            | session =
                                loadedModel.session
                                    |> Maybe.map
                                        (\baseSession ->
                                            { baseSession
                                                | items =
                                                    List.map
                                                        (\it ->
                                                            if it.index == 0 then
                                                                { it | container = Equipment, slotLabel = Just "Weapon2", width = 2, height = 3 }

                                                            else
                                                                it
                                                        )
                                                        baseSession.items
                                            }
                                        )
                        }
                            |> Update.update (HoverItem (Just 0))
                            |> Tuple.first

                    spaceKey =
                        HandleKeyShortcut
                            { key = " "
                            , code = "Space"
                            , ctrlKey = False
                            , altKey = False
                            , metaKey = False
                            , isInput = False
                            }

                    ( pickedModel, pickupOut ) =
                        Update.update spaceKey hoveredEquip

                    holdingModel =
                        { pickedModel
                            | session =
                                pickedModel.session
                                    |> Maybe.map (\s -> { s | selectedMoveItemIndex = Just 0 })
                        }

                    ( _, dropOut ) =
                        Update.update spaceKey holdingModel
                in
                Expect.all
                    [ \_ -> Expect.equal (EmitIntent (Protocol.SelectItemForMove { itemIndex = Just 0 })) pickupOut
                    , \_ -> Expect.equal (Just { container = Equipment, x = 5, y = 0 }) (SpatialState.hoveredDropTarget pickedModel.ui.spatial)
                    , \_ -> Expect.equal (EmitIntent (Protocol.MoveItem { itemIndex = 0, targetContainer = Equipment, x = 5, y = 0 })) dropOut
                    ]
                    ()
        , test "Cycle 21: View A inline gold editors emit FocusField/EditFocusedInput/CommitFocusedInput and socketed viewer renders child gems/runes" <|
            \_ ->
                let
                    viewAModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (SelectShopQualityTab QualityUnique)
                            |> Tuple.first
                            |> Update.update (SelectItem (Just 0))
                            |> Tuple.first

                    -- Promote merc_items[0] (Insight, 4 sockets) into session.items with index 99 for inspector socketed-viewer check
                    socketedViewAModel =
                        { viewAModel
                            | session =
                                viewAModel.session
                                    |> Maybe.map
                                        (\s ->
                                            let
                                                insight =
                                                    s.mercItems
                                                        |> List.head
                                                        |> Maybe.map (\it -> { it | index = 99 })
                                            in
                                            case insight of
                                                Just it ->
                                                    { s | items = s.items ++ [ it ] }

                                                Nothing ->
                                                    s
                                        )
                            , ui =
                                viewAModel.ui
                                    |> State.UiState.openItemEditorModal 99
                        }
                in
                Workspace.view socketedViewAModel
                    |> Query.fromHtml
                    |> Expect.all
                        [ Query.find [ testId "viewa-input-gold-stash" ]
                            >> Event.simulate (Event.input "500000")
                            >> Event.expect (EditFocusedInput "500000")
                        , Query.find [ testId "viewa-input-gold-inventory" ]
                            >> Event.simulate (Event.input "12345")
                            >> Event.expect (EditFocusedInput "12345")
                        , Query.find [ testId "socketed-items-viewer" ]
                            >> Query.has
                                [ Selector.text "Socketed Gems / Runes"
                                , Selector.text "4 / 4"
                                , Selector.text "Ral Rune"
                                , Selector.text "+30% Fire Resist"
                                , Selector.text "Sol Rune"
                                ]
                        ]
        , test "F key shortcut opens item editor modal for hovered or selected item" <|
            \_ ->
                let
                    hoveredModel =
                        loadedModel
                            |> Update.update (HoverItem (Just 0))
                            |> Tuple.first

                    ( afterHoverF, _ ) =
                        hoveredModel
                            |> Update.update
                                (HandleKeyShortcut
                                    { key = "f"
                                    , code = "KeyF"
                                    , ctrlKey = False
                                    , altKey = False
                                    , metaKey = False
                                    , isInput = False
                                    }
                                )

                    selectedModel =
                        loadedModel
                            |> Update.update (SelectItem (Just 0))
                            |> Tuple.first

                    ( afterSelectF, _ ) =
                        selectedModel
                            |> Update.update
                                (HandleKeyShortcut
                                    { key = "f"
                                    , code = "KeyF"
                                    , ctrlKey = False
                                    , altKey = False
                                    , metaKey = False
                                    , isInput = False
                                    }
                                )

                    ( afterEsc, _ ) =
                        afterSelectF
                            |> Update.update
                                (HandleKeyShortcut
                                    { key = "Escape"
                                    , code = "Escape"
                                    , ctrlKey = False
                                    , altKey = False
                                    , metaKey = False
                                    , isInput = False
                                    }
                                )
                in
                Expect.all
                    [ \_ -> Expect.equal (Just 0) (ForgeState.modalIndex afterHoverF.ui.forge)
                    , \_ -> Expect.equal (Just 0) (ForgeState.modalIndex afterSelectF.ui.forge)
                    , \_ -> Expect.equal Nothing (ForgeState.modalIndex afterEsc.ui.forge)
                    ]
                    ()
        , test "Direct integer input commits item_def and item_prop delta while rejecting invalid input" <|
            \_ ->
                let
                    propModel =
                        { loadedModel
                            | session =
                                loadedModel.session
                                    |> Maybe.map
                                        (\s ->
                                            { s
                                                | items =
                                                    List.map
                                                        (\it ->
                                                            if it.index == 0 then
                                                                { it
                                                                    | detailedProperties =
                                                                        [ { statId = 0
                                                                          , name = "Strength"
                                                                          , labelKo = "힘"
                                                                          , value = 10
                                                                          , minValue = 0
                                                                          , maxValue = 50
                                                                          , param = 0
                                                                          , paramBits = 0
                                                                          , valueLabel = "Value"
                                                                          , paramLabel = "Param"
                                                                          , paramKind = Protocol.ParamNone
                                                                          , paramPreview = Nothing
                                                                          , paramPreviewKo = Nothing
                                                                          , chargeSkillId = Nothing
                                                                          , chargeLevel = Nothing
                                                                          , chargeCurrent = Nothing
                                                                          , chargeMax = Nothing
                                                                          , affixSource = Nothing, affixMinValue = Nothing, affixMaxValue = Nothing, affixRangeStrict = False
                                                                          }
                                                                        ]
                                                                }

                                                            else
                                                                it
                                                        )
                                                        s.items
                                            }
                                        )
                        }

                    ( defModel, defOut ) =
                        propModel
                            |> Update.update (FocusField "item_def:0" "10")
                            |> Tuple.first
                            |> Update.update (EditFocusedInput "250")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput

                    ( badModel, badOut ) =
                        propModel
                            |> Update.update (FocusField "item_qty:0" "1")
                            |> Tuple.first
                            |> Update.update (EditFocusedInput "xyz")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput

                    ( _, propOut ) =
                        propModel
                            |> Update.update (FocusField "item_prop:0:0" "10")
                            |> Tuple.first
                            |> Update.update (EditFocusedInput "17")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput
                in
                Expect.all
                    [ \_ ->
                        Expect.equal
                            (EmitIntent
                                (Protocol.MutateItemBase
                                    { itemIndex = 0
                                    , defense = Just 250
                                    , currentDurability = Nothing
                                    , maxDurability = Nothing
                                    , quantity = Nothing
                                    , isEthereal = Nothing
                                    }
                                )
                            )
                            defOut
                    , \_ -> Expect.equal Nothing defModel.ui.focusedInput
                    , \_ -> Expect.equal NoOut badOut
                    , \_ ->
                        Expect.equal
                            True
                            (badModel.ui.statusBanner
                                |> Maybe.map (String.contains "Invalid integer")
                                |> Maybe.withDefault False
                            )
                    , \_ ->
                        Expect.equal
                            (EmitIntent
                                (Protocol.MutateItemProperty
                                    { itemIndex = 0
                                    , statId = 0
                                    , delta = 7
                                    }
                                )
                            )
                            propOut
                    ]
                    ()
        , test "Item Forge Studio notice bar shows focused range, clamps out-of-bounds values, and surfaces errors" <|
            \_ ->
                let
                    modalWithPropModel =
                        { loadedModel
                            | session =
                                loadedModel.session
                                    |> Maybe.map
                                        (\s ->
                                            { s
                                                | items =
                                                    List.map
                                                        (\it ->
                                                            if it.index == 0 then
                                                                { it
                                                                    | detailedProperties =
                                                                        [ { statId = 0
                                                                          , name = "Strength"
                                                                          , labelKo = "힘"
                                                                          , value = 10
                                                                          , minValue = 0
                                                                          , maxValue = 50
                                                                          , param = 0
                                                                          , paramBits = 0
                                                                          , valueLabel = "Value"
                                                                          , paramLabel = "Param"
                                                                          , paramKind = Protocol.ParamNone
                                                                          , paramPreview = Nothing
                                                                          , paramPreviewKo = Nothing
                                                                          , chargeSkillId = Nothing
                                                                          , chargeLevel = Nothing
                                                                          , chargeCurrent = Nothing
                                                                          , chargeMax = Nothing
                                                                          , affixSource = Nothing, affixMinValue = Nothing, affixMaxValue = Nothing, affixRangeStrict = False
                                                                          }
                                                                        ]
                                                                }

                                                            else
                                                                it
                                                        )
                                                        s.items
                                            }
                                        )
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    focusedModel =
                        modalWithPropModel
                            |> Update.update (FocusField "item_prop:0:0" "10")
                            |> Tuple.first

                    ( clampedHighModel, clampedHighOut ) =
                        focusedModel
                            |> Update.update (EditFocusedInput "999")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput

                    ( clampedLowModel, clampedLowOut ) =
                        focusedModel
                            |> Update.update (EditFocusedInput "-5")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput

                    ( invalidModalModel, invalidModalOut ) =
                        focusedModel
                            |> Update.update (EditFocusedInput "abc")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput
                in
                Expect.all
                    [ \_ ->
                        Workspace.view focusedModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "allowed range 0 .. 50" ]
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.MutateItemProperty { itemIndex = 0, statId = 0, delta = 40 }))
                            clampedHighOut
                    , \_ ->
                        Workspace.view clampedHighModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "clamped from 999 to 50" ]
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.MutateItemProperty { itemIndex = 0, statId = 0, delta = -10 }))
                            clampedLowOut
                    , \_ ->
                        Workspace.view clampedLowModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "clamped from -5 to 0" ]
                    , \_ -> Expect.equal NoOut invalidModalOut
                    , \_ ->
                        Workspace.view invalidModalModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "Invalid integer" ]
                    ]
                    ()
        , test "Space picks item back up immediately after dropping into Equipment slot without mouse move" <|
            \_ ->
                let
                    movingModel =
                        { loadedModel
                            | session =
                                loadedModel.session
                                    |> Maybe.map (\s -> { s | selectedMoveItemIndex = Just 0 })
                            , ui =
                                loadedModel.ui
                                    |> State.UiState.setHoveredItem Nothing
                                    |> State.UiState.setHoveredDropTarget (Just { container = Equipment, x = 1, y = 0 })
                        }

                    placedSession =
                        loadedModel.session
                            |> Maybe.map
                                (\s ->
                                    { s
                                        | selectedMoveItemIndex = Nothing
                                        , items =
                                            List.map
                                                (\it ->
                                                    if it.index == 0 then
                                                        { it | container = Equipment, slotLabel = Just "Head", x = 0, y = 0 }

                                                    else
                                                        it
                                                )
                                                s.items
                                    }
                                )

                    afterDropModel =
                        Update.applyEnvelope
                            { ok = True
                            , session = placedSession
                            , rejection = Nothing
                            }
                            movingModel

                    ( _, spaceOut ) =
                        afterDropModel
                            |> Update.update
                                (HandleKeyShortcut
                                    { key = " "
                                    , code = "Space"
                                    , ctrlKey = False
                                    , altKey = False
                                    , metaKey = False
                                    , isInput = False
                                    }
                                )
                in
                Expect.all
                    [ \_ -> Expect.equal (Just 0) (SpatialState.hoveredItemIndex afterDropModel.ui.spatial)
                    , \_ -> Expect.equal Nothing (SpatialState.hoveredDropTarget afterDropModel.ui.spatial)
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SelectItemForMove { itemIndex = Just 0 }))
                            spaceOut
                    ]
                    ()
        , test "Cycle 22 renders full stat_catalog beyond 40 entries and supports param injection" <|
            \_ ->
                let
                    largeCatalog =
                        List.range 0 59
                            |> List.map
                                (\i ->
                                    { statId = i
                                    , name = "stat_" ++ String.fromInt i
                                    , labelKo = ""
                                    , minValue = 0
                                    , maxValue = 100
                                    , paramBits =
                                        if i == 59 then
                                            9

                                        else
                                            0
                                    , valueLabel =
                                        if i == 59 then
                                            "Skill Level"

                                        else
                                            "Value"
                                    , paramLabel =
                                        if i == 59 then
                                            "Skill"

                                        else
                                            "Param"
                                    , paramKind =
                                        if i == 59 then
                                            Protocol.ParamSkill

                                        else
                                            Protocol.ParamNone
                                    }
                                )

                    modelWithLargeCatalog =
                        { loadedModel
                            | session =
                                loadedModel.session
                                    |> Maybe.map (\s -> { s | statCatalog = largeCatalog })
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first
                            |> Update.update (SelectItemEditorInjectStat 59 3)
                            |> Tuple.first
                            |> Update.update (SetItemEditorInjectParam "54")
                            |> Tuple.first
                in
                Workspace.view modelWithLargeCatalog
                    |> Query.fromHtml
                    |> Expect.all
                        [ Query.find [ testId "modal-catalog-stat-59" ]
                            >> Query.has [ Selector.text "#59 stat_59" ]
                        , Query.find [ testId "item-editor-inject-param" ]
                            >> Query.has [ Selector.text "#54 Teleport" ]
                        , Query.find [ testId "btn-inject-stat" ]
                            >> Event.simulate Event.click
                            >> Event.expect (AddItemProperty 0 59 3 54)
                        ]
        , test "Existing Properties edits both value and param with semantic labels and selector choices" <|
            \_ ->
                let
                    paramPropModel =
                        { loadedModel
                            | session =
                                loadedModel.session
                                    |> Maybe.map
                                        (\s ->
                                            { s
                                                | items =
                                                    List.map
                                                        (\it ->
                                                            if it.index == 0 then
                                                                { it
                                                                    | detailedProperties =
                                                                        [ { statId = 59
                                                                          , name = "item_singleskill"
                                                                          , labelKo = ""
                                                                          , value = 2
                                                                          , minValue = 0
                                                                          , maxValue = 30
                                                                          , param = 54
                                                                          , paramBits = 9
                                                                          , valueLabel = "Skill Level"
                                                                          , paramLabel = "Skill"
                                                                          , paramKind = Protocol.ParamSkill
                                                                          , paramPreview = Just "Teleport"
                                                                          , paramPreviewKo = Just "텔레포트"
                                                                          , chargeSkillId = Nothing
                                                                          , chargeLevel = Nothing
                                                                          , chargeCurrent = Nothing
                                                                          , chargeMax = Nothing
                                                                          , affixSource = Nothing, affixMinValue = Nothing, affixMaxValue = Nothing, affixRangeStrict = False
                                                                          }
                                                                        , { statId = 22
                                                                          , name = "monster_test"
                                                                          , labelKo = ""
                                                                          , value = 10
                                                                          , minValue = 0
                                                                          , maxValue = 100
                                                                          , param = 7
                                                                          , paramBits = 9
                                                                          , valueLabel = "Stat Value"
                                                                          , paramLabel = "Monster ID"
                                                                          , paramKind = Protocol.ParamRaw
                                                                          , paramPreview = Just "Fallen"
                                                                          , paramPreviewKo = Nothing
                                                                          , chargeSkillId = Nothing
                                                                          , chargeLevel = Nothing
                                                                          , chargeCurrent = Nothing
                                                                          , chargeMax = Nothing
                                                                          , affixSource = Nothing, affixMinValue = Nothing, affixMaxValue = Nothing, affixRangeStrict = False
                                                                          }
                                                                        ]
                                                                }

                                                            else
                                                                it
                                                        )
                                                        s.items
                                            }
                                        )
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    focusedRawParam =
                        paramPropModel
                            |> Update.update (FocusField "item_param:0:22" "7")
                            |> Tuple.first

                    ( _, commitRawParamOut ) =
                        focusedRawParam
                            |> Update.update (EditFocusedInput "12")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput
                in
                Expect.all
                    [ \_ ->
                        Workspace.view focusedRawParam
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-prop-row-59" ]
                                    >> Query.has [ Selector.text "Skill Level", Selector.text "Skill", Selector.text "Teleport" ]
                                , Query.find [ testId "modal-prop-param-input-59-toggle" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ToggleItemEditorSkillDropdown "modal-prop-param-input-59")
                                , Query.find [ testId "modal-prop-param-input-22" ]
                                    >> Query.has [ Selector.attribute (Html.Attributes.value "7") ]
                                , Query.find [ testId "item-editor-notice" ]
                                    >> Query.has [ Selector.text "Monster ID", Selector.text "allowed range 0 .. 511", Selector.text "Fallen" ]
                                ]
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetItemPropertyParam { itemIndex = 0, statId = 22, param = 12 }))
                            commitRawParamOut
                    ]
                    ()
        , test "Item Forge Studio validates and guides 2nd/3rd parameters (inject_param & Skill Level 1..63)" <|
            \_ ->
                let
                    packedModel =
                        { loadedModel
                            | session =
                                loadedModel.session
                                    |> Maybe.map
                                        (\s ->
                                            { s
                                                | statCatalog =
                                                    [ { statId = 198
                                                      , name = "item_skillonhit"
                                                      , labelKo = ""
                                                      , minValue = 1
                                                      , maxValue = 100
                                                      , paramBits = 16
                                                      , valueLabel = "Chance (%)"
                                                      , paramLabel = "Skill"
                                                      , paramKind = Protocol.ParamPackedSkill
                                                      }
                                                    ]
                                                , items =
                                                    List.map
                                                        (\it ->
                                                            if it.index == 0 then
                                                                { it
                                                                    | detailedProperties =
                                                                        [ { statId = 198
                                                                          , name = "item_skillonhit"
                                                                          , labelKo = ""
                                                                          , value = 10
                                                                          , minValue = 1
                                                                          , maxValue = 100
                                                                          , param = 54 * 64 + 5
                                                                          , paramBits = 16
                                                                          , valueLabel = "Chance (%)"
                                                                          , paramLabel = "Skill"
                                                                          , paramKind = Protocol.ParamPackedSkill
                                                                          , paramPreview = Just "Lv.5 Teleport (#54)"
                                                                          , paramPreviewKo = Nothing
                                                                          , chargeSkillId = Nothing
                                                                          , chargeLevel = Nothing
                                                                          , chargeCurrent = Nothing
                                                                          , chargeMax = Nothing
                                                                          , affixSource = Nothing, affixMinValue = Nothing, affixMaxValue = Nothing, affixRangeStrict = False
                                                                          }
                                                                        ]
                                                                }

                                                            else
                                                                it
                                                        )
                                                        s.items
                                            }
                                        )
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first
                            |> Update.update (SelectItemEditorInjectStat 198 10)
                            |> Tuple.first

                    focusedLvl =
                        packedModel
                            |> Update.update (FocusField "item_param_lvl:0:198" "5")
                            |> Tuple.first

                    ( clampedLvlModel, clampedLvlOut ) =
                        focusedLvl
                            |> Update.update (EditFocusedInput "99")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput

                    focusedInjectLvl =
                        packedModel
                            |> Update.update (FocusField "inject_param_lvl:198" "1")
                            |> Tuple.first

                    ( clampedInjectModel, _ ) =
                        focusedInjectLvl
                            |> Update.update (EditFocusedInput "99")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput
                in
                Expect.all
                    [ \_ ->
                        Workspace.view focusedLvl
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-prop-row-198" ]
                                    >> Query.has [ Selector.text "Chance (%) (1..100)", Selector.text "Skill", Selector.text "Skill Lv (1..63)", Selector.text "-10", Selector.text "+10" ]
                                , Query.find [ testId "item-editor-notice" ]
                                    >> Query.has [ Selector.text "Skill Level", Selector.text "allowed range 1 .. 63" ]
                                ]
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetItemPropertyParam { itemIndex = 0, statId = 198, param = 54 * 64 + 63 }))
                            clampedLvlOut
                    , \_ ->
                        Workspace.view clampedLvlModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "clamped from 99 to 63" ]
                    , \_ ->
                        Workspace.view focusedInjectLvl
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "Inject #198", Selector.text "allowed range 1 .. 63" ]
                    , \_ -> Expect.equal 63 (modBy 64 (ForgeState.injectParam clampedInjectModel.ui.forge))
                    ]
                    ()
        , test "Stepper +/- buttons surface allowed range and boundary warnings without input focus" <|
            \_ ->
                let
                    modalModel =
                        { loadedModel
                            | session =
                                loadedModel.session
                                    |> Maybe.map
                                        (\s ->
                                            { s
                                                | statCatalog =
                                                    [ { statId = 198
                                                      , name = "item_skillonhit"
                                                      , labelKo = ""
                                                      , minValue = 1
                                                      , maxValue = 100
                                                      , paramBits = 16
                                                      , valueLabel = "Chance (%)"
                                                      , paramLabel = "Skill"
                                                      , paramKind = Protocol.ParamPackedSkill
                                                      }
                                                    ]
                                                , items =
                                                    List.map
                                                        (\it ->
                                                            if it.index == 0 then
                                                                { it
                                                                    | detailedProperties =
                                                                        [ { statId = 198
                                                                          , name = "item_skillonhit"
                                                                          , labelKo = ""
                                                                          , value = 10
                                                                          , minValue = 1
                                                                          , maxValue = 100
                                                                          , param = 54 * 64 + 5
                                                                          , paramBits = 16
                                                                          , valueLabel = "Chance (%)"
                                                                          , paramLabel = "Skill"
                                                                          , paramKind = Protocol.ParamPackedSkill
                                                                          , paramPreview = Just "Lv.5 Teleport (#54)"
                                                                          , paramPreviewKo = Nothing
                                                                          , chargeSkillId = Nothing
                                                                          , chargeLevel = Nothing
                                                                          , chargeCurrent = Nothing
                                                                          , chargeMax = Nothing
                                                                          , affixSource = Nothing, affixMinValue = Nothing, affixMaxValue = Nothing, affixRangeStrict = False
                                                                          }
                                                                        ]
                                                                }

                                                            else
                                                                it
                                                        )
                                                        s.items
                                            }
                                        )
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first
                            |> Update.update (SelectItemEditorInjectStat 198 1)
                            |> Tuple.first

                    ( stepUpModel, stepUpOut ) =
                        modalModel
                            |> Update.update (MutateItemProperty 0 198 1)

                    ( clampedStepModel, clampedStepOut ) =
                        modalModel
                            |> Update.update (MutateItemProperty 0 198 999)

                    ( injectMinModel, _ ) =
                        modalModel
                            |> Update.update (SetItemEditorInjectValue "0")
                in
                Expect.all
                    [ \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.MutateItemProperty { itemIndex = 0, statId = 198, delta = 1 }))
                            stepUpOut
                    , \_ ->
                        Workspace.view stepUpModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "allowed 1..100" ]
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.MutateItemProperty { itemIndex = 0, statId = 198, delta = 90 }))
                            clampedStepOut
                    , \_ ->
                        Workspace.view clampedStepModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "at boundary 100 (allowed 1..100)" ]
                    , \_ -> Expect.equal 1 (ForgeState.injectValue injectMinModel.ui.forge)
                    , \_ ->
                        Workspace.view injectMinModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "at boundary 1 (allowed 1..100)" ]
                    ]
                    ()
        , test "Cycle 23 Item Forge Draft staging emits OpenItemForgeDraft, renders draft card, and wires Save/Discard" <|
            \_ ->
                let
                    viewAModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (SelectShopQualityTab QualityUnique)
                            |> Tuple.first

                    ( openedModel, openOut ) =
                        viewAModel
                            |> Update.update (OpenItemEditorModal 0)

                    stageDraft : Protocol.SessionView -> Protocol.SessionView
                    stageDraft oldSession =
                        case List.head oldSession.items of
                            Just firstItem ->
                                { oldSession
                                    | activeItemDraft =
                                        Just
                                            { itemIndex = 0
                                            , card = { firstItem | nameEn = "Staged Forge Sword" }
                                            , dirty = True
                                            , canUndo = True
                                            , canRedo = False
                                            }
                                }

                            Nothing ->
                                oldSession

                    draftSession =
                        Maybe.map stageDraft openedModel.session

                    stagedModel =
                        { openedModel | session = draftSession }

                    ( appliedModel, applyOut ) =
                        stagedModel
                            |> Update.update ApplyItemForgeDraft

                    ( discardedModel, discardOut ) =
                        stagedModel
                            |> Update.update DiscardItemForgeDraft
                in
                Expect.all
                    [ \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.OpenItemForgeDraft { itemIndex = 0 }))
                            openOut
                    , \_ ->
                        Expect.equal
                            (EmitIntent Protocol.ApplyItemForgeDraft)
                            applyOut
                    , \_ ->
                        Expect.equal Nothing (ForgeState.modalIndex appliedModel.ui.forge)
                    , \_ ->
                        Expect.equal
                            (EmitIntent Protocol.DiscardItemForgeDraft)
                            discardOut
                    , \_ ->
                        Expect.equal Nothing (ForgeState.modalIndex discardedModel.ui.forge)
                    , \_ ->
                        Workspace.view stagedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "item-editor-modal" ]
                                    >> Query.has [ Selector.text "Staged Forge Sword", Selector.text "Unsaved Draft" ]
                                , Query.find [ testId "btn-forge-apply" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect ApplyItemForgeDraft
                                , Query.find [ testId "btn-forge-discard" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect CloseItemEditorModal
                                ]
                    ]
                    ()
        , test "QuickMove hotkey toggles back via Undo when cursor stays inside origin item bounds, and clears when leaving" <|
            \_ ->
                let
                    viewAModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (SelectShopQualityTab QualityUnique)
                            |> Tuple.first

                    firstItem =
                        viewAModel.session
                            |> Maybe.andThen (.items >> List.head)

                    ( afterMove, moveOut ) =
                        case firstItem of
                            Just it ->
                                viewAModel
                                    |> Update.update (HoverItem (Just it.index))
                                    |> Tuple.first
                                    |> Update.update
                                        (HandleKeyShortcut
                                            { key = "s"
                                            , code = "KeyS"
                                            , ctrlKey = False
                                            , altKey = False
                                            , metaKey = False
                                            , isInput = False
                                            }
                                        )

                            Nothing ->
                                ( viewAModel, NoOut )

                    simulatedAfterMove =
                        let
                            nextSession =
                                afterMove.session
                                    |> Maybe.map (\s -> { s | revision = s.revision + 1, canUndo = True })
                        in
                        { afterMove | session = nextSession }
                            |> Update.update (HoverItem Nothing)
                            |> Tuple.first

                    sameSpotModel =
                        case firstItem of
                            Just it ->
                                simulatedAfterMove
                                    |> Update.update (HoverDropTarget (Just { container = it.container, x = it.x, y = it.y }))
                                    |> Tuple.first

                            Nothing ->
                                simulatedAfterMove

                    ( afterUndoShortcut, undoOut ) =
                        sameSpotModel
                            |> Update.update
                                (HandleKeyShortcut
                                    { key = "s"
                                    , code = "KeyS"
                                    , ctrlKey = False
                                    , altKey = False
                                    , metaKey = False
                                    , isInput = False
                                    }
                                )

                    leftAreaModel =
                        simulatedAfterMove
                            |> Update.update (HoverDropTarget Nothing)
                            |> Tuple.first

                    ( _, leftShortcutOut ) =
                        leftAreaModel
                            |> Update.update
                                (HandleKeyShortcut
                                    { key = "s"
                                    , code = "KeyS"
                                    , ctrlKey = False
                                    , altKey = False
                                    , metaKey = False
                                    , isInput = False
                                    }
                                )
                in
                Expect.all
                    [ \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.QuickMoveItem { itemIndex = 0, targetContainer = Stash }))
                            moveOut
                    , \_ -> Expect.equal (EmitIntent Protocol.Undo) undoOut
                    , \_ -> Expect.equal (Just 0) (SpatialState.hoveredItemIndex afterUndoShortcut.ui.spatial)
                    , \_ -> Expect.equal NoOut leftShortcutOut
                    ]
                    ()
        , test "Cycle 24 CharacterPanel Level and STR/DEX/VIT/ENE render -1/+1/-10/+10 steppers and clamp boundaries" <|
            \_ ->
                let
                    ( stepLvlOutModel, stepLvlOut ) =
                        loadedModel
                            |> Update.update (StepCharacterField "level" 10)

                    ( clampedLvlModel, clampedLvlOut ) =
                        loadedModel
                            |> Update.update (StepCharacterField "level" 999)

                    ( _, stepStrOut ) =
                        loadedModel
                            |> Update.update (StepCharacterField "strength" -10)
                in
                Expect.all
                    [ \_ ->
                        Workspace.view loadedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "step-level-10" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (StepCharacterField "level" 10)
                                , Query.find [ testId "step-level--1" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (StepCharacterField "level" -1)
                                , Query.find [ testId "step-strength-10" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (StepCharacterField "strength" 10)
                                , Query.find [ testId "step-dexterity--10" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (StepCharacterField "dexterity" -10)
                                , Query.find [ testId "step-vitality-1" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (StepCharacterField "vitality" 1)
                                , Query.find [ testId "step-energy--1" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (StepCharacterField "energy" -1)
                                ]
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetCharacterField { field = Protocol.Level, value = 41 }))
                            stepLvlOut
                    , \_ ->
                        Expect.equal Nothing stepLvlOutModel.ui.statusBanner
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetCharacterField { field = Protocol.Level, value = 99 }))
                            clampedLvlOut
                    , \_ ->
                        Expect.equal
                            (Just "Level at boundary 99 (allowed 1..99).")
                            clampedLvlModel.ui.statusBanner
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetCharacterField { field = Protocol.Strength, value = 50 }))
                            stepStrOut
                    ]
                    ()
        , test "Cycle 25 StatMode Legit/Free, Reset/Sync buttons, and Vitals Pure+Gear breakdown render cleanly" <|
            \_ ->
                let
                    ( _, modeOut ) =
                        loadedModel
                            |> Update.update (SelectStatMode Protocol.Free)

                    ( _, resetOut ) =
                        loadedModel
                            |> Update.update ClickResetStats

                    ( _, syncOut ) =
                        loadedModel
                            |> Update.update ClickSyncStatPointsToRules

                    ( clampedLegitModel, _ ) =
                        loadedModel
                            |> Update.update (StepCharacterField "strength" 500)
                in
                Expect.all
                    [ \_ ->
                        Workspace.view loadedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "stat-mode-panel" ]
                                    >> Query.has [ Selector.text "75 / 155", Selector.text "80 / 155" ]
                                , Query.find [ testId "stat-mode-free" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SelectStatMode Protocol.Free)
                                , Query.find [ testId "reset-stats-btn" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect ClickResetStats
                                , Query.find [ testId "sync-stat-points-btn" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect ClickSyncStatPointsToRules
                                , Query.find [ testId "vital-breakdown-life" ]
                                    >> Query.has [ Selector.text "Pure 170 + Gear +60" ]
                                , Query.find [ testId "vital-breakdown-mana" ]
                                    >> Query.has [ Selector.text "Pure 80 + Gear +46" ]
                                , Query.find [ testId "vital-breakdown-stamina" ]
                                    >> Query.has [ Selector.text "Pure 149 + Gear +41" ]
                                ]
                    , \_ -> Expect.equal (EmitIntent (Protocol.SelectStatMode { mode = Protocol.Free })) modeOut
                    , \_ -> Expect.equal (EmitIntent Protocol.ResetStats) resetOut
                    , \_ -> Expect.equal (EmitIntent Protocol.SyncStatPointsToRules) syncOut
                    , \_ ->
                        Expect.equal
                            (Just "STR at boundary 135 (allowed 15..135).")
                            clampedLegitModel.ui.statusBanner
                    ]
                    ()
        , test "Cycle 27 Skill Tree split-click zones, hover dependency classes, and detail panel" <|
            \_ ->
                let
                    hoveredModel =
                        loadedModel
                            |> Update.update (HoverSkill (Just 225))
                            |> Tuple.first

                    htmlQuery =
                        Workspace.view hoveredModel
                            |> Query.fromHtml
                in
                Expect.all
                    [ \_ ->
                        Expect.equal (Just 225) hoveredModel.ui.hoveredSkillId
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "skill-minus-221" ]
                            |> Event.simulate Event.click
                            |> Event.expect (ClickAdjustSkillRank 221 -1)
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "skill-plus-221" ]
                            |> Event.simulate Event.click
                            |> Event.expect (ClickAdjustSkillRank 221 1)
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "skill-node-225" ]
                            |> Query.has [ Selector.class "active-hover" ]
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "skill-node-221" ]
                            |> Query.has [ Selector.class "dep-prereq" ]
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "skill-deps-panel" ]
                            |> Query.has [ Selector.text "Raven" ]
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "skill-detail-panel" ]
                            |> Query.has [ Selector.text "Firestorm", Selector.text "Unleash fiery waves", Selector.text "Pure Skill", Selector.text "Synergy (+115%)", Selector.text "Total Damage" ]
                    ]
                    ()
        , test "Item Forge searchable skill parameter filters catalog.skills by name or #id while keeping selected value" <|
            \_ ->
                let
                    skillJson =
                        sampleSessionJson
                            |> String.replace
                                "\"stat_catalog\": ["
                                "\"stat_catalog\": [{ \"stat_id\": 97, \"name\": \"item_nonclassskill\", \"label_ko\": \"\", \"min_value\": 1, \"max_value\": 63, \"param_bits\": 9, \"value_label\": \"Value\", \"param_label\": \"Skill\", \"param_kind\": \"ParamSkill\" },"
                            |> String.replace
                                "\"skills\": [ { \"value\": 54, \"label\": \"#54 Teleport\", \"label_ko\": \"#54 텔레포트\" } ],"
                                "\"skills\": [ { \"value\": 54, \"label\": \"#54 Teleport\", \"label_ko\": \"#54 텔레포트\" }, { \"value\": 59, \"label\": \"#59 Blizzard\", \"label_ko\": \"#59 블리자드\" } ],"

                    skillModel =
                        case Json.Decode.decodeString Json.Decode.value skillJson of
                            Ok rawVal ->
                                Update.init
                                    |> Update.update (ReceiveSessionEnvelope rawVal)
                                    |> Tuple.first
                                    |> Update.update (SwitchView ViewA)
                                    |> Tuple.first
                                    |> Update.update (ContextEditItem 0)
                                    |> Tuple.first
                                    |> Update.update (SelectItemEditorInjectStat 97 1)
                                    |> Tuple.first
                                    |> Update.update (ToggleItemEditorSkillDropdown "item-editor-inject-param")
                                    |> Tuple.first
                                    |> Update.update (SetItemEditorSkillSearch "item-editor-inject-param" "Blizz")
                                    |> Tuple.first

                            Err _ ->
                                Update.init

                    htmlQuery =
                        Workspace.view skillModel
                            |> Query.fromHtml
                in
                Expect.all
                    [ \_ ->
                        htmlQuery
                            |> Query.find [ testId "item-editor-inject-param-search" ]
                            |> Event.simulate (Event.input "Teleport")
                            |> Event.expect (SetItemEditorSkillSearch "item-editor-inject-param" "Teleport")
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "item-editor-inject-param-opt-59" ]
                            |> Event.simulate Event.click
                            |> Event.expect (SetItemEditorInjectParam "59")
                    ]
                    ()
        , test "Item Forge searchable monster type parameter filters catalog.monsterTypes by EN/KO name or #id" <|
            \_ ->
                let
                    montypeJson =
                        sampleSessionJson
                            |> String.replace
                                "\"stat_catalog\": ["
                                "\"stat_catalog\": [{ \"stat_id\": 180, \"name\": \"damage_vs_montype\", \"label_ko\": \"\", \"min_value\": 0, \"max_value\": 511, \"param_bits\": 10, \"value_label\": \"Stat Value\", \"param_label\": \"Monster Type\", \"param_kind\": \"ParamMonsterType\" },"

                    montypeModel =
                        case Json.Decode.decodeString Json.Decode.value montypeJson of
                            Ok rawVal ->
                                Update.init
                                    |> Update.update (ReceiveSessionEnvelope rawVal)
                                    |> Tuple.first
                                    |> Update.update (SwitchView ViewA)
                                    |> Tuple.first
                                    |> Update.update (ContextEditItem 0)
                                    |> Tuple.first
                                    |> Update.update (SelectItemEditorInjectStat 180 50)
                                    |> Tuple.first
                                    |> Update.update (ToggleItemEditorSkillDropdown "item-editor-inject-param")
                                    |> Tuple.first
                                    |> Update.update (SetItemEditorSkillSearch "item-editor-inject-param" "지옥 소")
                                    |> Tuple.first

                            Err _ ->
                                Update.init

                    htmlQuery =
                        Workspace.view montypeModel
                            |> Query.fromHtml
                in
                Expect.all
                    [ \_ ->
                        htmlQuery
                            |> Query.find [ testId "item-editor-inject-param-search" ]
                            |> Event.simulate (Event.input "Undead")
                            |> Event.expect (SetItemEditorSkillSearch "item-editor-inject-param" "Undead")
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "item-editor-inject-param-opt-48" ]
                            |> Event.simulate Event.click
                            |> Event.expect (SetItemEditorInjectParam "48")
                    ]
                    ()
        , test "2x2 grid drop anchor uses 4-quadrant sub-cell snapping to hold center anchor until crossing outer half" <|
            \_ ->
                Expect.all
                    [ \_ -> Expect.equal ( 2, 2 ) (State.UiState.resolveGridDropAnchorWithSub [] Stash 2 2 2 2 ( 1, 1 ))
                    , \_ -> Expect.equal ( 2, 2 ) (State.UiState.resolveGridDropAnchorWithSub [] Stash 2 2 3 2 ( 0, 1 ))
                    , \_ -> Expect.equal ( 2, 2 ) (State.UiState.resolveGridDropAnchorWithSub [] Stash 2 2 2 3 ( 1, 0 ))
                    , \_ -> Expect.equal ( 2, 2 ) (State.UiState.resolveGridDropAnchorWithSub [] Stash 2 2 3 3 ( 0, 0 ))
                    , \_ -> Expect.equal ( 1, 3 ) (State.UiState.resolveGridDropAnchorWithSub [] Stash 2 2 2 3 ( 0, 1 ))
                    ]
                    ()
        , test "Unified progression header controls shared paint/difficulty actions and Waypoints show localized names" <|
            \_ ->
                let
                    htmlQuery =
                        Workspace.view loadedModel
                            |> Query.fromHtml

                    headerQuery =
                        htmlQuery
                            |> Query.find [ testId "progression-header" ]
                in
                Expect.all
                    [ \_ ->
                        headerQuery
                            |> Query.find [ testId "paint-mode-activate" ]
                            |> Event.simulate Event.click
                            |> Event.expect (TogglePaintMode Activate)
                    , \_ ->
                        headerQuery
                            |> Query.find [ testId "paint-mode-deactivate" ]
                            |> Event.simulate Event.click
                            |> Event.expect (TogglePaintMode Deactivate)
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "quests-panel" ]
                            |> Query.find [ testId "all-diff-quests-btn" ]
                            |> Event.simulate Event.click
                            |> Event.expect ToggleCurrentDiffQuests
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "waypoint-matrix" ]
                            |> Query.find [ testId "all-diff-waypoints-btn" ]
                            |> Event.simulate Event.click
                            |> Event.expect ToggleCurrentDiffWaypoints
                    , \_ ->
                        headerQuery
                            |> Query.find [ testId "prog-diff-nightmare" ]
                            |> Event.simulate Event.click
                            |> Event.expect (SelectProgressionDifficulty Nightmare)
                    , \_ ->
                        htmlQuery
                            |> Query.findAll [ testId "wp-paint-toolbar" ]
                            |> Query.count (Expect.equal 0)
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "wp-tile-0" ]
                            |> Query.has [ Selector.text "Rogue Encampment" ]
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "wp-tile-1" ]
                            |> Query.has [ Selector.text "Cold Plains" ]
                    ]
                    ()
        , test "ToggleCurrentDiffQuests and ToggleCurrentDiffWaypoints target only selected difficulty" <|
            \_ ->
                let
                    ( _, outNormalQuests ) =
                        Update.update ToggleCurrentDiffQuests loadedModel

                    ( nmModel, _ ) =
                        Update.update (SelectProgressionDifficulty Nightmare) loadedModel

                    ( _, outNmWps ) =
                        Update.update ToggleCurrentDiffWaypoints nmModel

                    fullNormalWpModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        let
                                            prog =
                                                s.progression
                                        in
                                        { s | progression = { prog | normalWaypointsActive = [ 0, 1 ] } }
                                    )
                                    loadedModel.session
                        }

                    ( _, outNormalWpsOff ) =
                        Update.update ToggleCurrentDiffWaypoints fullNormalWpModel
                in
                Expect.all
                    [ \_ ->
                        Expect.equal
                            (EmitIntent
                                (Protocol.SetQuestsBatch
                                    { difficulty = Normal
                                    , keys = [ "a1q1", "a1q2", "a5q3" ]
                                    , completed = True
                                    }
                                )
                            )
                            outNormalQuests
                    , \_ ->
                        Expect.equal
                            (EmitIntent
                                (Protocol.SetWaypointsBatch
                                    { difficulty = Nightmare
                                    , bits = [ 0, 1 ]
                                    , active = True
                                    }
                                )
                            )
                            outNmWps
                    , \_ ->
                        Expect.equal
                            (EmitIntent
                                (Protocol.SetWaypointsBatch
                                    { difficulty = Normal
                                    , bits = [ 0, 1 ]
                                    , active = False
                                    }
                                )
                            )
                            outNormalWpsOff
                    ]
                    ()
        , test "Quest tiles render localized game-data tooltips and semantic sub-quest status classes" <|
            \_ ->
                let
                    htmlQuery =
                        Workspace.view loadedModel
                            |> Query.fromHtml

                    ( koQueryModel, _ ) =
                        Update.update (SetLanguageMode (LangLocaleOnly LocaleKo)) loadedModel

                    koHtmlQuery =
                        Workspace.view koQueryModel
                            |> Query.fromHtml
                in
                Expect.all
                    [ \_ ->
                        htmlQuery
                            |> Query.find [ testId "quest-tile-a1q1" ]
                            |> Query.has
                                [ Selector.class "is-completed"
                                , Selector.attribute
                                    (Html.Attributes.title
                                        "a1q1 · Den of Evil\nStatus: Completed (0x1001)\nLook for the Den in the wilderness outside the Rogues' Camp."
                                    )
                                ]
                    , \_ ->
                        koHtmlQuery
                            |> Query.find [ testId "quest-tile-a1q1" ]
                            |> Query.has
                                [ Selector.class "is-completed"
                                , Selector.attribute
                                    (Html.Attributes.title
                                        "a1q1 · 덴 오브 이블\nStatus: 완료 (0x1001)\n로그 캠프 밖에 있는 덴 오브 이블을 찾으시오."
                                    )
                                ]
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "quest-tile-a1q2" ]
                            |> Query.has
                                [ Selector.class "is-reward-pending"
                                , Selector.attribute
                                    (Html.Attributes.title
                                        "a1q2 · Sisters' Burial Grounds\nStatus: Reward Pending (0x0002)\nLook for Blood Raven in the Burial Grounds next to the Cold Plains."
                                    )
                                ]
                    , \_ ->
                        htmlQuery
                            |> Query.find [ testId "quest-tile-a5q3" ]
                            |> Query.has
                                [ Selector.class "is-in-progress"
                                , Selector.attribute
                                    (Html.Attributes.title
                                        "a5q3 · Prison of Ice\nStatus: In Progress (0x0004)\nLook for Anya under the Crystalline Passage by the Frozen River."
                                    )
                                ]
                    ]
                    ()
        , test "Left-clicking a quest selects first then cycles semantic stages in sync with detail bar" <|
            \_ ->
                let
                    ( mFirstClick, outFirstClick ) =
                        Update.update (CycleOrSelectQuest Normal "a1q1") loadedModel

                    ( _, outSecondClickCompletedToUnstarted ) =
                        Update.update (CycleOrSelectQuest Normal "a1q1") mFirstClick

                    ( mSelectedRewardQuest, _ ) =
                        Update.update (SelectQuestTarget (Just { difficulty = Normal, key = "a5q3" })) loadedModel

                    ( _, outCycleReward ) =
                        Update.update (CycleOrSelectQuest Normal "a5q3") mSelectedRewardQuest

                    ( mSelectedNoRewardInProg, _ ) =
                        Update.update (SelectQuestTarget (Just { difficulty = Normal, key = "a1q2" }))
                            { loadedModel
                                | session =
                                    Maybe.map
                                        (\s ->
                                            let
                                                prog =
                                                    s.progression
                                            in
                                            { s
                                                | progression =
                                                    { prog
                                                        | normalQuestStates =
                                                            [ { key = "a1q2", status = Protocol.QuestInProgress, rawState = 4 } ]
                                                    }
                                            }
                                        )
                                        loadedModel.session
                            }

                    ( _, outCycleNoReward ) =
                        Update.update (CycleOrSelectQuest Normal "a1q2") mSelectedNoRewardInProg
                in
                Expect.all
                    [ \_ ->
                        Workspace.view loadedModel
                            |> Query.fromHtml
                            |> Query.find [ testId "quest-detail-bar" ]
                            |> Query.has [ Selector.class "is-empty" ]
                    , \_ ->
                        Workspace.view loadedModel
                            |> Query.fromHtml
                            |> Query.find [ testId "quest-tile-a1q1" ]
                            |> Event.simulate Event.click
                            |> Event.expect (CycleOrSelectQuest Normal "a1q1")
                    , \_ -> Expect.equal NoOut outFirstClick
                    , \_ -> Expect.equal (Just { difficulty = Normal, key = "a1q1" }) (ProgressionState.selectedQuestTarget mFirstClick.ui.progression)
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetQuestSemanticStatus { difficulty = Normal, key = "a1q1", status = Protocol.QuestUnstarted }))
                            outSecondClickCompletedToUnstarted
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetQuestSemanticStatus { difficulty = Normal, key = "a5q3", status = Protocol.QuestRewardPending }))
                            outCycleReward
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetQuestSemanticStatus { difficulty = Normal, key = "a1q2", status = Protocol.QuestRewardPending }))
                            outCycleNoReward
                    , \_ ->
                        Workspace.view mFirstClick
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "quest-detail-bar" ]
                                    >> Query.has [ Selector.class "diff-normal", Selector.text "Den of Evil", Selector.text "[0x1001]" ]
                                , Query.find [ testId "quest-status-reward-pending" ]
                                    >> Query.has [ Selector.class "status-reward-pending" ]
                                , Query.find [ testId "quest-status-reward-pending" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetQuestSemanticStatus Normal "a1q1" Protocol.QuestRewardPending)
                                ]
                    , \_ ->
                        Workspace.view mSelectedNoRewardInProg
                            |> Query.fromHtml
                            |> Query.find [ testId "quest-status-reward-pending" ]
                            |> Event.simulate Event.click
                            |> Event.expect (SetQuestSemanticStatus Normal "a1q2" Protocol.QuestRewardPending)
                    ]
                    ()
        , test "View A Shop renders all 9 quality tabs and switches tab on click" <|
            \_ ->
                let
                    viewAModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (SelectShopQualityTab QualityUnique)
                            |> Tuple.first
                in
                Workspace.view viewAModel
                    |> Query.fromHtml
                    |> Expect.all
                        [ Query.find [ testId "shop-tab-low" ]
                            >> Event.simulate Event.click
                            >> Event.expect (SelectShopQualityTab QualityLow)
                        , Query.find [ testId "shop-tab-normal" ]
                            >> Query.has [ Selector.text "Normal" ]
                        , Query.find [ testId "shop-tab-superior" ]
                            >> Event.simulate Event.click
                            >> Event.expect (SelectShopQualityTab QualitySuperior)
                        , Query.find [ testId "shop-tab-magic" ]
                            >> Query.has [ Selector.text "Magic" ]
                        , Query.find [ testId "shop-tab-rare" ]
                            >> Query.has [ Selector.text "Rare" ]
                        , Query.find [ testId "shop-tab-crafted" ]
                            >> Event.simulate Event.click
                            >> Event.expect (SelectShopQualityTab QualityCrafted)
                        , Query.find [ testId "shop-tab-set" ]
                            >> Query.has [ Selector.text "Set" ]
                        , Query.find [ testId "shop-tab-unique" ]
                            >> Query.has [ Selector.text "Unique", Selector.class "active" ]
                        , Query.find [ testId "shop-tab-runes-gems" ]
                            >> Event.simulate Event.click
                            >> Event.expect (SelectShopCategory "runes_gems")
                        , Query.find [ testId "shop-tab-consumables" ]
                            >> Event.simulate Event.click
                            >> Event.expect (SelectShopCategory "consumables")
                        , Query.find [ testId "shop-tab-other-bases" ]
                            >> Expect.all
                                [ Query.has [ Selector.text "Other Bases" ]
                                , Event.simulate Event.click
                                    >> Event.expect (SelectShopCategory "other_bases")
                                ]
                        , Query.findAll [ testId "shop-tab-runeword" ]
                            >> Query.count (Expect.equal 0)
                        , Query.find [ testId "shop-reroll-btn" ]
                            >> Event.simulate Event.click
                            >> Event.expect ClickRerollShop
                        ]
        , test "View A Shop hides Jewelry & Charms on white tabs and routes Normal Jewelry/Charms to Other Bases" <|
            \_ ->
                let
                    withOtherBases =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | shopCatalog =
                                                s.shopCatalog
                                                    ++ [ { catalogId = "base:rin"
                                                         , code = "rin"
                                                         , nameEn = "Ring"
                                                         , nameKo = "반지"
                                                         , quality = QualityNormal
                                                         , category = "other_bases"
                                                         , width = 1
                                                         , height = 1
                                                         , imageUrl = Nothing
                                                         , summary = "Other Base · rin"
                                                         , properties = []
                                                         , propertiesKo = []
                                                         }
                                                       , { catalogId = "magic:rin"
                                                         , code = "rin"
                                                         , nameEn = "Magic Ring"
                                                         , nameKo = "매직 반지"
                                                         , quality = QualityMagic
                                                         , category = "jewelry_charms"
                                                         , width = 1
                                                         , height = 1
                                                         , imageUrl = Nothing
                                                         , summary = "Magic · rin"
                                                         , properties = []
                                                         , propertiesKo = []
                                                         }
                                                       ]
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    onWhiteTab tab =
                        withOtherBases
                            |> Update.update (SelectShopQualityTab tab)
                            |> Tuple.first

                    onNormalAll =
                        onWhiteTab QualityNormal

                    onOtherBases =
                        withOtherBases
                            |> Update.update (SelectShopCategory "other_bases")
                            |> Tuple.first

                    onMagicJewelry =
                        withOtherBases
                            |> Update.update (SelectShopQualityTab QualityMagic)
                            |> Tuple.first
                            |> Update.update (SelectShopCategory "jewelry_charms")
                            |> Tuple.first

                    magicJewelryToNormal =
                        onMagicJewelry
                            |> Update.update (SelectShopQualityTab QualityNormal)
                            |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Workspace.view (onWhiteTab QualityLow)
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shop-cat-all" ] >> Query.has [ Selector.text "All" ]
                                , Query.find [ testId "shop-cat-weapons" ] >> Query.has [ Selector.text "Weapons" ]
                                , Query.find [ testId "shop-cat-armor" ] >> Query.has [ Selector.text "Armor" ]
                                , Query.findAll [ testId "shop-cat-jewelry_charms" ] >> Query.count (Expect.equal 0)
                                ]
                    , \_ ->
                        Workspace.view onNormalAll
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shop-cat-all" ] >> Query.has [ Selector.text "All" ]
                                , Query.find [ testId "shop-cat-weapons" ] >> Query.has [ Selector.text "Weapons" ]
                                , Query.find [ testId "shop-cat-armor" ] >> Query.has [ Selector.text "Armor" ]
                                , Query.findAll [ testId "shop-cat-jewelry_charms" ] >> Query.count (Expect.equal 0)
                                , Query.findAll [ testId "shop-item-base:rin" ] >> Query.count (Expect.equal 0)
                                ]
                    , \_ ->
                        Workspace.view (onWhiteTab QualitySuperior)
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shop-cat-all" ] >> Query.has [ Selector.text "All" ]
                                , Query.find [ testId "shop-cat-weapons" ] >> Query.has [ Selector.text "Weapons" ]
                                , Query.find [ testId "shop-cat-armor" ] >> Query.has [ Selector.text "Armor" ]
                                , Query.findAll [ testId "shop-cat-jewelry_charms" ] >> Query.count (Expect.equal 0)
                                ]
                    , \_ ->
                        Workspace.view onMagicJewelry
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shop-cat-jewelry_charms" ] >> Query.has [ Selector.text "Jewelry & Charms", Selector.class "active" ]
                                , Query.find [ testId "shop-item-magic:rin" ] >> Query.has [ Selector.text "Magic Ring" ]
                                ]
                    , \_ ->
                        Workspace.view onOtherBases
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shop-tab-other-bases" ] >> Query.has [ Selector.class "active" ]
                                , Query.find [ testId "shop-tab-normal" ] >> Query.hasNot [ Selector.class "active" ]
                                , Query.findAll [ testId "shop-cat-all" ] >> Query.count (Expect.equal 0)
                                , Query.find [ testId "shop-item-base:rin" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ClickSpawnShopItem "base:rin")
                                ]
                    , \_ ->
                        Expect.equal "all" magicJewelryToNormal.ui.shopCategoryFilter
                    ]
                    ()
        , test "View A Shop paginates Runes & Gems into Runes (Page 1), 6 Gem families (Page 2), and Skulls (Page 3)" <|
            \_ ->
                let
                    makeEntry code nameEn =
                        { catalogId = "base:" ++ code
                        , code = code
                        , nameEn = nameEn
                        , nameKo = nameEn
                        , quality = QualityNormal
                        , category = "runes_gems"
                        , width = 1
                        , height = 1
                        , imageUrl = Nothing
                        , summary = "Normal · " ++ code
                        , properties = []
                        , propertiesKo = []
                        }

                    runeEntries =
                        List.range 1 33
                            |> List.map
                                (\n ->
                                    let
                                        code =
                                            "r" ++ String.padLeft 2 '0' (String.fromInt n)
                                    in
                                    makeEntry code code
                                )

                    gemEntries =
                        [ "v", "b", "g", "r", "y", "w" ]
                            |> List.concatMap
                                (\suffix ->
                                    [ "c", "f", "s", "l", "p" ]
                                        |> List.map (\grade -> makeEntry ("g" ++ grade ++ suffix) ("g" ++ grade ++ suffix))
                                )

                    skullEntries =
                        [ "skc", "skf", "sku", "skl", "skz" ]
                            |> List.map (\code -> makeEntry code code)

                    runesGemsCatalog =
                        runeEntries ++ gemEntries ++ skullEntries

                    baseRunesGemsModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s -> { s | shopCatalog = runesGemsCatalog })
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (SelectShopCategory "runes_gems")
                            |> Tuple.first

                    page2Model =
                        baseRunesGemsModel
                            |> Update.update (ChangeShopPage 1)
                            |> Tuple.first

                    page3Model =
                        baseRunesGemsModel
                            |> Update.update (ChangeShopPage 2)
                            |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Workspace.view baseRunesGemsModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shop-page-indicator" ] >> Query.has [ Selector.text "Page 1 / 3 (68 items)" ]
                                , Query.find [ testId "shop-item-base:r01" ] >> Query.has [ Selector.text "r01" ]
                                , Query.find [ testId "shop-item-base:r33" ] >> Query.has [ Selector.text "r33" ]
                                , Query.findAll [ testId "shop-item-base:gcv" ] >> Query.count (Expect.equal 0)
                                ]
                    , \_ ->
                        Workspace.view page2Model
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shop-page-indicator" ] >> Query.has [ Selector.text "Page 2 / 3 (68 items)" ]
                                , Query.find [ testId "shop-item-base:gcv" ] >> Query.has [ Selector.text "gcv" ]
                                , Query.find [ testId "shop-item-base:gpw" ] >> Query.has [ Selector.text "gpw" ]
                                , Query.findAll [ testId "shop-item-base:r01" ] >> Query.count (Expect.equal 0)
                                , Query.findAll [ testId "shop-item-base:skc" ] >> Query.count (Expect.equal 0)
                                ]
                    , \_ ->
                        Workspace.view page3Model
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shop-page-indicator" ] >> Query.has [ Selector.text "Page 3 / 3 (68 items)" ]
                                , Query.find [ testId "shop-item-base:skc" ] >> Query.has [ Selector.text "skc" ]
                                , Query.find [ testId "shop-item-base:skz" ] >> Query.has [ Selector.text "skz" ]
                                , Query.findAll [ testId "shop-item-base:gcv" ] >> Query.count (Expect.equal 0)
                                ]
                    ]
                    ()
        , test "ForgeModal renders V3 Identified, Sockets/Runes, Unidentified notice, SingleSkill 107, and SkillCharges 204 controls" <|
            \_ ->
                let
                    v3ModalModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | runeCatalog =
                                                [ { code = "r01", label = "R01 · El", nameEn = "El Rune", nameKo = "엘 룬", reqLevel = 11 }
                                                , { code = "r08", label = "R08 · Ral", nameEn = "Ral Rune", nameKo = "랄 룬", reqLevel = 19 }
                                                ]
                                            , items =
                                                List.map
                                                    (\it ->
                                                        if it.index == 0 then
                                                            { it
                                                                | isIdentified = False
                                                                , socketCount = 2
                                                                , maxSockets = 4
                                                                , detailedProperties =
                                                                    [ { statId = 107
                                                                      , name = "item_singleskill"
                                                                      , labelKo = ""
                                                                      , value = 2
                                                                      , param = 66
                                                                      , paramBits = 9
                                                                      , minValue = 1
                                                                      , maxValue = 7
                                                                      , valueLabel = "Skill Bonus"
                                                                      , paramLabel = "Skill"
                                                                      , paramKind = Protocol.ParamSkill
                                                                      , paramPreview = Just "Amplify Damage"
                                                                      , paramPreviewKo = Nothing
                                                                      , chargeSkillId = Nothing
                                                                      , chargeLevel = Nothing
                                                                      , chargeCurrent = Nothing
                                                                      , chargeMax = Nothing
                                                    , affixSource = Nothing, affixMinValue = Nothing, affixMaxValue = Nothing, affixRangeStrict = False
                                                                      }
                                                                    , { statId = 204
                                                                      , name = "item_skill_charges"
                                                                      , labelKo = ""
                                                                      , value = 12 * 256 + 25
                                                                      , param = 54 * 64 + 5
                                                                      , paramBits = 16
                                                                      , minValue = 0
                                                                      , maxValue = 65535
                                                                      , valueLabel = "Charges"
                                                                      , paramLabel = "Skill"
                                                                      , paramKind = Protocol.ParamPackedSkill
                                                                      , paramPreview = Just "Lv.5 Teleport (#54)"
                                                                      , paramPreviewKo = Nothing
                                                                      , chargeSkillId = Just 54
                                                                      , chargeLevel = Just 5
                                                                      , chargeCurrent = Just 12
                                                                      , chargeMax = Just 25
                                                    , affixSource = Nothing, affixMinValue = Nothing, affixMaxValue = Nothing, affixRangeStrict = False
                                                                      }
                                                                    ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first
                    openedRuneModel =
                        v3ModalModel
                            |> Update.update (ToggleItemEditorSkillDropdown "modal-socket-rune-select")
                            |> Tuple.first
                            |> Update.update (SetItemEditorSkillSearch "modal-socket-rune-select" "ral")
                            |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Workspace.view v3ModalModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-unidentified-notice" ]
                                    >> Query.has [ Selector.text "Unidentified V3" ]
                                , Query.find [ testId "modal-identified-toggle" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemIdentified 0 True False)
                                , Query.find [ testId "modal-sockets-dec" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemSockets 0 1)
                                , Query.find [ testId "modal-sockets-inc" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemSockets 0 3)
                                , Query.find [ testId "modal-socket-rune-select" ]
                                    >> Query.has [ Selector.text "R01 · El" ]
                                , Query.find [ testId "modal-socket-rune-select-toggle" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ToggleItemEditorSkillDropdown "modal-socket-rune-select")
                                , Query.find [ testId "modal-insert-rune-btn" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (InsertSocketedRune 0 "r01")
                                , Query.find [ testId "modal-clear-sockets-btn" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ClearSocketedItems 0)
                                , Query.find [ testId "modal-single-skill-66" ]
                                    >> Query.findAll [ Selector.tag "button" ]
                                    >> Query.index 1
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemSingleSkillBonus 0 66 3)
                                , Query.find [ testId "modal-charge-row-54" ]
                                    >> Query.has [ Selector.text "/ 25 charges (Lv.5)" ]
                                , Query.find [ testId "modal-charge-row-54" ]
                                    >> Query.findAll [ Selector.tag "button" ]
                                    >> Query.index 1
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemSkillCharges 0 54 5 13)
                                ]
                    , \_ ->
                        Workspace.view openedRuneModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-socket-rune-select-popover" ]
                                    >> Query.has [ Selector.text "1/2", Selector.text "R08 · Ral" ]
                                , Query.find [ testId "modal-socket-rune-select-opt-r08" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemEditorSocketRuneCode "r08")
                                ]
                    ]
                    ()
        , test "ForgeModal renders searchable Prefix/Suffix affix slots for Magic/Rare items and emits SetItemAffixSlot" <|
            \_ ->
                let
                    affixCatalogSample =
                        [ { id = 304
                          , isPrefix = True
                          , name = "Sturdy"
                          , nameKo = "튼튼한"
                          , rare = True
                          , group = 0
                          , sourceVersion = Nothing
                          , level = 4
                          , levelReq = 3
                          , includeTypes = [ "armo" ]
                          , excludeTypes = []
                          , summary = "ac% 20..30"
                          , statIds = [ 16 ]
                          }
                        , { id = 740
                          , isPrefix = False
                          , name = "of Readiness"
                          , nameKo = "재빠른"
                          , rare = True
                          , group = 0
                          , sourceVersion = Nothing
                          , level = 5
                          , levelReq = 3
                          , includeTypes = [ "armo" ]
                          , excludeTypes = []
                          , summary = "swing1 10"
                          , statIds = [ 93 ]
                          }
                        ]

                    affixModalModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | affixCatalog = affixCatalogSample
                                            , items =
                                                List.map
                                                    (\it ->
                                                        if it.index == 0 then
                                                            { it
                                                                | quality = QualityMagic
                                                                , itemTypes = [ "helm", "armo" ]
                                                                , affixSlots =
                                                                    [ { slotIndex = 0, isPrefix = True, affixId = Just 304, affixName = Just "Sturdy", affixNameKo = Just "튼튼한", missingOptions = False }
                                                                    , { slotIndex = 1, isPrefix = False, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                                                    ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    openedSuffixModel =
                        affixModalModel
                            |> Update.update (ToggleItemEditorSkillDropdown "modal-affix-slot-1")
                            |> Tuple.first
                            |> Update.update (SetItemEditorSkillSearch "modal-affix-slot-1" "readiness")
                            |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Workspace.view affixModalModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-affix-editor" ]
                                    >> Query.has [ Selector.text "Prefixes & Suffixes", Selector.text "#304 Sturdy" ]
                                , Query.find [ testId "modal-affix-clear-0" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemAffixSlot 0 0 Nothing False)
                                ]
                    , \_ ->
                        Workspace.view openedSuffixModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-affix-slot-1-popover" ]
                                    >> Query.has [ Selector.text "1/1", Selector.text "#740 of Readiness" ]
                                , Query.find [ testId "modal-affix-slot-1-opt-740" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemAffixSlot 0 1 (Just 740) True)
                                ]
                    ]
                    ()
        , test "ForgeModal affix apply-effects toggle renders With/Without Options labels, tooltips, and inline hints in EN and KO" <|
            \_ ->
                let
                    affixCatalogSample =
                        [ { id = 740
                          , isPrefix = False
                          , name = "of Readiness"
                          , nameKo = "재빠른"
                          , rare = True
                          , group = 0
                          , sourceVersion = Nothing
                          , level = 5
                          , levelReq = 3
                          , includeTypes = [ "armo" ]
                          , excludeTypes = []
                          , summary = "swing1 10"
                          , statIds = [ 93 ]
                          }
                        ]

                    baseAffixModal =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | affixCatalog = affixCatalogSample
                                            , items =
                                                List.map
                                                    (\it ->
                                                        if it.index == 0 then
                                                            { it
                                                                | quality = QualityMagic
                                                                , itemTypes = [ "helm", "armo" ]
                                                                , affixSlots =
                                                                    [ { slotIndex = 0, isPrefix = True, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                                                    , { slotIndex = 1, isPrefix = False, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                                                    ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    enOffModel =
                        baseAffixModal
                            |> Update.update ToggleItemEditorAffixApplyEffects
                            |> Tuple.first

                    enOffOpenedModel =
                        enOffModel
                            |> Update.update (ToggleItemEditorSkillDropdown "modal-affix-slot-1")
                            |> Tuple.first

                    koOnModel =
                        baseAffixModal
                            |> Update.update (SetLanguageMode (LangLocaleOnly LocaleKo))
                            |> Tuple.first

                    koOffModel =
                        koOnModel
                            |> Update.update ToggleItemEditorAffixApplyEffects
                            |> Tuple.first

                    enOnHint =
                        "Adds or replaces the affix's item options when selecting a prefix/suffix."

                    enOffHint =
                        "Sets only the affix ID without changing existing item options."

                    koOnHint =
                        "접두/접미사 선택 시 해당 접사의 옵션도 아이템에 함께 추가·교체합니다."

                    koOffHint =
                        "기존 옵션은 그대로 두고 접사 ID(슬롯·출처)만 연결합니다."
                in
                Expect.all
                    [ \_ ->
                        Workspace.view baseAffixModal
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-affix-apply-effects" ]
                                    >> Query.has
                                        [ Selector.text "☑ With Options"
                                        , Selector.class "is-active"
                                        , Selector.attribute (Html.Attributes.title enOnHint)
                                        ]
                                , Query.find [ testId "modal-affix-apply-effects-hint" ]
                                    >> Query.has [ Selector.text enOnHint ]
                                ]
                    , \_ ->
                        Workspace.view enOffModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-affix-apply-effects" ]
                                    >> Query.has
                                        [ Selector.text "☐ Without Options"
                                        , Selector.attribute (Html.Attributes.title enOffHint)
                                        ]
                                , Query.find [ testId "modal-affix-apply-effects" ]
                                    >> Query.hasNot [ Selector.class "is-active" ]
                                , Query.find [ testId "modal-affix-apply-effects-hint" ]
                                    >> Query.has [ Selector.text enOffHint ]
                                ]
                    , \_ ->
                        Workspace.view enOffOpenedModel
                            |> Query.fromHtml
                            |> Query.find [ testId "modal-affix-slot-1-opt-740" ]
                            >> Event.simulate Event.click
                            >> Event.expect (SetItemAffixSlot 0 1 (Just 740) False)
                    , \_ ->
                        Workspace.view koOnModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-affix-apply-effects" ]
                                    >> Query.has
                                        [ Selector.text "☑ 옵션 포함"
                                        , Selector.attribute (Html.Attributes.title koOnHint)
                                        ]
                                , Query.find [ testId "modal-affix-apply-effects-hint" ]
                                    >> Query.has [ Selector.text koOnHint ]
                                ]
                    , \_ ->
                        Workspace.view koOffModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-affix-apply-effects" ]
                                    >> Query.has
                                        [ Selector.text "☐ 옵션 미적용"
                                        , Selector.attribute (Html.Attributes.title koOffHint)
                                        ]
                                , Query.find [ testId "modal-affix-apply-effects-hint" ]
                                    >> Query.has [ Selector.text koOffHint ]
                                ]
                    ]
                    ()
        , test "ForgeModal renders draft Undo/Redo buttons wired to canUndo/canRedo and emits ClickUndo/ClickRedo" <|
            \_ ->
                let
                    baseModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    firstCard =
                        baseModel.session
                            |> Maybe.andThen (.items >> List.head)

                    withDraft : Bool -> Bool -> Model -> Model
                    withDraft canU canR model =
                        { model
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | activeItemDraft =
                                                Maybe.map
                                                    (\c ->
                                                        { itemIndex = 0
                                                        , dirty = canU
                                                        , canUndo = canU
                                                        , canRedo = canR
                                                        , card = c
                                                        }
                                                    )
                                                    firstCard
                                        }
                                    )
                                    model.session
                        }
                in
                Expect.all
                    [ \_ ->
                        withDraft False False baseModel
                            |> Workspace.view
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "btn-forge-undo" ]
                                    >> Query.has [ Selector.attribute (Html.Attributes.disabled True) ]
                                , Query.find [ testId "btn-forge-redo" ]
                                    >> Query.has [ Selector.attribute (Html.Attributes.disabled True) ]
                                ]
                    , \_ ->
                        withDraft True True baseModel
                            |> Workspace.view
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "btn-forge-undo" ]
                                    >> Query.has [ Selector.attribute (Html.Attributes.disabled False) ]
                                , Query.find [ testId "btn-forge-undo" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect ClickUndo
                                , Query.find [ testId "btn-forge-redo" ]
                                    >> Query.has [ Selector.attribute (Html.Attributes.disabled False) ]
                                , Query.find [ testId "btn-forge-redo" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect ClickRedo
                                ]
                    ]
                    ()
        , test "ForgeModal distinguishes Affix vs Custom properties, warns on orphan affixes, and attaches matching affixes" <|
            \_ ->
                let
                    catalog =
                        [ { id = 304
                          , isPrefix = True
                          , name = "Sturdy"
                          , nameKo = "튼튼한"
                          , rare = True
                          , group = 0
                          , sourceVersion = Nothing
                          , level = 4
                          , levelReq = 3
                          , includeTypes = [ "armo" ]
                          , excludeTypes = []
                          , summary = "ac% 20..30"
                          , statIds = [ 16 ]
                          }
                        , { id = 740
                          , isPrefix = False
                          , name = "of Readiness"
                          , nameKo = "재빠른"
                          , rare = True
                          , group = 0
                          , sourceVersion = Nothing
                          , level = 5
                          , levelReq = 3
                          , includeTypes = [ "armo" ]
                          , excludeTypes = []
                          , summary = "swing1 10"
                          , statIds = [ 93 ]
                          }
                        ]

                    mkProp statIdVal nameVal affixSrc =
                        { statId = statIdVal
                        , name = nameVal
                        , labelKo = ""
                        , value = 20
                        , param = 0
                        , paramBits = 0
                        , minValue = 0
                        , maxValue = 100
                        , valueLabel = "Value"
                        , paramLabel = "Param"
                        , paramKind = Protocol.ParamNone
                        , paramPreview = Nothing
                        , paramPreviewKo = Nothing
                        , chargeSkillId = Nothing
                        , chargeLevel = Nothing
                        , chargeCurrent = Nothing
                        , chargeMax = Nothing
                        , affixSource = affixSrc
                        , affixMinValue = Nothing
                        , affixMaxValue = Nothing
                        , affixRangeStrict = False
                        }

                    model =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | affixCatalog = catalog
                                            , items =
                                                List.map
                                                    (\it ->
                                                        if it.index == 0 then
                                                            { it
                                                                | quality = QualityMagic
                                                                , itemTypes = [ "helm", "armo" ]
                                                                , affixSlots =
                                                                    [ { slotIndex = 0, isPrefix = True, affixId = Just 304, affixName = Just "Sturdy", affixNameKo = Just "튼튼한", missingOptions = True }
                                                                    , { slotIndex = 1, isPrefix = False, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                                                    ]
                                                                , detailedProperties =
                                                                    [ mkProp 16 "item_armor_percent" (Just "Prefix #304 Sturdy")
                                                                    , mkProp 93 "item_fasterattackrate" Nothing
                                                                    ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Workspace.view model
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-prop-origin-16" ]
                                    >> Query.has [ Selector.text "🏷️ Prefix #304 Sturdy" ]
                                , Query.find [ testId "modal-prop-origin-93" ]
                                    >> Query.has [ Selector.text "✨ Custom" ]
                                , Query.find [ testId "modal-prop-attach-affix-93" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ToggleItemEditorSkillDropdown "modal-prop-attach-affix-93")
                                , Query.find [ testId "modal-prop-attach-quick-93" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemAffixSlot 0 1 (Just 740) False)
                                , Query.find [ testId "modal-affix-missing-0" ]
                                    >> Query.has [ Selector.text "⚠️ No options" ]
                                , Query.find [ testId "modal-affix-fill-0" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemAffixSlot 0 0 (Just 304) True)
                                ]
                    , \_ ->
                        model
                            |> Update.update (ToggleItemEditorSkillDropdown "modal-prop-attach-affix-93")
                            |> Tuple.first
                            |> Workspace.view
                            |> Query.fromHtml
                            |> Query.find [ testId "modal-prop-attach-affix-93-opt-740" ]
                            >> Event.simulate Event.click
                            >> Event.expect (SelectItemEditorAffixCandidate "modal-prop-attach-affix-93" 740)
                    ]
                    ()
        , test "ForgeModal renders searchable Rare Name (Prefix/Suffix) comboboxes for Rare/Crafted items and emits SetItemRareName" <|
            \_ ->
                let
                    rareCatalog =
                        [ { id = 169, isPrefix = True, nameEn = "Storm", nameKo = "스톰" }
                        , { id = 170, isPrefix = True, nameEn = "Shadow", nameKo = "섀도우" }
                        , { id = 94, isPrefix = False, nameEn = "Shell", nameKo = "쉘" }
                        , { id = 95, isPrefix = False, nameEn = "Carapace", nameKo = "카라페이스" }
                        ]

                    rareModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | rareNameCatalog = rareCatalog
                                            , items =
                                                List.map
                                                    (\it ->
                                                        if it.index == 0 then
                                                            { it
                                                                | quality = QualityRare
                                                                , isIdentified = True
                                                                , rareName1 = Just 169
                                                                , rareName2 = Just 94
                                                                , editPolicy = Editable, maxQuantity = Nothing
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    openedPrefix =
                        rareModel
                            |> Update.update (ToggleItemEditorSkillDropdown "modal-rare-name-1")
                            |> Tuple.first
                            |> Update.update (SetItemEditorSkillSearch "modal-rare-name-1" "섀도우")
                            |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Workspace.view rareModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-rare-name-editor" ]
                                    >> Query.has [ Selector.text "Rare Name (Word 1 + Word 2)", Selector.text "#169 Storm", Selector.text "#94 Shell" ]
                                ]
                    , \_ ->
                        Workspace.view openedPrefix
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-rare-name-1-popover" ]
                                    >> Query.has [ Selector.text "1/2", Selector.text "#170 Shadow" ]
                                , Query.find [ testId "modal-rare-name-1-opt-170" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemRareName 0 170 94)
                                ]
                    ]
                    ()
        , test "Forge preserves the row key for repeated class properties" <|
            \_ ->
                let
                    classProp param amount =
                        { statId = 83, name = "Class skills", labelKo = "", value = amount, param = param
                        , paramBits = 3, minValue = 0, maxValue = if param == 4 then 5 else 7
                        , valueLabel = "Bonus", paramLabel = "Class", paramKind = Protocol.ParamClass
                        , paramPreview = Nothing, paramPreviewKo = Nothing, chargeSkillId = Nothing, chargeLevel = Nothing
                        , chargeCurrent = Nothing, chargeMax = Nothing, affixSource = Nothing
                        , affixMinValue = Nothing, affixMaxValue = Nothing, affixRangeStrict = False
                        }

                    entry =
                        { statId = 83, name = "Class skills", labelKo = "", minValue = 0, maxValue = 7
                        , paramBits = 3, valueLabel = "Bonus", paramLabel = "Class", paramKind = Protocol.ParamClass
                        }

                    model =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | items = List.map (\item -> if item.index == 0 then { item | detailedProperties = [ classProp 0 1, classProp 4 2 ] } else item) s.items
                                            , statCatalog = [ entry ]
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    focusSecond =
                        model
                            |> Update.update (FocusField "item_prop:0:83:4" "2")
                            |> Tuple.first

                    ( _, valueOut ) =
                        focusSecond
                            |> Update.update (EditFocusedInput "5")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput

                    ( _, staleOut ) =
                        model
                            |> Update.update (FocusField "item_prop:0:83:5" "2")
                            |> Tuple.first
                            |> Update.update (EditFocusedInput "5")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput

                    keyedOut param edit =
                        EmitIntent (Protocol.EditItemProperty { itemIndex = 0, statId = 83, param = param, edit = edit })

                    viewNode nodeId current =
                        Workspace.view current
                            |> Query.fromHtml
                            |> Query.find [ Selector.attribute (Html.Attributes.attribute "data-testid" nodeId) ]

                    selected =
                        Update.update (SelectItemEditorInjectStat 83 2) model |> Tuple.first

                    distinct =
                        Update.update (SetItemEditorInjectParam "1") selected |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Expect.equal (keyedOut 4 (Protocol.AdjustPropertyValue { delta = 3 })) valueOut
                    , \_ -> Expect.equal NoOut staleOut
                    , \_ ->
                        viewNode "modal-prop-input-83-4" model
                            |> Event.simulate Event.focus
                            |> Event.expect (FocusField "item_prop:0:83:4" "2")
                    , \_ ->
                        viewNode "item-editor-notice" focusSecond
                            |> Query.has [ Selector.text "allowed range 0 .. 5" ]
                    , \_ ->
                        viewNode "modal-prop-increment-83-4" model
                            |> Event.simulate Event.click
                            |> Event.expect (EditForgeProperty 0 83 4 (Protocol.AdjustPropertyValue { delta = 1 }))
                    , \_ ->
                        Update.update (EditForgeProperty 0 83 4 (Protocol.AdjustPropertyValue { delta = 1 })) model
                            |> Tuple.second
                            |> Expect.equal (keyedOut 4 (Protocol.AdjustPropertyValue { delta = 1 }))
                    , \_ ->
                        viewNode "modal-prop-param-input-83-4" model
                            |> Event.simulate (Event.input "1")
                            |> Event.expect (EditForgeProperty 0 83 4 (Protocol.ChangePropertyParam { newParam = 1 }))
                    , \_ ->
                        Update.update (EditForgeProperty 0 83 4 (Protocol.ChangePropertyParam { newParam = 1 })) model
                            |> Tuple.second
                            |> Expect.equal (keyedOut 4 (Protocol.ChangePropertyParam { newParam = 1 }))
                    , \_ ->
                        viewNode "modal-remove-prop-83-0" model
                            |> Event.simulate Event.click
                            |> Event.expect (EditForgeProperty 0 83 0 Protocol.RemoveProperty)
                    , \_ ->
                        Update.update (EditForgeProperty 0 83 0 Protocol.RemoveProperty) model
                            |> Tuple.second
                            |> Expect.equal (keyedOut 0 Protocol.RemoveProperty)
                    , \_ ->
                        viewNode "item-editor-stat-results" model
                            |> Query.has [ Selector.attribute (Html.Attributes.attribute "data-testid" "modal-catalog-stat-83") ]
                    , \_ ->
                        viewNode "btn-inject-stat" selected
                            |> Query.has [ Selector.attribute (Html.Attributes.disabled True) ]
                    , \_ ->
                        viewNode "btn-inject-stat" distinct
                            |> Event.simulate Event.click
                            |> Event.expect (AddItemProperty 0 83 2 1)
                    ]
                    ()
        , test "ForgeModal enforces affix min/max bounds when affixRangeStrict is True and toggles to Free Range" <|
            \_ ->
                let
                    clampedProp =
                        { statId = 16
                        , name = "item_armor_percent"
                        , labelKo = ""
                        , value = 25
                        , param = 0
                        , paramBits = 0
                        , minValue = 0
                        , maxValue = 511
                        , valueLabel = "Value"
                        , paramLabel = "Param"
                        , paramKind = Protocol.ParamNone
                        , paramPreview = Nothing
                        , paramPreviewKo = Nothing
                        , chargeSkillId = Nothing
                        , chargeLevel = Nothing
                        , chargeCurrent = Nothing
                        , chargeMax = Nothing
                        , affixSource = Just "Prefix #304 Sturdy"
                        , affixMinValue = Just 20
                        , affixMaxValue = Just 30
                        , affixRangeStrict = True
                        }

                    strictModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | items =
                                                List.map
                                                    (\it ->
                                                        if it.index == 0 then
                                                            { it
                                                                | quality = QualityMagic
                                                                , affixSlots =
                                                                    [ { slotIndex = 0, isPrefix = True, affixId = Just 304, affixName = Just "Sturdy", affixNameKo = Just "튼튼한", missingOptions = False }
                                                                    ]
                                                                , detailedProperties = [ clampedProp ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first
                    strictFocusedModel =
                        strictModel
                            |> Update.update (FocusField "item_prop:0:16" "25")
                            |> Tuple.first

                    ( clampedCommitModel, clampedCommitOut ) =
                        strictFocusedModel
                            |> Update.update (EditFocusedInput "100")
                            |> Tuple.first
                            |> Update.update CommitFocusedInput

                    ( stepWithinAffixModel, _ ) =
                        strictModel
                            |> Update.update (MutateItemProperty 0 16 1)

                    ( stepBoundaryAffixModel, stepBoundaryOut ) =
                        strictModel
                            |> Update.update (MutateItemProperty 0 16 10)

                    draftSteppedModel =
                        { strictModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        let
                                            baseItem =
                                                List.head s.items

                                            draftCard =
                                                baseItem
                                                    |> Maybe.map
                                                        (\it ->
                                                            { it
                                                                | detailedProperties =
                                                                    List.map
                                                                        (\p ->
                                                                            if p.statId == 16 then
                                                                                { p | value = 30 }

                                                                            else
                                                                                p
                                                                        )
                                                                        it.detailedProperties
                                                            }
                                                        )
                                        in
                                        { s
                                            | activeItemDraft =
                                                draftCard
                                                    |> Maybe.map
                                                        (\card ->
                                                            { itemIndex = 0
                                                            , card = card
                                                            , dirty = True
                                                            , canUndo = True
                                                            , canRedo = False
                                                            }
                                                        )
                                        }
                                    )
                                    strictModel.session
                        }

                    ( draftDecrementModel, draftDecrementOut ) =
                        draftSteppedModel
                            |> Update.update (MutateItemProperty 0 16 -1)
                in
                Expect.all
                    [ \_ ->
                        Workspace.view strictModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-prop-row-16" ]
                                    >> Query.has [ Selector.text "Value (20..30 · Affix)" ]
                                , Query.find [ testId "modal-prop-row-16" ]
                                    >> Query.findAll [ Selector.tag "button" ]
                                    >> Query.index 5
                                    >> Query.has [ Selector.attribute (Html.Attributes.disabled True) ]
                                , Query.find [ testId "modal-prop-affix-range-toggle-16" ]
                                    >> Query.has [ Selector.text "🔒 Fix" ]
                                , Query.find [ testId "modal-prop-affix-range-toggle-16" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetAffixRangeStrict 0 16 0 False)
                                ]
                    , \_ ->
                        Workspace.view strictFocusedModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "allowed range 20 .. 30 (Affix)" ]
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.MutateItemProperty { itemIndex = 0, statId = 16, delta = 5 }))
                            clampedCommitOut
                    , \_ ->
                        Workspace.view clampedCommitModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "20..30" ]
                    , \_ ->
                        Workspace.view stepWithinAffixModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "(allowed 20..30)" ]
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.MutateItemProperty { itemIndex = 0, statId = 16, delta = 5 }))
                            stepBoundaryOut
                    , \_ ->
                        Workspace.view stepBoundaryAffixModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "(allowed 20..30)" ]
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.MutateItemProperty { itemIndex = 0, statId = 16, delta = -1 }))
                            draftDecrementOut
                    , \_ ->
                        Workspace.view draftDecrementModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-notice" ]
                            |> Query.has [ Selector.text "29 (allowed 20..30)" ]
                    ]
                    ()
        , test "Global and Paperdoll-local SVG/Text item view toggles switch containers and honor override sync rules" <|
            \_ ->
                let
                    baseItemsWithImg s =
                        case List.head s.items of
                            Just ring ->
                                let
                                    invArmor =
                                        { ring
                                            | index = 1
                                            , code = "uui"
                                            , nameEn = "Test Armor"
                                            , container = Inventory
                                            , slotLabel = Nothing
                                            , x = 0
                                            , y = 0
                                            , width = 2
                                            , height = 3
                                            , baseAttributes = [ "Defense: 100" ]
                                            , properties = [ "+1 to All Skills", "+20% Faster Cast Rate" ]
                                            , imageUrl = Just "/assets/items/test.svg"
                                        }
                                in
                                [ ring, invArmor ]

                            Nothing ->
                                s.items

                    vectorViewModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | items = baseItemsWithImg s
                                            , mercItems = List.map (\it -> { it | imageUrl = Just "/assets/items/merc.svg" }) s.mercItems
                                            , shopCatalog = List.map (\c -> { c | imageUrl = Just "/assets/items/shop.svg" }) s.shopCatalog
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    ( globalTextModel, _ ) =
                        vectorViewModel |> Update.update (SetGlobalItemViewMode ItemViewText)

                    ( paperdollOverrideVectorsModel, _ ) =
                        globalTextModel |> Update.update (SetPaperdollItemViewMode ItemViewVectors)

                    ( resyncedGlobalVectorsModel, _ ) =
                        paperdollOverrideVectorsModel |> Update.update (SetGlobalItemViewMode ItemViewVectors)
                in
                Expect.all
                    [ \_ -> Expect.equal ItemViewVectors (SpatialState.globalViewMode vectorViewModel.ui.spatial)
                    , \_ -> Expect.equal ItemViewVectors (SpatialState.effectivePaperdollViewMode vectorViewModel.ui.spatial)
                    , \_ -> Expect.equal False (SpatialState.isPaperdollOverridden vectorViewModel.ui.spatial)
                    , \_ ->
                        Workspace.view vectorViewModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "btn-global-view-vectors" ]
                                    >> Query.has [ Selector.class "active" ]
                                , Query.find [ testId "paperdoll-view-toggle" ]
                                    >> Query.has [ Selector.class "is-synced-global" ]
                                , Query.find [ testId "paperdoll-panel" ]
                                    >> Query.find [ testId "equip-slot-6" ]
                                    >> Expect.all
                                        [ Query.has [ Selector.class "pure-svg" ]
                                        , Query.findAll [ Selector.tag "img" ] >> Query.count (Expect.greaterThan 0)
                                        ]
                                , Query.find [ testId "spatial-grid-inventory" ]
                                    >> Query.findAll [ Selector.tag "img" ]
                                    >> Query.count (Expect.greaterThan 0)
                                , Query.find [ testId "item-shop-preview" ]
                                    >> Query.findAll [ Selector.tag "img" ]
                                    >> Query.count (Expect.greaterThan 0)
                                , Query.find [ testId "view-a-merc-panel" ]
                                    >> Query.find [ testId "merc-slot-4" ]
                                    >> Expect.all
                                        [ Query.has [ Selector.class "pure-svg" ]
                                        , Query.findAll [ Selector.tag "img" ] >> Query.count (Expect.greaterThan 0)
                                        ]
                                ]
                    , \_ -> Expect.equal ItemViewText (SpatialState.globalViewMode globalTextModel.ui.spatial)
                    , \_ -> Expect.equal ItemViewText (SpatialState.effectivePaperdollViewMode globalTextModel.ui.spatial)
                    , \_ -> Expect.equal False (SpatialState.isPaperdollOverridden globalTextModel.ui.spatial)
                    , \_ ->
                        Workspace.view globalTextModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "btn-global-view-text" ]
                                    >> Query.has [ Selector.class "active" ]
                                , Query.find [ testId "paperdoll-view-toggle" ]
                                    >> Query.has [ Selector.class "is-synced-global" ]
                                , Query.find [ testId "paperdoll-panel" ]
                                    >> Expect.all
                                        [ Query.findAll [ Selector.tag "img" ] >> Query.count (Expect.equal 0)
                                        , Query.has [ Selector.text "Nagelring" ]
                                        ]
                                , Query.find [ testId "spatial-grid-inventory" ]
                                    >> Expect.all
                                        [ Query.findAll [ Selector.tag "img" ] >> Query.count (Expect.equal 0)
                                        , Query.has [ Selector.text "Test Armor" ]
                                        ]
                                , Query.find [ testId "item-shop-preview" ]
                                    >> Expect.all
                                        [ Query.findAll [ Selector.tag "img" ] >> Query.count (Expect.equal 0)
                                        , Query.has [ Selector.text "Andariel's Visage" ]
                                        ]
                                , Query.find [ testId "view-a-merc-panel" ]
                                    >> Expect.all
                                        [ Query.findAll [ Selector.tag "img" ] >> Query.count (Expect.equal 0)
                                        , Query.has [ Selector.text "Insight" ]
                                        ]
                                ]
                    , \_ -> Expect.equal ItemViewText (SpatialState.globalViewMode paperdollOverrideVectorsModel.ui.spatial)
                    , \_ -> Expect.equal ItemViewVectors (SpatialState.effectivePaperdollViewMode paperdollOverrideVectorsModel.ui.spatial)
                    , \_ -> Expect.equal True (SpatialState.isPaperdollOverridden paperdollOverrideVectorsModel.ui.spatial)
                    , \_ ->
                        Workspace.view paperdollOverrideVectorsModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "paperdoll-view-toggle" ]
                                    >> Query.hasNot [ Selector.class "is-synced-global" ]
                                , Query.find [ testId "btn-doll-view-vectors" ]
                                    >> Query.has [ Selector.class "active" ]
                                , Query.find [ testId "paperdoll-panel" ]
                                    >> Query.find [ testId "equip-slot-6" ]
                                    >> Expect.all
                                        [ Query.has [ Selector.class "pure-svg" ]
                                        , Query.findAll [ Selector.tag "img" ] >> Query.count (Expect.greaterThan 0)
                                        ]
                                , Query.find [ testId "item-shop-preview" ]
                                    >> Query.findAll [ Selector.tag "img" ]
                                    >> Query.count (Expect.equal 0)
                                , Query.find [ testId "view-a-merc-panel" ]
                                    >> Query.findAll [ Selector.tag "img" ]
                                    >> Query.count (Expect.equal 0)
                                ]
                    , \_ -> Expect.equal ItemViewVectors (SpatialState.globalViewMode resyncedGlobalVectorsModel.ui.spatial)
                    , \_ -> Expect.equal ItemViewVectors (SpatialState.effectivePaperdollViewMode resyncedGlobalVectorsModel.ui.spatial)
                    , \_ -> Expect.equal False (SpatialState.isPaperdollOverridden resyncedGlobalVectorsModel.ui.spatial)
                    , \_ ->
                        Workspace.view resyncedGlobalVectorsModel
                            |> Query.fromHtml
                            |> Query.find [ testId "paperdoll-view-toggle" ]
                            >> Query.has [ Selector.class "is-synced-global" ]
                    ]
                    ()
        , test "ForgeModal Lossless/Lossy unidentify buttons open confirmation dialogs that switch modes before executing" <|
            \_ ->
                let
                    modalModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    ( lossyConfirmModel, _ ) =
                        modalModel |> Update.update (OpenUnidentifyConfirm 0 ForgeState.UnidentifyLossy)

                    ( switchedToLosslessModel, _ ) =
                        lossyConfirmModel |> Update.update (OpenUnidentifyConfirm 0 ForgeState.UnidentifyLossless)

                    normalModalModel =
                        { modalModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | items =
                                                List.map
                                                    (\it ->
                                                        if it.index == 0 then
                                                            { it | quality = QualityNormal }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    modalModel.session
                        }
                            |> Update.update (OpenUnidentifyConfirm 0 ForgeState.UnidentifyLossy)
                            |> Tuple.first

                    escKey =
                        { key = "Escape", code = "Escape", ctrlKey = False, altKey = False, metaKey = False, isInput = False }

                    ( escClosesConfirmOnlyModel, escConfirmOut ) =
                        lossyConfirmModel |> Update.update (HandleKeyShortcut escKey)

                    ( escThenClosesForgeModel, escForgeOut ) =
                        escClosesConfirmOnlyModel |> Update.update (HandleKeyShortcut escKey)
                in
                Expect.all
                    [ \_ ->
                        Workspace.view modalModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-identified-status" ]
                                    >> Query.has [ Selector.text "Yes" ]
                                , Query.find [ testId "modal-unidentify-lossless-btn" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (OpenUnidentifyConfirm 0 ForgeState.UnidentifyLossless)
                                , Query.find [ testId "modal-unidentify-lossy-btn" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (OpenUnidentifyConfirm 0 ForgeState.UnidentifyLossy)
                                , Query.findAll [ testId "modal-unidentify-confirm" ]
                                    >> Query.count (Expect.equal 0)
                                ]
                    , \_ ->
                        Workspace.view lossyConfirmModel
                            |> Query.fromHtml
                            |> Query.find [ testId "modal-unidentify-confirm" ]
                            |> Expect.all
                                [ Query.has [ Selector.text "Game Domain Rules" ]
                                , Query.find [ testId "modal-unidentify-switch-mode" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (OpenUnidentifyConfirm 0 ForgeState.UnidentifyLossless)
                                , Query.find [ testId "modal-unidentify-confirm-apply" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemIdentified 0 False True)
                                , Query.find [ testId "modal-unidentify-confirm-cancel" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect CloseUnidentifyConfirm
                                ]
                    , \_ ->
                        Workspace.view switchedToLosslessModel
                            |> Query.fromHtml
                            |> Query.find [ testId "modal-unidentify-confirm" ]
                            |> Expect.all
                                [ Query.has [ Selector.text "Keep Item Info" ]
                                , Query.find [ testId "modal-unidentify-switch-mode" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (OpenUnidentifyConfirm 0 ForgeState.UnidentifyLossy)
                                , Query.find [ testId "modal-unidentify-confirm-apply" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemIdentified 0 False False)
                                ]
                    , \_ ->
                        Workspace.view normalModalModel
                            |> Query.fromHtml
                            |> Query.find [ testId "modal-unidentify-confirm-apply" ]
                            |> Query.has [ Selector.attribute (Html.Attributes.disabled True) ]
                    , \_ ->
                        Expect.equal NoOut escConfirmOut
                    , \_ ->
                        Workspace.view escClosesConfirmOnlyModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.findAll [ testId "modal-unidentify-confirm" ]
                                    >> Query.count (Expect.equal 0)
                                , Query.find [ testId "item-editor-modal" ]
                                    >> Query.has [ Selector.text "Base Stats & Flags" ]
                                ]
                    , \_ ->
                        Expect.equal (EmitIntent Protocol.DiscardItemForgeDraft) escForgeOut
                    , \_ ->
                        Workspace.view escThenClosesForgeModel
                            |> Query.fromHtml
                            |> Query.findAll [ testId "item-editor-modal" ]
                            |> Query.count (Expect.equal 0)
                    ]
                    ()
        , test "ForgeModal affix combobox colors options by item aLvl and shows hover tooltip for out-of-aLvl slots" <|
            \_ ->
                let
                    alvlAffixes =
                        [ { id = 1
                          , isPrefix = True
                          , name = "Sturdy"
                          , nameKo = ""
                          , rare = True
                          , group = 0
                          , sourceVersion = Nothing
                          , level = 4
                          , levelReq = 3
                          , includeTypes = []
                          , excludeTypes = []
                          , summary = "+20..30% Enhanced Defense"
                          , statIds = [ 16 ]
                          }
                        , { id = 99
                          , isPrefix = True
                          , name = "Godly"
                          , nameKo = ""
                          , rare = True
                          , group = 0
                          , sourceVersion = Nothing
                          , level = 50
                          , levelReq = 38
                          , includeTypes = []
                          , excludeTypes = []
                          , summary = "+101..200% Enhanced Defense"
                          , statIds = [ 16 ]
                          }
                        ]

                    rareItemWithOverAlvl =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | affixCatalog = alvlAffixes
                                            , items =
                                                List.map
                                                    (\it ->
                                                        if it.index == 0 then
                                                            { it
                                                                | quality = QualityRare
                                                                , itemLevel = 20
                                                                , affixLevel = 20
                                                                , affixSlots =
                                                                    [ { slotIndex = 0, isPrefix = True, affixId = Just 99, affixName = Just "Godly", affixNameKo = Nothing, missingOptions = False }
                                                                    , { slotIndex = 2, isPrefix = True, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                                                    ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    ( dropdownOpenModel, _ ) =
                        rareItemWithOverAlvl
                            |> Update.update (ToggleItemEditorSkillDropdown "modal-affix-slot-2")
                in
                Expect.all
                    [ \_ ->
                        Workspace.view dropdownOpenModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-affix-slot-0-toggle" ]
                                    >> Query.has [ Selector.attribute (Html.Attributes.disabled True) ]
                                , Query.find [ testId "modal-affix-slot-2-opt-1" ]
                                    >> Query.has [ Selector.class "is-alvl-ok", Selector.text "[aLvl 4]" ]
                                , Query.find [ testId "modal-affix-slot-2-opt-99" ]
                                    >> Query.has [ Selector.class "is-alvl-over", Selector.text "[aLvl 50]" ]
                                ]
                    , \_ ->
                        Workspace.view rareItemWithOverAlvl
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-affix-alvl-warn-0" ]
                                    >> Query.has [ Selector.text "⚠️" ]
                                , Query.find [ testId "modal-affix-alvl-tooltip-0" ]
                                    >> Query.has [ Selector.text "requires aLvl 50", Selector.text "aLvl is 20 (iLvl 20)" ]
                                ]
                    ]
                    ()
        , test "ForgeModal locks ImmutableCompact and ImmutableQuest items with read-only banner" <|
            \_ ->
                let
                    compactModal =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | items =
                                                List.indexedMap
                                                    (\idx it ->
                                                        if idx == 0 then
                                                            { it | editPolicy = ImmutableCompact }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    questModal =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | items =
                                                List.indexedMap
                                                    (\idx it ->
                                                        if idx == 0 then
                                                            { it | editPolicy = ImmutableQuest }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Workspace.view compactModal
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "item-edit-policy-banner" ]
                                    >> Query.has [ Selector.text "Read-Only (Compact Item)" ]
                                , Query.find [ Selector.class "item-editor-body" ]
                                    >> Query.has [ Selector.class "is-readonly-body" ]
                                , Query.find [ testId "modal-ethereal-toggle" ]
                                    >> Query.has [ Selector.disabled True ]
                                ]
                    , \_ ->
                        Workspace.view questModal
                            |> Query.fromHtml
                            |> Query.find [ testId "item-edit-policy-banner" ]
                            >> Query.has [ Selector.text "Read-Only (Quest Item)" ]
                    ]
                    ()
        , test "ForgeModal renders Quality conversion selector when allowedQualityTargets is non-empty and emits SetItemQuality" <|
            \_ ->
                let
                    convertibleModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | items =
                                                List.map
                                                    (\it ->
                                                        if it.index == 0 then
                                                            { it
                                                                | quality = QualityNormal
                                                                , editPolicy = Editable
                                                                , allowedQualityTargets = [ QualityLow, QualityNormal, QualitySuperior, QualityMagic, QualityRare, QualityCrafted ]
                                                                , allowedFreeQualityTargets = [ QualityLow, QualityNormal, QualitySuperior, QualityMagic, QualityRare, QualityCrafted ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    ( _, outMsg ) =
                        Update.update (SetItemQuality 0 QualityRare) convertibleModel
                in
                Expect.all
                    [ \_ ->
                        Workspace.view convertibleModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-quality-selector" ]
                                    >> Query.has [ Selector.text "Quality" ]
                                , Query.find [ testId "modal-quality-normal" ]
                                    >> Query.has [ Selector.disabled True ]
                                , Query.find [ testId "modal-quality-rare" ]
                                    >> Query.has [ Selector.disabled False, Selector.text "Rare" ]
                                , Query.find [ testId "modal-quality-crafted" ]
                                    >> Query.has [ Selector.text "Crafted" ]
                                ]
                    , \_ ->
                        case outMsg of
                            Update.EmitIntent (Protocol.SetItemQuality rec) ->
                                Expect.all
                                    [ \_ -> Expect.equal 0 rec.itemIndex
                                    , \_ -> Expect.equal QualityRare rec.quality
                                    ]
                                    ()

                            _ ->
                                Expect.fail "Expected EmitIntent (SetItemQuality ...)"
                    ]
                    ()
        , test "ForgeModal quality Free toggle expands charm quality targets and emits allowFreeQuality = True" <|
            \_ ->
                let
                    charmModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | items =
                                                List.map
                                                    (\it ->
                                                        if it.index == 0 then
                                                            { it
                                                                | code = "cm1"
                                                                , quality = QualityMagic
                                                                , editPolicy = Editable
                                                                , allowedQualityTargets = [ QualityMagic, QualityUnique ]
                                                                , allowedFreeQualityTargets = [ QualityNormal, QualityMagic, QualityRare, QualityCrafted, QualityUnique ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    ( freeModel, _ ) =
                        Update.update (SetQualityFreeMode True) charmModel

                    ( _, freeOut ) =
                        Update.update (ConfirmConvertQuality 0 QualityCrafted True) freeModel
                in
                Expect.all
                    [ \_ ->
                        Workspace.view charmModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-quality-free-toggle" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetQualityFreeMode True)
                                , Query.find [ testId "modal-quality-selector" ]
                                    >> Query.hasNot [ testId "modal-quality-crafted" ]
                                ]
                    , \_ ->
                        Workspace.view freeModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-quality-normal" ]
                                    >> Query.has [ Selector.text "Normal" ]
                                , Query.find [ testId "modal-quality-rare" ]
                                    >> Query.has [ Selector.text "Rare" ]
                                , Query.find [ testId "modal-quality-crafted" ]
                                    >> Query.has [ Selector.text "Crafted" ]
                                ]
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.ConvertItemQuality { itemIndex = 0, quality = QualityCrafted, preserveOptions = True, allowFreeQuality = True }))
                            freeOut
                    ]
                    ()
        , test "ForgeModal opens out-of-game charm in Free mode and warns when switching to Legit" <|
            \_ ->
                let
                    craftedCharmModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | items =
                                                List.map
                                                    (\it ->
                                                        if it.index == 0 then
                                                            { it
                                                                | code = "cm1"
                                                                , quality = QualityCrafted
                                                                , editPolicy = Editable
                                                                , allowedQualityTargets = [ QualityMagic, QualityUnique ]
                                                                , allowedFreeQualityTargets = [ QualityNormal, QualityMagic, QualityRare, QualityCrafted, QualityUnique ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    ( blockedLegitModel, _ ) =
                        Update.update (SetQualityFreeMode False) craftedCharmModel
                in
                Expect.all
                    [ \_ -> Expect.equal True (ForgeState.qualityFreeMode craftedCharmModel.ui.forge)
                    , \_ -> Expect.equal True (ForgeState.qualityFreeMode blockedLegitModel.ui.forge)
                    , \_ ->
                        case ForgeState.notice blockedLegitModel.ui.forge of
                            Just (ForgeState.NoticeWarning msg) ->
                                Expect.equal True (String.contains "Magic" msg && String.contains "Unique" msg)

                            other ->
                                Expect.fail ("Expected NoticeWarning, got " ++ Debug.toString other)
                    ]
                    ()
        , test "C duplicates and D deletes the hovered item via ShortcutPolicy" <|
            \_ ->
                let
                    hoveredModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (HoverItem (Just 0))
                            |> Tuple.first

                    ( _, dupOut ) =
                        Update.update
                            (HandleKeyShortcut
                                { key = "c"
                                , code = "KeyC"
                                , ctrlKey = False
                                , altKey = False
                                , metaKey = False
                                , isInput = False
                                }
                            )
                            hoveredModel

                    ( confirmModel, firstDelOut ) =
                        Update.update
                            (HandleKeyShortcut
                                { key = "d"
                                , code = "KeyD"
                                , ctrlKey = False
                                , altKey = False
                                , metaKey = False
                                , isInput = False
                                }
                            )
                            hoveredModel

                    ( afterConfirmModel, secondDelOut ) =
                        Update.update
                            (HandleKeyShortcut
                                { key = "d"
                                , code = "KeyD"
                                , ctrlKey = False
                                , altKey = False
                                , metaKey = False
                                , isInput = False
                                }
                            )
                            confirmModel

                    ( dismissedModel, escOut ) =
                        Update.update
                            (HandleKeyShortcut
                                { key = "Escape"
                                , code = "Escape"
                                , ctrlKey = False
                                , altKey = False
                                , metaKey = False
                                , isInput = False
                                }
                            )
                            confirmModel
                in
                Expect.all
                    [ \_ ->
                        Expect.equal
                            (Update.EmitIntent (Protocol.DuplicateItem { itemIndex = 0 }))
                            dupOut
                    , \_ ->
                        Expect.equal Update.NoOut firstDelOut
                    , \_ ->
                        Workspace.view confirmModel
                            |> Query.fromHtml
                            |> Query.find [ testId "delete-confirm-dialog" ]
                            >> Query.has [ Selector.text "Delete Item?" ]
                    , \_ ->
                        Expect.equal
                            (Update.EmitIntent (Protocol.DeleteItem { itemIndex = 0 }))
                            secondDelOut
                    , \_ ->
                        Workspace.view afterConfirmModel
                            |> Query.fromHtml
                            |> Query.hasNot [ Selector.class "item-tooltip" ]
                    , \_ ->
                        Expect.equal Update.NoOut escOut
                    , \_ ->
                        Workspace.view dismissedModel
                            |> Query.fromHtml
                            |> Query.hasNot [ testId "delete-confirm-dialog" ]
                    ]
                    ()
        , test "C ignores any held item (normal or duplicated) and duplicates when empty-handed" <|
            \_ ->
                let
                    setHeld maybeIdx model =
                        { model | session = Maybe.map (\s -> { s | selectedMoveItemIndex = maybeIdx }) model.session }

                    heldModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (HoverItem (Just 0))
                            |> Tuple.first
                            |> setHeld (Just 0)

                    cKey =
                        { key = "c"
                        , code = "KeyC"
                        , ctrlKey = False
                        , altKey = False
                        , metaKey = False
                        , isInput = False
                        }

                    ( _, heldOut ) =
                        Update.update (HandleKeyShortcut cKey) heldModel

                    ( _, emptyOut ) =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (HoverItem (Just 0))
                            |> Tuple.first
                            |> Update.update (HandleKeyShortcut cKey)
                in
                Expect.all
                    [ \_ -> Expect.equal Update.NoOut heldOut
                    , \_ -> Expect.equal (Update.EmitIntent (Protocol.DuplicateItem { itemIndex = 0 })) emptyOut
                    ]
                    ()
        , test "Space buys hovered shop catalog or rolled offer into TempInventory" <|
            \_ ->
                let
                    spaceKey =
                        { key = " "
                        , code = "Space"
                        , ctrlKey = False
                        , altKey = False
                        , metaKey = False
                        , isInput = False
                        }

                    ( _, catOut ) =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (HoverShopItem (Just "cat:base:r33"))
                            |> Tuple.first
                            |> Update.update (HandleKeyShortcut spaceKey)

                    ( _, rolledOut ) =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (HoverShopItem (Just "offer-42"))
                            |> Tuple.first
                            |> Update.update (HandleKeyShortcut spaceKey)
                in
                Expect.all
                    [ \_ ->
                        Expect.equal
                            (Update.EmitIntent (Protocol.SpawnShopItem { catalogId = "base:r33", targetContainer = Protocol.SpawnTempInventory }))
                            catOut
                    , \_ ->
                        Expect.equal
                            (Update.EmitIntent (Protocol.BuyRolledShopItem { offerId = "offer-42", targetContainer = Protocol.SpawnTempInventory }))
                            rolledOut
                    ]
                    ()
        , test "Shop disables Reroll on Low/Normal/Superior/Set and renders Set search/selector on Set tab" <|
            \_ ->
                let
                    viewAModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    normalTabModel =
                        viewAModel
                            |> Update.update (SelectShopQualityTab QualityNormal)
                            |> Tuple.first

                    setTabModel =
                        viewAModel
                            |> Update.update (SelectShopQualityTab QualitySet)
                            |> Tuple.first

                    ( _, rerollUniqueOut ) =
                        Update.update ClickRerollShop viewAModel
                in
                Expect.all
                    [ \_ ->
                        Workspace.view normalTabModel
                            |> Query.fromHtml
                            |> Query.find [ testId "shop-reroll-btn" ]
                            >> Query.has [ Selector.disabled True ]
                    , \_ ->
                        Workspace.view setTabModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shop-reroll-btn" ]
                                    >> Query.has [ Selector.disabled True ]
                                , Query.find [ testId "shop-set-controls" ]
                                    >> Query.has [ testId "shop-set-search", testId "shop-set-results", testId "shop-set-option-all" ]
                                ]
                    , \_ ->
                        Expect.equal
                            (Update.EmitIntent (Protocol.RerollShop { ilvlMin = 70, ilvlMax = 90, quality = Just QualityUnique }))
                            rerollUniqueOut
                    ]
                    ()
        , test "Skill damage breakdown renders mastery, item elemental skill, and item elemental dmg rows" <|
            \_ ->
                let
                    dmg =
                        { elemType = "Fire"
                        , pureMin = 100
                        , pureMax = 120
                        , synergyPct = 50
                        , synergyBonusMin = 50
                        , synergyBonusMax = 60
                        , gearBonusMin = 40
                        , gearBonusMax = 50
                        , masteryPct = 37
                        , masteryBonusMin = 51
                        , masteryBonusMax = 62
                        , itemElemSkillBonus = 2
                        , itemElemDmgPct = 15
                        , itemElemDmgBonusMin = 21
                        , itemElemDmgBonusMax = 25
                        , totalMin = 212
                        , totalMax = 257
                        , previewOnly = False
                        }
                in
                Expect.all
                    [ \_ ->
                        CharacterPanel.viewSkillDamageBox (LangLocaleOnly LocaleKo) 3 (Just dmg)
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.has [ Selector.text "장비 스킬 보정 (+3 Skills · +2 Elem)" ]
                                , Query.has [ Selector.text "소서리스 마스터리 (+37%)" ]
                                , Query.has [ Selector.text "아이템 계열 데미지 (+15%)" ]
                                , Query.has [ Selector.text "212 – 257" ]
                                ]
                    , \_ ->
                        CharacterPanel.viewSkillDamageBox LangEnOnly 3 (Just dmg)
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.has [ Selector.text "Gear Skills (+3 Skills · +2 Elem)" ]
                                , Query.has [ Selector.text "Sorceress Mastery (+37%)" ]
                                , Query.has [ Selector.text "Item Elem Damage (+15%)" ]
                                ]
                    ]
                    ()
        , test "Header language select switches between EN, KO, and future locales without +EN toggle" <|
            \_ ->
                let
                    ( koModel, _ ) =
                        Update.update (SetLanguageMode (I18n.setLocale LocaleKo loadedModel.ui.languageMode)) loadedModel

                    ( enModel, _ ) =
                        Update.update (SetLanguageMode (I18n.setLocale LocaleEn koModel.ui.languageMode)) koModel

                    ( jaModel, _ ) =
                        Update.update (SetLanguageMode (I18n.setLocale (LocaleOther "ja") enModel.ui.languageMode)) enModel
                in
                Expect.all
                    [ \_ ->
                        Expect.equal (LangLocaleOnly LocaleKo) koModel.ui.languageMode
                    , \_ ->
                        Expect.equal (LangLocaleOnly (LocaleOther "ja")) jaModel.ui.languageMode
                    , \_ ->
                        Workspace.view loadedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.has [ testId "language-select" ]
                                , Query.findAll [ testId "language-bilingual-toggle" ] >> Query.count (Expect.equal 0)
                                ]
                    , \_ ->
                        Workspace.view koModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "tab-view-a" ] >> Query.has [ Selector.text "View A · 아이템" ]
                                , Query.find [ testId "undo-btn" ] >> Query.has [ Selector.text "실행 취소" ]
                                , Query.findAll [ testId "language-bilingual-toggle" ] >> Query.count (Expect.equal 0)
                                ]
                    , \_ ->
                        Workspace.view enModel
                            |> Query.fromHtml
                            |> Query.find [ testId "tab-view-a" ]
                            |> Query.has [ Selector.text "View A · Items" ]
                    ]
                    ()
        , test "Item hover tooltip renders Korean descriptions and italic Opaque fallback" <|
            \_ ->
                let
                    sampleItems =
                        case loadedModel.session of
                            Just s ->
                                List.map
                                    (\it ->
                                        { it
                                            | properties = it.properties ++ [ "Untranslated Secret Option" ]
                                            , propertiesKo = it.propertiesKo ++ [ "" ]
                                        }
                                    )
                                    s.items

                            Nothing ->
                                []
                in
                ContainersShared.viewHoverTooltip (LangLocaleOnly LocaleKo) (Just 0) Nothing sampleItems
                    |> Query.fromHtml
                    |> Expect.all
                        [ Query.has [ Selector.text "나겔링", Selector.text "유니크", Selector.text "요구 레벨: 7", Selector.text "+30% 매직 아이템 발견 확률 증가" ]
                        , Query.find [ Selector.class "i18n-opaque-fallback" ] >> Query.has [ Selector.text "Untranslated Secret Option" ]
                        ]
        , test "I18n emits italic Opaque fallback when translation is empty or locale is unsupported" <|
            \_ ->
                let
                    missingKo =
                        I18n.resolvePair (LangLocaleOnly LocaleKo) "skill:999" "Shadow Burst" ""

                    missingJa =
                        I18n.resolve (LangLocaleOnly (LocaleOther "ja"))
                            { key = "ui.test", en = "Runeword", ko = Just "룬어" }
                in
                Expect.all
                    [ \_ ->
                        Expect.equal
                            (I18n.OpaqueFallback { key = "skill:999", english = "Shadow Burst" })
                            missingKo
                    , \_ ->
                        Expect.equal
                            (I18n.OpaqueFallback { key = "ui.test", english = "Runeword" })
                            missingJa
                    , \_ ->
                        I18n.renderText missingKo
                            |> Query.fromHtml
                            |> Query.has
                                [ Selector.class "i18n-opaque-fallback"
                                , Selector.attribute (Html.Attributes.attribute "data-i18n-opaque" "skill:999")
                                , Selector.text "Shadow Burst"
                                ]
                    ]
                    ()
        , test "Cycle 34 View B panels (Character, SkillTree, Mercenary, Progression) switch across EN and KO" <|
            \_ ->
                let
                    ( questSelectedModel, _ ) =
                        Update.update (CycleOrSelectQuest Normal "a1q1") loadedModel

                    ( koModel, _ ) =
                        Update.update (SetLanguageMode (LangLocaleOnly LocaleKo)) questSelectedModel

                    ( viewAKoModel, _ ) =
                        Update.update (SwitchView ViewA) koModel
                in
                Expect.all
                    [ \_ ->
                        Workspace.view questSelectedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "character-summary" ] >> Query.has [ Selector.text "Character Profile & Stats" ]
                                , Query.find [ testId "merc-summary" ] >> Query.has [ Selector.text "Mercenary Summary", Selector.text "Act 2 Desert" ]
                                , Query.find [ testId "progression-panel" ] >> Query.has [ Selector.text "Activate Box (Green)", Selector.text "Waypoints (5 Acts)" ]
                                ]
                    , \_ ->
                        Workspace.view koModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "character-summary" ] >> Query.has [ Selector.text "캐릭터 프로필 & 능력치" ]
                                , Query.find [ testId "skill-tree-preview" ] >> Query.has [ Selector.text "스킬 초기화", Selector.text "REQ 선행" ]
                                , Query.find [ testId "merc-summary" ] >> Query.has [ Selector.text "용병 요약", Selector.text "2막 사막 용병", Selector.text "용병 저항력" ]
                                , Query.find [ testId "progression-panel" ] >> Query.has [ Selector.text "활성화 박스 (초록)", Selector.text "웨이포인트 (5막)", Selector.text "난이도 퀘스트 전체" ]
                                ]
                    , \_ ->
                        Workspace.view viewAKoModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.has [ Selector.text "창고 (Zone 1)", Selector.text "개인 창고 (10 x 10)", Selector.text "아이템 상점" ]
                                ]
                    ]
                    ()
        , test "Cycle 36 Item Forge Studio localizes catalogs, Korean search, unidentify dialogs, and italic Opaque fallback" <|
            \_ ->
                let
                    forgeSessionModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | paramCatalog =
                                                { classes =
                                                    [ { value = 0, label = "#0 Amazon", labelKo = "#0 아마존" }
                                                    ]
                                                , elements =
                                                    [ { value = 1, label = "#1 Fire", labelKo = "#1 화염" }
                                                    ]
                                                , skillTabs =
                                                    [ { value = 0, label = "#0 Bow and Crossbow", labelKo = "#0 활과 쇠뇌" }
                                                    ]
                                                , skills =
                                                    [ { value = 54, label = "#54 Teleport", labelKo = "#54 텔레포트" }
                                                    , { value = 999, label = "#999 UntranslatedSkill", labelKo = "" }
                                                    ]
                                                , monsterTypes = []
                                                , packedSkill = s.paramCatalog.packedSkill
                                                }
                                            , statCatalog =
                                                [ { statId = 16
                                                  , name = "item_armor_percent"
                                                  , labelKo = "방어 상승"
                                                  , minValue = 0
                                                  , maxValue = 511
                                                  , paramBits = 0
                                                  , valueLabel = "Value"
                                                  , paramLabel = "Param"
                                                  , paramKind = Protocol.ParamNone
                                                  }
                                                , { statId = 99
                                                  , name = "untranslated_stat"
                                                  , labelKo = ""
                                                  , minValue = 0
                                                  , maxValue = 100
                                                  , paramBits = 0
                                                  , valueLabel = "Value"
                                                  , paramLabel = "Param"
                                                  , paramKind = Protocol.ParamNone
                                                  }
                                                ]
                                            , affixCatalog =
                                                [ { id = 304
                                                  , isPrefix = True
                                                  , name = "Sturdy"
                                                  , nameKo = "튼튼한"
                                                  , rare = True
                                                  , group = 0
                                                  , sourceVersion = Nothing
                                                  , level = 4
                                                  , levelReq = 3
                                                  , includeTypes = [ "armo" ]
                                                  , excludeTypes = []
                                                  , summary = "ac% 20..30"
                                                  , statIds = [ 16 ]
                                                  }
                                                , { id = 900
                                                  , isPrefix = False
                                                  , name = "of Mystery"
                                                  , nameKo = ""
                                                  , rare = True
                                                  , group = 0
                                                  , sourceVersion = Nothing
                                                  , level = 5
                                                  , levelReq = 3
                                                  , includeTypes = [ "armo" ]
                                                  , excludeTypes = []
                                                  , summary = "str 1"
                                                  , statIds = [ 0 ]
                                                  }
                                                ]
                                            , runeCatalog =
                                                [ { code = "r01", label = "R01 · El", nameEn = "El Rune", nameKo = "엘 룬", reqLevel = 11 }
                                                , { code = "r08", label = "R08 · Ral", nameEn = "Ral Rune", nameKo = "랄 룬", reqLevel = 19 }
                                                ]
                                            , items =
                                                List.map
                                                    (\it ->
                                                        if it.index == 0 then
                                                            { it
                                                                | quality = QualityMagic
                                                                , itemTypes = [ "helm", "armo" ]
                                                                , maxSockets = 4
                                                                , socketCount = 2
                                                                , affixSlots =
                                                                    [ { slotIndex = 0, isPrefix = True, affixId = Just 304, affixName = Just "Sturdy", affixNameKo = Just "튼튼한", missingOptions = True }
                                                                    , { slotIndex = 1, isPrefix = False, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                                                    ]
                                                                , detailedProperties =
                                                                    [ { statId = 0
                                                                      , name = "strength"
                                                                      , labelKo = "힘"
                                                                      , value = 10
                                                                      , param = 0
                                                                      , paramBits = 0
                                                                      , minValue = -32
                                                                      , maxValue = 223
                                                                      , valueLabel = "Value"
                                                                      , paramLabel = "Param"
                                                                      , paramKind = Protocol.ParamNone
                                                                      , paramPreview = Nothing
                                                                      , paramPreviewKo = Nothing
                                                                      , chargeSkillId = Nothing
                                                                      , chargeLevel = Nothing
                                                                      , chargeCurrent = Nothing
                                                                      , chargeMax = Nothing
                                                                      , affixSource = Nothing
                                                                      , affixMinValue = Nothing
                                                                      , affixMaxValue = Nothing
                                                                      , affixRangeStrict = False
                                                                      }
                                                                    , { statId = 83
                                                                      , name = "item_addclassskills"
                                                                      , labelKo = ""
                                                                      , value = 2
                                                                      , param = 0
                                                                      , paramBits = 3
                                                                      , minValue = 0
                                                                      , maxValue = 7
                                                                      , valueLabel = "Skill Bonus"
                                                                      , paramLabel = "Class"
                                                                      , paramKind = Protocol.ParamClass
                                                                      , paramPreview = Just "Amazon"
                                                                      , paramPreviewKo = Just "아마존"
                                                                      , chargeSkillId = Nothing
                                                                      , chargeLevel = Nothing
                                                                      , chargeCurrent = Nothing
                                                                      , chargeMax = Nothing
                                                                      , affixSource = Nothing
                                                                      , affixMinValue = Nothing
                                                                      , affixMaxValue = Nothing
                                                                      , affixRangeStrict = False
                                                                      }
                                                                    ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    koModal =
                        forgeSessionModel
                            |> Update.update (SetLanguageMode (LangLocaleOnly LocaleKo))
                            |> Tuple.first

                    koRuneSearch =
                        koModal
                            |> Update.update (ToggleItemEditorSkillDropdown "modal-socket-rune-select")
                            |> Tuple.first
                            |> Update.update (SetItemEditorSkillSearch "modal-socket-rune-select" "랄")
                            |> Tuple.first

                    koStatSearch =
                        koModal
                            |> Update.update (SetItemEditorSearch "방어")
                            |> Tuple.first

                    koAffixOpen =
                        koModal
                            |> Update.update (ToggleItemEditorSkillDropdown "modal-affix-slot-1")
                            |> Tuple.first

                    koLossy =
                        koModal
                            |> Update.update (OpenUnidentifyConfirm 0 ForgeState.UnidentifyLossy)
                            |> Tuple.first

                    koLossless =
                        koModal
                            |> Update.update (OpenUnidentifyConfirm 0 ForgeState.UnidentifyLossless)
                            |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Workspace.view koModal
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-modal" ]
                            |> Expect.all
                                [ Query.has
                                    [ Selector.text "아이템 단조 스튜디오"
                                    , Selector.text "기본 능력치 & 플래그"
                                    , Selector.text "홈 (소켓) (2/4)"
                                    , Selector.text "룬 장착"
                                    , Selector.text "홈 비우기"
                                    , Selector.text "보유 속성 (2)"
                                    , Selector.text "접두사 & 접미사"
                                    , Selector.text "#304 튼튼한"
                                    , Selector.text "⚠️ 옵션 없음"
                                    , Selector.text "옵션 채우기"
                                    , Selector.text "속성 검색 & 추가"
                                    , Selector.text "💾 저장"
                                    , Selector.text "↩️ 버리기 (Esc)"
                                    ]
                                , Query.find [ testId "modal-prop-row-0" ]
                                    >> Query.has [ Selector.text "힘" ]
                                , Query.find [ testId "modal-prop-row-83" ]
                                    >> Query.has
                                        [ Selector.class "i18n-opaque-fallback"
                                        , Selector.attribute (Html.Attributes.attribute "data-i18n-opaque" "stat:83")
                                        , Selector.text "item_addclassskills"
                                        , Selector.text "아마존"
                                        ]
                                , Query.find [ testId "modal-catalog-stat-99" ]
                                    >> Query.has
                                        [ Selector.class "i18n-opaque-fallback"
                                        , Selector.attribute (Html.Attributes.attribute "data-i18n-opaque" "stat:99")
                                        , Selector.text "untranslated_stat"
                                        ]
                                ]
                    , \_ ->
                        Workspace.view koRuneSearch
                            |> Query.fromHtml
                            |> Query.find [ testId "modal-socket-rune-select-popover" ]
                            |> Query.has [ Selector.text "1/2", Selector.text "R08 · 랄 룬" ]
                    , \_ ->
                        Workspace.view koStatSearch
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.has [ Selector.text "1 / 2 개" ]
                                , Query.find [ testId "modal-catalog-stat-16" ]
                                    >> Query.has [ Selector.text "#16 방어 상승" ]
                                ]
                    , \_ ->
                        Workspace.view koAffixOpen
                            |> Query.fromHtml
                            |> Query.find [ testId "modal-affix-slot-1-opt-900" ]
                            |> Query.has
                                [ Selector.class "i18n-opaque-fallback"
                                , Selector.attribute (Html.Attributes.attribute "data-i18n-opaque" "affix:900")
                                , Selector.text "of Mystery"
                                ]
                    , \_ ->
                        Workspace.view koLossy
                            |> Query.fromHtml
                            |> Query.find [ testId "modal-unidentify-confirm" ]
                            |> Query.has [ Selector.text "미확인 전환 (손실 · 게임 도메인 규칙)", Selector.text "규칙 적용 전환" ]
                    , \_ ->
                        Workspace.view koLossless
                            |> Query.fromHtml
                            |> Query.find [ testId "modal-unidentify-confirm" ]
                            |> Query.has [ Selector.text "미확인 전환 (무손실 · 아이템 정보 보존)", Selector.text "무손실 전환" ]
                    ]
                    ()
        , test "ForgeModal dirty draft prompts Save/Discard confirmation on Escape or CloseItemEditorModal and dismisses inner dialog first" <|
            \_ ->
                let
                    dirtyModalModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        let
                                            draftCard =
                                                List.head s.items
                                        in
                                        { s
                                            | activeItemDraft =
                                                Maybe.map
                                                    (\card ->
                                                        { itemIndex = card.index
                                                        , card = card
                                                        , dirty = True
                                                        , canUndo = True
                                                        , canRedo = False
                                                        }
                                                    )
                                                    draftCard
                                        }
                                    )
                                    loadedModel.session
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    escKey =
                        { key = "Escape", code = "Escape", ctrlKey = False, altKey = False, metaKey = False, isInput = False }

                    ( confirmViaEscModel, confirmViaEscOut ) =
                        dirtyModalModel |> Update.update (HandleKeyShortcut escKey)

                    ( confirmViaCloseBtnModel, confirmViaCloseOut ) =
                        dirtyModalModel |> Update.update CloseItemEditorModal

                    ( dismissedConfirmViaEscModel, dismissedConfirmOut ) =
                        confirmViaEscModel |> Update.update (HandleKeyShortcut escKey)

                    koConfirmModel =
                        confirmViaEscModel
                            |> Update.update (SetLanguageMode (LangLocaleOnly LocaleKo))
                            |> Tuple.first
                in
                Expect.all
                    [ \_ -> Expect.equal NoOut confirmViaEscOut
                    , \_ -> Expect.equal NoOut confirmViaCloseOut
                    , \_ -> Expect.equal NoOut dismissedConfirmOut
                    , \_ ->
                        Workspace.view confirmViaEscModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-forge-close-confirm" ]
                                    >> Expect.all
                                        [ Query.has [ Selector.text "Unsaved Item Changes" ]
                                        , Query.find [ testId "modal-forge-close-save" ]
                                            >> Event.simulate Event.click
                                            >> Event.expect ApplyItemForgeDraft
                                        , Query.find [ testId "modal-forge-close-discard" ]
                                            >> Event.simulate Event.click
                                            >> Event.expect DiscardItemForgeDraft
                                        , Query.find [ testId "modal-forge-close-cancel" ]
                                            >> Event.simulate Event.click
                                            >> Event.expect DismissForgeCloseConfirm
                                        ]
                                , Query.find [ testId "item-editor-modal" ]
                                    >> Query.has [ Selector.text "Base Stats & Flags" ]
                                ]
                    , \_ ->
                        Workspace.view confirmViaCloseBtnModel
                            |> Query.fromHtml
                            |> Query.find [ testId "modal-forge-close-confirm" ]
                            |> Query.has [ Selector.text "Unsaved Item Changes" ]
                    , \_ ->
                        Workspace.view koConfirmModel
                            |> Query.fromHtml
                            |> Query.find [ testId "modal-forge-close-confirm" ]
                            |> Query.has [ Selector.text "수정된 아이템 정보 저장", Selector.text "💾 저장 후 닫기", Selector.text "🗑️ 저장하지 않고 닫기", Selector.text "계속 편집" ]
                    , \_ ->
                        Workspace.view dismissedConfirmViaEscModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.findAll [ testId "modal-forge-close-confirm" ]
                                    >> Query.count (Expect.equal 0)
                                , Query.find [ testId "item-editor-modal" ]
                                    >> Query.has [ Selector.text "Base Stats & Flags" ]
                                ]
                    ]
                    ()
        , test "hovering another item updates selectedItemIndex and clicking non-item area clears selection" <|
            \_ ->
                let
                    initialModel =
                        loadedModel

                    ( hoveredAModel, _ ) =
                        Update.update (HoverItem (Just 0)) initialModel

                    ( hoveredBModel, _ ) =
                        Update.update (HoverItem (Just 1)) hoveredAModel

                    ( clearedModel, _ ) =
                        Update.update CloseItemMenu hoveredBModel

                    ( shopHoveredModel, _ ) =
                        Update.update (HoverShopItem (Just "cat:hp1")) hoveredBModel
                in
                Expect.all
                    [ \_ -> Expect.equal (Just 0) (SpatialState.selectedItemIndex hoveredAModel.ui.spatial)
                    , \_ -> Expect.equal (Just 1) (SpatialState.selectedItemIndex hoveredBModel.ui.spatial)
                    , \_ -> Expect.equal Nothing (SpatialState.selectedItemIndex clearedModel.ui.spatial)
                    , \_ -> Expect.equal Nothing (SpatialState.selectedItemIndex shopHoveredModel.ui.spatial)
                    ]
                    ()
        , test "Forge close confirm handles S (save), D (discard), and Esc (cancel) even when an input had focus" <|
            \_ ->
                let
                    confirmModel =
                        { loadedModel
                            | ui =
                                loadedModel.ui
                                    |> State.UiState.openItemEditorModal 0
                                    |> State.UiState.openForgeCloseConfirm
                        }

                    ( savedModel, savedOut ) =
                        Update.update
                            (HandleKeyShortcut { key = "s", code = "KeyS", ctrlKey = False, altKey = False, metaKey = False, isInput = True })
                            confirmModel

                    ( discardedModel, discardedOut ) =
                        Update.update
                            (HandleKeyShortcut { key = "d", code = "KeyD", ctrlKey = False, altKey = False, metaKey = False, isInput = True })
                            confirmModel
                in
                Expect.all
                    [ \_ -> Expect.equal False (ForgeState.isOpen savedModel.ui.forge)
                    , \_ -> Expect.equal (EmitIntent Protocol.ApplyItemForgeDraft) savedOut
                    , \_ -> Expect.equal False (ForgeState.isOpen discardedModel.ui.forge)
                    , \_ -> Expect.equal (EmitIntent Protocol.DiscardItemForgeDraft) discardedOut
                    ]
                    ()
        , test "Unique picker filters by base in Legit mode and allows any unique in Free mode" <|
            \_ ->
                let
                    whiteItemSession =
                        Maybe.map
                            (\s ->
                                { s
                                    | items =
                                        List.indexedMap
                                            (\i it ->
                                                if i == 0 then
                                                    { it
                                                        | code = "uap"
                                                        , quality = QualityNormal
                                                        , allowedQualityTargets = [ QualityNormal, QualityMagic, QualityRare, QualityUnique ]
                                                        , allowedFreeQualityTargets = [ QualityNormal, QualityMagic, QualityRare, QualityUnique ]
                                                    }

                                                else
                                                    it
                                            )
                                            s.items
                                }
                            )
                            loadedModel.session

                    pickerLegitModel =
                        { loadedModel
                            | session = whiteItemSession
                            , ui =
                                loadedModel.ui
                                    |> State.UiState.setView State.UiState.ViewA
                                    |> State.UiState.openItemEditorModal 0
                                    |> State.UiState.toggleUniquePicker
                        }

                    ( pickerFreeModel, _ ) =
                        Update.update (SetUniqueFreeMode True) pickerLegitModel

                    ( convertedModel, convertedOut ) =
                        Update.update (ConvertItemToUnique 0 129 True) pickerFreeModel
                in
                Expect.all
                    [ \_ ->
                        Workspace.view pickerLegitModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-unique-option-248" ]
                                    >> Query.has [ Selector.text "Harlequin Crest" ]
                                , Query.findAll [ testId "modal-unique-option-129" ]
                                    >> Query.count (Expect.equal 0)
                                ]
                    , \_ ->
                        Workspace.view pickerFreeModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-unique-option-248" ]
                                    >> Query.has [ Selector.text "Harlequin Crest" ]
                                , Query.find [ testId "modal-unique-option-129" ]
                                    >> Query.has [ Selector.text "Nagelring" ]
                                ]
                    , \_ -> Expect.equal False (ForgeState.uniquePickerOpen convertedModel.ui.forge)
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.ConvertItemToUnique { itemIndex = 0, uniqueId = 129, allowAnyBase = True }))
                            convertedOut
                    ]
                    ()
        , test "Unique item shows Unique Options recorder, version badge, Granted by Unique origin, FIX/FREE toggle, and Restore button" <|
            \_ ->
                let
                    uniqueItemSession =
                        Maybe.map
                            (\s ->
                                { s
                                    | items =
                                        List.indexedMap
                                            (\i it ->
                                                if i == 0 then
                                                    { it
                                                        | code = "uap"
                                                        , quality = QualityUnique
                                                        , uniqueVersion = Just "d2r-v105"
                                                        , uniqueEffects =
                                                            [ { statId = 127
                                                              , param = 0
                                                              , name = "item_allskills"
                                                              , labelKo = "모든 기술 상승"
                                                              , minValue = 2
                                                              , maxValue = 2
                                                              , activeValue = Just 2
                                                              , templateVersion = "d2r-v105"
                                                              }
                                                            , { statId = 80
                                                              , param = 0
                                                              , name = "item_magicbonus"
                                                              , labelKo = "마법 아이템 발견 확률"
                                                              , minValue = 50
                                                              , maxValue = 50
                                                              , activeValue = Nothing
                                                              , templateVersion = "d2r-v105"
                                                              }
                                                            ]
                                                        , detailedProperties =
                                                            [ { statId = 127
                                                              , name = "item_allskills"
                                                              , labelKo = "모든 기술 상승"
                                                              , value = 2
                                                              , param = 0
                                                              , paramBits = 0
                                                              , minValue = 0
                                                              , maxValue = 7
                                                              , valueLabel = "Value"
                                                              , paramLabel = "Param"
                                                              , paramKind = Protocol.ParamNone
                                                              , paramPreview = Nothing
                                                              , paramPreviewKo = Nothing
                                                              , chargeSkillId = Nothing
                                                              , chargeLevel = Nothing
                                                              , chargeCurrent = Nothing
                                                              , chargeMax = Nothing
                                                              , affixSource = Just "Unique #248 Harlequin Crest"
                                                              , affixMinValue = Just 2
                                                              , affixMaxValue = Just 2
                                                              , affixRangeStrict = True
                                                              }
                                                            ]
                                                    }

                                                else
                                                    it
                                            )
                                            s.items
                                }
                            )
                            loadedModel.session

                    uniqueModalModel =
                        { loadedModel
                            | session = uniqueItemSession
                            , ui =
                                loadedModel.ui
                                    |> State.UiState.setView State.UiState.ViewA
                                    |> State.UiState.openItemEditorModal 0
                        }

                    ( restoredModel, restoredOut ) =
                        Update.update (RestoreUniqueEffect 0 (Just 80) (Just 0)) uniqueModalModel
                in
                Expect.all
                    [ \_ ->
                        Workspace.view uniqueModalModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-unique-effects-editor" ]
                                    >> Query.has [ Selector.text "Unique Options", Selector.text "d2r-v105" ]
                                , Query.find [ testId "modal-unique-effect-restore-80" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (RestoreUniqueEffect 0 (Just 80) (Just 0))
                                , Query.find [ testId "modal-prop-origin-127" ]
                                    >> Query.has [ Selector.text "Granted by Unique", Selector.text "Unique #248 Harlequin Crest" ]
                                , Query.find [ testId "modal-prop-affix-range-toggle-127" ]
                                    >> Query.has [ Selector.text "Fix" ]
                                ]
                    , \_ -> Expect.equal (EmitIntent (Protocol.RestoreUniqueEffect { itemIndex = 0, statId = Just 80, param = Just 0 })) restoredOut
                    , \_ -> Expect.equal True (ForgeState.isOpen restoredModel.ui.forge)
                    ]
                    ()
        , test "Non-white item quality conversion opens Lossless/Lossy confirm modal and Esc dismisses inner confirm" <|
            \_ ->
                let
                    rareItemSession =
                        Maybe.map
                            (\s ->
                                { s
                                    | items =
                                        List.indexedMap
                                            (\i it ->
                                                if i == 0 then
                                                    { it
                                                        | code = "uap"
                                                        , quality = QualityRare
                                                        , allowedQualityTargets = [ QualityNormal, QualityMagic, QualityRare, QualityCrafted, QualityUnique ]
                                                        , allowedFreeQualityTargets = [ QualityNormal, QualityMagic, QualityRare, QualityCrafted, QualityUnique ]
                                                    }

                                                else
                                                    it
                                            )
                                            s.items
                                }
                            )
                            loadedModel.session

                    baseModal =
                        { loadedModel
                            | session = rareItemSession
                            , ui =
                                loadedModel.ui
                                    |> State.UiState.setView State.UiState.ViewA
                                    |> State.UiState.openItemEditorModal 0
                        }

                    ( confirmModal, _ ) =
                        Update.update (OpenQualityConfirm QualityNormal) baseModal

                    ( escClosedConfirmModal, _ ) =
                        Update.update (HandleKeyShortcut { key = "Escape", code = "Escape", ctrlKey = False, altKey = False, metaKey = False, isInput = False }) confirmModal

                    ( losslessModel, losslessOut ) =
                        Update.update (ConfirmConvertQuality 0 QualityNormal True) confirmModal

                    ( lossyModel, lossyOut ) =
                        Update.update (ConfirmConvertQuality 0 QualityNormal False) confirmModal
                in
                Expect.all
                    [ \_ ->
                        Workspace.view confirmModal
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-quality-confirm" ]
                                    >> Query.has [ Selector.text "Convert Item Quality" ]
                                , Query.find [ testId "modal-quality-confirm-lossless" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ConfirmConvertQuality 0 QualityNormal True)
                                , Query.find [ testId "modal-quality-confirm-lossy" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ConfirmConvertQuality 0 QualityNormal False)
                                ]
                    , \_ -> Expect.equal Nothing (ForgeState.qualityConfirmTarget escClosedConfirmModal.ui.forge)
                    , \_ -> Expect.equal True (ForgeState.isOpen escClosedConfirmModal.ui.forge)
                    , \_ -> Expect.equal Nothing (ForgeState.qualityConfirmTarget losslessModel.ui.forge)
                    , \_ -> Expect.equal (EmitIntent (Protocol.ConvertItemQuality { itemIndex = 0, quality = QualityNormal, preserveOptions = True, allowFreeQuality = False })) losslessOut
                    , \_ -> Expect.equal Nothing (ForgeState.qualityConfirmTarget lossyModel.ui.forge)
                    , \_ -> Expect.equal (EmitIntent (Protocol.ConvertItemQuality { itemIndex = 0, quality = QualityNormal, preserveOptions = False, allowFreeQuality = False })) lossyOut
                    ]
                    ()
        , test "Reverse affix lookup returns candidates respecting Legit aLvl and toggles Free/Legit state" <|
            \_ ->
                let
                    sampleCatalog =
                        [ { id = 10, isPrefix = True, name = "Lizard's", nameKo = "리저드", rare = True, group = 115, sourceVersion = Just 0, level = 12, levelReq = 9, includeTypes = [ "helm" ], excludeTypes = [], summary = "mana 5..10", statIds = [ 9 ] }
                        , { id = 20, isPrefix = True, name = "Wyrm's", nameKo = "웜", rare = True, group = 115, sourceVersion = Just 100, level = 45, levelReq = 35, includeTypes = [ "helm" ], excludeTypes = [], summary = "mana 41..60", statIds = [ 9 ] }
                        , { id = 30, isPrefix = False, name = "of Energy", nameKo = "에너지", rare = True, group = 5, sourceVersion = Just 0, level = 10, levelReq = 7, includeTypes = [], excludeTypes = [], summary = "enr 3..5", statIds = [ 1 ] }
                        ]

                    rareSession =
                        Maybe.map
                            (\s ->
                                { s
                                    | affixCatalog = sampleCatalog
                                    , items =
                                        List.indexedMap
                                            (\i it ->
                                                if i == 0 then
                                                    { it
                                                        | code = "msk"
                                                        , quality = QualityRare
                                                        , itemLevel = 26
                                                        , affixLevel = 26
                                                        , itemTypes = [ "helm", "armo" ]
                                                        , affixSlots =
                                                            [ { slotIndex = 0, isPrefix = True, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                                            , { slotIndex = 1, isPrefix = False, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                                            ]
                                                    }

                                                else
                                                    it
                                            )
                                            s.items
                                }
                            )
                            loadedModel.session

                    baseModal =
                        { loadedModel
                            | session = rareSession
                            , ui =
                                loadedModel.ui
                                    |> State.UiState.setView State.UiState.ViewA
                                    |> State.UiState.openItemEditorModal 0
                        }

                    sampleItem =
                        baseModal.session
                            |> Maybe.andThen (\s -> List.head s.items)

                    freeMatches =
                        Maybe.map (\it -> ForgeAffixes.findMatchingAffixesForStat False it sampleCatalog 9) sampleItem
                            |> Maybe.withDefault []

                    legitMatches =
                        Maybe.map (\it -> ForgeAffixes.findMatchingAffixesForStat True it sampleCatalog 9) sampleItem
                            |> Maybe.withDefault []

                    ( legitModel, _ ) =
                        Update.update ToggleItemEditorAffixLegitOnly baseModal

                    ( attachModel, attachOut ) =
                        baseModal
                            |> Update.update (ToggleItemEditorSkillDropdown "modal-prop-attach-affix-0-0")
                            |> Tuple.first
                            |> Update.update (SetItemAffixSlot 0 0 (Just 20) False)
                in
                Expect.all
                    [ \_ -> Expect.equal [ 10, 20 ] (List.map (.entry >> .id) freeMatches)
                    , \_ -> Expect.equal [ ( 1, 2 ), ( 2, 2 ) ] (List.map (\c -> ( c.tierRank, c.tierTotal )) freeMatches)
                    , \_ -> Expect.equal [ Just 0, Just 0 ] (List.map .targetSlot freeMatches)
                    , \_ -> Expect.equal [ 10 ] (List.map (.entry >> .id) legitMatches)
                    , \_ -> Expect.equal [ ( 1, 2 ) ] (List.map (\c -> ( c.tierRank, c.tierTotal )) legitMatches)
                    , \_ -> Expect.equal False (ForgeState.affixLegitOnly baseModal.ui.forge)
                    , \_ -> Expect.equal True (ForgeState.affixLegitOnly legitModel.ui.forge)
                    , \_ -> Expect.equal Nothing (ForgeState.openSkillDropdown attachModel.ui.forge)
                    , \_ -> Expect.equal (EmitIntent (Protocol.SetItemAffixSlot { itemIndex = 0, slotIndex = 0, affixId = Just 20, applyEffects = False })) attachOut
                    ]
                    ()
        , test "Assigned option row renders inline tier selector (▼ / T1/2 ▾ / ▲) and emits SetItemAffixSlot on tier pick" <|
            \_ ->
                let
                    sampleCatalog =
                        [ { id = 10, isPrefix = True, name = "Lizard's", nameKo = "리저드", rare = True, group = 115, sourceVersion = Just 0, level = 12, levelReq = 9, includeTypes = [ "helm" ], excludeTypes = [], summary = "mana 5..10", statIds = [ 9 ] }
                        , { id = 20, isPrefix = True, name = "Wyrm's", nameKo = "웜", rare = True, group = 115, sourceVersion = Just 100, level = 45, levelReq = 35, includeTypes = [ "helm" ], excludeTypes = [], summary = "mana 41..60", statIds = [ 9 ] }
                        ]

                    assignedProp =
                        { statId = 9
                        , name = "maxmana"
                        , labelKo = "최대 마나"
                        , value = 25
                        , param = 0
                        , minValue = 0
                        , maxValue = 100
                        , paramBits = 0
                        , valueLabel = "Value"
                        , paramLabel = "Param"
                        , paramKind = Protocol.ParamNone
                        , paramPreview = Nothing
                        , paramPreviewKo = Nothing
                        , chargeSkillId = Nothing
                        , chargeLevel = Nothing
                        , chargeCurrent = Nothing
                        , chargeMax = Nothing
                        , affixSource = Just "Prefix #10 Lizard's"
                        , affixMinValue = Just 5
                        , affixMaxValue = Just 10
                        , affixRangeStrict = False
                        }

                    tierModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | affixCatalog = sampleCatalog
                                            , items =
                                                List.indexedMap
                                                    (\i it ->
                                                        if i == 0 then
                                                            { it
                                                                | code = "msk"
                                                                , quality = QualityMagic
                                                                , itemLevel = 26
                                                                , affixLevel = 26
                                                                , itemTypes = [ "helm", "armo" ]
                                                                , affixSlots =
                                                                    [ { slotIndex = 0, isPrefix = True, affixId = Just 10, affixName = Just "Lizard's", affixNameKo = Just "리저드", missingOptions = False }
                                                                    , { slotIndex = 1, isPrefix = False, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                                                    ]
                                                                , detailedProperties = [ assignedProp ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                            , ui =
                                loadedModel.ui
                                    |> State.UiState.setView State.UiState.ViewA
                                    |> State.UiState.openItemEditorModal 0
                        }

                    ( openedPickerModel, _ ) =
                        Update.update (ToggleItemEditorSkillDropdown "modal-prop-tier-picker-9") tierModel
                in
                Expect.all
                    [ \_ ->
                        Workspace.view tierModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-prop-affix-row-9" ]
                                    >> Query.find [ testId "modal-prop-tier-picker-9" ]
                                    >> Query.has [ Selector.text "T1/2" ]
                                , Query.findAll [ testId "modal-prop-tier-up-9" ]
                                    >> Query.count (Expect.equal 0)
                                , Query.findAll [ testId "modal-prop-tier-down-9" ]
                                    >> Query.count (Expect.equal 0)
                                ]
                    , \_ ->
                        Workspace.view openedPickerModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-prop-tier-picker-9-opt-10" ]
                                    >> Query.has [ Selector.attribute (Html.Attributes.title (I18n.formatAffixUsageTooltip LangEnOnly { id = 10, isPrefix = True, name = "Lizard's", nameKo = "리저드", rare = True, group = 115, sourceVersion = Just 0, level = 12, levelReq = 9, includeTypes = [ "helm" ], excludeTypes = [], summary = "mana 5..10", statIds = [ 9 ] } Nothing)) ]
                                , Query.find [ testId "modal-prop-tier-picker-9-opt-20" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (SetItemAffixSlot 0 0 (Just 20) False)
                                ]
                    , \_ ->
                        Expect.all
                            [ \_ -> Expect.equal True (String.contains "Original / Classic (v0)" (I18n.formatAffixUsageTooltip LangEnOnly { id = 10, isPrefix = True, name = "Lizard's", nameKo = "", rare = True, group = 115, sourceVersion = Just 0, level = 12, levelReq = 9, includeTypes = [ "helm" ], excludeTypes = [], summary = "", statIds = [ 9 ] } Nothing))
                            , \_ -> Expect.equal True (String.contains "확장팩 / 파괴의 군주 (v1)" (I18n.formatAffixUsageTooltip (LangLocaleOnly LocaleKo) { id = 20, isPrefix = True, name = "Wyrm's", nameKo = "", rare = False, group = 115, sourceVersion = Just 1, level = 45, levelReq = 35, includeTypes = [ "helm" ], excludeTypes = [], summary = "", statIds = [ 9 ] } Nothing))
                            , \_ -> Expect.equal True (String.contains "매직 전용" (I18n.formatAffixUsageTooltip (LangLocaleOnly LocaleKo) { id = 20, isPrefix = True, name = "Wyrm's", nameKo = "", rare = False, group = 115, sourceVersion = Just 1, level = 45, levelReq = 35, includeTypes = [ "helm" ], excludeTypes = [], summary = "", statIds = [ 9 ] } Nothing))
                            , \_ -> Expect.equal True (String.contains "세트/그룹 옵션 필요" (I18n.formatAffixUsageTooltip (LangLocaleOnly LocaleKo) { id = 400, isPrefix = True, name = "Shimmering", nameKo = "쉬머링", rare = True, group = 116, sourceVersion = Just 1, level = 15, levelReq = 10, includeTypes = [ "armo" ], excludeTypes = [], summary = "res-all 5..10", statIds = [ 39, 41, 43, 45 ] } Nothing))
                            ]
                            ()
                    ]
                    ()
        , test "Bundled multi-stat affix triggers group confirm modal and Esc dismisses inner confirm" <|
            \_ ->
                let
                    groupCatalog =
                        [ { id = 400, isPrefix = True, name = "Shimmering", nameKo = "쉬머링", rare = True, group = 116, sourceVersion = Just 1, level = 15, levelReq = 10, includeTypes = [ "helm" ], excludeTypes = [], summary = "res-all 5..10", statIds = [ 39, 41, 43, 45 ] }
                        ]

                    fireOnlyProp =
                        { statId = 39
                        , name = "fireresist"
                        , labelKo = "화염 저항"
                        , value = 20
                        , param = 0
                        , minValue = -200
                        , maxValue = 311
                        , paramBits = 0
                        , valueLabel = "Value"
                        , paramLabel = "Param"
                        , paramKind = Protocol.ParamNone
                        , paramPreview = Nothing
                        , paramPreviewKo = Nothing
                        , chargeSkillId = Nothing
                        , chargeLevel = Nothing
                        , chargeCurrent = Nothing
                        , chargeMax = Nothing
                        , affixSource = Nothing
                        , affixMinValue = Nothing
                        , affixMaxValue = Nothing
                        , affixRangeStrict = False
                        }

                    groupModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | affixCatalog = groupCatalog
                                            , items =
                                                List.indexedMap
                                                    (\i it ->
                                                        if i == 0 then
                                                            { it
                                                                | code = "msk"
                                                                , quality = QualityMagic
                                                                , itemLevel = 26
                                                                , affixLevel = 26
                                                                , itemTypes = [ "helm", "armo" ]
                                                                , affixSlots =
                                                                    [ { slotIndex = 0, isPrefix = True, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                                                    , { slotIndex = 1, isPrefix = False, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                                                    ]
                                                                , detailedProperties = [ fireOnlyProp ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                            , ui =
                                loadedModel.ui
                                    |> State.UiState.setView State.UiState.ViewA
                                    |> State.UiState.openItemEditorModal 0
                        }

                    confirmCfg =
                        { itemIndex = 0, slotIndex = 0, affixId = 400, affixName = "Shimmering", affixNameKo = "쉬머링", groupSummary = "res-all 5..10" }

                    ( confirmOpenModel, _ ) =
                        Update.update (OpenAffixGroupConfirm confirmCfg) groupModel

                    ( escClosedModel, _ ) =
                        Update.update (HandleKeyShortcut { key = "Escape", code = "Escape", ctrlKey = False, altKey = False, metaKey = False, isInput = False }) confirmOpenModel

                    ( withStatsModel, withStatsOut ) =
                        Update.update (ConfirmAffixGroupSlot 0 0 400 True) confirmOpenModel

                    ( idOnlyModel, idOnlyOut ) =
                        Update.update (ConfirmAffixGroupSlot 0 0 400 False) confirmOpenModel
                in
                Expect.all
                    [ \_ ->
                        Workspace.view groupModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-prop-affix-row-39" ]
                                    >> Query.find [ testId "modal-prop-attach-affix-39" ]
                                    >> Query.has [ Selector.text "[SET]" ]
                                , Query.find [ testId "modal-prop-attach-quick-39" ]
                                    >> Query.has [ Selector.text "▲" ]
                                , Query.find [ testId "modal-prop-attach-quick-39" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (OpenAffixGroupConfirm confirmCfg)
                                ]
                    , \_ ->
                        Workspace.view confirmOpenModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-affix-group-confirm" ]
                                    >> Query.has [ Selector.text "res-all 5..10" ]
                                , Query.find [ testId "modal-affix-group-confirm-with-stats" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ConfirmAffixGroupSlot 0 0 400 True)
                                , Query.find [ testId "modal-affix-group-confirm-id-only" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (ConfirmAffixGroupSlot 0 0 400 False)
                                ]
                    , \_ -> Expect.equal Nothing (ForgeState.affixGroupConfirm escClosedModel.ui.forge)
                    , \_ -> Expect.equal True (ForgeState.isOpen escClosedModel.ui.forge)
                    , \_ -> Expect.equal Nothing (ForgeState.affixGroupConfirm withStatsModel.ui.forge)
                    , \_ -> Expect.equal (EmitIntent (Protocol.SetItemAffixSlot { itemIndex = 0, slotIndex = 0, affixId = Just 400, applyEffects = True })) withStatsOut
                    , \_ -> Expect.equal Nothing (ForgeState.affixGroupConfirm idOnlyModel.ui.forge)
                    , \_ -> Expect.equal (EmitIntent (Protocol.SetItemAffixSlot { itemIndex = 0, slotIndex = 0, affixId = Just 400, applyEffects = False })) idOnlyOut
                    ]
                    ()
        , test "findMatchingAffixesForStat prioritizes single-stat and Expansion affixes over [SET] and Original affixes" <|
            \_ ->
                let
                    mixedCatalog =
                        [ { id = 74, isPrefix = True, name = "Crimson", nameKo = "크림슨", rare = True, group = 122, sourceVersion = Just 0, level = 5, levelReq = 3, includeTypes = [ "ring" ], excludeTypes = [], summary = "res-fire 5..10", statIds = [ 39 ] }
                        , { id = 333, isPrefix = True, name = "Shimmering", nameKo = "쉬머링", rare = True, group = 116, sourceVersion = Just 1, level = 5, levelReq = 3, includeTypes = [ "ring" ], excludeTypes = [], summary = "res-all 3..7", statIds = [ 39, 41, 43, 45 ] }
                        , { id = 500, isPrefix = True, name = "Russet", nameKo = "러셋", rare = True, group = 118, sourceVersion = Just 1, level = 15, levelReq = 10, includeTypes = [ "ring" ], excludeTypes = [], summary = "res-fire 11..20", statIds = [ 39 ] }
                        ]

                    ringItem =
                        loadedModel.session
                            |> Maybe.andThen (\s -> List.head s.items)
                            |> Maybe.map
                                (\it ->
                                    { it
                                        | code = "rin"
                                        , quality = QualityCrafted
                                        , itemLevel = 26
                                        , affixLevel = 26
                                        , itemTypes = [ "ring" ]
                                        , affixSlots =
                                            [ { slotIndex = 0, isPrefix = True, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                            ]
                                    }
                                )

                    rankedIds =
                        ringItem
                            |> Maybe.map (\it -> ForgeAffixes.findMatchingAffixesForStat False it mixedCatalog 39 |> List.map (.entry >> .id))
                            |> Maybe.withDefault []

                    selectModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | affixCatalog = mixedCatalog
                                            , items =
                                                List.indexedMap
                                                    (\i it ->
                                                        if i == 0 then
                                                            { it
                                                                | code = "rin"
                                                                , quality = QualityCrafted
                                                                , itemLevel = 26
                                                                , affixLevel = 26
                                                                , itemTypes = [ "ring" ]
                                                                , affixSlots =
                                                                    [ { slotIndex = 0, isPrefix = True, affixId = Nothing, affixName = Nothing, affixNameKo = Nothing, missingOptions = False }
                                                                    ]
                                                                , detailedProperties =
                                                                    [ { statId = 39
                                                                      , name = "fireresist"
                                                                      , labelKo = "화염 저항"
                                                                      , value = 15
                                                                      , param = 0
                                                                      , minValue = -200
                                                                      , maxValue = 311
                                                                      , paramBits = 0
                                                                      , valueLabel = "Value"
                                                                      , paramLabel = "Param"
                                                                      , paramKind = Protocol.ParamNone
                                                                      , paramPreview = Nothing
                                                                      , paramPreviewKo = Nothing
                                                                      , chargeSkillId = Nothing
                                                                      , chargeLevel = Nothing
                                                                      , chargeCurrent = Nothing
                                                                      , chargeMax = Nothing
                                                                      , affixSource = Nothing
                                                                      , affixMinValue = Nothing
                                                                      , affixMaxValue = Nothing
                                                                      , affixRangeStrict = False
                                                                      }
                                                                    ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                            , ui =
                                loadedModel.ui
                                    |> State.UiState.setView State.UiState.ViewA
                                    |> State.UiState.openItemEditorModal 0
                        }

                    ( stagedModel, stagedOut ) =
                        Update.update (SelectItemEditorAffixCandidate "modal-prop-attach-affix-39" 333) selectModel
                in
                Expect.all
                    [ \_ -> Expect.equal [ 500, 74, 333 ] rankedIds
                    , \_ -> Expect.equal NoOut stagedOut
                    , \_ ->
                        Workspace.view stagedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-prop-attach-affix-39" ]
                                    >> Query.has [ Selector.text "#333", Selector.text "Shimmering", Selector.text "[SET]" ]
                                , Query.find [ testId "modal-prop-attach-quick-39" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (OpenAffixGroupConfirm { itemIndex = 0, slotIndex = 0, affixId = 333, affixName = "Shimmering", affixNameKo = "쉬머링", groupSummary = "res-all 3..7" })
                                ]
                    ]
                    ()
        , test "selecting an affix slot in Prefixes & Suffixes highlights the slot and its matching property rows" <|
            \_ ->
                let
                    shimmeringEntry =
                        { id = 333
                        , isPrefix = True
                        , name = "Shimmering"
                        , nameKo = "쉬머링"
                        , group = 333
                        , sourceVersion = Just 1
                        , level = 25
                        , levelReq = 18
                        , rare = True
                        , includeTypes = [ "ring" ]
                        , excludeTypes = []
                        , summary = "res-all 3..7"
                        , statIds = [ 39, 41, 43, 45 ]
                        }

                    strengthEntry =
                        { id = 10
                        , isPrefix = False
                        , name = "of Strength"
                        , nameKo = "힘의"
                        , group = 10
                        , sourceVersion = Just 0
                        , level = 1
                        , levelReq = 1
                        , rare = True
                        , includeTypes = [ "ring" ]
                        , excludeTypes = []
                        , summary = "str 1..2"
                        , statIds = [ 0 ]
                        }

                    mkProp sid sname sko src =
                        { statId = sid
                        , name = sname
                        , labelKo = sko
                        , value = 5
                        , param = 0
                        , minValue = -200
                        , maxValue = 311
                        , paramBits = 0
                        , valueLabel = "Value"
                        , paramLabel = "Param"
                        , paramKind = Protocol.ParamNone
                        , paramPreview = Nothing
                        , paramPreviewKo = Nothing
                        , chargeSkillId = Nothing
                        , chargeLevel = Nothing
                        , chargeCurrent = Nothing
                        , chargeMax = Nothing
                        , affixSource = src
                        , affixMinValue = Nothing
                        , affixMaxValue = Nothing
                        , affixRangeStrict = False
                        }

                    baseModel =
                        { loadedModel
                            | session =
                                Maybe.map
                                    (\s ->
                                        { s
                                            | affixCatalog = [ shimmeringEntry, strengthEntry ]
                                            , items =
                                                List.indexedMap
                                                    (\i it ->
                                                        if i == 0 then
                                                            { it
                                                                | code = "rin"
                                                                , quality = QualityMagic
                                                                , itemLevel = 30
                                                                , affixLevel = 30
                                                                , itemTypes = [ "ring" ]
                                                                , affixSlots =
                                                                    [ { slotIndex = 0, isPrefix = True, affixId = Just 333, affixName = Just "Shimmering", affixNameKo = Just "쉬머링", missingOptions = False }
                                                                    , { slotIndex = 1, isPrefix = False, affixId = Just 10, affixName = Just "of Strength", affixNameKo = Just "힘의", missingOptions = False }
                                                                    ]
                                                                , detailedProperties =
                                                                    [ mkProp 39 "fireresist" "화염 저항" (Just "Prefix #333")
                                                                    , mkProp 41 "lightresist" "번개 저항" (Just "Prefix #333")
                                                                    , mkProp 0 "strength" "힘" (Just "Suffix #10")
                                                                    ]
                                                            }

                                                        else
                                                            it
                                                    )
                                                    s.items
                                        }
                                    )
                                    loadedModel.session
                            , ui =
                                loadedModel.ui
                                    |> State.UiState.setView State.UiState.ViewA
                                    |> State.UiState.openItemEditorModal 0
                        }

                    ( selectedModel, selectedOut ) =
                        Update.update (SelectItemEditorAffixSlot 0) baseModel

                    ( deselectedModel, _ ) =
                        Update.update (SelectItemEditorAffixSlot 0) selectedModel
                in
                Expect.all
                    [ \_ -> Expect.equal NoOut selectedOut
                    , \_ ->
                        Workspace.view selectedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-affix-row-0" ]
                                    >> Query.has [ Selector.class "is-selected" ]
                                , Query.find [ testId "modal-affix-row-1" ]
                                    >> Query.hasNot [ Selector.class "is-selected" ]
                                , Query.find [ testId "modal-prop-row-39" ]
                                    >> Query.has [ Selector.class "is-affix-highlighted" ]
                                , Query.find [ testId "modal-prop-row-41" ]
                                    >> Query.has [ Selector.class "is-affix-highlighted" ]
                                , Query.find [ testId "modal-prop-row-0" ]
                                    >> Query.hasNot [ Selector.class "is-affix-highlighted" ]
                                ]
                    , \_ ->
                        Workspace.view deselectedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-affix-row-0" ]
                                    >> Query.hasNot [ Selector.class "is-selected" ]
                                , Query.find [ testId "modal-prop-row-39" ]
                                    >> Query.hasNot [ Selector.class "is-affix-highlighted" ]
                                ]
                    ]
                    ()
        , test "SetPaintQuestStatus activates paint mode and applies semantic quest status on click and marquee" <|
            \_ ->
                let
                    ( mReward, _ ) =
                        Update.update (SetPaintQuestStatus Protocol.QuestRewardPending) loadedModel

                    ( _, clickOut ) =
                        Update.update (ClickQuestTile Normal "a1q1") mReward

                    ( mDragStart, _ ) =
                        Update.update (BeginMarquee DragQuests 10 10 [ "normal:a1q1", "nightmare:a1q2" ]) mReward

                    ( _, marqueeOut ) =
                        Update.update (CommitMarquee Normal) mDragStart
                in
                Expect.all
                    [ \_ -> Expect.equal (Just Activate) (ProgressionState.paintMode mReward.ui.progression)
                    , \_ -> Expect.equal Protocol.QuestRewardPending (ProgressionState.paintQuestStatus mReward.ui.progression)
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.SetQuestSemanticStatus { difficulty = Normal, key = "a1q1", status = Protocol.QuestRewardPending }))
                            clickOut
                    , \_ ->
                        Expect.equal
                            (EmitIntents
                                [ Protocol.SetQuestSemanticStatus { difficulty = Normal, key = "a1q1", status = Protocol.QuestRewardPending }
                                , Protocol.SetQuestSemanticStatus { difficulty = Nightmare, key = "a1q2", status = Protocol.QuestRewardPending }
                                ]
                            )
                            marqueeOut
                    , \_ ->
                        Workspace.view mReward
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "quest-paint-subbar" ]
                                    >> Query.has [ Selector.class "is-active-mode" ]
                                , Query.find [ testId "quest-paint-status-reward-pending" ]
                                    >> Query.has [ Selector.class "is-active" ]
                                , Query.find [ testId "quest-paint-status-completed" ]
                                    >> Query.hasNot [ Selector.class "is-active" ]
                                ]
                    ]
                    ()
        , test "Ethereal items receive is-ethereal class and Superior/Low quality items receive distinct quality classes" <|
            \_ ->
                let
                    styledModel =
                        case loadedModel.session of
                            Just s ->
                                case List.head s.items of
                                    Just baseItem ->
                                        let
                                            ethEquipItem =
                                                { baseItem | isEthereal = True }

                                            supEthInvItem =
                                                { baseItem
                                                    | index = 101
                                                    , container = Protocol.Inventory
                                                    , slotLabel = Nothing
                                                    , x = 0
                                                    , y = 0
                                                    , isEthereal = True
                                                    , quality = Protocol.QualitySuperior
                                                }

                                            lowInvItem =
                                                { baseItem
                                                    | index = 102
                                                    , container = Protocol.Inventory
                                                    , slotLabel = Nothing
                                                    , x = 2
                                                    , y = 0
                                                    , isEthereal = False
                                                    , quality = Protocol.QualityLow
                                                }
                                        in
                                        { loadedModel | session = Just { s | items = [ ethEquipItem, supEthInvItem, lowInvItem ] } }
                                            |> Update.update (SwitchView ViewA)
                                            |> Tuple.first

                                    Nothing ->
                                        loadedModel

                            Nothing ->
                                loadedModel
                in
                Workspace.view styledModel
                    |> Query.fromHtml
                    |> Expect.all
                        [ Query.find [ testId "grid-item-101" ]
                            >> Query.has [ Selector.class "is-ethereal", Selector.class "q-superior" ]
                        , Query.find [ testId "grid-item-102" ]
                            >> Query.has [ Selector.class "q-low" ]
                        , Query.find [ testId "grid-item-102" ]
                            >> Query.hasNot [ Selector.class "is-ethereal" ]
                        , Query.find [ testId "equip-slot-6" ]
                            >> Query.has [ Selector.class "is-ethereal" ]
                        ]
        , test "passive_mastery_gethit_rate (#212) and passive_mastery_attack_speed (#213) are selected independently" <|
            \_ ->
                let
                    catalog =
                        [ { statId = 212
                          , name = "passive_mastery_gethit_rate"
                          , labelKo = ""
                          , minValue = 0
                          , maxValue = 255
                          , paramBits = 0
                          , valueLabel = "Value"
                          , paramLabel = "Param"
                          , paramKind = Protocol.ParamNone
                          }
                        , { statId = 213
                          , name = "passive_mastery_attack_speed"
                          , labelKo = ""
                          , minValue = 0
                          , maxValue = 255
                          , paramBits = 0
                          , valueLabel = "Value"
                          , paramLabel = "Param"
                          , paramKind = Protocol.ParamNone
                          }
                        ]

                    modalOpened =
                        { loadedModel
                            | session =
                                loadedModel.session
                                    |> Maybe.map (\s -> { s | statCatalog = catalog })
                        }
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first
                            |> Update.update (OpenItemEditorModal 0)
                            |> Tuple.first

                    selected212 =
                        modalOpened
                            |> Update.update (SelectItemEditorInjectStat 212 10)
                            |> Tuple.first

                    selected213 =
                        modalOpened
                            |> Update.update (SelectItemEditorInjectStat 213 10)
                            |> Tuple.first
                in
                Expect.all
                    [ \_ ->
                        Workspace.view selected212
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-catalog-stat-212" ]
                                    >> Query.has [ Selector.class "selected" ]
                                , Query.find [ testId "modal-catalog-stat-213" ]
                                    >> Query.hasNot [ Selector.class "selected" ]
                                , Query.find [ testId "btn-inject-stat" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (AddItemProperty 0 212 10 0)
                                ]
                    , \_ ->
                        Workspace.view selected213
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "modal-catalog-stat-213" ]
                                    >> Query.has [ Selector.class "selected" ]
                                , Query.find [ testId "modal-catalog-stat-212" ]
                                    >> Query.hasNot [ Selector.class "selected" ]
                                , Query.find [ testId "btn-inject-stat" ]
                                    >> Event.simulate Event.click
                                    >> Event.expect (AddItemProperty 0 213 10 0)
                                ]
                    ]
                    ()
        , test "Zone 1 unloaded Shared tab opens connect modal, Escape closes it, and synced Cube + non-standard warning render" <|
            \_ ->
                let
                    baseModel =
                        loadedModel
                            |> (\m ->
                                    let
                                        ( next, _ ) =
                                            Update.update (SwitchView State.UiState.ViewA) m
                                    in
                                    next
                               )

                    ( modalOpenModel, outMsg ) =
                        Update.update (SelectStashTab (State.UiState.SharedStash 1)) baseModel

                    ( probedModel, _ ) =
                        Update.update
                            (ReceiveSharedStashProbe
                                { saveDir = Just "C:\\Saves"
                                , isHardcore = False
                                , expectedFilename = "ModernSharedStashSoftCoreV2.d2i"
                                , expectedPath = Just "C:\\Saves\\ModernSharedStashSoftCoreV2.d2i"
                                , exists = True
                                }
                            )
                            modalOpenModel

                    ( escClosedModel, _ ) =
                        Update.update
                            (HandleKeyShortcut
                                { key = "Escape"
                                , code = "Escape"
                                , ctrlKey = False
                                , altKey = False
                                , metaKey = False
                                , isInput = False
                                }
                            )
                            probedModel

                    sharedSessionJson =
                        sampleSessionJson
                            |> String.replace
                                "\"shared_stash\": null"
                                ("\"shared_stash\": { \"source_label\": \"custom_stash.d2i\", \"source_path\": \"C:\\\\Other\\\\custom_stash.d2i\", \"is_standard_location\": false, \"non_standard_warning\": \"Non-standard shared stash\", \"dirty\": false, \"total_gold\": 500, \"normal_tabs\": [{ \"page_index\": 0, \"label\": \"Shared 1\", \"gold\": 500, \"items\": [] }], \"advanced_slots\": [{ \"code\": \"r01\", \"name\": \"El Rune\", \"category\": \"runes\", \"group\": \"grid\", \"col\": 1, \"row\": 1, \"height\": 1, \"present\": true, \"quantity\": 15, \"image_url\": null }], \"chronicle_summary\": null }")

                    loadedSharedModel =
                        case Json.Decode.decodeString Json.Decode.value sharedSessionJson of
                            Ok val ->
                                let
                                    ( m1, _ ) =
                                        Update.update (ReceiveSessionEnvelope val) baseModel

                                    ( m2, _ ) =
                                        Update.update (SelectStashTab State.UiState.SharedRunes) m1
                                in
                                m2

                            Err _ ->
                                baseModel
                in
                Expect.all
                    [ \_ ->
                        outMsg
                            |> Expect.equal RequestSharedStashProbe
                    , \_ ->
                        Workspace.view probedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shared-stash-connect-modal" ]
                                    >> Query.has [ Selector.text "ModernSharedStashSoftCoreV2.d2i" ]
                                , Query.find [ testId "shared-stash-modal-browse" ]
                                    >> Query.has [ Selector.text "Choose Another File..." ]
                                ]
                    , \_ ->
                        escClosedModel.ui.sharedStashModal.isOpen
                            |> Expect.equal False
                    , \_ ->
                        Workspace.view loadedSharedModel
                            |> Query.fromHtml
                            |> Expect.all
                                [ Query.find [ testId "shared-stash-nonstandard-warning" ]
                                    >> Query.has [ Selector.text "Non-standard shared stash" ]
                                , Query.find [ testId "advanced-stash-runes" ]
                                    >> Query.has [ Selector.text "15" ]
                                , Query.find [ testId "zone1-synced-cube" ]
                                    >> Query.has [ Selector.text "Horadric Cube (3x4)" ]
                                ]
                    ]
                    ()
        , test "Shared stash normal tab items and advanced slots render floating hover tooltips" <|
            \_ ->
                let
                    baseModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    sharedSessionJson =
                        sampleSessionJson
                            |> String.replace
                                "\"shared_stash\": null"
                                ("\"shared_stash\": { \"source_label\": \"ModernSharedStashSoftCoreV2.d2i\", \"source_path\": \"C:\\\\Saves\\\\ModernSharedStashSoftCoreV2.d2i\", \"is_standard_location\": true, \"non_standard_warning\": null, \"dirty\": false, \"total_gold\": 500, \"normal_tabs\": [{ \"page_index\": 0, \"label\": \"Shared 1\", \"gold\": 500, \"items\": [] }], \"advanced_slots\": [{ \"code\": \"r01\", \"name\": \"El Rune\", \"category\": \"runes\", \"group\": \"grid\", \"col\": 1, \"row\": 1, \"height\": 1, \"present\": true, \"quantity\": 15, \"image_url\": null }], \"chronicle_summary\": null }")

                    seededModel =
                        case Json.Decode.decodeString Json.Decode.value sharedSessionJson of
                            Ok val ->
                                let
                                    ( m1, _ ) =
                                        Update.update (ReceiveSessionEnvelope val) baseModel

                                    withNormalItem =
                                        { m1
                                            | session =
                                                Maybe.map
                                                    (\s ->
                                                        let
                                                            sampleItem =
                                                                s.items |> List.head |> Maybe.map (\it -> { it | index = 0, nameEn = "Shared Relic", nameKo = "공유 유물", properties = [ "+10 to Strength" ] })

                                                            patchedStash =
                                                                Maybe.map
                                                                    (\st ->
                                                                        { st
                                                                            | normalTabs =
                                                                                [ { pageIndex = 0
                                                                                  , label = "Shared 1"
                                                                                  , gold = 500
                                                                                  , items =
                                                                                        case sampleItem of
                                                                                            Just it ->
                                                                                                [ it ]

                                                                                            Nothing ->
                                                                                                []
                                                                                  }
                                                                                ]
                                                                        }
                                                                    )
                                                                    s.sharedStash
                                                        in
                                                        { s | sharedStash = patchedStash }
                                                    )
                                                    m1.session
                                        }
                                in
                                withNormalItem

                            Err _ ->
                                baseModel

                    ( hoverNormalModel, _ ) =
                        seededModel
                            |> Update.update (SelectStashTab (State.UiState.SharedStash 1))
                            |> Tuple.first
                            |> Update.update (HoverSharedStashItem (Just ( 0, 0 )))

                    ( unhoverNormalModel, _ ) =
                        Update.update (HoverSharedStashItem Nothing) hoverNormalModel

                    ( hoverAdvancedModel, _ ) =
                        seededModel
                            |> Update.update (SelectStashTab State.UiState.SharedRunes)
                            |> Tuple.first
                            |> Update.update (HoverSharedAdvancedSlot (Just "r01"))
                in
                Expect.all
                    [ \_ ->
                        Workspace.view hoverNormalModel
                            |> Query.fromHtml
                            |> Query.find [ testId "shared-stash-hover-tooltip" ]
                            |> Query.has [ Selector.text "Shared Relic", Selector.text "+10 to Strength" ]
                    , \_ ->
                        Workspace.view unhoverNormalModel
                            |> Query.fromHtml
                            |> Query.hasNot [ testId "shared-stash-hover-tooltip" ]
                    , \_ ->
                        Workspace.view hoverAdvancedModel
                            |> Query.fromHtml
                            |> Query.find [ testId "shared-advanced-hover-tooltip" ]
                            |> Query.has [ Selector.text "El Rune", Selector.text "Quantity: 15 / 99" ]
                    ]
                    ()
        , test "Shared stash normal tab supports selecting virtual item index and emitting MoveSelectedItemTo" <|
            \_ ->
                let
                    baseModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    sharedSessionJson =
                        sampleSessionJson
                            |> String.replace
                                "\"shared_stash\": null"
                                ("\"shared_stash\": { \"source_label\": \"ModernSharedStashSoftCoreV2.d2i\", \"source_path\": \"C:\\\\Saves\\\\ModernSharedStashSoftCoreV2.d2i\", \"is_standard_location\": true, \"non_standard_warning\": null, \"dirty\": false, \"total_gold\": 500, \"normal_tabs\": [{ \"page_index\": 0, \"label\": \"Shared 1\", \"gold\": 500, \"items\": [] }], \"advanced_slots\": [], \"chronicle_summary\": null }")

                    holdingModel =
                        case Json.Decode.decodeString Json.Decode.value sharedSessionJson of
                            Ok val ->
                                let
                                    ( m1, _ ) =
                                        Update.update (ReceiveSessionEnvelope val) baseModel

                                    patched =
                                        { m1
                                            | session =
                                                Maybe.map
                                                    (\s ->
                                                        let
                                                            sampleItem =
                                                                s.items |> List.head |> Maybe.map (\it -> { it | index = 100000, container = Protocol.SharedStash1, x = 0, y = 0, width = 1, height = 1, nameEn = "Held Shared Item", nameKo = "공유 아이템" })

                                                            patchedStash =
                                                                Maybe.map
                                                                    (\st ->
                                                                        { st
                                                                            | normalTabs =
                                                                                [ { pageIndex = 0
                                                                                  , label = "Shared 1"
                                                                                  , gold = 500
                                                                                  , items =
                                                                                        case sampleItem of
                                                                                            Just it ->
                                                                                                [ it ]

                                                                                            Nothing ->
                                                                                                []
                                                                                  }
                                                                                ]
                                                                        }
                                                                    )
                                                                    s.sharedStash
                                                        in
                                                        { s
                                                            | sharedStash = patchedStash
                                                            , selectedMoveItemIndex = Just 100000
                                                            , allowedMoveTargets = [ { container = Protocol.SharedStash1, x = 2, y = 3 } ]
                                                        }
                                                    )
                                                    m1.session
                                        }
                                in
                                patched |> Update.update (SelectStashTab (State.UiState.SharedStash 1)) |> Tuple.first

                            Err _ ->
                                baseModel
                in
                Workspace.view holdingModel
                    |> Query.fromHtml
                    |> Expect.all
                        [ Query.find [ testId "move-mode-bar" ]
                            >> Query.has [ Selector.text "Held Shared Item" ]
                        , Query.find [ testId "grid-cell-shared_stash_1-2-3" ]
                            >> Event.simulate Event.click
                            >> Event.expect (MoveSelectedItemTo Protocol.SharedStash1 2 3)
                        ]
        , test "1x3 shared stash item drops centered at y=0 via Space and unhovered click on Inventory y=1" <|
            \_ ->
                let
                    baseModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    sharedSessionJson =
                        sampleSessionJson
                            |> String.replace
                                "\"shared_stash\": null"
                                ("\"shared_stash\": { \"source_label\": \"ModernSharedStashSoftCoreV2.d2i\", \"source_path\": \"C:\\\\Saves\\\\ModernSharedStashSoftCoreV2.d2i\", \"is_standard_location\": true, \"non_standard_warning\": null, \"dirty\": false, \"total_gold\": 500, \"normal_tabs\": [{ \"page_index\": 0, \"label\": \"Shared 1\", \"gold\": 500, \"items\": [] }], \"advanced_slots\": [], \"chronicle_summary\": null }")

                    holdingModel =
                        case Json.Decode.decodeString Json.Decode.value sharedSessionJson of
                            Ok val ->
                                let
                                    ( m1, _ ) =
                                        Update.update (ReceiveSessionEnvelope val) baseModel
                                in
                                { m1
                                    | session =
                                        Maybe.map
                                            (\s ->
                                                let
                                                    tallItem =
                                                        s.items |> List.head |> Maybe.map (\it -> { it | index = 100000, container = Protocol.SharedStash1, x = 0, y = 0, width = 1, height = 3, nameEn = "Tall Shared Spear", nameKo = "긴 창" })

                                                    patchedStash =
                                                        Maybe.map
                                                            (\st ->
                                                                { st
                                                                    | normalTabs =
                                                                        [ { pageIndex = 0
                                                                          , label = "Shared 1"
                                                                          , gold = 500
                                                                          , items =
                                                                                case tallItem of
                                                                                    Just it ->
                                                                                        [ it ]

                                                                                    Nothing ->
                                                                                        []
                                                                          }
                                                                        ]
                                                                }
                                                            )
                                                            s.sharedStash
                                                in
                                                { s
                                                    | sharedStash = patchedStash
                                                    , selectedMoveItemIndex = Just 100000
                                                    , allowedMoveTargets = [ { container = Protocol.Inventory, x = 2, y = 0 } ]
                                                }
                                            )
                                            m1.session
                                }

                            Err _ ->
                                baseModel

                    hoverCenterModel =
                        holdingModel
                            |> Update.update (HoverDropTarget (Just { container = Protocol.Inventory, x = 2, y = 1 }))
                            |> Tuple.first

                    ( _, spaceOut ) =
                        Update.update
                            (HandleKeyShortcut { key = " ", code = "Space", ctrlKey = False, altKey = False, metaKey = False, isInput = False })
                            hoverCenterModel
                in
                Expect.all
                    [ \_ ->
                        Expect.equal
                            (EmitIntent
                                (Protocol.MoveItem
                                    { itemIndex = 100000
                                    , targetContainer = Protocol.Inventory
                                    , x = 2
                                    , y = 0
                                    }
                                )
                            )
                            spaceOut
                    , \_ ->
                        Workspace.view holdingModel
                            |> Query.fromHtml
                            |> Query.find [ testId "grid-cell-inventory-2-1" ]
                            |> Event.simulate Event.click
                            |> Event.expect (MoveSelectedItemTo Protocol.Inventory 2 0)
                    ]
                    ()
        , test "Rejected OpenItemForgeDraft on missing virtual index closes zombie modal and allows reopening Forge for character item" <|
            \_ ->
                let
                    baseModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    ( optimisticOpenModel, _ ) =
                        Update.update (OpenItemEditorModal 100005) baseModel

                    rejectedJson =
                        sampleSessionJson
                            |> String.replace
                                "\"ok\": true"
                                "\"ok\": false"
                            |> String.replace
                                "\"rejection\": null"
                                ("\"rejection\": { \"code\": \"RejectionUnknown\", \"raw_code\": \"item_not_found\", \"message\": \"Item index 100005 was not found in the player stream.\", \"target_id\": \"item_100005\", \"suggested_action\": null }")

                    afterRejectModel =
                        case Json.Decode.decodeString Json.Decode.value rejectedJson of
                            Ok val ->
                                Update.update (ReceiveSessionEnvelope val) optimisticOpenModel
                                    |> Tuple.first

                            Err _ ->
                                optimisticOpenModel

                    afterHoverModel =
                        afterRejectModel
                            |> Update.update (HoverItem (Just 0))
                            |> Tuple.first

                    ( reopenedModel, reopenOut ) =
                        Update.update
                            (HandleKeyShortcut { key = "f", code = "KeyF", ctrlKey = False, altKey = False, metaKey = False, isInput = False })
                            afterHoverModel
                in
                Expect.all
                    [ \_ ->
                        Expect.equal False (ForgeState.isOpen afterRejectModel.ui.forge)
                    , \_ ->
                        Expect.equal
                            (Just "item_not_found: Item index 100005 was not found in the player stream.")
                            afterRejectModel.ui.statusBanner
                    , \_ ->
                        Expect.notEqual Nothing afterRejectModel.ui.toast
                    , \_ ->
                        Expect.equal (Just 0) (ForgeState.modalIndex reopenedModel.ui.forge)
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.OpenItemForgeDraft { itemIndex = 0 }))
                            reopenOut
                    ]
                    ()
        , test "Shared stash Slice 2 supports Action Palette, Delete Confirm, and C/D/S hover shortcuts" <|
            \_ ->
                let
                    baseModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    sharedSessionJson =
                        sampleSessionJson
                            |> String.replace
                                "\"shared_stash\": null"
                                ("\"shared_stash\": { \"source_label\": \"ModernSharedStashSoftCoreV2.d2i\", \"source_path\": \"C:\\\\Saves\\\\ModernSharedStashSoftCoreV2.d2i\", \"is_standard_location\": true, \"non_standard_warning\": null, \"dirty\": false, \"total_gold\": 500, \"normal_tabs\": [{ \"page_index\": 0, \"label\": \"Shared 1\", \"gold\": 500, \"items\": [] }], \"advanced_slots\": [], \"chronicle_summary\": null }")

                    sharedModel =
                        case Json.Decode.decodeString Json.Decode.value sharedSessionJson of
                            Ok val ->
                                let
                                    ( m1, _ ) =
                                        Update.update (ReceiveSessionEnvelope val) baseModel
                                in
                                { m1
                                    | session =
                                        Maybe.map
                                            (\s ->
                                                let
                                                    sharedItem =
                                                        s.items
                                                            |> List.head
                                                            |> Maybe.map
                                                                (\it ->
                                                                    { it
                                                                        | index = 100000
                                                                        , container = Protocol.SharedStash1
                                                                        , x = 0
                                                                        , y = 0
                                                                        , width = 1
                                                                        , height = 1
                                                                        , nameEn = "Shared Charm"
                                                                        , nameKo = "공유 부적"
                                                                    }
                                                                )

                                                    patchedStash =
                                                        Maybe.map
                                                            (\st ->
                                                                { st
                                                                    | normalTabs =
                                                                        [ { pageIndex = 0
                                                                          , label = "Shared 1"
                                                                          , gold = 500
                                                                          , items =
                                                                                case sharedItem of
                                                                                    Just it ->
                                                                                        [ it ]

                                                                                    Nothing ->
                                                                                        []
                                                                          }
                                                                        ]
                                                                }
                                                            )
                                                            s.sharedStash
                                                in
                                                { s | sharedStash = patchedStash }
                                            )
                                            m1.session
                                }

                            Err _ ->
                                baseModel

                    hoverShared =
                        sharedModel
                            |> Update.update (HoverItem (Just 100000))
                            |> Tuple.first

                    ( paletteModel, _ ) =
                        Update.update (OpenActionPalette 100000 120 140) hoverShared

                    ( _, dupOut ) =
                        Update.update
                            (HandleKeyShortcut { key = "c", code = "KeyC", ctrlKey = False, altKey = False, metaKey = False, isInput = False })
                            hoverShared

                    ( delConfirmModel, _ ) =
                        Update.update
                            (HandleKeyShortcut { key = "d", code = "KeyD", ctrlKey = False, altKey = False, metaKey = False, isInput = False })
                            hoverShared

                    ( _, delOut ) =
                        Update.update
                            (HandleKeyShortcut { key = "d", code = "KeyD", ctrlKey = False, altKey = False, metaKey = False, isInput = False })
                            delConfirmModel

                    ( _, quickMoveOut ) =
                        Update.update
                            (HandleKeyShortcut { key = "s", code = "KeyS", ctrlKey = False, altKey = False, metaKey = False, isInput = False })
                            hoverShared
                in
                Expect.all
                    [ \_ ->
                        Workspace.view paletteModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-action-palette" ]
                            |> Query.has [ testId "palette-action-duplicate", testId "palette-action-delete" ]
                    , \_ ->
                        Workspace.view delConfirmModel
                            |> Query.fromHtml
                            |> Query.find [ testId "delete-confirm-dialog" ]
                            |> Query.has [ Selector.text "Shared Charm" ]
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.DuplicateItem { itemIndex = 100000 }))
                            dupOut
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.DeleteItem { itemIndex = 100000 }))
                            delOut
                    , \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.QuickMoveItem { itemIndex = 100000, targetContainer = Protocol.Inventory }))
                            quickMoveOut
                    ]
                    ()
        , test "Shared stash Slice 3 opens Item Forge modal for virtual item and shows unsaved badge when shared stash is dirty" <|
            \_ ->
                let
                    baseModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    sharedSessionJson =
                        sampleSessionJson
                            |> String.replace
                                "\"shared_stash\": null"
                                ("\"shared_stash\": { \"source_label\": \"ModernSharedStashSoftCoreV2.d2i\", \"source_path\": \"C:\\\\Saves\\\\ModernSharedStashSoftCoreV2.d2i\", \"is_standard_location\": true, \"non_standard_warning\": null, \"dirty\": true, \"total_gold\": 500, \"normal_tabs\": [{ \"page_index\": 0, \"label\": \"Shared 1\", \"gold\": 500, \"items\": [] }], \"advanced_slots\": [], \"chronicle_summary\": null }")

                    sharedModel =
                        case Json.Decode.decodeString Json.Decode.value sharedSessionJson of
                            Ok val ->
                                let
                                    ( m1, _ ) =
                                        Update.update (ReceiveSessionEnvelope val) baseModel
                                in
                                { m1
                                    | session =
                                        Maybe.map
                                            (\s ->
                                                let
                                                    sharedItem =
                                                        s.items
                                                            |> List.head
                                                            |> Maybe.map
                                                                (\it ->
                                                                    { it
                                                                        | index = 100000
                                                                        , container = Protocol.SharedStash1
                                                                        , x = 0
                                                                        , y = 0
                                                                        , width = 1
                                                                        , height = 1
                                                                        , nameEn = "Forged Shared Relic"
                                                                        , nameKo = "공유 유물"
                                                                    }
                                                                )

                                                    patchedStash =
                                                        Maybe.map
                                                            (\st ->
                                                                { st
                                                                    | normalTabs =
                                                                        [ { pageIndex = 0
                                                                          , label = "Shared 1"
                                                                          , gold = 500
                                                                          , items =
                                                                                case sharedItem of
                                                                                    Just it ->
                                                                                        [ it ]

                                                                                    Nothing ->
                                                                                        []
                                                                          }
                                                                        ]
                                                                }
                                                            )
                                                            s.sharedStash
                                                in
                                                { s | dirty = False, sharedStash = patchedStash }
                                            )
                                            m1.session
                                }

                            Err _ ->
                                baseModel

                    ( forgeOpenModel, forgeOut ) =
                        Update.update (OpenItemEditorModal 100000) sharedModel
                in
                Expect.all
                    [ \_ ->
                        Expect.equal
                            (EmitIntent (Protocol.OpenItemForgeDraft { itemIndex = 100000 }))
                            forgeOut
                    , \_ ->
                        Workspace.view forgeOpenModel
                            |> Query.fromHtml
                            |> Query.find [ testId "item-editor-modal" ]
                            |> Query.has [ Selector.text "Forged Shared Relic" ]
                    , \_ ->
                        Workspace.view forgeOpenModel
                            |> Query.fromHtml
                            |> Query.find [ testId "unsaved-badge" ]
                            |> Query.has [ Selector.text "Unsaved changes" ]
                    ]
                    ()
        , test "Dirty shared stash prompts Save/Save As/Discard/Cancel before unload or switch and header Save As works" <|
            \_ ->
                let
                    baseModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    makeSharedModel isDirty =
                        let
                            dirtyStr =
                                if isDirty then
                                    "true"

                                else
                                    "false"

                            sharedSessionJson =
                                sampleSessionJson
                                    |> String.replace
                                        "\"shared_stash\": null"
                                        ("\"shared_stash\": { \"source_label\": \"ModernSharedStashSoftCoreV2.d2i\", \"source_path\": \"C:\\\\Saves\\\\ModernSharedStashSoftCoreV2.d2i\", \"is_standard_location\": true, \"non_standard_warning\": null, \"dirty\": " ++ dirtyStr ++ ", \"total_gold\": 500, \"normal_tabs\": [{ \"page_index\": 0, \"label\": \"Shared 1\", \"gold\": 500, \"items\": [] }], \"advanced_slots\": [], \"chronicle_summary\": null }")
                        in
                        case Json.Decode.decodeString Json.Decode.value sharedSessionJson of
                            Ok val ->
                                Update.update (ReceiveSessionEnvelope val) baseModel
                                    |> Tuple.first
                                    |> Update.update (SelectStashTab (State.UiState.SharedStash 1))
                                    |> Tuple.first

                            Err _ ->
                                baseModel

                    dirtyModel =
                        makeSharedModel True

                    cleanModel =
                        makeSharedModel False

                    ( cleanUnloadModel, cleanUnloadOut ) =
                        Update.update ClickUnloadSharedStash cleanModel

                    ( _, cleanDiscardOut ) =
                        Update.update ConfirmSharedStashDiscardAndContinue cleanUnloadModel

                    ( promptModel, promptOut ) =
                        Update.update ClickUnloadSharedStash dirtyModel

                    ( escModel, escOut ) =
                        Update.update
                            (HandleKeyShortcut { key = "Escape", code = "Escape", ctrlKey = False, altKey = False, metaKey = False, isInput = False })
                            promptModel

                    ( savePendingModel, savePendingOut ) =
                        Update.update
                            (HandleKeyShortcut { key = "s", code = "KeyS", ctrlKey = False, altKey = False, metaKey = False, isInput = False })
                            promptModel

                    ( afterSaveOkModel, afterSaveOkOut ) =
                        Update.update (ReceiveSharedStashSaveResult { ok = True, error = Nothing }) savePendingModel

                    ( _, afterSaveFailOut ) =
                        Update.update (ReceiveSharedStashSaveResult { ok = False, error = Just "disk full" }) savePendingModel

                    ( afterSaveFailModel, _ ) =
                        Update.update (ReceiveSharedStashSaveResult { ok = False, error = Just "disk full" }) savePendingModel

                    ( _, saveAsShortcutOut ) =
                        Update.update
                            (HandleKeyShortcut { key = "a", code = "KeyA", ctrlKey = False, altKey = False, metaKey = False, isInput = False })
                            promptModel

                    ( afterDiscardModel, afterDiscardOut ) =
                        Update.update
                            (HandleKeyShortcut { key = "d", code = "KeyD", ctrlKey = False, altKey = False, metaKey = False, isInput = False })
                            promptModel

                    ( switchPromptModel, switchPromptOut ) =
                        Update.update (OpenSharedStashConnectModal Nothing) dirtyModel

                    ( afterSwitchDiscardModel, afterSwitchDiscardOut ) =
                        Update.update ConfirmSharedStashDiscardAndContinue switchPromptModel
                in
                Expect.all
                    [ \_ ->
                        Expect.equal NoOut cleanUnloadOut
                    , \_ ->
                        Expect.equal (Just State.UiState.PendingUnloadSharedStash) cleanUnloadModel.ui.sharedStashUnsavedConfirm
                    , \_ ->
                        Expect.equal (EmitIntent Protocol.UnloadSharedStash) cleanDiscardOut
                    , \_ ->
                        Expect.equal NoOut promptOut
                    , \_ ->
                        Workspace.view promptModel
                            |> Query.fromHtml
                            |> Query.find [ testId "shared-stash-unsaved-modal" ]
                            |> Query.has
                                [ testId "shared-unsaved-save"
                                , testId "shared-unsaved-save-as"
                                , testId "shared-unsaved-discard"
                                , testId "shared-unsaved-cancel"
                                ]
                    , \_ ->
                        Expect.equal Nothing escModel.ui.sharedStashUnsavedConfirm
                    , \_ ->
                        Expect.equal NoOut escOut
                    , \_ ->
                        Expect.equal RequestSharedStashSave savePendingOut
                    , \_ ->
                        Expect.equal (EmitIntent Protocol.UnloadSharedStash) afterSaveOkOut
                    , \_ ->
                        Expect.equal Nothing afterSaveOkModel.ui.sharedStashPendingAfterSave
                    , \_ ->
                        Expect.equal NoOut afterSaveFailOut
                    , \_ ->
                        Expect.equal (Just "Shared stash save failed: disk full") afterSaveFailModel.ui.statusBanner
                    , \_ ->
                        Expect.equal (RequestSharedStashSaveAs Nothing) saveAsShortcutOut
                    , \_ ->
                        Expect.equal (EmitIntent Protocol.UnloadSharedStash) afterDiscardOut
                    , \_ ->
                        Expect.equal Nothing afterDiscardModel.ui.sharedStashUnsavedConfirm
                    , \_ ->
                        Expect.equal NoOut switchPromptOut
                    , \_ ->
                        Expect.equal RequestSharedStashProbe afterSwitchDiscardOut
                    , \_ ->
                        Expect.equal True afterSwitchDiscardModel.ui.sharedStashModal.isOpen
                    , \_ ->
                        Workspace.view dirtyModel
                            |> Query.fromHtml
                            |> Query.find [ testId "shared-stash-save-as-btn" ]
                            |> Event.simulate Event.click
                            |> Event.expect ClickSaveAsSharedStash
                    ]
                    ()
        , test "Advanced stash slots expose vertical half-cell red/green quantity click zones" <|
            \_ ->
                let
                    baseModel =
                        loadedModel
                            |> Update.update (SwitchView ViewA)
                            |> Tuple.first

                    sharedSessionJson =
                        sampleSessionJson
                            |> String.replace
                                "\"shared_stash\": null"
                                ("\"shared_stash\": { \"source_label\": \"ModernSharedStashSoftCoreV2.d2i\", \"source_path\": \"C:\\\\Saves\\\\ModernSharedStashSoftCoreV2.d2i\", \"is_standard_location\": true, \"non_standard_warning\": null, \"dirty\": false, \"total_gold\": 0, \"normal_tabs\": [], \"advanced_slots\": [{ \"code\": \"r01\", \"name\": \"El Rune\", \"category\": \"runes\", \"group\": \"runes\", \"col\": 0, \"row\": 0, \"height\": 1, \"present\": true, \"quantity\": 5, \"image_url\": null }], \"chronicle_summary\": null }")

                    runesModel =
                        case Json.Decode.decodeString Json.Decode.value sharedSessionJson of
                            Ok val ->
                                Update.update (ReceiveSessionEnvelope val) baseModel
                                    |> Tuple.first
                                    |> Update.update (SelectStashTab State.UiState.SharedRunes)
                                    |> Tuple.first

                            Err _ ->
                                baseModel
                in
                Workspace.view runesModel
                    |> Query.fromHtml
                    |> Expect.all
                        [ Query.find [ testId "rotw-dec-r01" ]
                            >> Event.simulate Event.click
                            >> Event.expect (AdjustSharedAdvancedQty "r01" 4)
                        , Query.find [ testId "rotw-inc-r01" ]
                            >> Event.simulate Event.click
                            >> Event.expect (AdjustSharedAdvancedQty "r01" 6)
                        ]
        ]
