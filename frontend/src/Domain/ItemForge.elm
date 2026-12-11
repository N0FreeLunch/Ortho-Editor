module Domain.ItemForge exposing
    ( PackedSkillSpec
    , PropertyKind(..)
    , classifyProperty
    , effectivePropBounds
    , effectivePropBoundsWithSource
    , findCatalogStat
    , findForgeTargetItem
    , findItemCardProperty
    , findItemProperty
    , findSingleSkillBonusProp
    , findSkillChargesProp
    , isOutOfGameQuality
    , isQualityFreeActive
    , itemMaxDurability
    , itemMaxQuantity
    , maxParamForBits
    , mutateItemBase
    , mutateItemProperty
    , packSkillParam
    , packedSkillSpecFromSession
    , propertyEditIntent
    , rangeNotice
    , schemaDefenseMax
    , schemaQuantityMax
    , setInjectParam
    , setInjectValue
    , setItemPropertyParam
    , supportsPropertyKey
    , unpackSkillParam
    )

{-| Item Forge authoring domain.

Owns schema-guided numeric bounds, strict affix range intersection, packed skill-parameter
encoding (`skillId * stride + level`), boundary notices, and Forge mutation/injection decisions.
-}

import Domain.SpatialPlacement as Spatial
import Generated.Protocol as Protocol
    exposing
        ( ItemCardView
        , ItemPropertyView
        , SessionView
        , StatCatalogEntryView
        , UiIntent
        )
import State.ItemForge as ForgeState exposing (ModalNotice(..))
import State.UiState as UiState exposing (UiState)


{-| Specification for bit-packed skill parameters (`skillId * stride + level`). -}
type alias PackedSkillSpec =
    { stride : Int
    , minLevel : Int
    , maxLevel : Int
    }


{-| Read `PackedSkillSpec` from the Rust-projected `paramCatalog`, falling back to
the canonical D2R 6-bit level stride (`64`, levels `1..63`).
-}
packedSkillSpecFromSession : Maybe SessionView -> PackedSkillSpec
packedSkillSpecFromSession maybeSession =
    maybeSession
        |> Maybe.map (.paramCatalog >> .packedSkill)
        |> Maybe.withDefault { stride = 64, minLevel = 1, maxLevel = 63 }


{-| Unpack a packed skill parameter into `{ skillId, level }`. -}
unpackSkillParam : PackedSkillSpec -> Int -> { skillId : Int, level : Int }
unpackSkillParam spec packed =
    let
        stride =
            max 1 spec.stride
    in
    { skillId = packed // stride
    , level = modBy stride packed
    }


{-| Pack `{ skillId, level }` into a single wire parameter integer. -}
packSkillParam : PackedSkillSpec -> Int -> Int -> Int
packSkillParam spec skillId level =
    let
        stride =
            max 1 spec.stride
    in
    skillId * stride + level


{-| Compute the maximum unsigned parameter value representable in `paramBits` bits
(capped at 30 bits to stay within safe Elm `Int` arithmetic).
-}
maxParamForBits : Int -> Int
maxParamForBits paramBits =
    (2 ^ min 30 paramBits) - 1


{-| Compute effective `(minValue, maxValue)` bounds for an item property.
When `affixRangeStrict` is enabled and affix min/max bounds are present, intersects
the affix range with the stat's wire range; falls back to wire range if disjoint.
-}
effectivePropBounds :
    { a
        | minValue : Int
        , maxValue : Int
        , affixMinValue : Maybe Int
        , affixMaxValue : Maybe Int
        , affixRangeStrict : Bool
    }
    -> ( Int, Int )
effectivePropBounds prop =
    let
        res =
            effectivePropBoundsWithSource prop
    in
    ( res.minVal, res.maxVal )


{-| Compute effective bounds together with whether strict affix clamping is active. -}
effectivePropBoundsWithSource :
    { a
        | minValue : Int
        , maxValue : Int
        , affixMinValue : Maybe Int
        , affixMaxValue : Maybe Int
        , affixRangeStrict : Bool
    }
    -> { minVal : Int, maxVal : Int, isAffixClamped : Bool }
