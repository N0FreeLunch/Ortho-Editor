module Component.Containers.ForgeModal exposing (viewItemEditorModal)

import Component.Containers.Shared exposing (..)
import Domain.FocusedInput as FocusedInput exposing (InputTarget(..))
import Domain.ItemForge as ItemForge
import Generated.Protocol exposing (AffixCatalogEntryView, CharacterSchemaView, CharacterStatsView, ContainerCountsView, ContainerKind(..), ItemAffixSlotView, ItemCardView, ItemQualityKind(..), MercSummaryView, PackedSkillSpecView, ParamCatalogView, ParamOptionView, RareNameCatalogEntryView, SessionView, SetBonusView, ShopCatalogItemView, SocketedItemView, StatCatalogEntryView, StatParamKind(..))
import Html exposing (Html, button, div, h2, h3, img, input, li, option, section, select, span, text, ul)
import Html.Attributes exposing (alt, attribute, checked, class, classList, disabled, id, placeholder, readonly, selected, src, style, title, type_, value)
import Html.Events exposing (custom, on, onBlur, onClick, onFocus, onInput, onMouseEnter, onMouseLeave)
import Json.Decode as Decode
import State.ItemForge as ForgeState exposing (ModalNotice(..), UnidentifyConfirmMode(..))
import State.UiState as UiState exposing (ItemMenuState(..), StashTab(..), UiState)
import Update exposing (Msg(..))


