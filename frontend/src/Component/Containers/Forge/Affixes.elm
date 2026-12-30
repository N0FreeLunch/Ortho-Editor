module Component.Containers.Forge.Affixes exposing (AffixMatchCandidate, AssignedAffixTierContext, affixTierRank, findAssignedAffixTierContext, findMatchingAffixesForStat, viewAffixSlotsEditor, viewRareNameEditor, viewUniqueEffectsEditor)

import Component.Containers.Shared exposing (..)
import Domain.FocusedInput as FocusedInput exposing (InputTarget(..))
import Domain.I18n as I18n
import Domain.ItemForge as ItemForge exposing (PropertyKind(..))
import Generated.Protocol exposing (AffixCatalogEntryView, CharacterSchemaView, CharacterStatsView, ContainerCountsView, ContainerKind(..), ItemAffixSlotView, ItemCardView, ItemQualityKind(..), ItemUniqueEffectView, MercSummaryView, PackedSkillSpecView, ParamCatalogView, ParamOptionView, RareNameCatalogEntryView, SessionView, SetBonusView, ShopCatalogItemView, SocketedItemView, StatCatalogEntryView, StatParamKind(..))
import Html exposing (Html, button, div, h2, h3, img, input, li, option, section, select, span, text, ul)
import Html.Attributes exposing (alt, attribute, checked, class, classList, disabled, id, placeholder, readonly, selected, src, style, title, type_, value)
import Html.Events exposing (custom, on, onBlur, onClick, onFocus, onInput, onMouseEnter, onMouseLeave, stopPropagationOn)
import Json.Decode as Decode
import State.ItemForge as ForgeState exposing (ModalNotice(..), UnidentifyConfirmMode(..))
import State.UiState as UiState exposing (StashTab(..), UiState)
import Update exposing (Msg(..))


