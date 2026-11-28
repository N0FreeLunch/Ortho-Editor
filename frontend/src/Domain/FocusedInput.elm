module Domain.FocusedInput exposing
    ( InputTarget(..)
    , characterFieldFromKey
    , commitFocusedInput
    , parseInputTarget
    , stepCharacterField
    )

{-| Ephemeral focused-input draft & typed field commit domain (ADR-0026 §2.2).

Parses raw DOM input keys into an explicit `InputTarget` ADT in one authoritative place
(`parseInputTarget`), eliminating scattered string-prefix parsing across `Update.elm`.
Also owns character field stepping (`Legit` vs `Free` stat mode floor/ceiling rules).
-}

import Domain.ItemForge as ItemForge
import Domain.SpatialPlacement as Spatial
import Generated.Protocol as Protocol
    exposing
        ( CharacterField(..)
        , SessionView
        , UiIntent
        )
import State.ItemForge as ForgeState exposing (ModalNotice(..))
import State.UiState as UiState exposing (UiState)


{-| Strongly-typed target for every editable text/numeric input in the editor. -}
type alias PropertyTarget =
    { itemIndex : Int, statId : Int, savedParam : Maybe Int }


type InputTarget
    = CharNameTarget
    | CharExperienceTarget
    | CharFieldTarget CharacterField
    | ItemPropertyValueTarget PropertyTarget
    | ItemPropertyParamTarget PropertyTarget
    | ItemPropertySkillLevelTarget PropertyTarget
    | InjectStatValueTarget { statId : Int }
    | InjectStatParamTarget { statId : Int }
    | InjectStatSkillLevelTarget { statId : Int }
    | ItemDefenseTarget { itemIndex : Int }
    | ItemDurabilityTarget { itemIndex : Int }
    | ItemQuantityTarget { itemIndex : Int }
    | SingleSkillBonusTarget { itemIndex : Int, skillId : Int }
    | SkillChargesTarget { itemIndex : Int, skillId : Int, level : Int }


{-| Map a character input key to its Rust-projected `CharacterField` enum. -}
characterFieldFromKey : String -> Maybe CharacterField
characterFieldFromKey key =
    case key of
        "level" ->
            Just Level

        "strength" ->
            Just Strength

        "dexterity" ->
            Just Dexterity

        "vitality" ->
            Just Vitality

        "energy" ->
            Just Energy

        "stat_points" ->
            Just StatPoints

        "gold_character" ->
            Just GoldCharacter

        "gold_stash" ->
            Just GoldStash

        _ ->
            Nothing


