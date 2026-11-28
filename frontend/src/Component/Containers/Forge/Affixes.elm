module Component.Containers.Forge.Affixes exposing (findMatchingAffixForStat, viewAffixSlotsEditor, viewRareNameEditor)

import Component.Containers.Shared exposing (..)
import Domain.FocusedInput as FocusedInput exposing (InputTarget(..))
import Domain.I18n as I18n
import Domain.ItemForge as ItemForge exposing (PropertyKind(..))
import Generated.Protocol exposing (AffixCatalogEntryView, CharacterSchemaView, CharacterStatsView, ContainerCountsView, ContainerKind(..), ItemAffixSlotView, ItemCardView, ItemQualityKind(..), MercSummaryView, PackedSkillSpecView, ParamCatalogView, ParamOptionView, RareNameCatalogEntryView, SessionView, SetBonusView, ShopCatalogItemView, SocketedItemView, StatCatalogEntryView, StatParamKind(..))
import Html exposing (Html, button, div, h2, h3, img, input, li, option, section, select, span, text, ul)
import Html.Attributes exposing (alt, attribute, checked, class, classList, disabled, id, placeholder, readonly, selected, src, style, title, type_, value)
import Html.Events exposing (custom, on, onBlur, onClick, onFocus, onInput, onMouseEnter, onMouseLeave)
import Json.Decode as Decode
import State.ItemForge as ForgeState exposing (ModalNotice(..), UnidentifyConfirmMode(..))
import State.UiState as UiState exposing (StashTab(..), UiState)
import Update exposing (Msg(..))


viewAffixSlotsEditor : UiState -> List AffixCatalogEntryView -> ItemCardView -> Html Msg
viewAffixSlotsEditor ui affixCatalog item =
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

        eligibleForSlot isPrefix =
            List.filter
                (\entry ->
                    (entry.isPrefix == isPrefix)
                        && (not isRareOrCrafted || entry.rare)
                        && (List.isEmpty entry.includeTypes || List.any (\t -> List.member t item.itemTypes) entry.includeTypes)
                        && not (List.any (\t -> List.member t item.itemTypes) entry.excludeTypes)
                )
                affixCatalog

        slotLabel slot =
            let
                base =
                    if slot.isPrefix then
                        "Prefix"

                    else
                        "Suffix"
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

                currentLabel =
                    case slot.affixId of
                        Just aid ->
                            "#" ++ String.fromInt aid ++ " " ++ Maybe.withDefault "Affix" slot.affixName

                        Nothing ->
                            "None (Empty)"
            in
            div [ class "affix-slot-group" ]
                ([ div [ class "affix-slot-row", attribute "data-testid" ("modal-affix-row-" ++ String.fromInt slot.slotIndex) ]
                    [ span [ class "affix-slot-label-wrap" ]
                        ([ span [ class "affix-slot-label" ] [ text (slotLabel slot) ] ]
                            ++ (case outOfAlvlEntry of
                                    Just e ->
                                        let
                                            explainText =
                                                "⚠️ '"
                                                    ++ e.name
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
                , div [ class "skill-combobox", attribute "data-testid" selectTid ]
                    [ button
                        [ type_ "button"
                        , classList [ ( "item-editor-input", True ), ( "skill-combobox-trigger", True ), ( "is-open", isOpen ) ]
                        , attribute "data-testid" (selectTid ++ "-toggle")
                        , onClick (ToggleItemEditorSkillDropdown selectTid)
                        ]
                        [ span [ class "skill-combobox-value" ] [ text currentLabel ]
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
                                    , placeholder "🔍 Search prefix/suffix (name, #id, stat)..."
                                    , value query
                                    , onInput (SetItemEditorSkillSearch selectTid)
                                    ]
                                    []
                                , span [ class "skill-param-search-count" ]
                                    [ text (String.fromInt (List.length filtered) ++ "/" ++ String.fromInt (List.length candidates)) ]
                                ]
                            , div [ class "skill-combobox-list" ]
                                (if List.isEmpty filtered then
                                    [ div [ class "skill-combobox-empty" ] [ text "No matching affixes." ] ]

                                 else
                                    List.map
                                        (\entry ->
                                            let
                                                alvlOk =
                                                    isAlvlEligible entry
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
                                                , onClick (SetItemAffixSlot item.index slot.slotIndex (Just entry.id) (ForgeState.affixApplyEffects ui.forge))
                                                ]
                                                [ text
                                                    ("#"
                                                        ++ String.fromInt entry.id
                                                        ++ " "
                                                        ++ entry.name
                                                        ++ " [aLvl "
                                                        ++ String.fromInt entry.level
                                                        ++ "]"
                                                        ++ (if String.isEmpty entry.summary then
                                                                ""

                                                            else
                                                                " · " ++ entry.summary
                                                           )
                                                    )
                                                ]
                                        )
                                        (List.take 80 filtered)
                                )
                            ]

                      else
                        text ""
                    ]
                , button
                    [ type_ "button"
                    , class "mini-btn"
                    , attribute "data-testid" ("modal-affix-clear-" ++ String.fromInt slot.slotIndex)
                    , disabled (slot.affixId == Nothing)
                    , onClick (SetItemAffixSlot item.index slot.slotIndex Nothing False)
                    ]
                    [ text "Clear" ]
                ]
                ]
                    ++ (if slot.missingOptions && slot.affixId /= Nothing then
                            [ div [ class "affix-slot-warning-row" ]
                                [ span
                                    [ class "item-editor-stat-id-badge"
                                    , attribute "data-testid" ("modal-affix-missing-" ++ String.fromInt slot.slotIndex)
                                    ]
                                    [ text "⚠️ 옵션 없음" ]
                                , button
                                    [ type_ "button"
                                    , class "mini-btn"
                                    , attribute "data-testid" ("modal-affix-fill-" ++ String.fromInt slot.slotIndex)
                                    , onClick (SetItemAffixSlot item.index slot.slotIndex slot.affixId True)
                                    ]
                                    [ text "옵션 채우기" ]
                                ]
                            ]

                        else
                            []
                       )
                )
    in
    div [ class "affix-editor-section", attribute "data-testid" "modal-affix-editor" ]
        ([ div [ class "item-editor-col-title" ]
            [ span [] [ text "Prefixes & Suffixes" ]
            , button
                [ type_ "button"
                , class "mini-btn"
                , attribute "data-testid" "modal-affix-apply-effects"
                , onClick ToggleItemEditorAffixApplyEffects
                ]
                [ text
                    (if (ForgeState.affixApplyEffects ui.forge) then
                        "☑ Apply stats"

                     else
                        "☐ ID only"
                    )
                ]
            ]
         ]
            ++ List.map renderSlot item.affixSlots
        )