viewItemEditorModal : UiState -> SessionView -> Html Msg
viewItemEditorModal ui session =
    case ForgeState.modalIndex ui.forge of
        Nothing ->
            text ""

        Just targetIdx ->
            let
                draftItem =
                    session.activeItemDraft
                        |> Maybe.andThen
                            (\d ->
                                if d.itemIndex == targetIdx then
                                    Just d.card

                                else
                                    Nothing
                            )

                resolvedItem =
                    case draftItem of
                        Just dCard ->
                            Just dCard

                        Nothing ->
                            (session.items ++ session.mercItems ++ session.mercReplacedItems)
                                |> List.filter (\it -> it.index == targetIdx)
                                |> List.head
            in
            case resolvedItem of
                Nothing ->
                    text ""

                Just item ->
                    let
                        isDraftDirty =
                            session.activeItemDraft
                                |> Maybe.map (\d -> d.itemIndex == targetIdx && d.dirty)
                                |> Maybe.withDefault False

                        canDraftUndo =
                            session.activeItemDraft
                                |> Maybe.map (\d -> d.itemIndex == targetIdx && d.canUndo)
                                |> Maybe.withDefault False

                        canDraftRedo =
                            session.activeItemDraft
                                |> Maybe.map (\d -> d.itemIndex == targetIdx && d.canRedo)
                                |> Maybe.withDefault False

                        queryLower =
                            String.trim (String.toLower (ForgeState.search ui.forge))

                        existingStatIds =
                            List.map .statId item.detailedProperties

                        filteredCatalog : List StatCatalogEntryView
                        filteredCatalog =
                            session.statCatalog
                                |> List.filter
                                    (\s ->
                                        not (List.member s.statId existingStatIds)
                                            && (String.isEmpty queryLower
                                                    || String.contains queryLower (String.toLower s.name)
                                                    || String.contains queryLower (String.fromInt s.statId)
                                                    || String.contains queryLower ("#" ++ String.fromInt s.statId)
                                               )
                                    )

                        selectedInjectStat : Maybe StatCatalogEntryView
                        selectedInjectStat =
                            ForgeState.injectStatId ui.forge
                                |> Maybe.andThen
                                    (\sid ->
                                        session.statCatalog
                                            |> List.filter (\s -> s.statId == sid)
                                            |> List.head
                                    )

                        stopPropClick =
                            custom "click" (Decode.succeed { message = CloseItemMenu, stopPropagation = True, preventDefault = False })
                    in
                    div
                        [ class "item-editor-backdrop"
                        , id "item-editor-modal"
                        , attribute "data-testid" "item-editor-modal"
                        , onClick CloseItemEditorModal
                        ]
                        [ div [ class "item-editor-dialog", stopPropClick ]
                            [ div [ class "item-editor-header" ]
                                [ div [ class "item-editor-title" ]
                                    [ span [] [ text "⚒️" ]
                                    , span [] [ text ("Item Forge Studio · " ++ item.nameEn) ]
                                    ]
                                , button
                                    [ class "item-editor-close-btn"
                                    , attribute "data-testid" "item-editor-close-btn"
                                    , title "Close (Esc)"
                                    , onClick CloseItemEditorModal
                                    ]
                                    [ text "✕" ]
                                ]
                            , div [ class "item-editor-preview-bar" ]
                                [ div [ class "item-editor-preview-img-box" ]
                                    [ case item.imageUrl of
                                        Just url ->
                                            img [ src url, alt item.nameEn ] []

                                        Nothing ->
                                            span [ class "meta-line" ] [ text item.code ]
                                    ]
                                , div [ class "item-editor-preview-meta" ]
                                    [ div [ class "item-editor-preview-row1" ]
                                        [ span [ class ("item-editor-preview-name " ++ qualityClass item.quality) ] [ text item.nameEn ]
                                        , span [ class "item-editor-preview-pill" ] [ text (UiState.qualityLabel item.quality) ]
                                        , span [ class "item-editor-preview-sub" ] [ text ("iLvl: " ++ String.fromInt item.itemLevel) ]
                                        , span [ class "item-editor-preview-sub" ] [ text (UiState.containerLabel item.container) ]
                                        ]
                                    , div [ class "item-editor-preview-summary-line" ]
                                        [ text (String.join " · " (List.take 4 item.properties)) ]
                                    ]
                                ]
                            , div [ class "item-editor-body" ]
                                [ div [ class "item-editor-col item-editor-col-1" ]
                                    [ div [ class "item-editor-col-title" ]
                                        [ span [] [ text "Base Stats & Flags" ]
                                        , span [ class "meta-line" ] [ text "COL 1" ]
                                        ]
                                    , div [ class "item-editor-field-row" ]
                                        [ span [ class "item-editor-field-label" ] [ text "Ethereal" ]
                                        , button
                                            [ class "mini-btn"
                                            , attribute "data-testid" "modal-ethereal-toggle"
                                            , onClick (MutateItemBase item.index Nothing Nothing Nothing Nothing (Just (not item.isEthereal)))
                                            ]
                                            [ text
                                                (if item.isEthereal then
                                                    "Yes (Toggle)"

                                                 else
                                                    "No (Toggle)"
                                                )
                                            ]
                                        ]
                                    , div [ class "item-editor-field-row" ]
                                        [ span [ class "item-editor-field-label" ] [ text "Identified" ]
                                        , if item.isIdentified then
                                            div [ class "identified-mode-group" ]
                                                [ span [ class "item-editor-stat-id-badge", attribute "data-testid" "modal-identified-status" ] [ text "Yes" ]
                                                , button
                                                    [ type_ "button"
                                                    , class "mini-btn"
                                                    , attribute "data-testid" "modal-unidentify-lossless-btn"
                                                    , title "Convert to Unidentified while keeping item stats (Editor mode)"
                                                    , onClick (OpenUnidentifyConfirm item.index UnidentifyLossless)
                                                    ]
                                                    [ text "Lossless" ]
                                                , button
                                                    [ type_ "button"
                                                    , class "mini-btn"
                                                    , attribute "data-testid" "modal-unidentify-lossy-btn"
                                                    , title "Convert to Unidentified following game domain rules"
                                                    , onClick (OpenUnidentifyConfirm item.index UnidentifyLossy)
                                                    ]
                                                    [ text "Lossy" ]
                                                ]

                                          else
                                            div [ class "identified-mode-group" ]
                                                [ span [ class "item-editor-stat-id-badge", attribute "data-testid" "modal-identified-status" ] [ text "No" ]
                                                , button
                                                    [ type_ "button"
                                                    , class "mini-btn"
                                                    , attribute "data-testid" "modal-identified-toggle"
                                                    , onClick (SetItemIdentified item.index True False)
                                                    ]
                                                    [ text "Identify (Yes)" ]
                                                ]
                                        ]
                                    , case item.defense of
                                        Just def ->
                                            div [ class "item-editor-field-row" ]
                                                [ span [ class "item-editor-field-label" ] [ text "Defense" ]
                                                , div [ class "stepper-stack" ]
                                                    [ viewInlineIntInput ui "item-editor-input item-editor-prop-num" ("item_def:" ++ String.fromInt item.index) def "modal-defense-input"
                                                    , div [ class "stepper-btn-row" ]
                                                        [ button [ class "mini-btn", onClick (MutateItemBase item.index (Just (def - 1)) Nothing Nothing Nothing Nothing) ] [ text "-1" ]
                                                        , button [ class "mini-btn", onClick (MutateItemBase item.index (Just (def + 1)) Nothing Nothing Nothing Nothing) ] [ text "+1" ]
                                                        , button [ class "mini-btn", onClick (MutateItemBase item.index (Just (def - 10)) Nothing Nothing Nothing Nothing) ] [ text "-10" ]
                                                        , button [ class "mini-btn", onClick (MutateItemBase item.index (Just (def + 10)) Nothing Nothing Nothing Nothing) ] [ text "+10" ]
                                                        ]
                                                    ]
                                                ]

                                        Nothing ->
                                            text ""
                                    , case ( item.currentDurability, item.maxDurability ) of
                                        ( Just cur, Just mx ) ->
                                            div [ class "item-editor-field-row" ]
                                                [ span [ class "item-editor-field-label" ] [ text "Durability" ]
                                                , div [ class "row-actions" ]
                                                    [ button [ class "mini-btn", onClick (MutateItemBase item.index Nothing (Just mx) Nothing Nothing Nothing) ] [ text "Repair" ]
                                                    , viewInlineIntInput ui "item-editor-input item-editor-prop-num" ("item_dur:" ++ String.fromInt item.index) cur "modal-durability-input"
                                                    , span [ class "meta-line" ] [ text ("/ " ++ String.fromInt mx) ]
                                                    ]
                                                ]

                                        _ ->
                                            text ""
                                    , case item.quantity of
                                        Just qty ->
                                            div [ class "item-editor-field-row" ]
                                                [ span [ class "item-editor-field-label" ] [ text "Quantity" ]
                                                , div [ class "stepper-stack" ]
                                                    [ viewInlineIntInput ui "item-editor-input item-editor-prop-num" ("item_qty:" ++ String.fromInt item.index) qty "modal-quantity-input"
                                                    , div [ class "stepper-btn-row" ]
                                                        [ button [ class "mini-btn", onClick (MutateItemBase item.index Nothing Nothing Nothing (Just (qty - 1)) Nothing) ] [ text "-1" ]
                                                        , button [ class "mini-btn", onClick (MutateItemBase item.index Nothing Nothing Nothing (Just (qty + 1)) Nothing) ] [ text "+1" ]
                                                        , button [ class "mini-btn", onClick (MutateItemBase item.index Nothing Nothing Nothing (Just (qty - 10)) Nothing) ] [ text "-10" ]
                                                        , button [ class "mini-btn", onClick (MutateItemBase item.index Nothing Nothing Nothing (Just (qty + 10)) Nothing) ] [ text "+10" ]
                                                        ]
                                                    ]
                                                ]

                                        Nothing ->
                                            text ""
                                    , div [ class "item-editor-field-row" ]
                                        [ span [ class "item-editor-field-label" ] [ text "Item Code" ]
                                        , input [ class "item-editor-input", value item.code, readonly True, disabled True ] []
                                        ]
                                    , if item.maxSockets > 0 then
                                        let
                                            runeCatalog =
                                                List.map (\r -> ( r.code, r.label )) session.runeCatalog

                                            selectTid =
                                                "modal-socket-rune-select"

                                            isOpen =
                                                ForgeState.openSkillDropdown ui.forge == Just selectTid

                                            selectedLabel =
                                                runeCatalog
                                                    |> List.filter (\( code, _ ) -> code == (ForgeState.socketRuneCode ui.forge))
                                                    |> List.head
                                                    |> Maybe.map Tuple.second
                                                    |> Maybe.withDefault (ForgeState.socketRuneCode ui.forge)

                                            query =
                                                ForgeState.skillSearchQuery selectTid ui.forge

                                            trimmed =
                                                String.toLower (String.trim query)

                                            filteredRunes =
                                                if String.isEmpty trimmed then
                                                    runeCatalog

                                                else
                                                    List.filter
                                                        (\( code, label ) ->
                                                            String.contains trimmed (String.toLower label)
                                                                || String.contains trimmed (String.toLower code)
                                                        )
                                                        runeCatalog
                                        in
                                        div [ class "socket-editor-controls", attribute "data-testid" "modal-socket-editor" ]
                                            [ div [ class "item-editor-field-row" ]
                                                [ span [ class "item-editor-field-label" ] [ text ("Sockets (" ++ String.fromInt item.socketCount ++ "/" ++ String.fromInt item.maxSockets ++ ")") ]
                                                , div [ class "stepper-btn-row" ]
                                                    [ button
                                                        [ class "mini-btn"
                                                        , attribute "data-testid" "modal-sockets-dec"
                                                        , onClick (SetItemSockets item.index (max 0 (item.socketCount - 1)))
                                                        ]
                                                        [ text "-1" ]
                                                    , button
                                                        [ class "mini-btn"
                                                        , attribute "data-testid" "modal-sockets-inc"
                                                        , onClick (SetItemSockets item.index (min item.maxSockets (item.socketCount + 1)))
                                                        ]
                                                        [ text "+1" ]
                                                    ]
                                                ]
                                            , div [ class "row-actions" ]
                                                [ div [ class "skill-combobox", attribute "data-testid" selectTid ]
                                                    [ button
                                                        [ type_ "button"
                                                        , classList [ ( "item-editor-input", True ), ( "skill-combobox-trigger", True ), ( "is-open", isOpen ) ]
                                                        , attribute "data-testid" (selectTid ++ "-toggle")
                                                        , onClick (ToggleItemEditorSkillDropdown selectTid)
                                                        ]
                                                        [ span [ class "skill-combobox-value" ] [ text selectedLabel ]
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
                                                                    , placeholder "🔍 Search rune (R08 / Ral)..."
                                                                    , value query
                                                                    , onInput (SetItemEditorSkillSearch selectTid)
                                                                    ]
                                                                    []
                                                                , span [ class "skill-param-search-count" ]
                                                                    [ text (String.fromInt (List.length filteredRunes) ++ "/" ++ String.fromInt (List.length runeCatalog)) ]
                                                                ]
                                                            , div [ class "skill-combobox-list" ]
                                                                (if List.isEmpty filteredRunes then
                                                                    [ div [ class "skill-combobox-empty" ] [ text "No matching runes." ] ]

                                                                 else
                                                                    List.map
                                                                        (\( code, label ) ->
                                                                            button
                                                                                [ type_ "button"
                                                                                , classList
                                                                                    [ ( "skill-combobox-option", True )
                                                                                    , ( "is-selected", code == (ForgeState.socketRuneCode ui.forge) )
                                                                                    ]
                                                                                , attribute "data-testid" (selectTid ++ "-opt-" ++ code)
                                                                                , onClick (SetItemEditorSocketRuneCode code)
                                                                                ]
                                                                                [ text label ]
                                                                        )
                                                                        filteredRunes
                                                                )
                                                            ]

                                                      else
                                                        text ""
                                                    ]
                                                , button
                                                    [ class "mini-btn"
                                                    , attribute "data-testid" "modal-insert-rune-btn"
                                                    , onClick (InsertSocketedRune item.index (ForgeState.socketRuneCode ui.forge))
                                                    ]
                                                    [ text "Socket Rune" ]
                                                , button
                                                    [ class "mini-btn"
                                                    , attribute "data-testid" "modal-clear-sockets-btn"
                                                    , onClick (ClearSocketedItems item.index)
                                                    ]
                                                    [ text "Clear Sockets" ]
                                                ]
                                            ]

                                      else
                                        text ""
                                    , viewSocketedItemsSection item
                                    , viewRareNameEditor ui session.rareNameCatalog item
                                    ]
                                , div [ class "item-editor-col item-editor-col-2" ]
                                    ([ if List.isEmpty item.affixSlots then
                                        text ""

                                       else
                                        viewAffixSlotsEditor ui session.affixCatalog item
                                     , div [ class "item-editor-col-title" ]
                                        [ span [] [ text ("Existing Properties (" ++ String.fromInt (List.length item.detailedProperties) ++ ")") ]
                                        , span [ class "meta-line" ] [ text "COL 2" ]
                                        ]
                                     , if item.isIdentified then
                                        text ""

                                       else
                                        div [ class "unidentified-notice", attribute "data-testid" "modal-unidentified-notice" ]
                                            [ text "Unidentified V3 items cannot modify stats, properties, or sockets until identified." ]
                                     ]
                                        ++ (if List.isEmpty item.detailedProperties then
                                                [ div [ class "meta-line" ] [ text "No editable properties on this item." ] ]

                                            else
                                                [ div []
                                                    (List.map
                                                        (\prop ->
                                                            div [ class "item-editor-prop-row", attribute "data-testid" ("modal-prop-row-" ++ String.fromInt prop.statId) ]
                                                                ([ div [ class "item-editor-prop-header" ]
                                                                    [ div [ class "item-editor-prop-title" ]
                                                                        ([ span [ class "item-editor-stat-id-badge" ] [ text ("#" ++ String.fromInt prop.statId) ]
                                                                         , span [] [ text prop.name ]
                                                                         , if prop.param /= 0 then
                                                                             span [ class "item-editor-stat-id-badge" ] [ text ("p:" ++ String.fromInt prop.param) ]

                                                                           else
                                                                             text ""
                                                                         ]
                                                                            ++ (case prop.affixSource of
                                                                                    Just src ->
                                                                                        [ span
                                                                                            [ class "item-editor-stat-id-badge"
                                                                                            , attribute "data-testid" ("modal-prop-origin-" ++ String.fromInt prop.statId)
                                                                                            ]
                                                                                            [ text ("🏷️ " ++ src) ]
                                                                                        ]

                                                                                    Nothing ->
                                                                                        if List.isEmpty item.affixSlots then
                                                                                            []

                                                                                        else
                                                                                            let
                                                                                                maybeAttach =
                                                                                                    findMatchingAffixForStat item session.affixCatalog prop.statId
                                                                                            in
                                                                                            [ span
                                                                                                [ class "item-editor-stat-id-badge"
                                                                                                , attribute "data-testid" ("modal-prop-origin-" ++ String.fromInt prop.statId)
                                                                                                ]
                                                                                                [ text "✨ Custom" ]
                                                                                            ]
                                                                                                ++ (case maybeAttach of
                                                                                                        Just ( emptySlotIdx, matchEntry ) ->
                                                                                                            [ button
                                                                                                                [ type_ "button"
                                                                                                                , class "mini-btn"
                                                                                                                , attribute "data-testid" ("modal-prop-attach-affix-" ++ String.fromInt prop.statId)
                                                                                                                , title "Attach matching affix to empty slot without overwriting value"
                                                                                                                , onClick (SetItemAffixSlot item.index emptySlotIdx (Just matchEntry.id) False)
                                                                                                                ]
                                                                                                                [ text ("+ #" ++ String.fromInt matchEntry.id ++ " " ++ matchEntry.name) ]
                                                                                                            ]

                                                                                                        Nothing ->
                                                                                                            []
                                                                                                   )
                                                                               )
                                                                        )
                                                                    , button
                                                                        [ class "item-editor-prop-delete-btn"
                                                                        , attribute "data-testid" ("modal-remove-prop-" ++ String.fromInt prop.statId)
                                                                        , title "Remove property"
                                                                        , onClick (RemoveItemProperty item.index prop.statId)
                                                                        ]
                                                                        [ text "🗑️" ]
                                                                    ]
                                                                 ]
                                                                    ++ (if prop.statId == 107 then
                                                                            [ div [ class "item-editor-prop-controls", attribute "data-testid" ("modal-single-skill-" ++ String.fromInt prop.param) ]
                                                                                [ div [ class "stepper-stack" ]
                                                                                    [ div [ class "stepper-input-row" ]
                                                                                        [ viewInlineIntInput ui
                                                                                            "item-editor-input item-editor-prop-num"
                                                                                            ("single_skill:" ++ String.fromInt item.index ++ ":" ++ String.fromInt prop.param)
                                                                                            prop.value
                                                                                            ("modal-single-skill-input-" ++ String.fromInt prop.param)
                                                                                        , span [ class "item-editor-param-label" ] [ text (Maybe.withDefault ("Skill #" ++ String.fromInt prop.param) prop.paramPreview ++ " (1..7)") ]
                                                                                        ]
                                                                                    , div [ class "stepper-btn-row" ]
                                                                                        [ button [ class "mini-btn", onClick (SetItemSingleSkillBonus item.index prop.param (max 1 (prop.value - 1))) ] [ text "-1" ]
                                                                                        , button [ class "mini-btn", onClick (SetItemSingleSkillBonus item.index prop.param (min 7 (prop.value + 1))) ] [ text "+1" ]
                                                                                        ]
                                                                                    ]
                                                                                ]
                                                                            ]

                                                                        else
                                                                            case ( prop.statId == 204, ( prop.chargeSkillId, prop.chargeLevel ), ( prop.chargeCurrent, prop.chargeMax ) ) of
                                                                                ( True, ( Just skillId, Just lvl ), ( Just cur, Just maxC ) ) ->
                                                                                    [ div [ class "item-editor-prop-controls", attribute "data-testid" ("modal-charge-row-" ++ String.fromInt skillId) ]
                                                                                        [ div [ class "stepper-stack" ]
                                                                                            [ div [ class "stepper-input-row" ]
                                                                                                [ viewInlineIntInput ui
                                                                                                    "item-editor-input item-editor-prop-num"
                                                                                                    ("skill_charges:" ++ String.fromInt item.index ++ ":" ++ String.fromInt skillId ++ ":" ++ String.fromInt lvl)
                                                                                                    cur
                                                                                                    ("modal-charge-input-" ++ String.fromInt skillId)
                                                                                                , span [ class "item-editor-param-label" ] [ text ("/ " ++ String.fromInt maxC ++ " charges (Lv." ++ String.fromInt lvl ++ ")") ]
                                                                                                ]
                                                                                            , div [ class "stepper-btn-row" ]
                                                                                                [ button [ class "mini-btn", onClick (SetItemSkillCharges item.index skillId lvl (max 0 (cur - 1))) ] [ text "-1" ]
                                                                                                , button [ class "mini-btn", onClick (SetItemSkillCharges item.index skillId lvl (min maxC (cur + 1))) ] [ text "+1" ]
                                                                                                ]
                                                                                            ]
                                                                                        ]
                                                                                    ]

                                                                                _ ->
                                                                                    let
                                                                                        ( effMin, effMax, isAffixClamped ) =
                                                                                            if prop.affixRangeStrict then
                                                                                                case ( prop.affixMinValue, prop.affixMaxValue ) of
                                                                                                    ( Just aMin, Just aMax ) ->
                                                                                                        ( aMin, aMax, True )

                                                                                                    _ ->
                                                                                                        ( prop.minValue, prop.maxValue, False )

                                                                                            else
                                                                                                ( prop.minValue, prop.maxValue, False )
                                                                                    in
                                                                                    [ div [ class "item-editor-prop-controls" ]
                                                                                        [ div [ class "stepper-stack" ]
                                                                                            [ div [ class "stepper-input-row" ]
                                                                                                ([ viewInlineIntInput ui
                                                                                                    "item-editor-input item-editor-prop-num"
                                                                                                    ("item_prop:" ++ String.fromInt item.index ++ ":" ++ String.fromInt prop.statId)
                                                                                                    prop.value
                                                                                                    ("modal-prop-input-" ++ String.fromInt prop.statId)
                                                                                                 , span [ class "item-editor-param-label" ]
                                                                                                    [ text
                                                                                                        (prop.valueLabel
                                                                                                            ++ " ("
                                                                                                            ++ String.fromInt effMin
                                                                                                            ++ ".."
                                                                                                            ++ String.fromInt effMax
                                                                                                            ++ (if isAffixClamped then
                                                                                                                    " · Affix"

                                                                                                                else
                                                                                                                    ""
                                                                                                               )
                                                                                                            ++ ")"
                                                                                                        )
                                                                                                    ]
                                                                                                 ]
                                                                                                    ++ (case ( prop.affixMinValue, prop.affixMaxValue ) of
                                                                                                            ( Just _, Just _ ) ->
                                                                                                                [ button
                                                                                                                    [ type_ "button"
                                                                                                                    , class "mini-btn"
                                                                                                                    , attribute "data-testid" ("modal-prop-affix-range-toggle-" ++ String.fromInt prop.statId)
                                                                                                                    , title
                                                                                                                        (if prop.affixRangeStrict then
                                                                                                                            "Affix range locked (click for Free)"

                                                                                                                         else
                                                                                                                            "Free range (click to lock to Affix min/max)"
                                                                                                                        )
                                                                                                                    , onClick (SetAffixRangeStrict item.index prop.statId prop.param (not prop.affixRangeStrict))
                                                                                                                    ]
                                                                                                                    [ text
                                                                                                                        (if prop.affixRangeStrict then
                                                                                                                            "🔒 Fix"

                                                                                                                         else
                                                                                                                            "🔓 Free"
                                                                                                                        )
                                                                                                                    ]
                                                                                                                ]

                                                                                                            _ ->
                                                                                                                []
                                                                                                       )
                                                                                                )
                                                                                            , div [ class "stepper-btn-row" ]
                                                                                                [ button [ class "mini-btn", disabled (isAffixClamped && prop.value - 1 < effMin), onClick (MutateItemProperty item.index prop.statId -1) ] [ text "-1" ]
                                                                                                , button [ class "mini-btn", disabled (isAffixClamped && prop.value + 1 > effMax), onClick (MutateItemProperty item.index prop.statId 1) ] [ text "+1" ]
                                                                                                , button [ class "mini-btn", disabled (isAffixClamped && prop.value - 10 < effMin), onClick (MutateItemProperty item.index prop.statId -10) ] [ text "-10" ]
                                                                                                , button [ class "mini-btn", disabled (isAffixClamped && prop.value + 10 > effMax), onClick (MutateItemProperty item.index prop.statId 10) ] [ text "+10" ]
                                                                                                ]
                                                                                            ]
                                                                                        ]
                                                                                    ]
                                                                                        ++ (if prop.paramBits > 0 then
                                                                                                let
                                                                                                    maxParam =
                                                                                                        ItemForge.maxParamForBits prop.paramBits

                                                                                                    rawInput =
                                                                                                        viewNumericStepper
                                                                                                            ui
                                                                                                            ("item_param:" ++ String.fromInt item.index ++ ":" ++ String.fromInt prop.statId)
                                                                                                            ("modal-prop-param-input-" ++ String.fromInt prop.statId)
                                                                                                            0
                                                                                                            maxParam
                                                                                                            prop.param
                                                                                                            (\newParam -> SetItemPropertyParam item.index prop.statId newParam)
                                                                                                in
                                                                                                viewParamRows
                                                                                                    ui
                                                                                                    session.paramCatalog
                                                                                                    prop.paramKind
                                                                                                    prop.paramLabel
                                                                                                    maxParam
                                                                                                    prop.param
                                                                                                    ("item_param_lvl:" ++ String.fromInt item.index ++ ":" ++ String.fromInt prop.statId)
                                                                                                    ("modal-prop-param-input-" ++ String.fromInt prop.statId)
                                                                                                    (\newParam -> SetItemPropertyParam item.index prop.statId newParam)
                                                                                                    rawInput
                                                                                                    prop.paramPreview

                                                                                            else
                                                                                                []
                                                                                           )
                                                                       )
                                                                )
                                                        )
                                                        item.detailedProperties
                                                    )
                                                ]
                                           )
                                    )
                                , div [ class "item-editor-col item-editor-col-3" ]
                                    [ div [ class "item-editor-col-title" ]
                                        [ span [] [ text "Search & Inject Option" ]
                                        , span [ class "meta-line" ]
                                            [ text
                                                (String.fromInt (List.length filteredCatalog)
                                                    ++ " / "
                                                    ++ String.fromInt (List.length session.statCatalog)
                                                    ++ " stats"
                                                )
                                            ]
                                        ]
                                    , div [ class "item-editor-search-box" ]
                                        [ input
                                            [ class "item-editor-input"
                                            , attribute "data-testid" "item-editor-stat-search"
                                            , placeholder "Search stat name or #id..."
                                            , value (ForgeState.search ui.forge)
                                            , onInput SetItemEditorSearch
                                            ]
                                            []
                                        ]
                                    , div [ class "item-editor-search-results-list", attribute "data-testid" "item-editor-stat-results" ]
                                        (List.map
                                            (\entry ->
                                                let
                                                    isSel =
                                                        ForgeState.injectStatId ui.forge == Just entry.statId

                                                    defaultVal =
                                                        clamp entry.minValue entry.maxValue 10
                                                in
                                                div
                                                    [ classList [ ( "item-editor-search-item", True ), ( "selected", isSel ) ]
                                                    , attribute "data-testid" ("modal-catalog-stat-" ++ String.fromInt entry.statId)
                                                    , onClick (SelectItemEditorInjectStat entry.statId defaultVal)
                                                    ]
                                                    [ span [] [ text ("#" ++ String.fromInt entry.statId ++ " " ++ entry.name) ]
                                                    , span [ class "meta-line" ]
                                                        [ text
                                                            (String.fromInt entry.minValue
                                                                ++ ".."
                                                                ++ String.fromInt entry.maxValue
                                                                ++ (if entry.paramBits > 0 then
                                                                        " · param"

                                                                    else
                                                                        ""
                                                                   )
                                                            )
                                                        ]
                                                    ]
                                            )
                                            filteredCatalog
                                        )
                                    , case selectedInjectStat of
                                        Nothing ->
                                            div [ class "meta-line" ] [ text "Select a stat above to inject." ]

                                        Just sel ->
                                            let
                                                maxParam =
                                                    ItemForge.maxParamForBits sel.paramBits
                                            in
                                            div [ class "item-editor-injector-panel", attribute "data-testid" "item-editor-injector-panel" ]
                                                ([ div [ class "item-editor-prop-title" ] [ text ("#" ++ String.fromInt sel.statId ++ " " ++ sel.name) ]
                                                 , div [ class "item-editor-prop-controls" ]
                                                    [ viewNumericStepperWithAction
                                                        ui
                                                        ("inject_val:" ++ String.fromInt sel.statId)
                                                        "item-editor-inject-value"
                                                        (ForgeState.injectValue ui.forge)
                                                        (\v -> SetItemEditorInjectValue (String.fromInt v))
                                                        [ span [ class "item-editor-param-label" ] [ text (sel.valueLabel ++ " (" ++ String.fromInt sel.minValue ++ ".." ++ String.fromInt sel.maxValue ++ ")") ]
                                                        , button
                                                            [ class "mini-btn"
                                                            , attribute "data-testid" "btn-inject-stat"
                                                            , onClick (AddItemProperty item.index sel.statId (ForgeState.injectValue ui.forge) (ForgeState.injectParam ui.forge))
                                                            ]
                                                            [ text "➕ Add" ]
                                                        ]
                                                    ]
                                                 ]
                                                    ++ (if sel.paramBits > 0 then
                                                            let
                                                                rawParamInput =
                                                                    viewNumericStepper ui ("inject_param:" ++ String.fromInt sel.statId) "item-editor-inject-param" 0 maxParam (ForgeState.injectParam ui.forge) (\p -> SetItemEditorInjectParam (String.fromInt p))
                                                            in
                                                            viewParamRows
                                                                ui
                                                                session.paramCatalog
                                                                sel.paramKind
                                                                sel.paramLabel
                                                                maxParam
                                                                (ForgeState.injectParam ui.forge)
                                                                ("inject_param_lvl:" ++ String.fromInt sel.statId)
                                                                "item-editor-inject-param"
                                                                (\newParam -> SetItemEditorInjectParam (String.fromInt (clamp 0 maxParam newParam)))
                                                                rawParamInput
                                                                Nothing

                                                        else
                                                            []
                                                       )
                                                )
                                    ]
                                ]
                            , viewItemEditorNoticeBar ui session.schema session.statCatalog session.paramCatalog.packedSkill item
                            , div [ class "item-editor-footer" ]
                                [ div [ class "item-editor-integrity-badge" ]
                                    [ text
                                        (if isDraftDirty then
                                            "🟡 Unsaved Draft Changes · Save to Commit"

                                         else
                                            "✅ Rust Draft Ready · Undoable on Save"
                                        )
                                    ]
                                , div [ class "row-actions" ]
                                    [ button
                                        [ class "mini-btn"
                                        , attribute "data-testid" "btn-forge-undo"
                                        , disabled (not canDraftUndo)
                                        , onClick ClickUndo
                                        ]
                                        [ text "↩ Undo" ]
                                    , button
                                        [ class "mini-btn"
                                        , attribute "data-testid" "btn-forge-redo"
                                        , disabled (not canDraftRedo)
                                        , onClick ClickRedo
                                        ]
                                        [ text "↪ Redo" ]
                                    , button
                                        [ class "mini-btn"
                                        , attribute "data-testid" "btn-forge-apply"
                                        , disabled (not isDraftDirty)
                                        , onClick ApplyItemForgeDraft
                                        ]
                                        [ text "💾 Save" ]
                                    , button
                                        [ class "mini-btn"
                                        , attribute "data-testid" "btn-forge-discard"
                                        , onClick DiscardItemForgeDraft
                                        ]
                                        [ text "↩️ Discard (Esc)" ]
                                    ]
                                ]
                            , viewUnidentifyConfirmDialog ui item
                            ]
                        ]