{-| Parse a raw DOM input key (e.g. `"char_name"`, `"level"`, `"item_prop:0:7"`)
into a strongly-typed `InputTarget`.
-}
parseInputTarget : String -> Maybe InputTarget
parseInputTarget key =
    if key == "char_name" then
        Just CharNameTarget

    else if key == "experience" then
        Just CharExperienceTarget

    else
        case characterFieldFromKey key of
            Just field ->
                Just (CharFieldTarget field)

            Nothing ->
                case String.split ":" key of
                    [ "item_prop", itemIdxStr, statIdStr ] ->
                        Maybe.map2 (\i s -> ItemPropertyValueTarget { itemIndex = i, statId = s, savedParam = Nothing })
                            (String.toInt itemIdxStr)
                            (String.toInt statIdStr)

                    [ "item_param", itemIdxStr, statIdStr ] ->
                        Maybe.map2 (\i s -> ItemPropertyParamTarget { itemIndex = i, statId = s, savedParam = Nothing })
                            (String.toInt itemIdxStr)
                            (String.toInt statIdStr)

                    [ "item_param_lvl", itemIdxStr, statIdStr ] ->
                        Maybe.map2 (\i s -> ItemPropertySkillLevelTarget { itemIndex = i, statId = s, savedParam = Nothing })
                            (String.toInt itemIdxStr)
                            (String.toInt statIdStr)

                    [ kind, itemIdxStr, statIdStr, paramStr ] ->
                        let
                            target =
                                Maybe.map3 (\i s p -> { itemIndex = i, statId = s, savedParam = Just p })
                                    (String.toInt itemIdxStr)
                                    (String.toInt statIdStr)
                                    (String.toInt paramStr)
                        in
                        case kind of
                            "item_prop" ->
                                Maybe.map ItemPropertyValueTarget target

                            "item_param" ->
                                Maybe.map ItemPropertyParamTarget target

                            "item_param_lvl" ->
                                Maybe.map ItemPropertySkillLevelTarget target

                            "skill_charges" ->
                                Maybe.map3 (\i sk lvl -> SkillChargesTarget { itemIndex = i, skillId = sk, level = lvl })
                                    (String.toInt itemIdxStr)
                                    (String.toInt statIdStr)
                                    (String.toInt paramStr)

                            _ ->
                                Nothing

                    [ "inject_val", statIdStr ] ->
                        String.toInt statIdStr
                            |> Maybe.map (\s -> InjectStatValueTarget { statId = s })

                    [ "inject_param", statIdStr ] ->
                        String.toInt statIdStr
                            |> Maybe.map (\s -> InjectStatParamTarget { statId = s })

                    [ "inject_param_lvl", statIdStr ] ->
                        String.toInt statIdStr
                            |> Maybe.map (\s -> InjectStatSkillLevelTarget { statId = s })

                    [ "item_def", itemIdxStr ] ->
                        String.toInt itemIdxStr
                            |> Maybe.map (\i -> ItemDefenseTarget { itemIndex = i })

                    [ "item_dur", itemIdxStr ] ->
                        String.toInt itemIdxStr
                            |> Maybe.map (\i -> ItemDurabilityTarget { itemIndex = i })

                    [ "item_qty", itemIdxStr ] ->
                        String.toInt itemIdxStr
                            |> Maybe.map (\i -> ItemQuantityTarget { itemIndex = i })

                    [ "single_skill", itemIdxStr, skillIdStr ] ->
                        Maybe.map2 (\i sk -> SingleSkillBonusTarget { itemIndex = i, skillId = sk })
                            (String.toInt itemIdxStr)
                            (String.toInt skillIdStr)

                    _ ->
                        Nothing


{-| Step a numeric character field by `delta`, applying `Legit` vs `Free` stat bounds
from `SessionView.schema` and surfacing a boundary banner when clamped.
-}
stepCharacterField : Maybe SessionView -> UiState -> String -> Int -> ( UiState, Maybe UiIntent )
stepCharacterField maybeSession ui key delta =
    case ( maybeSession, characterFieldFromKey key ) of
        ( Just session, Just field ) ->
            let
                schema =
                    session.schema

                statFloor baseMin curVal =
                    if session.statMode == Protocol.Legit then
                        min baseMin curVal

                    else
                        schema.statMin

                statCeil curVal =
                    if session.statMode == Protocol.Legit then
                        min schema.statMax (curVal + max 0 session.stats.unspentStatPoints)

                    else
                        schema.statMax

                spec =
                    case field of
                        Level ->
                            { label = "Level", currentVal = session.charLevel, minVal = schema.levelMin, maxVal = schema.levelMax }

                        Strength ->
                            { label = "STR", currentVal = session.stats.strengthBase, minVal = statFloor schema.classBaseStr session.stats.strengthBase, maxVal = statCeil session.stats.strengthBase }

                        Dexterity ->
                            { label = "DEX", currentVal = session.stats.dexterityBase, minVal = statFloor schema.classBaseDex session.stats.dexterityBase, maxVal = statCeil session.stats.dexterityBase }

                        Vitality ->
                            { label = "VIT", currentVal = session.stats.vitalityBase, minVal = statFloor schema.classBaseVit session.stats.vitalityBase, maxVal = statCeil session.stats.vitalityBase }

                        Energy ->
                            { label = "ENE", currentVal = session.stats.energyBase, minVal = statFloor schema.classBaseEne session.stats.energyBase, maxVal = statCeil session.stats.energyBase }

                        _ ->
                            { label = key, currentVal = 0, minVal = 0, maxVal = 0 }

                rawNext =
                    spec.currentVal + delta

                clamped =
                    clamp spec.minVal spec.maxVal rawNext

                nextUi =
                    ui
                        |> UiState.clearFocusInput
                        |> UiState.setStatusBanner
                            (if rawNext /= clamped || clamped == spec.currentVal then
                                Just (spec.label ++ " at boundary " ++ String.fromInt clamped ++ " (allowed " ++ String.fromInt spec.minVal ++ ".." ++ String.fromInt spec.maxVal ++ ").")

                             else
                                Nothing
                            )
            in
            if clamped == spec.currentVal then
                ( nextUi, Nothing )

            else
                ( nextUi
                , Just (Protocol.SetCharacterField { field = field, value = clamped })
                )

        _ ->
            ( ui, Nothing )