effectivePropBoundsWithSource prop =
    if prop.affixRangeStrict then
        case ( prop.affixMinValue, prop.affixMaxValue ) of
            ( Just aMin, Just aMax ) ->
                let
                    lo =
                        max prop.minValue aMin

                    hi =
                        min prop.maxValue aMax
                in
                if lo <= hi then
                    { minVal = lo, maxVal = hi, isAffixClamped = True }

                else
                    { minVal = prop.minValue, maxVal = prop.maxValue, isAffixClamped = False }

            _ ->
                { minVal = prop.minValue, maxVal = prop.maxValue, isAffixClamped = False }

    else
        { minVal = prop.minValue, maxVal = prop.maxValue, isAffixClamped = False }


{-| Format a Forge modal notice distinguishing boundary clamping (`NoticeWarning`)
from in-range adjustments (`NoticeInfo`).
-}
rangeNotice : String -> Int -> Int -> Int -> Int -> Bool -> ModalNotice
rangeNotice label minVal maxVal rawVal clampedVal atBoundary =
    if rawVal /= clampedVal || atBoundary then
        NoticeWarning
            (label
                ++ " at boundary "
                ++ String.fromInt clampedVal
                ++ " (allowed "
                ++ String.fromInt minVal
                ++ ".."
                ++ String.fromInt maxVal
                ++ ")."
            )

    else
        NoticeInfo
            (label
                ++ ": "
                ++ String.fromInt clampedVal
                ++ " (allowed "
                ++ String.fromInt minVal
                ++ ".."
                ++ String.fromInt maxVal
                ++ ")"
            )


{-| Look up a stat entry in `SessionView.statCatalog` by stat ID. -}
findCatalogStat : Maybe SessionView -> Int -> Maybe StatCatalogEntryView
findCatalogStat maybeSession statId =
    maybeSession
        |> Maybe.map .statCatalog
        |> Maybe.withDefault []
        |> List.filter (\s -> s.statId == statId)
        |> List.head


{-| Look up a detailed property on an item (respecting active Forge draft precedence). -}
supportsPropertyKey : String -> Int -> Bool
supportsPropertyKey dialect paramBits =
    dialect == "d2r-v3" && paramBits > 0


findItemProperty : Maybe SessionView -> Int -> Int -> Maybe Int -> Maybe ItemPropertyView
findItemProperty maybeSession itemIndex statId savedParam =
    Spatial.findSessionItem maybeSession itemIndex
        |> Maybe.andThen (\item -> findItemCardProperty item statId savedParam)


findItemCardProperty : ItemCardView -> Int -> Maybe Int -> Maybe ItemPropertyView
findItemCardProperty item statId savedParam =
    let
        matching =
            List.filter (\p -> p.statId == statId && Maybe.withDefault p.param savedParam == p.param) item.detailedProperties
    in
    case ( savedParam, matching ) of
        ( Just _, [ prop ] ) ->
            Just prop

        ( Nothing, prop :: _ ) ->
            Just prop

        _ ->
            Nothing


propertyEditIntent : Int -> Int -> Maybe Int -> Protocol.ItemPropertyEdit -> UiIntent
propertyEditIntent itemIndex statId savedParam edit =
    case savedParam of
        Just param ->
            Protocol.EditItemProperty { itemIndex = itemIndex, statId = statId, param = param, edit = edit }

        Nothing ->
            case edit of
                Protocol.AdjustPropertyValue { delta } ->
                    Protocol.MutateItemProperty { itemIndex = itemIndex, statId = statId, delta = delta }

                Protocol.ChangePropertyParam { newParam } ->
                    Protocol.SetItemPropertyParam { itemIndex = itemIndex, statId = statId, param = newParam }

                Protocol.RemoveProperty ->
                    Protocol.RemoveItemProperty { itemIndex = itemIndex, statId = statId }


{-| Canonical D2 wire stat ID for `+N to <Skill>` (`item_single_skill`). -}
singleSkillStatId : Int
singleSkillStatId =
    107


{-| Canonical D2 wire stat ID for skill charges (`item_skill_on_attack_charges`). -}
skillChargesStatId : Int
skillChargesStatId =
    204


{-| Semantic classification of an `ItemPropertyView` for Forge UI rendering and editing. -}
type PropertyKind
    = SingleSkillProperty
    | SkillChargesProperty { skillId : Int, level : Int, current : Int, maxCharges : Int }
    | StandardProperty