viewUnidentifyConfirmDialog : UiState -> ItemCardView -> Html Msg
viewUnidentifyConfirmDialog ui item =
    case ForgeState.unidentifyConfirm ui.forge of
        Just confirmState ->
            if confirmState.itemIndex /= item.index then
                text ""

            else
                let
                    isDomainBlockedQuality =
                        item.quality
                            == QualityLow
                            || item.quality
                            == QualityNormal
                            || item.quality
                            == QualitySuperior
                            || item.quality
                            == QualityRuneword

                    socketLossItem =
                        if List.isEmpty item.socketedItems then
                            []

                        else
                            [ li []
                                [ text
                                    ("Socketed items ("
                                        ++ String.fromInt (List.length item.socketedItems)
                                        ++ "x) will be removed."
                                    )
                                ]
                            ]

                    qualityBlockItem =
                        if isDomainBlockedQuality then
                            [ li [ class "is-blocked" ]
                                [ text "Blocked: Normal, Low, Superior, and Runeword items cannot be unidentified under game domain rules." ]
                            ]

                        else
                            []
                in
                div [ class "unidentify-confirm-overlay", attribute "data-testid" "modal-unidentify-confirm" ]
                    [ div [ class "unidentify-confirm-dialog" ]
                        (case confirmState.mode of
                            UnidentifyLossy ->
                                [ div [ class "unidentify-confirm-title" ] [ text "Unidentify (Lossy · Game Domain Rules)" ]
                                , div [ class "unidentify-confirm-desc" ]
                                    [ text "Converting to Unidentified under game domain rules will remove incompatible post-identification state:" ]
                                , ul [ class "unidentify-loss-list" ]
                                    (qualityBlockItem
                                        ++ socketLossItem
                                        ++ [ li [] [ text "Personalization (if any) will be cleared; base/rolled properties remain concealed." ] ]
                                    )
                                , div [ class "unidentify-confirm-actions" ]
                                    [ button
                                        [ type_ "button"
                                        , class "mini-btn"
                                        , attribute "data-testid" "modal-unidentify-confirm-apply"
                                        , disabled isDomainBlockedQuality
                                        , onClick (SetItemIdentified item.index False True)
                                        ]
                                        [ text "Confirm Lossy" ]
                                    , button
                                        [ type_ "button"
                                        , class "mini-btn"
                                        , attribute "data-testid" "modal-unidentify-switch-mode"
                                        , onClick (OpenUnidentifyConfirm item.index UnidentifyLossless)
                                        ]
                                        [ text "Switch to Lossless" ]
                                    , button
                                        [ type_ "button"
                                        , class "btn-ghost"
                                        , attribute "data-testid" "modal-unidentify-confirm-cancel"
                                        , onClick CloseUnidentifyConfirm
                                        ]
                                        [ text "Cancel" ]
                                    ]
                                ]

                            UnidentifyLossless ->
                                [ div [ class "unidentify-confirm-title" ] [ text "Unidentify (Lossless · Keep Item Info)" ]
                                , div [ class "unidentify-confirm-desc" ]
                                    [ text "Keeps all existing item properties, sockets, and state intact while marking the item Unidentified. To follow game domain rules, switch to Lossy instead." ]
                                , div [ class "unidentify-confirm-actions" ]
                                    [ button
                                        [ type_ "button"
                                        , class "mini-btn"
                                        , attribute "data-testid" "modal-unidentify-confirm-apply"
                                        , onClick (SetItemIdentified item.index False False)
                                        ]
                                        [ text "Confirm Lossless" ]
                                    , button
                                        [ type_ "button"
                                        , class "mini-btn"
                                        , attribute "data-testid" "modal-unidentify-switch-mode"
                                        , onClick (OpenUnidentifyConfirm item.index UnidentifyLossy)
                                        ]
                                        [ text "Switch to Lossy" ]
                                    , button
                                        [ type_ "button"
                                        , class "btn-ghost"
                                        , attribute "data-testid" "modal-unidentify-confirm-cancel"
                                        , onClick CloseUnidentifyConfirm
                                        ]
                                        [ text "Cancel" ]
                                    ]
                                ]
                        )
                    ]

        Nothing ->
            text ""