{-| Commit the currently focused input draft (on `Enter` or `onBlur`), clearing `focusedInput`
and emitting the corresponding domain `UiIntent` or validation error notice.
-}
commitFocusedInput : Maybe SessionView -> UiState -> ( UiState, Maybe UiIntent )
commitFocusedInput maybeSession ui =
    case ui.focusedInput of
        Nothing ->
            ( ui, Nothing )

        Just { key, raw } ->
            let
                nextUi =
                    UiState.clearFocusInput ui

                trimmed =
                    String.trim raw
            in
            case parseInputTarget key of
                Nothing ->
                    ( nextUi, Nothing )

                Just CharNameTarget ->
                    ( nextUi, Just (Protocol.SetCharacterName { name = trimmed }) )

                Just CharExperienceTarget ->
                    let
                        cleaned =
                            String.replace "," "" trimmed
                    in
                    case String.toFloat cleaned of
                        Just xpVal ->
                            if xpVal >= 0 && xpVal <= 4294967295 then
                                ( nextUi
                                , Just (Protocol.SetCharacterExperience { experience = toFloat (round xpVal) })
                                )

                            else
                                ( UiState.setStatusBanner
                                    (Just ("Experience out of range (0..4,294,967,295): " ++ trimmed))
                                    nextUi
                                , Nothing
                                )

                        Nothing ->
                            ( UiState.setStatusBanner
                                (Just ("Invalid experience input: " ++ trimmed))
                                nextUi
                            , Nothing
                            )

                Just (CharFieldTarget field) ->
                    case String.toInt trimmed of
                        Just intVal ->
                            ( nextUi
                            , Just (Protocol.SetCharacterField { field = field, value = intVal })
                            )

                        Nothing ->
                            ( UiState.setStatusBanner
                                (Just ("Invalid integer input for " ++ key ++ ": " ++ trimmed))
                                nextUi
                            , Nothing
                            )

                Just target ->
                    commitItemTarget maybeSession ui target trimmed nextUi