findMatchingAffixForStat : ItemCardView -> List AffixCatalogEntryView -> Int -> Maybe ( Int, AffixCatalogEntryView )
findMatchingAffixForStat item affixCatalog statId =
    let
        isRareOrCrafted =
            item.quality == QualityRare || item.quality == QualityCrafted

        isEligible entry =
            List.member statId entry.statIds
                && (not isRareOrCrafted || entry.rare)
                && (List.isEmpty entry.includeTypes || List.any (\t -> List.member t item.itemTypes) entry.includeTypes)
                && not (List.any (\t -> List.member t item.itemTypes) entry.excludeTypes)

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
                    |> Maybe.map (\slot -> ( slot.slotIndex, entry ))
            )
        |> List.head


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
                                        , placeholder "🔍 Search rare name (EN/KO/#id)..."
                                        , value query
                                        , onInput (SetItemEditorSkillSearch selectTid)
                                        ]
                                        []
                                    , span [ class "skill-param-search-count" ]
                                        [ text (String.fromInt (List.length filtered) ++ "/" ++ String.fromInt (List.length candidates)) ]
                                    ]
                                , div [ class "skill-combobox-list" ]
                                    (if List.isEmpty filtered then
                                        [ div [ class "skill-combobox-empty" ] [ text "No matching rare names." ] ]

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
                [ span [] [ text "Rare Name (Word 1 + Word 2)" ] ]
            , renderWordBox "modal-rare-name-1" "Prefix" curName1 prefixes (\newId -> SetItemRareName item.index newId curName2)
            , renderWordBox "modal-rare-name-2" "Suffix" curName2 suffixes (\newId -> SetItemRareName item.index curName1 newId)
            ]