viewParamRows : UiState -> ParamCatalogView -> StatParamKind -> String -> Int -> Int -> String -> String -> (Int -> Msg) -> Html Msg -> Maybe String -> List (Html Msg)
viewParamRows ui catalog kind paramLabel maxParam currentParam lvlFieldKey tid onSelect fallbackInput maybePreview =
    let
        renderSelect selectTid selectedVal optionsList onPick =
            if List.isEmpty optionsList then
                fallbackInput

            else
                select
                    [ class "item-editor-input"
                    , attribute "data-testid" selectTid
                    , onInput
                        (\raw ->
                            String.toInt raw
                                |> Maybe.withDefault selectedVal
                                |> onPick
                        )
                    ]
                    (List.map
                        (\opt ->
                            option
                                [ value (String.fromInt opt.value)
                                , selected (opt.value == selectedVal)
                                ]
                                [ text opt.label ]
                        )
                        optionsList
                    )

        renderSearchableSkillSelect selectTid selectedVal optionsList onPick =
            if List.isEmpty optionsList then
                fallbackInput

            else
                let
                    isOpen =
                        ForgeState.openSkillDropdown ui.forge == Just selectTid

                    selectedLabel =
                        optionsList
                            |> List.filter (\opt -> opt.value == selectedVal)
                            |> List.head
                            |> Maybe.map .label
                            |> Maybe.withDefault ("#" ++ String.fromInt selectedVal)

                    query =
                        ForgeState.skillSearchQuery selectTid ui.forge

                    trimmed =
                        String.toLower (String.trim query)

                    filtered =
                        if String.isEmpty trimmed then
                            optionsList

                        else
                            List.filter
                                (\opt -> String.contains trimmed (String.toLower opt.label))
                                optionsList
                in
                div [ class "skill-combobox", attribute "data-testid" selectTid ]
                    [ button
                        [ type_ "button"
                        , classList [ ( "item-editor-input", True ), ( "skill-combobox-trigger", True ), ( "is-open", isOpen ) ]
                        , attribute "data-testid" (selectTid ++ "-toggle")
                        , onClick (ToggleItemEditorSkillDropdown selectTid)
                        ]
                        [ span [ class "skill-combobox-value" ] [ text selectedLabel ]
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
                                    , placeholder "🔍 Search skill (name / #id)..."
                                    , value query
                                    , onInput (SetItemEditorSkillSearch selectTid)
                                    ]
                                    []
                                , span [ class "skill-param-search-count" ]
                                    [ text (String.fromInt (List.length filtered) ++ "/" ++ String.fromInt (List.length optionsList)) ]
                                ]
                            , div [ class "skill-combobox-list" ]
                                (if List.isEmpty filtered then
                                    [ div [ class "skill-combobox-empty" ] [ text "No matching skills." ] ]

                                 else
                                    List.map
                                        (\opt ->
                                            button
                                                [ type_ "button"
                                                , classList
                                                    [ ( "skill-combobox-option", True )
                                                    , ( "is-selected", opt.value == selectedVal )
                                                    ]
                                                , attribute "data-testid" (selectTid ++ "-opt-" ++ String.fromInt opt.value)
                                                , onClick (onPick opt.value)
                                                ]
                                                [ text opt.label ]
                                        )
                                        filtered
                                )
                            ]

                      else
                        text ""
                    ]

        previewOrRange =
            case maybePreview of
                Just preview ->
                    span [ class "item-editor-stat-id-badge" ] [ text preview ]

                Nothing ->
                    span [ class "meta-line" ] [ text ("(0.." ++ String.fromInt maxParam ++ ")") ]

        singleRow controlNode =
            [ div [ class "item-editor-prop-controls" ]
                [ controlNode
                , span [ class "item-editor-param-label" ] [ text paramLabel ]
                , previewOrRange
                ]
            ]
    in
    case kind of
        ParamClass ->
            singleRow (renderSelect tid currentParam catalog.classes onSelect)

        ParamElement ->
            singleRow (renderSelect tid currentParam catalog.elements onSelect)

        ParamSkillTab ->
            singleRow (renderSelect tid currentParam catalog.skillTabs onSelect)

        ParamSkill ->
            singleRow (renderSearchableSkillSelect tid currentParam catalog.skills onSelect)

        ParamPackedSkill ->
            if List.isEmpty catalog.skills then
                singleRow fallbackInput

            else
                let
                    minLvl =
                        catalog.packedSkill.minLevel

                    maxLvl =
                        catalog.packedSkill.maxLevel

                    unpacked =
                        ItemForge.unpackSkillParam catalog.packedSkill currentParam
                in
                [ div [ class "item-editor-prop-controls" ]
                    [ renderSearchableSkillSelect tid unpacked.skillId catalog.skills (\newSid -> onSelect (ItemForge.packSkillParam catalog.packedSkill newSid (clamp minLvl maxLvl unpacked.level)))
                    , span [ class "item-editor-param-label" ] [ text paramLabel ]
                    ]
                , div [ class "item-editor-prop-controls" ]
                    [ viewNumericStepperWithAction ui lvlFieldKey (tid ++ "-level") unpacked.level (\lvl -> onSelect (ItemForge.packSkillParam catalog.packedSkill unpacked.skillId lvl)) [ span [ class "item-editor-param-label" ] [ text ("Skill Lv (" ++ String.fromInt minLvl ++ ".." ++ String.fromInt maxLvl ++ ")") ] ]
                    ]
                ]

        _ ->
            singleRow fallbackInput