commitItemTarget : Maybe SessionView -> UiState -> InputTarget -> String -> UiState -> ( UiState, Maybe UiIntent )
commitItemTarget maybeSession prevUi target trimmed nextUi =
    let
        commitClampedUi label minVal maxVal unchangedVal toResult =
            case String.toInt trimmed of
                Nothing ->
                    let
                        errMsg =
                            "Invalid integer for "
                                ++ label
                                ++ ": \""
                                ++ trimmed
                                ++ "\" (allowed "
                                ++ String.fromInt minVal
                                ++ ".."
                                ++ String.fromInt maxVal
                                ++ ")."
                    in
                    ( nextUi
                        |> UiState.setStatusBanner (Just errMsg)
                        |> UiState.setItemEditorNotice (Just (NoticeError errMsg))
                    , Nothing
                    )

                Just rawInt ->
                    let
                        clamped =
                            clamp minVal maxVal rawInt

                        uiAfterClamp =
                            if clamped /= rawInt then
                                UiState.setItemEditorNotice
                                    (Just
                                        (NoticeWarning
                                            (label
                                                ++ " clamped from "
                                                ++ String.fromInt rawInt
                                                ++ " to "
                                                ++ String.fromInt clamped
                                                ++ " (allowed "
                                                ++ String.fromInt minVal
                                                ++ ".."
                                                ++ String.fromInt maxVal
                                                ++ ")."
                                            )
                                        )
                                    )
                                    nextUi

                            else
                                nextUi
                    in
                    if unchangedVal == Just clamped then
                        ( uiAfterClamp, Nothing )

                    else
                        toResult clamped uiAfterClamp

        commitClampedIntent label minVal maxVal unchangedVal toIntent =
            commitClampedUi label minVal maxVal unchangedVal (\clamped uiState -> ( uiState, Just (toIntent clamped) ))

        commitPropertyIntent savedParam property label minVal maxVal unchangedVal toIntent =
            case ( savedParam, property ) of
                ( Just _, Nothing ) ->
                    ( nextUi, Nothing )

                _ ->
                    commitClampedIntent label minVal maxVal unchangedVal toIntent
    in
    case target of
        ItemPropertyValueTarget { itemIndex, statId, savedParam } ->
            let
                maybeProp =
                    ItemForge.findItemProperty maybeSession itemIndex statId savedParam

                ( label, minVal, maxVal ) =
                    maybeProp
                        |> Maybe.map
                            (\p ->
                                let
                                    ( eMin, eMax ) =
                                        ItemForge.effectivePropBounds p
                                in
                                ( "#" ++ String.fromInt statId ++ " " ++ p.name, eMin, eMax )
                            )
                        |> Maybe.withDefault ( "Property #" ++ String.fromInt statId, -32768, 32767 )

                currentVal =
                    maybeProp |> Maybe.map .value
            in
            commitPropertyIntent savedParam maybeProp
                label
                minVal
                maxVal
                currentVal
                (\clamped ->
                    ItemForge.propertyEditIntent itemIndex statId savedParam
                        (Protocol.AdjustPropertyValue { delta = clamped - Maybe.withDefault clamped currentVal })
                )

        ItemPropertyParamTarget { itemIndex, statId, savedParam } ->
            let
                maybeProp =
                    ItemForge.findItemProperty maybeSession itemIndex statId savedParam

                ( label, maxParam, currentParam ) =
                    case maybeProp of
                        Just p ->
                            ( "#" ++ String.fromInt statId ++ " " ++ p.name ++ " Param"
                            , ItemForge.maxParamForBits p.paramBits
                            , Just p.param
                            )

                        Nothing ->
                            ( "Property #" ++ String.fromInt statId ++ " Param", 65535, Nothing )
            in
            commitPropertyIntent savedParam maybeProp
                label
                0
                maxParam
                currentParam
                (\clamped ->
                    ItemForge.propertyEditIntent itemIndex statId savedParam
                        (Protocol.ChangePropertyParam { newParam = clamped })
                )

        ItemPropertySkillLevelTarget { itemIndex, statId, savedParam } ->
            let
                maybeProp =
                    ItemForge.findItemProperty maybeSession itemIndex statId savedParam

                packedSpec =
                    ItemForge.packedSkillSpecFromSession maybeSession

                currentParam =
                    maybeProp |> Maybe.map .param |> Maybe.withDefault 0

                unpacked =
                    ItemForge.unpackSkillParam packedSpec currentParam

                label =
                    maybeProp
                        |> Maybe.map (\p -> "#" ++ String.fromInt statId ++ " " ++ p.name ++ " Skill Level")
                        |> Maybe.withDefault ("Property #" ++ String.fromInt statId ++ " Skill Level")
            in
            commitPropertyIntent savedParam maybeProp
                label
                packedSpec.minLevel
                packedSpec.maxLevel
                (Just unpacked.level)
                (\clamped ->
                    ItemForge.propertyEditIntent itemIndex statId savedParam
                        (Protocol.ChangePropertyParam { newParam = ItemForge.packSkillParam packedSpec unpacked.skillId clamped })
                )

        InjectStatValueTarget { statId } ->
            case ItemForge.findCatalogStat maybeSession statId of
                Just entry ->
                    commitClampedUi
                        ("#" ++ String.fromInt entry.statId ++ " " ++ entry.name ++ " (" ++ entry.valueLabel ++ ")")
                        entry.minValue
                        entry.maxValue
                        Nothing
                        (\clamped uiState -> ( UiState.setItemEditorInjectValue clamped uiState, Nothing ))

                Nothing ->
                    ( nextUi, Nothing )

        InjectStatParamTarget { statId } ->
            case ItemForge.findCatalogStat maybeSession statId of
                Just entry ->
                    commitClampedUi
                        ("#" ++ String.fromInt entry.statId ++ " " ++ entry.name ++ " (" ++ entry.paramLabel ++ ")")
                        0
                        (ItemForge.maxParamForBits entry.paramBits)
                        Nothing
                        (\clamped uiState -> ( UiState.setItemEditorInjectParam clamped uiState, Nothing ))

                Nothing ->
                    ( nextUi, Nothing )

        InjectStatSkillLevelTarget { statId } ->
            case ItemForge.findCatalogStat maybeSession statId of
                Just entry ->
                    let
                        packedSpec =
                            ItemForge.packedSkillSpecFromSession maybeSession

                        unpacked =
                            ItemForge.unpackSkillParam packedSpec (ForgeState.injectParam prevUi.forge)
                    in
                    commitClampedUi
                        ("#" ++ String.fromInt entry.statId ++ " " ++ entry.name ++ " Skill Level")
                        packedSpec.minLevel
                        packedSpec.maxLevel
                        Nothing
                        (\clamped uiState ->
                            ( UiState.setItemEditorInjectParam (ItemForge.packSkillParam packedSpec unpacked.skillId clamped) uiState
                            , Nothing
                            )
                        )

                Nothing ->
                    ( nextUi, Nothing )

        ItemDefenseTarget { itemIndex } ->
            let
                defMax =
                    ItemForge.schemaDefenseMax maybeSession
            in
            commitClampedIntent
                "Defense"
                0
                defMax
                (Spatial.findSessionItem maybeSession itemIndex |> Maybe.andThen .defense)
                (\clamped ->
                    Protocol.MutateItemBase
                        { itemIndex = itemIndex
                        , defense = Just clamped
                        , currentDurability = Nothing
                        , maxDurability = Nothing
                        , quantity = Nothing
                        , isEthereal = Nothing
                        }
                )

        ItemDurabilityTarget { itemIndex } ->
            let
                maybeItem =
                    Spatial.findSessionItem maybeSession itemIndex

                maxDur =
                    ItemForge.itemMaxDurability maybeItem
            in
            commitClampedIntent
                "Durability"
                0
                maxDur
                (maybeItem |> Maybe.andThen .currentDurability)
                (\clamped ->
                    Protocol.MutateItemBase
                        { itemIndex = itemIndex
                        , defense = Nothing
                        , currentDurability = Just clamped
                        , maxDurability = Nothing
                        , quantity = Nothing
                        , isEthereal = Nothing
                        }
                )

        ItemQuantityTarget { itemIndex } ->
            let
                maybeItem =
                    Spatial.findSessionItem maybeSession itemIndex

                qtyMax =
                    ItemForge.itemMaxQuantity maybeSession maybeItem
            in
            commitClampedIntent
                "Quantity"
                1
                qtyMax
                (maybeItem |> Maybe.andThen .quantity)
                (\clamped ->
                    Protocol.MutateItemBase
                        { itemIndex = itemIndex
                        , defense = Nothing
                        , currentDurability = Nothing
                        , maxDurability = Nothing
                        , quantity = Just clamped
                        , isEthereal = Nothing
                        }
                )

        SingleSkillBonusTarget { itemIndex, skillId } ->
            let
                currentBonus =
                    ItemForge.findSingleSkillBonusProp maybeSession itemIndex skillId
                        |> Maybe.map .value
            in
            commitClampedIntent
                ("Single Skill #" ++ String.fromInt skillId)
                1
                7
                currentBonus
                (\clamped ->
                    Protocol.SetItemSingleSkillBonus
                        { itemIndex = itemIndex
                        , skillId = skillId
                        , bonus = clamped
                        }
                )

        SkillChargesTarget { itemIndex, skillId, level } ->
            let
                maybeProp =
                    ItemForge.findSkillChargesProp maybeSession itemIndex skillId level

                maxCharges =
                    maybeProp |> Maybe.andThen .chargeMax |> Maybe.withDefault 255

                currentCharges =
                    maybeProp |> Maybe.andThen .chargeCurrent
            in
            commitClampedIntent
                ("Skill Charges #" ++ String.fromInt skillId)
                0
                maxCharges
                currentCharges
                (\clamped ->
                    Protocol.SetItemSkillCharges
                        { itemIndex = itemIndex
                        , skillId = skillId
                        , level = level
                        , current = clamped
                        }
                )

        CharNameTarget ->
            ( nextUi, Nothing )

        CharExperienceTarget ->
            ( nextUi, Nothing )

        CharFieldTarget _ ->
            ( nextUi, Nothing )