viewAffixSlotsEditor : UiState -> List AffixCatalogEntryView -> ItemCardView -> Html Msg
viewAffixSlotsEditor ui affixCatalog item =
    let
        isRareOrCrafted =
            item.quality == QualityRare || item.quality == QualityCrafted

        legitOnly =
            ForgeState.affixLegitOnly ui.forge

        effectiveAlvl =
            if item.affixLevel > 0 then
                item.affixLevel

            else
                item.itemLevel

        isAlvlEligible entry =
            effectiveAlvl <= 0 || entry.level <= effectiveAlvl

        eligibleForSlot isPrefix =
            List.filter
                (\entry ->
                    (entry.isPrefix == isPrefix)
                        && (not isRareOrCrafted || entry.rare)
                        && (not legitOnly || isAlvlEligible entry)
                        && (List.isEmpty entry.includeTypes || List.any (\t -> List.member t item.itemTypes) entry.includeTypes)
                        && not (List.any (\t -> List.member t item.itemTypes) entry.excludeTypes)
                )
                affixCatalog

        slotLabel slot =
            let
                base =
                    if slot.isPrefix then
                        I18n.uiStr ui.languageMode I18n.UiForgePrefix

                    else
                        I18n.uiStr ui.languageMode I18n.UiForgeSuffix
            in
            if isRareOrCrafted then
                base ++ " " ++ String.fromInt ((slot.slotIndex // 2) + 1)

            else
                base

        renderSlot slot =
            let
                selectTid =
                    "modal-affix-slot-" ++ String.fromInt slot.slotIndex

                isOpen =
                    ForgeState.openSkillDropdown ui.forge == Just selectTid

                candidates =
                    eligibleForSlot slot.isPrefix

                query =
                    ForgeState.skillSearchQuery selectTid ui.forge

                trimmed =
                    String.toLower (String.trim query)

                filtered =
                    if String.isEmpty trimmed then
                        candidates

                    else
                        List.filter
                            (\entry ->
                                String.contains trimmed (String.toLower entry.name)
                                    || String.contains trimmed (String.toLower entry.nameKo)
                                    || String.contains trimmed (String.fromInt entry.id)
                                    || String.contains trimmed (String.toLower entry.summary)
                            )
                            candidates

                assignedEntry =
                    slot.affixId
                        |> Maybe.andThen
                            (\aid ->
                                affixCatalog
                                    |> List.filter (\e -> e.isPrefix == slot.isPrefix && e.id == aid)
                                    |> List.head
                            )

                outOfAlvlEntry =
                    assignedEntry
                        |> Maybe.andThen
                            (\e ->
                                if effectiveAlvl > 0 && e.level > effectiveAlvl then
                                    Just e

                                else
                                    Nothing
                            )

                currentLabelNode =
                    case slot.affixId of
                        Just aid ->
                            let
                                tierSuffix =
                                    case assignedEntry of
                                        Just cur ->
                                            let
                                                ( rank, total ) =
                                                    affixTierRank item affixCatalog cur
                                            in
                                            " (" ++ I18n.formatTierRank ui.languageMode rank total ++ ")"

                                        Nothing ->
                                            ""
                            in
                            span []
                                [ I18n.renderPairWithPrefix ui.languageMode
                                    ("#" ++ String.fromInt aid ++ " ")
                                    ("affix:" ++ String.fromInt aid)
                                    (Maybe.withDefault "Affix" slot.affixName)
                                    (Maybe.withDefault "" slot.affixNameKo)
                                , text tierSuffix
                                ]

                        Nothing ->
                            I18n.uiHtml ui.languageMode I18n.UiForgeNoneEmpty

                isSlotSelected =
                    ForgeState.selectedAffixSlot ui.forge == Just slot.slotIndex

                stopClick msg =
                    stopPropagationOn "click" (Decode.succeed ( msg, True ))
            in
            div [ class "affix-slot-group" ]
                ([ div
                    [ classList [ ( "affix-slot-row", True ), ( "is-selected", isSlotSelected ) ]
                    , attribute "data-testid" ("modal-affix-row-" ++ String.fromInt slot.slotIndex)
                    , onClick (SelectItemEditorAffixSlot slot.slotIndex)
                    ]
                    ([ span [ class "affix-slot-label-wrap" ]
                        ([ span [ class "affix-slot-label" ] [ text (slotLabel slot) ] ]
                            ++ (case outOfAlvlEntry of
                                    Just e ->
                                        let
                                            explainText =
                                                "⚠️ '"
                                                    ++ (I18n.resolvePair ui.languageMode ("affix:" ++ String.fromInt e.id) e.name e.nameKo |> I18n.textOf)
                                                    ++ "' requires aLvl "
                                                    ++ String.fromInt e.level
                                                    ++ ", but this item's aLvl is "
                                                    ++ String.fromInt effectiveAlvl
                                                    ++ " (iLvl "
                                                    ++ String.fromInt item.itemLevel
                                                    ++ ")."
                                        in
                                        [ span
                                            [ class "affix-alvl-warn-badge"
                                            , attribute "tabindex" "0"
                                            , attribute "data-testid" ("modal-affix-alvl-warn-" ++ String.fromInt slot.slotIndex)
                                            , title explainText
                                            ]
                                            [ text "⚠️"
                                            , span
                                                [ class "affix-alvl-tooltip"
                                                , attribute "data-testid" ("modal-affix-alvl-tooltip-" ++ String.fromInt slot.slotIndex)
                                                ]
                                                [ text explainText ]
                                            ]
                                        ]

                                    Nothing ->
                                        []
                               )
                        )
                , div
                    [ class "skill-combobox"
                    , attribute "data-testid" selectTid
                    , title
                        (if slot.affixId /= Nothing then
                            I18n.uiStr ui.languageMode I18n.UiForgeClearBeforeReplaceHint

                         else
                            ""
                        )
                    ]
                    (let
                        isOccupied =
                            slot.affixId /= Nothing
                     in
                     [ button
                        [ type_ "button"
                        , classList [ ( "item-editor-input", True ), ( "skill-combobox-trigger", True ), ( "is-open", isOpen && not isOccupied ) ]
                        , attribute "data-testid" (selectTid ++ "-toggle")
                        , disabled isOccupied
                        , title
                            (if isOccupied then
                                I18n.uiStr ui.languageMode I18n.UiForgeClearBeforeReplaceHint

                             else
                                ""
                            )
                        , if isOccupied then
                            onClick NoOp

                          else
                            stopClick (ToggleItemEditorSkillDropdown selectTid)
                        ]
                        [ span [ class "skill-combobox-value" ] [ currentLabelNode ]
                        , span [ class "skill-combobox-arrow" ]
                            [ text
                                (if isOccupied then
                                    "🔒"

                                 else if isOpen then
                                    "▴"

                                 else
                                    "▾"
                                )
                            ]
                        ]
                     , if isOpen && not isOccupied then
                        div [ class "skill-combobox-popover", attribute "data-testid" (selectTid ++ "-popover"), stopClick NoOp ]
                            [ div [ class "skill-param-search-row" ]
                                [ input
                                    [ type_ "text"
                                    , class "item-editor-input skill-param-search-input"
                                    , attribute "data-testid" (selectTid ++ "-search")
                                    , placeholder (I18n.uiStr ui.languageMode I18n.UiForgeSearchAffixPlaceholder)
                                    , value query
                                    , onInput (SetItemEditorSkillSearch selectTid)
                                    ]
                                    []
                                , span [ class "skill-param-search-count" ]
                                    [ text (String.fromInt (List.length filtered) ++ "/" ++ String.fromInt (List.length candidates)) ]
                                ]
                            , div [ class "skill-combobox-list" ]
                                (if List.isEmpty filtered then
                                    [ div [ class "skill-combobox-empty" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeNoMatchingAffixes ] ]

                                 else
                                    List.map
                                        (\entry ->
                                            let
                                                alvlOk =
                                                    isAlvlEligible entry

                                                ( rank, total ) =
                                                    affixTierRank item affixCatalog entry

                                                suffixText =
                                                    (if List.length entry.statIds > 1 then
                                                        " [SET]"

                                                     else
                                                        ""
                                                    )
                                                        ++ " ("
                                                        ++ I18n.formatTierRank ui.languageMode rank total
                                                        ++ ") [aLvl "
                                                        ++ String.fromInt entry.level
                                                        ++ "] [Grp "
                                                        ++ String.fromInt entry.group
                                                        ++ "]"
                                                        ++ (if String.isEmpty entry.summary then
                                                                ""

                                                            else
                                                                " · " ++ entry.summary
                                                           )

                                                entryContent =
                                                    case I18n.resolvePair ui.languageMode ("affix:" ++ String.fromInt entry.id) entry.name entry.nameKo of
                                                        I18n.Translated s ->
                                                            text ("#" ++ String.fromInt entry.id ++ " " ++ s ++ suffixText)

                                                        I18n.OpaqueFallback _ as fb ->
                                                            span []
                                                                [ text ("#" ++ String.fromInt entry.id ++ " ")
                                                                , I18n.renderText fb
                                                                , text suffixText
                                                                ]
                                            in
                                            button
                                                [ type_ "button"
                                                , classList
                                                    [ ( "skill-combobox-option", True )
                                                    , ( "is-selected", slot.affixId == Just entry.id )
                                                    , ( "is-alvl-ok", alvlOk )
                                                    , ( "is-alvl-over", not alvlOk )
                                                    ]
                                                , attribute "data-testid" (selectTid ++ "-opt-" ++ String.fromInt entry.id)
                                                , title (I18n.formatAffixUsageTooltip ui.languageMode entry Nothing)
                                                , onClick (SetItemAffixSlot item.index slot.slotIndex (Just entry.id) (ForgeState.affixApplyEffects ui.forge))
                                                ]
                                                [ entryContent ]
                                        )
                                        (List.take 80 filtered)
                                )
                            ]

                      else
                        text ""
                     ]
                    )
                ]
                    ++ (let
                            sameFamilyTiers =
                                case assignedEntry of
                                    Just cur ->
                                        candidates
                                            |> List.filter
                                                (\e ->
                                                    if cur.group > 0 then
                                                        e.group == cur.group

                                                    else
                                                        e.statIds == cur.statIds
                                                )
                                            |> List.sortBy (\e -> ( e.level, e.id ))

                                    Nothing ->
                                        []

                            lowerTier =
                                assignedEntry
                                    |> Maybe.andThen
                                        (\cur ->
                                            sameFamilyTiers
                                                |> List.filter (\e -> e.level < cur.level || (e.level == cur.level && e.id < cur.id))
                                                |> List.reverse
                                                |> List.head
                                        )

                            higherTier =
                                assignedEntry
                                    |> Maybe.andThen
                                        (\cur ->
                                            sameFamilyTiers
                                                |> List.filter (\e -> e.level > cur.level || (e.level == cur.level && e.id > cur.id))
                                                |> List.head
                                        )

                            tierDesc hint target =
                                I18n.uiStr ui.languageMode hint
                                    ++ ": #"
                                    ++ String.fromInt target.id
                                    ++ " "
                                    ++ (I18n.resolvePair ui.languageMode ("affix:" ++ String.fromInt target.id) target.name target.nameKo |> I18n.textOf)
                                    ++ " [aLvl "
                                    ++ String.fromInt target.level
                                    ++ "]"
                                    ++ (if String.isEmpty target.summary then
                                            ""

                                        else
                                            " · " ++ target.summary
                                       )
                        in
                        [ button
                            [ type_ "button"
                            , class "mini-btn"
                            , attribute "data-testid" ("modal-affix-tier-down-" ++ String.fromInt slot.slotIndex)
                            , disabled (lowerTier == Nothing)
                            , title (Maybe.map (tierDesc I18n.UiForgeTierDownHint) lowerTier |> Maybe.withDefault (I18n.uiStr ui.languageMode I18n.UiForgeTierDownHint))
                            , stopClick
                                (case lowerTier of
                                    Just target ->
                                        SetItemAffixSlot item.index slot.slotIndex (Just target.id) False

                                    Nothing ->
                                        NoOp
                                )
                            ]
                            [ text "▼" ]
                        , button
                            [ type_ "button"
                            , class "mini-btn"
                            , attribute "data-testid" ("modal-affix-tier-up-" ++ String.fromInt slot.slotIndex)
                            , disabled (higherTier == Nothing)
                            , title (Maybe.map (tierDesc I18n.UiForgeTierUpHint) higherTier |> Maybe.withDefault (I18n.uiStr ui.languageMode I18n.UiForgeTierUpHint))
                            , stopClick
                                (case higherTier of
                                    Just target ->
                                        SetItemAffixSlot item.index slot.slotIndex (Just target.id) False

                                    Nothing ->
                                        NoOp
                                )
                            ]
                            [ text "▲" ]
                        ]
                       )
                    ++ [ button
                            [ type_ "button"
                            , class "mini-btn"
                            , attribute "data-testid" ("modal-affix-clear-" ++ String.fromInt slot.slotIndex)
                            , disabled (slot.affixId == Nothing)
                            , stopClick (SetItemAffixSlot item.index slot.slotIndex Nothing False)
                            ]
                            [ I18n.uiHtml ui.languageMode I18n.UiForgeClear ]
                       ]
                    )
                ]
                    ++ (if slot.missingOptions && slot.affixId /= Nothing then
                            [ div [ class "affix-slot-warning-row" ]
                                [ span
                                    [ class "item-editor-stat-id-badge"
                                    , attribute "data-testid" ("modal-affix-missing-" ++ String.fromInt slot.slotIndex)
                                    ]
                                    [ I18n.uiHtml ui.languageMode I18n.UiForgeAffixMissingOptions ]
                                , button
                                    [ type_ "button"
                                    , class "mini-btn"
                                    , attribute "data-testid" ("modal-affix-fill-" ++ String.fromInt slot.slotIndex)
                                    , stopClick (SetItemAffixSlot item.index slot.slotIndex slot.affixId True)
                                    ]
                                    [ I18n.uiHtml ui.languageMode I18n.UiForgeAffixFillOptions ]
                                ]
                            ]

                        else
                            []
                       )
                )

        applyEffects =
            ForgeState.affixApplyEffects ui.forge

        applyModeHintKey =
            if applyEffects then
                I18n.UiForgeApplyOptionsHint

            else
                I18n.UiForgeWithoutOptionsHint
    in
    div [ class "affix-editor-section", attribute "data-testid" "modal-affix-editor" ]
        ([ div [ class "item-editor-col-title" ]
            [ span [] [ I18n.uiHtml ui.languageMode I18n.UiForgeAffixSection ]
            , button
                [ type_ "button"
                , classList [ ( "mini-btn", True ), ( "is-active", legitOnly ) ]
                , attribute "data-testid" "modal-affix-legit-toggle"
                , onClick ToggleItemEditorAffixLegitOnly
                ]
                [ I18n.uiHtml ui.languageMode
                    (if legitOnly then
                        I18n.UiForgeAffixLegitBtn

                     else
                        I18n.UiForgeAffixFreeBtn
                    )
                ]
            , button
                [ type_ "button"
                , classList [ ( "mini-btn", True ), ( "is-active", applyEffects ) ]
                , attribute "data-testid" "modal-affix-apply-effects"
                , title (I18n.uiStr ui.languageMode applyModeHintKey)
                , onClick ToggleItemEditorAffixApplyEffects
                ]
                [ I18n.uiHtml ui.languageMode
                    (if applyEffects then
                        I18n.UiForgeApplyStats

                     else
                        I18n.UiForgeIdOnly
                    )
                ]
            ]
         , div
            [ class "meta-line affix-apply-mode-hint"
            , attribute "data-testid" "modal-affix-apply-effects-hint"
            ]
            [ I18n.uiHtml ui.languageMode applyModeHintKey ]
         ]
            ++ List.map renderSlot item.affixSlots
        )


viewUniqueEffectsEditor : UiState -> ItemCardView -> Html Msg
viewUniqueEffectsEditor ui item =
    let
        hasMissing =
            List.any (\eff -> eff.activeValue == Nothing) item.uniqueEffects

        versionBadge =
            Maybe.withDefault "d2r-v105" item.uniqueVersion

        renderEffectRow eff =
            let
                isActive =
                    eff.activeValue /= Nothing

                rangeLabel =
                    if eff.minValue == eff.maxValue then
                        "[" ++ String.fromInt eff.minValue ++ "]"

                    else
                        "[" ++ String.fromInt eff.minValue ++ ".." ++ String.fromInt eff.maxValue ++ "]"
            in
            div
                [ classList
                    [ ( "unique-effect-row", True )
                    , ( "is-removed", not isActive )
                    ]
                , attribute "data-testid" ("modal-unique-effect-" ++ String.fromInt eff.statId)
                ]
                [ div [ class "unique-effect-info" ]
                    [ span [ class "item-editor-stat-id-badge" ] [ text ("#" ++ String.fromInt eff.statId) ]
                    , span [ class "unique-effect-name" ]
                        [ I18n.renderPair ui.languageMode ("stat:" ++ String.fromInt eff.statId) eff.name eff.labelKo ]
                    , span [ class "meta-line" ] [ text rangeLabel ]
                    ]
                , div [ class "unique-effect-actions" ]
                    (case eff.activeValue of
                        Just v ->
                            [ span [ class "item-editor-stat-id-badge" ] [ text (String.fromInt v) ]
                            , button
                                [ type_ "button"
                                , class "mini-btn"
                                , attribute "data-testid" ("modal-unique-effect-clear-" ++ String.fromInt eff.statId)
                                , onClick (RemoveItemProperty item.index eff.statId)
                                ]
                                [ I18n.uiHtml ui.languageMode I18n.UiForgeUniqueClearBtn ]
                            ]

                        Nothing ->
                            [ span [ class "unique-effect-removed-badge" ]
                                [ I18n.uiHtml ui.languageMode I18n.UiForgeUniqueRemovedBadge ]
                            , button
                                [ type_ "button"
                                , class "mini-btn"
                                , attribute "data-testid" ("modal-unique-effect-restore-" ++ String.fromInt eff.statId)
                                , onClick (RestoreUniqueEffect item.index (Just eff.statId) (Just eff.param))
                                ]
                                [ I18n.uiHtml ui.languageMode I18n.UiForgeUniqueRestoreBtn ]
                            ]
                    )
                ]
    in
    div [ class "affix-editor-section", attribute "data-testid" "modal-unique-effects-editor" ]
        ([ div [ class "item-editor-col-title" ]
            [ span [] [ I18n.uiHtml ui.languageMode I18n.UiForgeUniqueEffectsTitle ]
            , div [ class "unique-effects-header-right" ]
                [ span [ class "unique-version-badge", attribute "data-testid" "modal-unique-version-badge" ]
                    [ text versionBadge ]
                , if hasMissing then
                    button
                        [ type_ "button"
                        , class "mini-btn"
                        , attribute "data-testid" "modal-unique-effect-restore-all"
                        , onClick (RestoreUniqueEffect item.index Nothing Nothing)
                        ]
                        [ I18n.uiHtml ui.languageMode I18n.UiForgeUniqueRestoreAllBtn ]

                  else
                    text ""
                ]
            ]
         ]
            ++ List.map renderEffectRow item.uniqueEffects
        )


type alias AffixMatchCandidate =
    { targetSlot : Maybe Int
    , entry : AffixCatalogEntryView
    , tierRank : Int
    , tierTotal : Int
    }


type alias AssignedAffixTierContext =
    { slotIndex : Int
    , entry : AffixCatalogEntryView
    , tierRank : Int
    , tierTotal : Int
    , lowerTier : Maybe AffixCatalogEntryView
    , higherTier : Maybe AffixCatalogEntryView
    , peers : List AffixCatalogEntryView
    }


findAssignedAffixTierContext : Bool -> ItemCardView -> List AffixCatalogEntryView -> Int -> Maybe AssignedAffixTierContext
findAssignedAffixTierContext legitOnly item affixCatalog statId =
    let
        isRareOrCrafted =
            item.quality == QualityRare || item.quality == QualityCrafted

        effectiveAlvl =
            if item.affixLevel > 0 then
                item.affixLevel

            else
                item.itemLevel

        isAlvlEligible entry =
            effectiveAlvl <= 0 || entry.level <= effectiveAlvl

        findAssigned slot =
            slot.affixId
                |> Maybe.andThen
                    (\aid ->
                        affixCatalog
                            |> List.filter (\e -> e.isPrefix == slot.isPrefix && e.id == aid && List.member statId e.statIds)
                            |> List.head
                            |> Maybe.map (\entry -> ( slot.slotIndex, entry ))
                    )
    in
    item.affixSlots
        |> List.filterMap findAssigned
        |> List.head
        |> Maybe.map
            (\( slotIndex, cur ) ->
                let
                    ( tierRank, tierTotal ) =
                        affixTierRank item affixCatalog cur

                    peers =
                        affixCatalog
                            |> List.filter
                                (\e ->
                                    (e.isPrefix == cur.isPrefix)
                                        && (not isRareOrCrafted || e.rare)
                                        && (not legitOnly || isAlvlEligible e)
                                        && (List.isEmpty e.includeTypes || List.any (\t -> List.member t item.itemTypes) e.includeTypes)
                                        && not (List.any (\t -> List.member t item.itemTypes) e.excludeTypes)
                                        && (if cur.group > 0 then
                                                e.group == cur.group

                                            else
                                                e.statIds == cur.statIds
                                           )
                                )
                            |> List.sortBy (\e -> ( e.level, e.id ))

                    lowerTier =
                        peers
                            |> List.filter (\e -> e.level < cur.level || (e.level == cur.level && e.id < cur.id))
                            |> List.reverse
                            |> List.head

                    higherTier =
                        peers
                            |> List.filter (\e -> e.level > cur.level || (e.level == cur.level && e.id > cur.id))
                            |> List.head
                in
                { slotIndex = slotIndex
                , entry = cur
                , tierRank = tierRank
                , tierTotal = tierTotal
                , lowerTier = lowerTier
                , higherTier = higherTier
                , peers = peers
                }
            )


affixTierRank : ItemCardView -> List AffixCatalogEntryView -> AffixCatalogEntryView -> ( Int, Int )
affixTierRank item affixCatalog entry =
    let
        isRareOrCrafted =
            item.quality == QualityRare || item.quality == QualityCrafted

        peers =
            affixCatalog
                |> List.filter
                    (\e ->
                        (e.isPrefix == entry.isPrefix)
                            && (not isRareOrCrafted || e.rare)
                            && (List.isEmpty e.includeTypes || List.any (\t -> List.member t item.itemTypes) e.includeTypes)
                            && not (List.any (\t -> List.member t item.itemTypes) e.excludeTypes)
                            && (if entry.group > 0 then
                                    e.group == entry.group

                                else
                                    e.statIds == entry.statIds
                               )
                    )
                |> List.sortBy (\e -> ( e.level, e.id ))

        total =
            max 1 (List.length peers)

        rank =
            peers
                |> List.indexedMap Tuple.pair
                |> List.filter (\( _, e ) -> e.id == entry.id)
                |> List.head
                |> Maybe.map (\( i, _ ) -> i + 1)
                |> Maybe.withDefault 1
    in
    ( rank, total )


findMatchingAffixesForStat : Bool -> ItemCardView -> List AffixCatalogEntryView -> Int -> List AffixMatchCandidate
findMatchingAffixesForStat legitOnly item affixCatalog statId =
    let
        isRareOrCrafted =
            item.quality == QualityRare || item.quality == QualityCrafted

        effectiveAlvl =
            if item.affixLevel > 0 then
                item.affixLevel

            else
                item.itemLevel

        isAlvlEligible entry =
            effectiveAlvl <= 0 || entry.level <= effectiveAlvl

        usedGroups isPrefix =
            item.affixSlots
                |> List.filter (\s -> s.isPrefix == isPrefix)
                |> List.filterMap
                    (\s ->
                        s.affixId
                            |> Maybe.andThen
                                (\aid ->
                                    affixCatalog
                                        |> List.filter (\e -> e.isPrefix == isPrefix && e.id == aid && e.group > 0)
                                        |> List.head
                                        |> Maybe.map .group
                                )
                    )

        isEligible entry =
            List.member statId entry.statIds
                && (not isRareOrCrafted || entry.rare)
                && (List.isEmpty entry.includeTypes || List.any (\t -> List.member t item.itemTypes) entry.includeTypes)
                && not (List.any (\t -> List.member t item.itemTypes) entry.excludeTypes)
                && (not legitOnly || isAlvlEligible entry)
                && (not isRareOrCrafted || entry.group <= 0 || not (List.member entry.group (usedGroups entry.isPrefix)))

        firstEmptySlot isPrefix =
            item.affixSlots
                |> List.filter (\s -> s.affixId == Nothing && s.isPrefix == isPrefix)
                |> List.head
    in
    affixCatalog
        |> List.filter isEligible
        |> List.filterMap
            (\entry ->
                firstEmptySlot entry.isPrefix
                    |> Maybe.map
                        (\slot ->
                            let
                                ( tierRank, tierTotal ) =
                                    affixTierRank item affixCatalog entry
                            in
                            { targetSlot = Just slot.slotIndex
                            , entry = entry
                            , tierRank = tierRank
                            , tierTotal = tierTotal
                            }
                        )
            )
        |> List.sortBy
            (\cand ->
                let
                    isExpansionEntry e =
                        case e.sourceVersion of
                            Just 0 ->
                                False

                            Just _ ->
                                True

                            Nothing ->
                                False

                    bucket =
                        (if isAlvlEligible cand.entry then
                            0

                         else
                            4
                        )
                            + (if List.length cand.entry.statIds <= 1 then
                                0

                               else
                                2
                              )
                            + (if isExpansionEntry cand.entry then
                                0

                               else
                                1
                              )
                in
                ( bucket
                , cand.entry.level
                , cand.entry.id
                )
            )


viewRareNameEditor : UiState -> List RareNameCatalogEntryView -> ItemCardView -> Html Msg
viewRareNameEditor ui rareNameCatalog item =
    let
        isRareOrCrafted =
            item.quality == QualityRare || item.quality == QualityCrafted
    in
    if not isRareOrCrafted || not item.isIdentified then
        text ""

    else
        let
            prefixes =
                List.filter .isPrefix rareNameCatalog

            suffixes =
                List.filter (not << .isPrefix) rareNameCatalog

            curName1 =
                item.rareName1
                    |> Maybe.withDefault (prefixes |> List.head |> Maybe.map .id |> Maybe.withDefault 0)

            curName2 =
                item.rareName2
                    |> Maybe.withDefault (suffixes |> List.head |> Maybe.map .id |> Maybe.withDefault 0)

            renderWordBox selectTid labelText currentId candidates onPick =
                let
                    isOpen =
                        ForgeState.openSkillDropdown ui.forge == Just selectTid

                    query =
                        ForgeState.skillSearchQuery selectTid ui.forge

                    trimmed =
                        String.toLower (String.trim query)

                    filtered =
                        if String.isEmpty trimmed then
                            candidates

                        else
                            List.filter
                                (\entry ->
                                    String.contains trimmed (String.toLower entry.nameEn)
                                        || String.contains trimmed (String.toLower entry.nameKo)
                                        || String.contains trimmed (String.fromInt entry.id)
                                )
                                candidates

                    currentNameNode =
                        candidates
                            |> List.filter (\e -> e.id == currentId)
                            |> List.head
                            |> Maybe.map
                                (\e ->
                                    I18n.renderPairWithPrefix ui.languageMode
                                        ("#" ++ String.fromInt e.id ++ " ")
                                        ("rare_name:" ++ String.fromInt e.id)
                                        e.nameEn
                                        e.nameKo
                                )
                            |> Maybe.withDefault (text ("#" ++ String.fromInt currentId))
                in
                div [ class "affix-slot-row", attribute "data-testid" (selectTid ++ "-row") ]
                    [ span [ class "affix-slot-label" ] [ text labelText ]
                    , div [ class "skill-combobox", attribute "data-testid" selectTid ]
                        [ button
                            [ type_ "button"
                            , classList [ ( "item-editor-input", True ), ( "skill-combobox-trigger", True ), ( "is-open", isOpen ) ]
                            , attribute "data-testid" (selectTid ++ "-toggle")
                            , onClick (ToggleItemEditorSkillDropdown selectTid)
                            ]
                            [ span [ class "skill-combobox-value" ] [ currentNameNode ]
                            , span [ class "skill-combobox-arrow" ]
                                [ text
                                    (if isOpen then
                                        "▴"

                                     else
                                        "▾"
                                    )
                                ]
                            ]
                        , if isOpen then
                            div [ class "skill-combobox-popover", attribute "data-testid" (selectTid ++ "-popover") ]
                                [ div [ class "skill-param-search-row" ]
                                        [ input
                                            [ type_ "text"
                                            , class "item-editor-input skill-param-search-input"
                                            , attribute "data-testid" (selectTid ++ "-search")
                                            , placeholder (I18n.uiStr ui.languageMode I18n.UiForgeSearchRareNamePlaceholder)
                                            , value query
                                            , onInput (SetItemEditorSkillSearch selectTid)
                                            ]
                                            []
                                        , span [ class "skill-param-search-count" ]
                                            [ text (String.fromInt (List.length filtered) ++ "/" ++ String.fromInt (List.length candidates)) ]
                                        ]
                                    , div [ class "skill-combobox-list" ]
                                        (if List.isEmpty filtered then
                                            [ div [ class "skill-combobox-empty" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeNoMatchingRareNames ] ]

                                         else
                                            List.map
                                                (\entry ->
                                                    button
                                                        [ type_ "button"
                                                        , classList
                                                            [ ( "skill-combobox-option", True )
                                                            , ( "is-selected", entry.id == currentId )
                                                            ]
                                                        , attribute "data-testid" (selectTid ++ "-opt-" ++ String.fromInt entry.id)
                                                        , onClick (onPick entry.id)
                                                        ]
                                                        [ I18n.renderPairWithPrefix ui.languageMode
                                                            ("#" ++ String.fromInt entry.id ++ " ")
                                                            ("rare_name:" ++ String.fromInt entry.id)
                                                            entry.nameEn
                                                            entry.nameKo
                                                        ]
                                                )
                                                (List.take 80 filtered)
                                        )
                                    ]

                              else
                                text ""
                            ]
                        ]
        in
        div [ class "affix-editor-section", attribute "data-testid" "modal-rare-name-editor" ]
            [ div [ class "item-editor-col-title" ]
                [ span [] [ I18n.uiHtml ui.languageMode I18n.UiForgeRareNameTitle ] ]
            , renderWordBox "modal-rare-name-1" (I18n.uiStr ui.languageMode I18n.UiForgePrefix) curName1 prefixes (\newId -> SetItemRareName item.index newId curName2)
            , renderWordBox "modal-rare-name-2" (I18n.uiStr ui.languageMode I18n.UiForgeSuffix) curName2 suffixes (\newId -> SetItemRareName item.index curName1 newId)
            ]