viewNumericStepper : UiState -> String -> String -> Int -> Int -> Int -> (Int -> Msg) -> Html Msg
viewNumericStepper ui fieldKey tid _ _ currentVal onSet =
    viewNumericStepperWithAction ui fieldKey tid currentVal onSet []


viewNumericStepperWithAction : UiState -> String -> String -> Int -> (Int -> Msg) -> List (Html Msg) -> Html Msg
viewNumericStepperWithAction ui fieldKey tid currentVal onSet trailingNodes =
    div [ class "stepper-stack" ]
        [ div [ class "stepper-input-row" ]
            (viewInlineIntInput ui "item-editor-input item-editor-prop-num" fieldKey currentVal tid :: trailingNodes)
        , div [ class "stepper-btn-row" ]
            [ button
                [ class "mini-btn"
                , onClick (onSet (currentVal - 1))
                ]
                [ text "-1" ]
            , button
                [ class "mini-btn"
                , onClick (onSet (currentVal + 1))
                ]
                [ text "+1" ]
            , button
                [ class "mini-btn"
                , onClick (onSet (currentVal - 10))
                ]
                [ text "-10" ]
            , button
                [ class "mini-btn"
                , onClick (onSet (currentVal + 10))
                ]
                [ text "+10" ]
            ]
        ]