{-| Classify an `ItemPropertyView` into its semantic Forge editing kind,
eliminating raw wire stat ID checks (`107`, `204`) from view components.
-}
classifyProperty : ItemPropertyView -> PropertyKind
classifyProperty prop =
    if prop.statId == singleSkillStatId then
        SingleSkillProperty

    else
        case ( prop.statId == skillChargesStatId, ( prop.chargeSkillId, prop.chargeLevel ), ( prop.chargeCurrent, prop.chargeMax ) ) of
            ( True, ( Just skillId, Just lvl ), ( Just cur, Just maxC ) ) ->
                SkillChargesProperty { skillId = skillId, level = lvl, current = cur, maxCharges = maxC }

            _ ->
                StandardProperty


{-| Look up a single-skill bonus property (`statId = 107`) for `skillId`. -}
findSingleSkillBonusProp : Maybe SessionView -> Int -> Int -> Maybe ItemPropertyView
findSingleSkillBonusProp maybeSession itemIndex skillId =
    Spatial.findSessionItem maybeSession itemIndex
        |> Maybe.andThen
            (\it ->
                it.detailedProperties
                    |> List.filter (\p -> p.statId == singleSkillStatId && p.param == skillId)
                    |> List.head
            )


{-| Look up a skill-charges property (`statId = 204`) for `(skillId, level)`. -}
findSkillChargesProp : Maybe SessionView -> Int -> Int -> Int -> Maybe ItemPropertyView
findSkillChargesProp maybeSession itemIndex skillId level =
    Spatial.findSessionItem maybeSession itemIndex
        |> Maybe.andThen
            (\it ->
                it.detailedProperties
                    |> List.filter (\p -> p.statId == skillChargesStatId && p.chargeSkillId == Just skillId && p.chargeLevel == Just level)
                    |> List.head
            )


{-| Read `itemDefenseMax` from `SessionView.schema` (with D2R wire fallback `2037`). -}
schemaDefenseMax : Maybe SessionView -> Int
schemaDefenseMax maybeSession =
    maybeSession |> Maybe.map (.schema >> .itemDefenseMax) |> Maybe.withDefault 2037


{-| Read `itemQuantityMax` from `SessionView.schema` (with D2R wire fallback `511`). -}
schemaQuantityMax : Maybe SessionView -> Int
schemaQuantityMax maybeSession =
    maybeSession |> Maybe.map (.schema >> .itemQuantityMax) |> Maybe.withDefault 511


{-| Read `maxQuantity` from an `ItemCardView` (falling back to `schemaQuantityMax`). -}
itemMaxQuantity : Maybe SessionView -> Maybe ItemCardView -> Int
itemMaxQuantity maybeSession maybeItem =
    maybeItem
        |> Maybe.andThen .maxQuantity
        |> Maybe.withDefault (schemaQuantityMax maybeSession)


{-| Read `maxDurability` from an `ItemCardView` (with 8-bit wire fallback `255`). -}
itemMaxDurability : Maybe ItemCardView -> Int
itemMaxDurability maybeItem =
    maybeItem |> Maybe.andThen .maxDurability |> Maybe.withDefault 255


{-| Clamp base item fields (defense, current durability, quantity) against Rust-projected
schema limits, surface a Forge notice if the modal is open, and emit `MutateItemBase`.
-}
mutateItemBase :
    Maybe SessionView
    -> UiState
    ->
        { itemIndex : Int
        , defense : Maybe Int
        , currentDurability : Maybe Int
        , maxDurability : Maybe Int
        , quantity : Maybe Int
        , isEthereal : Maybe Bool
        }
    -> ( UiState, UiIntent )
mutateItemBase maybeSession ui req =
    let
        maybeItem =
            Spatial.findSessionItem maybeSession req.itemIndex

        clampOpt minVal maxVal maybeVal =
            Maybe.map (clamp minVal maxVal) maybeVal

        defMax =
            schemaDefenseMax maybeSession

        qtyMax =
            itemMaxQuantity maybeSession maybeItem

        maxDur =
            itemMaxDurability maybeItem

        clampedDef =
            clampOpt 0 defMax req.defense

        clampedCurDur =
            clampOpt 0 maxDur req.currentDurability

        clampedQty =
            clampOpt 1 qtyMax req.quantity

        noticeFromBase =
            case ( req.defense, clampedDef ) of
                ( Just rawDef, Just cDef ) ->
                    Just (rangeNotice "Defense" 0 defMax rawDef cDef (maybeItem |> Maybe.andThen .defense |> Maybe.map ((==) cDef) |> Maybe.withDefault False))

                _ ->
                    case ( req.currentDurability, clampedCurDur ) of
                        ( Just rawDur, Just cDur ) ->
                            Just (rangeNotice "Durability" 0 maxDur rawDur cDur (maybeItem |> Maybe.andThen .currentDurability |> Maybe.map ((==) cDur) |> Maybe.withDefault False))

                        _ ->
                            case ( req.quantity, clampedQty ) of
                                ( Just rawQty, Just cQty ) ->
                                    Just (rangeNotice "Quantity" 1 qtyMax rawQty cQty (maybeItem |> Maybe.andThen .quantity |> Maybe.map ((==) cQty) |> Maybe.withDefault False))

                                _ ->
                                    Nothing

        nextUi =
            case noticeFromBase of
                Just n ->
                    UiState.setItemEditorNotice (Just n) ui

                Nothing ->
                    ui
    in
    ( nextUi
    , Protocol.MutateItemBase
        { itemIndex = req.itemIndex
        , defense = clampedDef
        , currentDurability = clampedCurDur
        , maxDurability = req.maxDurability
        , quantity = clampedQty
        , isEthereal = req.isEthereal
        }
    )


{-| Apply a delta to an item property, clamping against `effectivePropBounds`, surfacing
a Forge notice when open, and suppressing no-op intents when already at boundary.
-}
mutateItemProperty : Maybe SessionView -> UiState -> Int -> Int -> Maybe Int -> Int -> ( UiState, Maybe UiIntent )
mutateItemProperty maybeSession ui itemIndex statId savedParam delta =
    case findItemProperty maybeSession itemIndex statId savedParam of
        Just prop ->
            let
                ( effMin, effMax ) =
                    effectivePropBounds prop

                rawNext =
                    prop.value + delta

                clampedNext =
                    clamp effMin effMax rawNext

                actualDelta =
                    clampedNext - prop.value

                notice =
                    rangeNotice
                        ("#" ++ String.fromInt prop.statId ++ " " ++ prop.name)
                        effMin
                        effMax
                        rawNext
                        clampedNext
                        (actualDelta == 0)

                nextUi =
                    UiState.setItemEditorNotice (Just notice) ui
            in
            if actualDelta == 0 then
                ( nextUi, Nothing )

            else
                ( nextUi
                , Just (propertyEditIntent itemIndex statId savedParam (Protocol.AdjustPropertyValue { delta = actualDelta }))
                )

        Nothing ->
            case savedParam of
                Just _ ->
                    ( ui, Nothing )

                Nothing ->
                    ( ui, Just (propertyEditIntent itemIndex statId Nothing (Protocol.AdjustPropertyValue { delta = delta })) )


{-| Set an item property's parameter value, clamping against `maxParamForBits` and
suppressing no-op intents when unchanged.
-}
setItemPropertyParam : Maybe SessionView -> UiState -> Int -> Int -> Maybe Int -> Int -> ( UiState, Maybe UiIntent )
setItemPropertyParam maybeSession ui itemIndex statId savedParam param =
    case findItemProperty maybeSession itemIndex statId savedParam of
        Just prop ->
            let
                maxParam =
                    maxParamForBits prop.paramBits

                clamped =
                    clamp 0 maxParam param

                atBoundary =
                    clamped == prop.param && param /= prop.param

                n =
                    rangeNotice
                        ("#" ++ String.fromInt prop.statId ++ " " ++ prop.name ++ " (" ++ prop.paramLabel ++ ")")
                        0
                        maxParam
                        param
                        clamped
                        atBoundary

                nextUi =
                    if ForgeState.isOpen ui.forge then
                        ui
                            |> UiState.clearFocusInput
                            |> UiState.setItemEditorNotice (Just n)

                    else
                        ui
            in
            if clamped == prop.param then
                ( nextUi, Nothing )

            else
                ( UiState.closeSkillDropdown nextUi
                , Just (propertyEditIntent itemIndex statId savedParam (Protocol.ChangePropertyParam { newParam = clamped }))
                )

        Nothing ->
            case savedParam of
                Just _ ->
                    ( UiState.closeSkillDropdown ui, Nothing )

                Nothing ->
                    ( UiState.closeSkillDropdown ui, Just (propertyEditIntent itemIndex statId Nothing (Protocol.ChangePropertyParam { newParam = param })) )