viewItemEditorNoticeBar : UiState -> CharacterSchemaView -> List StatCatalogEntryView -> PackedSkillSpecView -> ItemCardView -> Html Msg
viewItemEditorNoticeBar ui schema statCatalog packedSkill item =
    let
        focusedHint =
            ui.focusedInput
                |> Maybe.andThen (.key >> FocusedInput.parseInputTarget)
                |> Maybe.andThen
                    (\target ->
                        case target of
                            ItemDefenseTarget _ ->
                                Just ("Defense: allowed range 0 .. " ++ String.fromInt schema.itemDefenseMax)

                            ItemDurabilityTarget _ ->
                                let
                                    maxDur =
                                        item.maxDurability |> Maybe.withDefault 255
                                in
                                Just ("Durability: allowed range 0 .. " ++ String.fromInt maxDur)

                            ItemQuantityTarget _ ->
                                Just ("Quantity: allowed range 1 .. " ++ String.fromInt schema.itemQuantityMax)

                            ItemPropertyValueTarget { statId } ->
                                item.detailedProperties
                                    |> List.filter (\p -> p.statId == statId)
                                    |> List.head
                                    |> Maybe.map
                                        (\p ->
                                            let
                                                bounds =
                                                    ItemForge.effectivePropBoundsWithSource p

                                                affixSuffix =
                                                    if bounds.isAffixClamped then
                                                        " (Affix)"

                                                    else
                                                        ""
                                            in
                                            "#"
                                                ++ String.fromInt p.statId
                                                ++ " "
                                                ++ p.name
                                                ++ " ("
                                                ++ p.valueLabel
                                                ++ "): allowed range "
                                                ++ String.fromInt bounds.minVal
                                                ++ " .. "
                                                ++ String.fromInt bounds.maxVal
                                                ++ affixSuffix
                                        )

                            ItemPropertyParamTarget { statId } ->
                                item.detailedProperties
                                    |> List.filter (\p -> p.statId == statId)
                                    |> List.head
                                    |> Maybe.map
                                        (\p ->
                                            let
                                                maxParam =
                                                    ItemForge.maxParamForBits p.paramBits

                                                previewSuffix =
                                                    p.paramPreview
                                                        |> Maybe.map (\pv -> " · " ++ pv)
                                                        |> Maybe.withDefault ""
                                            in
                                            "#"
                                                ++ String.fromInt p.statId
                                                ++ " "
                                                ++ p.name
                                                ++ " ("
                                                ++ p.paramLabel
                                                ++ "): allowed range 0 .. "
                                                ++ String.fromInt maxParam
                                                ++ previewSuffix
                                        )

                            ItemPropertySkillLevelTarget { statId } ->
                                item.detailedProperties
                                    |> List.filter (\p -> p.statId == statId)
                                    |> List.head
                                    |> Maybe.map
                                        (\p ->
                                            "#"
                                                ++ String.fromInt p.statId
                                                ++ " "
                                                ++ p.name
                                                ++ " (Skill Level): allowed range "
                                                ++ String.fromInt packedSkill.minLevel
                                                ++ " .. "
                                                ++ String.fromInt packedSkill.maxLevel
                                        )

                            InjectStatValueTarget { statId } ->
                                statCatalog
                                    |> List.filter (\s -> s.statId == statId)
                                    |> List.head
                                    |> Maybe.map
                                        (\s ->
                                            "Inject #"
                                                ++ String.fromInt s.statId
                                                ++ " "
                                                ++ s.name
                                                ++ " ("
                                                ++ s.valueLabel
                                                ++ "): allowed range "
                                                ++ String.fromInt s.minValue
                                                ++ " .. "
                                                ++ String.fromInt s.maxValue
                                        )

                            InjectStatParamTarget { statId } ->
                                statCatalog
                                    |> List.filter (\s -> s.statId == statId)
                                    |> List.head
                                    |> Maybe.map
                                        (\s ->
                                            "Inject #"
                                                ++ String.fromInt s.statId
                                                ++ " "
                                                ++ s.name
                                                ++ " ("
                                                ++ s.paramLabel
                                                ++ "): allowed range 0 .. "
                                                ++ String.fromInt (ItemForge.maxParamForBits s.paramBits)
                                        )

                            InjectStatSkillLevelTarget { statId } ->
                                statCatalog
                                    |> List.filter (\s -> s.statId == statId)
                                    |> List.head
                                    |> Maybe.map
                                        (\s ->
                                            "Inject #"
                                                ++ String.fromInt s.statId
                                                ++ " "
                                                ++ s.name
                                                ++ " (Skill Level): allowed range "
                                                ++ String.fromInt packedSkill.minLevel
                                                ++ " .. "
                                                ++ String.fromInt packedSkill.maxLevel
                                        )

                            _ ->
                                Nothing
                    )

        ( levelClass, messageText ) =
            case ForgeState.notice ui.forge of
                Just (NoticeError msg) ->
                    ( "is-error", "❌ " ++ msg )

                Just (NoticeWarning msg) ->
                    ( "is-warning", "⚠️ " ++ msg )

                Just (NoticeInfo msg) ->
                    ( "is-info", "💡 " ++ msg )

                Nothing ->
                    case focusedHint of
                        Just hint ->
                            ( "is-info", "💡 " ++ hint )

                        Nothing ->
                            ( "is-idle", "Tip: Click any number to type directly (Enter to apply, Esc to cancel)." )
    in
    div
        [ class ("item-editor-notice-bar " ++ levelClass)
        , attribute "data-testid" "item-editor-notice"
        ]
        [ text messageText ]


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

                    currentLabel =
                        candidates
                            |> List.filter (\e -> e.id == currentId)
                            |> List.head
                            |> Maybe.map (\e -> "#" ++ String.fromInt e.id ++ " " ++ e.nameEn ++ " (" ++ e.nameKo ++ ")")
                            |> Maybe.withDefault ("#" ++ String.fromInt currentId)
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
                                                    [ text ("#" ++ String.fromInt entry.id ++ " " ++ entry.nameEn ++ " (" ++ entry.nameKo ++ ")") ]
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