{-| Update the Forge "Inject Stat" value buffer, clamping against the selected catalog stat's range. -}
setInjectValue : Maybe SessionView -> UiState -> String -> UiState
setInjectValue maybeSession ui raw =
    case String.toInt (String.trim raw) of
        Just val ->
            let
                maybeEntry =
                    ForgeState.injectStatId ui.forge
                        |> Maybe.andThen (findCatalogStat maybeSession)

                ( nextVal, nextUi ) =
                    case maybeEntry of
                        Just s ->
                            let
                                clamped =
                                    clamp s.minValue s.maxValue val

                                n =
                                    rangeNotice
                                        ("Inject #" ++ String.fromInt s.statId ++ " " ++ s.name ++ " (" ++ s.valueLabel ++ ")")
                                        s.minValue
                                        s.maxValue
                                        val
                                        clamped
                                        (val /= clamped || (clamped == ForgeState.injectValue ui.forge && (val < s.minValue || val > s.maxValue)))
                            in
                            ( clamped
                            , ui
                                |> UiState.clearFocusInput
                                |> UiState.setItemEditorNotice (Just n)
                            )

                        Nothing ->
                            ( val, UiState.clearFocusInput ui )
            in
            UiState.setItemEditorInjectValue nextVal nextUi

        Nothing ->
            ui


{-| Update the Forge "Inject Stat" parameter buffer, clamping against `maxParamForBits`. -}
setInjectParam : Maybe SessionView -> UiState -> String -> UiState
setInjectParam maybeSession ui raw =
    case String.toInt (String.trim raw) of
        Just param ->
            let
                maybeEntry =
                    ForgeState.injectStatId ui.forge
                        |> Maybe.andThen (findCatalogStat maybeSession)

                ( nextParam, nextUi ) =
                    case maybeEntry of
                        Just s ->
                            let
                                maxParam =
                                    maxParamForBits s.paramBits

                                clamped =
                                    clamp 0 maxParam param

                                n =
                                    rangeNotice
                                        ("Inject #" ++ String.fromInt s.statId ++ " " ++ s.name ++ " (" ++ s.paramLabel ++ ")")
                                        0
                                        maxParam
                                        param
                                        clamped
                                        (param /= clamped)
                            in
                            ( clamped
                            , ui
                                |> UiState.clearFocusInput
                                |> UiState.setItemEditorNotice (Just n)
                            )

                        Nothing ->
                            ( param, UiState.clearFocusInput ui )
            in
            UiState.setItemEditorInjectParam nextParam nextUi
                |> UiState.closeSkillDropdown

        Nothing ->
            ui


{-| Resolves the Forge target item by index, preferring an active matching draft
before scanning all projected containers.
-}
findForgeTargetItem : Int -> SessionView -> Maybe ItemCardView
findForgeTargetItem itemIndex session =
    case session.activeItemDraft of
        Just draft ->
            if draft.itemIndex == itemIndex then
                Just draft.card

            else
                (session.items ++ session.mercItems ++ session.mercReplacedItems ++ session.tempItems)
                    |> List.filter (\it -> it.index == itemIndex)
                    |> List.head

        Nothing ->
            (session.items ++ session.mercItems ++ session.mercReplacedItems ++ session.tempItems)
                |> List.filter (\it -> it.index == itemIndex)
                |> List.head


{-| True when an item's current quality lies outside Legit targets but inside
the Free-mode expansion set projected by Rust.
-}
isOutOfGameQuality : ItemCardView -> Bool
isOutOfGameQuality item =
    not (List.member item.quality item.allowedQualityTargets)
        && List.member item.quality item.allowedFreeQualityTargets


{-| Effective quality Free-mode flag: true when toggled on or when the item
already holds an out-of-game quality.
-}
isQualityFreeActive : ForgeState.ItemForgeState -> ItemCardView -> Bool
isQualityFreeActive forge item =
    ForgeState.qualityFreeMode forge || isOutOfGameQuality item
