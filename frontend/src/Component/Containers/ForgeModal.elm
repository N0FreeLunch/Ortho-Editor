module Component.Containers.ForgeModal exposing (viewItemEditorModal)

import Component.Containers.Forge.Affixes exposing (AffixMatchCandidate, AssignedAffixTierContext, affixTierRank, findAssignedAffixTierContext, findMatchingAffixesForStat, viewAffixSlotsEditor, viewRareNameEditor, viewUniqueEffectsEditor)
import Component.Containers.Forge.Shared exposing (viewItemEditorNoticeBar, viewNumericStepper, viewNumericStepperWithAction, viewParamRows)
import Component.Containers.Forge.Sockets exposing (viewAffixGroupConfirmDialog, viewForgeCloseConfirmDialog, viewQualityConfirmDialog, viewUnidentifyConfirmDialog)
import Component.Containers.Shared exposing (..)
import Domain.FocusedInput as FocusedInput exposing (InputTarget(..))
import Domain.I18n as I18n
import Domain.ItemForge as ItemForge exposing (PropertyKind(..))
import Generated.Protocol as Protocol exposing (AffixCatalogEntryView, CharacterSchemaView, CharacterStatsView, ContainerCountsView, ContainerKind(..), ItemAffixSlotView, ItemCardView, ItemEditPolicy(..), ItemQualityKind(..), MercSummaryView, PackedSkillSpecView, ParamCatalogView, ParamOptionView, RareNameCatalogEntryView, SessionView, SetBonusView, ShopCatalogItemView, SocketedItemView, StatCatalogEntryView, StatParamKind(..), UniqueCatalogEntryView)
import Html exposing (Html, button, div, h2, h3, img, input, li, option, section, select, span, text, ul)
import Html.Attributes exposing (alt, attribute, checked, class, classList, disabled, id, placeholder, readonly, selected, src, style, title, type_, value)
import Html.Events exposing (custom, on, onBlur, onClick, onFocus, onInput, onMouseEnter, onMouseLeave)
import Json.Decode as Decode
import State.ItemForge as ForgeState exposing (ModalNotice(..), UnidentifyConfirmMode(..))
import State.UiState as UiState exposing (StashTab(..), UiState)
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

                        isFullyImmutable =
                            item.editPolicy == ImmutableCompact || item.editPolicy == ImmutableQuest

                        isQuantityOnly =
                            item.editPolicy == QuantityOnly

                        editPolicyBanner =
                            case item.editPolicy of
                                Editable ->
                                    text ""

                                QuantityOnly ->
                                    div [ class "item-edit-policy-banner is-quantity-only", attribute "data-testid" "item-edit-policy-banner" ]
                                        [ I18n.uiHtml ui.languageMode I18n.UiForgePolicyQuantityOnly ]

                                ImmutableCompact ->
                                    div [ class "item-edit-policy-banner is-immutable", attribute "data-testid" "item-edit-policy-banner" ]
                                        [ I18n.uiHtml ui.languageMode I18n.UiForgePolicyCompact ]

                                ImmutableQuest ->
                                    div [ class "item-edit-policy-banner is-immutable", attribute "data-testid" "item-edit-policy-banner" ]
                                        [ I18n.uiHtml ui.languageMode I18n.UiForgePolicyQuest ]

                        queryLower =
                            String.trim (String.toLower (ForgeState.search ui.forge))

                        existingStatIds =
                            List.map .statId item.detailedProperties

                        filteredCatalog : List StatCatalogEntryView
                        filteredCatalog =
                            session.statCatalog
                                |> List.filter
                                    (\s ->
                                        (ItemForge.supportsPropertyKey session.itemDialect s.paramBits || not (List.member s.statId existingStatIds))
                                            && (String.isEmpty queryLower
                                                    || String.contains queryLower (String.toLower s.name)
                                                    || String.contains queryLower (String.toLower s.labelKo)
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
                        ]
                        [ div [ class "item-editor-dialog", stopPropClick ]
                            [ div [ class "item-editor-header" ]
                                [ div [ class "item-editor-title" ]
                                    [ span [] [ text "⚒️" ]
                                    , span []
                                        [ I18n.uiHtmlWithSuffix ui.languageMode I18n.UiForgeTitle " · "
                                        , I18n.renderPair ui.languageMode ("item:" ++ item.code) item.nameEn item.nameKo
                                        ]
                                    ]
                                , button
                                    [ class "item-editor-close-btn"
                                    , attribute "data-testid" "item-editor-close-btn"
                                    , title (I18n.uiStr ui.languageMode I18n.UiForgeCloseEsc)
                                    , onClick CloseItemEditorModal
                                    ]
                                    [ text "✕" ]
                                ]
                            , div [ class "item-editor-preview-bar" ]
                                [ div
                                    [ classList
                                        [ ( "item-editor-preview-img-box", True )
                                        , ( "is-ethereal", item.isEthereal )
                                        ]
                                    ]
                                    [ case item.imageUrl of
                                        Just url ->
                                            img [ src url, alt item.nameEn ] []

                                        Nothing ->
                                            span [ class "meta-line" ] [ text item.code ]
                                    ]
                                , div [ class "item-editor-preview-meta" ]
                                    [ div [ class "item-editor-preview-row1" ]
                                        [ span [ class ("item-editor-preview-name " ++ qualityClass item.quality) ]
                                            [ I18n.renderPair ui.languageMode ("item:" ++ item.code) item.nameEn item.nameKo ]
                                        , span [ class "item-editor-preview-pill" ] [ I18n.renderText (I18n.qualityLabelLocalized ui.languageMode item.quality) ]
                                        , span [ class "item-editor-preview-sub" ] [ text ("iLvl: " ++ String.fromInt item.itemLevel) ]
                                        , span [ class "item-editor-preview-sub" ] [ text (UiState.containerLabel item.container) ]
                                        ]
                                    , div [ class "item-editor-preview-summary-line" ]
                                        (I18n.renderPairedLines ui.languageMode
                                            ("item_prop:" ++ String.fromInt item.index)
                                            (List.take 4 item.properties)
                                            (List.take 4 item.propertiesKo)
                                            |> List.intersperse (text " · ")
                                        )
                                    ]
                                ]
                            , editPolicyBanner
                            , div
                                [ classList
                                    [ ( "item-editor-body", True )
                                    , ( "is-readonly-body", isFullyImmutable )
                                    ]
                                ]
                                [ div [ class "item-editor-col item-editor-col-1" ]
                                    [ div [ class "item-editor-col-title" ]
                                        [ span [] [ I18n.uiHtml ui.languageMode I18n.UiForgeColBaseStats ]
                                        , span [ class "meta-line" ] [ text "COL 1" ]
                                        ]
                                    , div [ class "item-editor-field-row" ]
                                        [ span [ class "item-editor-field-label" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeEthereal ]
                                        , button
                                            [ class "mini-btn"
                                            , attribute "data-testid" "modal-ethereal-toggle"
                                            , disabled (isFullyImmutable || isQuantityOnly)
                                            , onClick (MutateItemBase item.index Nothing Nothing Nothing Nothing (Just (not item.isEthereal)))
                                            ]
                                            [ I18n.uiHtml ui.languageMode
                                                (if item.isEthereal then
                                                    I18n.UiForgeYesToggle

                                                 else
                                                    I18n.UiForgeNoToggle
                                                )
                                            ]
                                        ]
                                    , if List.isEmpty item.allowedQualityTargets && List.isEmpty item.allowedFreeQualityTargets && item.quality /= QualityUnique then
                                        text ""

                                      else
                                        let
                                            isQualityFree =
                                                ItemForge.isQualityFreeActive ui.forge item

                                            hasFreeExpansion =
                                                item.allowedFreeQualityTargets /= item.allowedQualityTargets

                                            activeQualityTargets =
                                                if isQualityFree && not (List.isEmpty item.allowedFreeQualityTargets) then
                                                    item.allowedFreeQualityTargets

                                                else
                                                    item.allowedQualityTargets

                                            qualityTargets =
                                                if List.isEmpty activeQualityTargets && item.quality == QualityUnique then
                                                    [ QualityUnique ]

                                                else
                                                    activeQualityTargets
                                        in
                                        div [ class "item-editor-field-row", attribute "data-testid" "modal-quality-selector" ]
                                            [ span [ class "item-editor-field-label" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeQuality ]
                                            , div [ class "quality-selector-controls" ]
                                                ([ div [ class "quality-conversion-group" ]
                                                    (List.map
                                                        (\targetQ ->
                                                            let
                                                                qTestId =
                                                                    case targetQ of
                                                                        QualityLow ->
                                                                            "low"

                                                                        QualityNormal ->
                                                                            "normal"

                                                                        QualitySuperior ->
                                                                            "superior"

                                                                        QualityMagic ->
                                                                            "magic"

                                                                        QualityRare ->
                                                                            "rare"

                                                                        QualityCrafted ->
                                                                            "crafted"

                                                                        QualityUnique ->
                                                                            "unique"

                                                                        _ ->
                                                                            "other"

                                                                isCurrent =
                                                                    item.quality == targetQ

                                                                isUniquePickerBtn =
                                                                    targetQ == QualityUnique

                                                                btnDisabled =
                                                                    if isUniquePickerBtn then
                                                                        isFullyImmutable || isQuantityOnly

                                                                    else
                                                                        isFullyImmutable || isQuantityOnly || isCurrent

                                                                btnActive =
                                                                    if isUniquePickerBtn then
                                                                        isCurrent || ForgeState.uniquePickerOpen ui.forge

                                                                    else
                                                                        isCurrent

                                                                isCurrentWhite =
                                                                    item.quality == QualityLow || item.quality == QualityNormal || item.quality == QualitySuperior

                                                                btnClick =
                                                                    if isUniquePickerBtn then
                                                                        ToggleUniquePicker

                                                                    else if isCurrentWhite then
                                                                        SetItemQuality item.index targetQ

                                                                    else
                                                                        OpenQualityConfirm targetQ
                                                            in
                                                            button
                                                                [ type_ "button"
                                                                , classList
                                                                    [ ( "mini-btn", True )
                                                                    , ( "is-active", btnActive )
                                                                    ]
                                                                , attribute "data-testid" ("modal-quality-" ++ qTestId)
                                                                , disabled btnDisabled
                                                                , onClick btnClick
                                                                ]
                                                                [ I18n.renderText (I18n.qualityLabelLocalized ui.languageMode targetQ) ]
                                                        )
                                                        qualityTargets
                                                    )
                                                 ]
                                                    ++ (if hasFreeExpansion then
                                                            [ div [ class "quality-free-toggle-wrap" ]
                                                                [ button
                                                                    [ type_ "button"
                                                                    , classList
                                                                        [ ( "quality-free-toggle", True )
                                                                        , ( "is-free", isQualityFree )
                                                                        ]
                                                                    , attribute "data-testid" "modal-quality-free-toggle"
                                                                    , disabled (isFullyImmutable || isQuantityOnly)
                                                                    , onClick (SetQualityFreeMode (not isQualityFree))
                                                                    ]
                                                                    [ I18n.uiHtml ui.languageMode
                                                                        (if isQualityFree then
                                                                            I18n.UiForgeQualityModeFree

                                                                         else
                                                                            I18n.UiForgeQualityModeLegit
                                                                        )
                                                                    ]
                                                                ]
                                                            ]

                                                        else
                                                            []
                                                       )
                                                )
                                            ]
                                    , div [ class "item-editor-field-row" ]
                                        [ span [ class "item-editor-field-label" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeIdentified ]
                                        , if item.isIdentified then
                                            div [ class "identified-mode-group" ]
                                                [ span [ class "item-editor-stat-id-badge", attribute "data-testid" "modal-identified-status" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeYes ]
                                                , button
                                                    [ type_ "button"
                                                    , class "mini-btn"
                                                    , attribute "data-testid" "modal-unidentify-lossless-btn"
                                                    , title (I18n.uiStr ui.languageMode I18n.UiForgeLosslessHint)
                                                    , onClick (OpenUnidentifyConfirm item.index UnidentifyLossless)
                                                    ]
                                                    [ I18n.uiHtml ui.languageMode I18n.UiForgeLossless ]
                                                , button
                                                    [ type_ "button"
                                                    , class "mini-btn"
                                                    , attribute "data-testid" "modal-unidentify-lossy-btn"
                                                    , title (I18n.uiStr ui.languageMode I18n.UiForgeLossyHint)
                                                    , onClick (OpenUnidentifyConfirm item.index UnidentifyLossy)
                                                    ]
                                                    [ I18n.uiHtml ui.languageMode I18n.UiForgeLossy ]
                                                ]

                                          else
                                            div [ class "identified-mode-group" ]
                                                [ span [ class "item-editor-stat-id-badge", attribute "data-testid" "modal-identified-status" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeNo ]
                                                , button
                                                    [ type_ "button"
                                                    , class "mini-btn"
                                                    , attribute "data-testid" "modal-identified-toggle"
                                                    , onClick (SetItemIdentified item.index True False)
                                                    ]
                                                    [ I18n.uiHtml ui.languageMode I18n.UiForgeIdentifyYes ]
                                                ]
                                        ]
                                    , case item.defense of
                                        Just def ->
                                            div [ class "item-editor-field-row" ]
                                                [ span [ class "item-editor-field-label" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeDefense ]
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
                                                [ span [ class "item-editor-field-label" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeDurability ]
                                                , div [ class "row-actions" ]
                                                    [ button [ class "mini-btn", onClick (MutateItemBase item.index Nothing (Just mx) Nothing Nothing Nothing) ] [ I18n.uiHtml ui.languageMode I18n.UiForgeRepair ]
                                                    , viewInlineIntInput ui "item-editor-input item-editor-prop-num" ("item_dur:" ++ String.fromInt item.index) cur "modal-durability-input"
                                                    , span [ class "meta-line" ] [ text ("/ " ++ String.fromInt mx) ]
                                                    ]
                                                ]

                                        _ ->
                                            text ""
                                    , case item.quantity of
                                        Just qty ->
                                            let
                                                maxQty =
                                                    Maybe.withDefault session.schema.itemQuantityMax item.maxQuantity
                                            in
                                            div [ class "item-editor-field-row" ]
                                                [ span [ class "item-editor-field-label" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeQuantity ]
                                                , div [ class "stepper-stack" ]
                                                    [ div [ class "stepper-input-row" ]
                                                        [ viewInlineIntInput ui "item-editor-input item-editor-prop-num" ("item_qty:" ++ String.fromInt item.index) qty "modal-quantity-input"
                                                        , span [ class "meta-line", attribute "data-testid" "modal-quantity-max" ] [ text ("/ " ++ String.fromInt maxQty) ]
                                                        , button [ class "mini-btn", onClick (MutateItemBase item.index Nothing Nothing Nothing (Just maxQty) Nothing) ] [ I18n.uiHtml ui.languageMode I18n.UiForgeMax ]
                                                        ]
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
                                        [ span [ class "item-editor-field-label" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeItemCode ]
                                        , input [ class "item-editor-input", value item.code, readonly True, disabled True ] []
                                        ]
                                    , if item.maxSockets > 0 then
                                        let
                                            renderRuneLabel r =
                                                case ui.languageMode of
                                                    I18n.LangEnOnly ->
                                                        text r.label

                                                    _ ->
                                                        I18n.renderPairWithPrefix ui.languageMode (String.toUpper r.code ++ " · ") ("rune:" ++ r.code) r.nameEn r.nameKo

                                            selectTid =
                                                "modal-socket-rune-select"

                                            isOpen =
                                                ForgeState.openSkillDropdown ui.forge == Just selectTid

                                            selectedNode =
                                                session.runeCatalog
                                                    |> List.filter (\r -> r.code == ForgeState.socketRuneCode ui.forge)
                                                    |> List.head
                                                    |> Maybe.map renderRuneLabel
                                                    |> Maybe.withDefault (text (ForgeState.socketRuneCode ui.forge))

                                            query =
                                                ForgeState.skillSearchQuery selectTid ui.forge

                                            trimmed =
                                                String.toLower (String.trim query)

                                            filteredRunes =
                                                if String.isEmpty trimmed then
                                                    session.runeCatalog

                                                else
                                                    List.filter
                                                        (\r ->
                                                            String.contains trimmed (String.toLower r.label)
                                                                || String.contains trimmed (String.toLower r.code)
                                                                || String.contains trimmed (String.toLower r.nameEn)
                                                                || String.contains trimmed (String.toLower r.nameKo)
                                                        )
                                                        session.runeCatalog
                                        in
                                        div [ class "socket-editor-controls", attribute "data-testid" "modal-socket-editor" ]
                                            [ div [ class "item-editor-field-row" ]
                                                [ span [ class "item-editor-field-label" ]
                                                    [ I18n.uiHtmlWithSuffix ui.languageMode I18n.UiForgeSockets (" (" ++ String.fromInt item.socketCount ++ "/" ++ String.fromInt item.maxSockets ++ ")") ]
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
                                                        [ span [ class "skill-combobox-value" ] [ selectedNode ]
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
                                                                    , placeholder (I18n.uiStr ui.languageMode I18n.UiForgeSearchRunePlaceholder)
                                                                    , value query
                                                                    , onInput (SetItemEditorSkillSearch selectTid)
                                                                    ]
                                                                    []
                                                                , span [ class "skill-param-search-count" ]
                                                                    [ text (String.fromInt (List.length filteredRunes) ++ "/" ++ String.fromInt (List.length session.runeCatalog)) ]
                                                                ]
                                                            , div [ class "skill-combobox-list" ]
                                                                (if List.isEmpty filteredRunes then
                                                                    [ div [ class "skill-combobox-empty" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeNoMatchingRunes ] ]

                                                                 else
                                                                    List.map
                                                                        (\r ->
                                                                            button
                                                                                [ type_ "button"
                                                                                , classList
                                                                                    [ ( "skill-combobox-option", True )
                                                                                    , ( "is-selected", r.code == ForgeState.socketRuneCode ui.forge )
                                                                                    ]
                                                                                , attribute "data-testid" (selectTid ++ "-opt-" ++ r.code)
                                                                                , onClick (SetItemEditorSocketRuneCode r.code)
                                                                                ]
                                                                                [ renderRuneLabel r ]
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
                                                    [ I18n.uiHtml ui.languageMode I18n.UiForgeSocketRune ]
                                                , button
                                                    [ class "mini-btn"
                                                    , attribute "data-testid" "modal-clear-sockets-btn"
                                                    , onClick (ClearSocketedItems item.index)
                                                    ]
                                                    [ I18n.uiHtml ui.languageMode I18n.UiForgeClearSockets ]
                                                ]
                                            ]

                                      else
                                        text ""
                                    , viewSocketedItemsSection ui.languageMode item
                                    , viewRareNameEditor ui session.rareNameCatalog item
                                    ]
                                , div
                                    [ classList
                                        [ ( "item-editor-col", True )
                                        , ( "item-editor-col-2", True )
                                        , ( "is-readonly-body", isQuantityOnly )
                                        ]
                                    ]
                                    ([ if not (List.isEmpty item.uniqueEffects) then
                                        viewUniqueEffectsEditor ui item

                                       else if not (List.isEmpty item.affixSlots) then
                                        viewAffixSlotsEditor ui session.affixCatalog item

                                       else
                                        text ""
                                     , div [ class "item-editor-col-title" ]
                                        [ span [] [ I18n.uiHtmlWithSuffix ui.languageMode I18n.UiForgeExistingProperties (" (" ++ String.fromInt (List.length item.detailedProperties) ++ ")") ]
                                        , span [ class "meta-line" ] [ text "COL 2" ]
                                        ]
                                     , if item.isIdentified then
                                        text ""

                                       else
                                        div [ class "unidentified-notice", attribute "data-testid" "modal-unidentified-notice" ]
                                            [ I18n.uiHtml ui.languageMode I18n.UiForgeUnidentifiedNotice ]
                                     ]
                                        ++ (if List.isEmpty item.detailedProperties then
                                                [ div [ class "meta-line" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeNoEditableProps ] ]

                                            else
                                                let
                                                    selectedAffixEntry =
                                                        ForgeState.selectedAffixSlot ui.forge
                                                            |> Maybe.andThen
                                                                (\slotIdx ->
                                                                    item.affixSlots
                                                                        |> List.filter (\s -> s.slotIndex == slotIdx)
                                                                        |> List.head
                                                                        |> Maybe.andThen
                                                                            (\slot ->
                                                                                slot.affixId
                                                                                    |> Maybe.andThen
                                                                                        (\aid ->
                                                                                            session.affixCatalog
                                                                                                |> List.filter (\e -> e.isPrefix == slot.isPrefix && e.id == aid)
                                                                                                |> List.head
                                                                                        )
                                                                            )
                                                                )
                                                in
                                                [ div []
                                                    (List.map
                                                        (\prop ->
                                                            let
                                                                keyed =
                                                                    ItemForge.supportsPropertyKey session.itemDialect prop.paramBits

                                                                rowId =
                                                                    String.fromInt prop.statId
                                                                        ++ (if keyed && List.length (List.filter ((==) prop.statId) existingStatIds) > 1 then
                                                                                "-" ++ String.fromInt prop.param

                                                                            else
                                                                                ""
                                                                           )

                                                                fieldKey kind =
                                                                    kind ++ ":" ++ String.fromInt item.index ++ ":" ++ String.fromInt prop.statId
                                                                        ++ (if keyed then
                                                                                ":" ++ String.fromInt prop.param

                                                                            else
                                                                                ""
                                                                           )

                                                                rowEdit edit legacy =
                                                                    if keyed then
                                                                        EditForgeProperty item.index prop.statId prop.param edit

                                                                    else
                                                                        legacy

                                                                adjust delta =
                                                                    rowEdit (Protocol.AdjustPropertyValue { delta = delta }) (MutateItemProperty item.index prop.statId delta)

                                                                changeParam newParam =
                                                                    rowEdit (Protocol.ChangePropertyParam { newParam = newParam }) (SetItemPropertyParam item.index prop.statId newParam)

                                                                ( originBadgeNodes, affixRowNodes ) =
                                                                    case prop.affixSource of
                                                                        Just src ->
                                                                            if item.quality == QualityUnique then
                                                                                ( [ span
                                                                                        [ class "item-editor-unique-origin-badge"
                                                                                        , attribute "data-testid" ("modal-prop-origin-" ++ rowId)
                                                                                        ]
                                                                                        [ text ("✨ " ++ I18n.uiStr ui.languageMode I18n.UiForgeUniqueGrantedLabel ++ " · " ++ src) ]
                                                                                  ]
                                                                                , []
                                                                                )

                                                                            else
                                                                                            let
                                                                                                maybeCtx =
                                                                                                    findAssignedAffixTierContext (ForgeState.affixLegitOnly ui.forge) item session.affixCatalog prop.statId

                                                                                                tierTid =
                                                                                                    "modal-prop-tier-picker-" ++ rowId

                                                                                                isTierOpen =
                                                                                                    ForgeState.openSkillDropdown ui.forge == Just tierTid

                                                                                                effectiveAlvl =
                                                                                                    if item.affixLevel > 0 then
                                                                                                        item.affixLevel

                                                                                                    else
                                                                                                        item.itemLevel

                                                                                                tierControls =
                                                                                                    case maybeCtx of
                                                                                                        Just ctx ->
                                                                                                            if ctx.tierTotal > 1 || not (List.isEmpty ctx.peers) then
                                                                                                                [ div [ class "skill-combobox-inline" ]
                                                                                                                    [ button
                                                                                                                        [ type_ "button"
                                                                                                                        , class "mini-btn"
                                                                                                                        , attribute "data-testid" tierTid
                                                                                                                        , title (I18n.formatAffixUsageTooltip ui.languageMode ctx.entry Nothing)
                                                                                                                        , onClick (ToggleItemEditorSkillDropdown tierTid)
                                                                                                                        ]
                                                                                                                        [ text
                                                                                                                            ((if List.length ctx.entry.statIds > 1 then
                                                                                                                                "[SET] "

                                                                                                                              else
                                                                                                                                ""
                                                                                                                             )
                                                                                                                                ++ I18n.formatTierRank ui.languageMode ctx.tierRank ctx.tierTotal
                                                                                                                                ++ (if isTierOpen then
                                                                                                                                        " ▴"

                                                                                                                                    else
                                                                                                                                        " ▾"
                                                                                                                                   )
                                                                                                                            )
                                                                                                                        ]
                                                                                                                    , if isTierOpen then
                                                                                                                        div [ class "skill-combobox-popover", attribute "data-testid" (tierTid ++ "-popover") ]
                                                                                                                            [ div [ class "skill-combobox-list" ]
                                                                                                                                (List.map
                                                                                                                                    (\e ->
                                                                                                                                        let
                                                                                                                                            ( r, tot ) =
                                                                                                                                                affixTierRank item session.affixCatalog e

                                                                                                                                            alvlOk =
                                                                                                                                                effectiveAlvl <= 0 || e.level <= effectiveAlvl

                                                                                                                                            setTag =
                                                                                                                                                if List.length e.statIds > 1 then
                                                                                                                                                    " [SET]"

                                                                                                                                                else
                                                                                                                                                    ""

                                                                                                                                            summaryTail =
                                                                                                                                                setTag
                                                                                                                                                    ++ " ("
                                                                                                                                                    ++ I18n.formatTierRank ui.languageMode r tot
                                                                                                                                                    ++ ") [aLvl "
                                                                                                                                                    ++ String.fromInt e.level
                                                                                                                                                    ++ "] [Grp "
                                                                                                                                                    ++ String.fromInt e.group
                                                                                                                                                    ++ "]"
                                                                                                                                                    ++ (if String.isEmpty e.summary then
                                                                                                                                                            ""

                                                                                                                                                        else
                                                                                                                                                            " · " ++ e.summary
                                                                                                                                                       )
                                                                                                                                        in
                                                                                                                                        button
                                                                                                                                            [ type_ "button"
                                                                                                                                            , classList
                                                                                                                                                [ ( "skill-combobox-option", True )
                                                                                                                                                , ( "is-selected", e.id == ctx.entry.id )
                                                                                                                                                , ( "is-alvl-ok", alvlOk )
                                                                                                                                                , ( "is-alvl-over", not alvlOk )
                                                                                                                                                ]
                                                                                                                                                                                                            , attribute "data-testid" (tierTid ++ "-opt-" ++ String.fromInt e.id)
                                                                                                                                            , title (I18n.formatAffixUsageTooltip ui.languageMode e Nothing)
                                                                                                                                            , onClick (SetItemAffixSlot item.index ctx.slotIndex (Just e.id) False)
                                                                                                                                            ]
                                                                                                                                            [ text ("#" ++ String.fromInt e.id ++ " ")
                                                                                                                                            , I18n.renderPair ui.languageMode ("affix:" ++ String.fromInt e.id) e.name e.nameKo
                                                                                                                                            , text summaryTail
                                                                                                                                            ]
                                                                                                                                    )
                                                                                                                                    ctx.peers
                                                                                                                                )
                                                                                                                            ]

                                                                                                                      else
                                                                                                                        text ""
                                                                                                                    ]
                                                                                                                ]

                                                                                                            else
                                                                                                                []

                                                                                                        Nothing ->
                                                                                                            []
                                                                                            in
                                                                                            ( [ span
                                                                                                    [ class "item-editor-stat-id-badge"
                                                                                                    , attribute "data-testid" ("modal-prop-origin-" ++ rowId)
                                                                                                    ]
                                                                                                    [ text ("🏷️ " ++ src) ]
                                                                                              ]
                                                                                            , tierControls
                                                                                            )

                                                                        Nothing ->
                                                                            if List.isEmpty item.affixSlots && List.isEmpty item.uniqueEffects then
                                                                                            ( [], [] )

                                                                                        else
                                                                                            let
                                                                                                matches =
                                                                                                    findMatchingAffixesForStat (ForgeState.affixLegitOnly ui.forge) item session.affixCatalog prop.statId

                                                                                                attachTid =
                                                                                                    "modal-prop-attach-affix-" ++ rowId

                                                                                                isAttachOpen =
                                                                                                    ForgeState.openSkillDropdown ui.forge == Just attachTid

                                                                                                attachQuery =
                                                                                                    ForgeState.skillSearchQuery attachTid ui.forge

                                                                                                attachTrimmed =
                                                                                                    String.toLower (String.trim attachQuery)

                                                                                                filteredMatches =
                                                                                                    if String.isEmpty attachTrimmed then
                                                                                                        matches

                                                                                                    else
                                                                                                        List.filter
                                                                                                            (\cand ->
                                                                                                                String.contains attachTrimmed (String.toLower cand.entry.name)
                                                                                                                    || String.contains attachTrimmed (String.toLower cand.entry.nameKo)
                                                                                                                    || String.contains attachTrimmed (String.fromInt cand.entry.id)
                                                                                                                    || String.contains attachTrimmed (String.toLower cand.entry.summary)
                                                                                                            )
                                                                                                            matches

                                                                                                effectiveAlvl =
                                                                                                    if item.affixLevel > 0 then
                                                                                                        item.affixLevel

                                                                                                    else
                                                                                                        item.itemLevel

                                                                                                selectedMatch =
                                                                                                    case ForgeState.selectedAffixCandidate attachTid ui.forge of
                                                                                                        Just sid ->
                                                                                                            matches
                                                                                                                |> List.filter (\c -> c.entry.id == sid)
                                                                                                                |> List.head
                                                                                                                |> (\found ->
                                                                                                                        case found of
                                                                                                                            Just _ ->
                                                                                                                                found

                                                                                                                            Nothing ->
                                                                                                                                List.head matches
                                                                                                                   )

                                                                                                        Nothing ->
                                                                                                            List.head matches

                                                                                                attachControls =
                                                                                                    case selectedMatch of
                                                                                                        Nothing ->
                                                                                                            []

                                                                                                        Just best ->
                                                                                                            let
                                                                                                                bestRole =
                                                                                                                    I18n.uiStr ui.languageMode
                                                                                                                        (if best.entry.isPrefix then
                                                                                                                            I18n.UiForgePrefix

                                                                                                                         else
                                                                                                                            I18n.UiForgeSuffix
                                                                                                                        )

                                                                                                                bestSetTag =
                                                                                                                    if List.length best.entry.statIds > 1 then
                                                                                                                        " [SET]"

                                                                                                                    else
                                                                                                                        ""

                                                                                                                bestTier =
                                                                                                                    I18n.formatTierRank ui.languageMode best.tierRank best.tierTotal

                                                                                                                extraText =
                                                                                                                    I18n.formatExtraCount ui.languageMode (List.length matches - 1)

                                                                                                                itemStatIds =
                                                                                                                    List.map .statId item.detailedProperties

                                                                                                                pickMsgForAffix emptySlotIdx entry =
                                                                                                                    if List.length entry.statIds > 1 && List.any (\sid -> not (List.member sid itemStatIds)) entry.statIds then
                                                                                                                        OpenAffixGroupConfirm
                                                                                                                            { itemIndex = item.index
                                                                                                                            , slotIndex = emptySlotIdx
                                                                                                                            , affixId = entry.id
                                                                                                                            , affixName = entry.name
                                                                                                                            , affixNameKo = entry.nameKo
                                                                                                                            , groupSummary = entry.summary
                                                                                                                            }

                                                                                                                    else
                                                                                                                        SetItemAffixSlot item.index emptySlotIdx (Just entry.id) False

                                                                                                                quickInsertBtn =
                                                                                                                    case best.targetSlot of
                                                                                                                        Just emptySlotIdx ->
                                                                                                                            [ button
                                                                                                                                [ type_ "button"
                                                                                                                                , class "mini-btn"
                                                                                                                                , attribute "data-testid" ("modal-prop-attach-quick-" ++ rowId)
                                                                                                                                , title (I18n.formatSlotApplyTooltip ui.languageMode (item.quality == QualityRare || item.quality == QualityCrafted) best.entry.isPrefix emptySlotIdx)
                                                                                                                                , onClick (pickMsgForAffix emptySlotIdx best.entry)
                                                                                                                                ]
                                                                                                                                [ text "▲" ]
                                                                                                                            ]

                                                                                                                        Nothing ->
                                                                                                                            []
                                                                                                            in
                                                                                                            [ div [ class "skill-combobox-inline" ]
                                                                                                                [ button
                                                                                                                    [ type_ "button"
                                                                                                                    , class "mini-btn"
                                                                                                                    , attribute "data-testid" attachTid
                                                                                                                    , title (I18n.formatAffixUsageTooltip ui.languageMode best.entry Nothing)
                                                                                                                    , onClick (ToggleItemEditorSkillDropdown attachTid)
                                                                                                                    ]
                                                                                                                    [ text (bestRole ++ " #" ++ String.fromInt best.entry.id ++ " ")
                                                                                                                    , I18n.renderPair ui.languageMode ("affix:" ++ String.fromInt best.entry.id) best.entry.name best.entry.nameKo
                                                                                                                    , text
                                                                                                                        (bestSetTag
                                                                                                                            ++ " ("
                                                                                                                            ++ bestTier
                                                                                                                            ++ ")"
                                                                                                                            ++ extraText
                                                                                                                            ++ " "
                                                                                                                            ++ (if isAttachOpen then
                                                                                                                                    "▴"

                                                                                                                                else
                                                                                                                                    "▾"
                                                                                                                               )
                                                                                                                        )
                                                                                                                    ]
                                                                                                                , if isAttachOpen then
                                                                                                                    div [ class "skill-combobox-popover", attribute "data-testid" (attachTid ++ "-popover") ]
                                                                                                                        [ div [ class "skill-param-search-row" ]
                                                                                                                            [ input
                                                                                                                                [ type_ "text"
                                                                                                                                , class "item-editor-input skill-param-search-input"
                                                                                                                                , attribute "data-testid" (attachTid ++ "-search")
                                                                                                                                , placeholder (I18n.uiStr ui.languageMode I18n.UiForgeSearchAffixPlaceholder)
                                                                                                                                , value attachQuery
                                                                                                                                , onInput (SetItemEditorSkillSearch attachTid)
                                                                                                                                ]
                                                                                                                                []
                                                                                                                            , span [ class "skill-param-search-count" ]
                                                                                                                                [ text (String.fromInt (List.length filteredMatches) ++ "/" ++ String.fromInt (List.length matches)) ]
                                                                                                                            ]
                                                                                                                        , div [ class "skill-combobox-list" ]
                                                                                                                            (if List.isEmpty filteredMatches then
                                                                                                                                [ div [ class "skill-combobox-empty" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeNoMatchingAffixes ] ]

                                                                                                                             else
                                                                                                                                List.map
                                                                                                                                    (\cand ->
                                                                                                                                        let
                                                                                                                                            alvlOk =
                                                                                                                                                effectiveAlvl <= 0 || cand.entry.level <= effectiveAlvl

                                                                                                                                            roleTag =
                                                                                                                                                I18n.uiStr ui.languageMode
                                                                                                                                                    (if cand.entry.isPrefix then
                                                                                                                                                        I18n.UiForgePrefix

                                                                                                                                                     else
                                                                                                                                                        I18n.UiForgeSuffix
                                                                                                                                                    )
                                                                                                                                                    ++ " "

                                                                                                                                            setTag =
                                                                                                                                                if List.length cand.entry.statIds > 1 then
                                                                                                                                                    " [SET]"

                                                                                                                                                else
                                                                                                                                                    ""

                                                                                                                                            tierStr =
                                                                                                                                                setTag ++ " (" ++ I18n.formatTierRank ui.languageMode cand.tierRank cand.tierTotal ++ ")"

                                                                                                                                            ( isDisabled, slotTooltip ) =
                                                                                                                                                case cand.targetSlot of
                                                                                                                                                    Just emptySlotIdx ->
                                                                                                                                                        ( False
                                                                                                                                                        , I18n.formatSlotApplyTooltip ui.languageMode (item.quality == QualityRare || item.quality == QualityCrafted) cand.entry.isPrefix emptySlotIdx
                                                                                                                                                        )

                                                                                                                                                    Nothing ->
                                                                                                                                                        ( True
                                                                                                                                                        , ""
                                                                                                                                                        )

                                                                                                                                            optionTitle =
                                                                                                                                                I18n.formatAffixUsageTooltip ui.languageMode cand.entry (Just slotTooltip)

                                                                                                                                            tailStr =
                                                                                                                                                tierStr
                                                                                                                                                    ++ " [aLvl "
                                                                                                                                                    ++ String.fromInt cand.entry.level
                                                                                                                                                    ++ "] [Grp "
                                                                                                                                                    ++ String.fromInt cand.entry.group
                                                                                                                                                    ++ "]"
                                                                                                                                                    ++ (if String.isEmpty cand.entry.summary then
                                                                                                                                                            ""

                                                                                                                                                        else
                                                                                                                                                            " · " ++ cand.entry.summary
                                                                                                                                                       )
                                                                                                                                        in
                                                                                                                                        button
                                                                                                                                            [ type_ "button"
                                                                                                                                            , classList
                                                                                                                                                [ ( "skill-combobox-option", True )
                                                                                                                                                , ( "is-selected", cand.entry.id == best.entry.id )
                                                                                                                                                , ( "is-alvl-ok", alvlOk )
                                                                                                                                                , ( "is-alvl-over", not alvlOk )
                                                                                                                                                ]
                                                                                                                                            , disabled isDisabled
                                                                                                                                            , title optionTitle
                                                                                                                                            , attribute "data-testid" (attachTid ++ "-opt-" ++ String.fromInt cand.entry.id)
                                                                                                                                            , onClick (SelectItemEditorAffixCandidate attachTid cand.entry.id)
                                                                                                                                            ]
                                                                                                                                            [ text (roleTag ++ "#" ++ String.fromInt cand.entry.id ++ " ")
                                                                                                                                            , I18n.renderPair ui.languageMode ("affix:" ++ String.fromInt cand.entry.id) cand.entry.name cand.entry.nameKo
                                                                                                                                            , text tailStr
                                                                                                                                            ]
                                                                                                                                    )
                                                                                                                                    (List.take 80 filteredMatches)
                                                                                                                            )
                                                                                                                        ]

                                                                                                                  else
                                                                                                                    text ""
                                                                                                                ]
                                                                                                            ]
                                                                                                                ++ quickInsertBtn
                                                                                            in
                                                                                            ( [ span
                                                                                                    [ class "item-editor-stat-id-badge"
                                                                                                    , attribute "data-testid" ("modal-prop-origin-" ++ rowId)
                                                                                                    ]
                                                                                                    [ I18n.uiHtml ui.languageMode I18n.UiForgeCustomOrigin ]
                                                                                              ]
                                                                                            , attachControls
                                                                                            )
                                                                isAffixHighlighted =
                                                                    item.quality
                                                                        /= QualityUnique
                                                                        && prop.affixSource
                                                                        /= Nothing
                                                                        && (case selectedAffixEntry of
                                                                                Just entry ->
                                                                                    List.member prop.statId entry.statIds

                                                                                Nothing ->
                                                                                    False
                                                                           )
                                                            in
                                                            div
                                                                [ classList
                                                                    [ ( "item-editor-prop-row", True )
                                                                    , ( "is-affix-highlighted", isAffixHighlighted )
                                                                    ]
                                                                , attribute "data-testid" ("modal-prop-row-" ++ rowId)
                                                                ]
                                                                ([ div [ class "item-editor-prop-header" ]
                                                                    [ div [ class "item-editor-prop-title" ]
                                                                        ([ span [ class "item-editor-stat-id-badge" ] [ text ("#" ++ String.fromInt prop.statId) ]
                                                                         , span [] [ I18n.renderPair ui.languageMode ("stat:" ++ String.fromInt prop.statId) prop.name prop.labelKo ]
                                                                         , if keyed || prop.param /= 0 then
                                                                             span [ class "item-editor-stat-id-badge" ] [ text ("p:" ++ String.fromInt prop.param) ]

                                                                           else
                                                                             text ""
                                                                         ]
                                                                            ++ originBadgeNodes
                                                                        )
                                                                    , button
                                                                        [ class "item-editor-prop-delete-btn"
                                                                        , attribute "data-testid" ("modal-remove-prop-" ++ rowId)
                                                                        , title (I18n.uiStr ui.languageMode I18n.UiForgeRemovePropHint)
                                                                        , onClick (rowEdit Protocol.RemoveProperty (RemoveItemProperty item.index prop.statId))
                                                                        ]
                                                                        [ text "🗑️" ]
                                                                    ]
                                                                 ]
                                                                    ++ (if List.isEmpty affixRowNodes then
                                                                            []

                                                                        else
                                                                            [ div [ class "item-editor-prop-affix-row", attribute "data-testid" ("modal-prop-affix-row-" ++ rowId) ] affixRowNodes ]
                                                                       )
                                                                    ++ (case ItemForge.classifyProperty prop of
                                                                            SingleSkillProperty ->
                                                                                [ div [ class "item-editor-prop-controls", attribute "data-testid" ("modal-single-skill-" ++ String.fromInt prop.param) ]
                                                                                    [ div [ class "stepper-stack" ]
                                                                                        [ div [ class "stepper-input-row" ]
                                                                                            [ viewInlineIntInput ui
                                                                                                "item-editor-input item-editor-prop-num"
                                                                                                ("single_skill:" ++ String.fromInt item.index ++ ":" ++ String.fromInt prop.param)
                                                                                                prop.value
                                                                                                ("modal-single-skill-input-" ++ String.fromInt prop.param)
                                                                                            , span [ class "item-editor-param-label" ]
                                                                                                [ I18n.renderPair ui.languageMode
                                                                                                    ("skill_preview:" ++ String.fromInt prop.param)
                                                                                                    (Maybe.withDefault ("Skill #" ++ String.fromInt prop.param) prop.paramPreview)
                                                                                                    (Maybe.withDefault "" prop.paramPreviewKo)
                                                                                                , text " (1..7)"
                                                                                                ]
                                                                                            ]
                                                                                        , div [ class "stepper-btn-row" ]
                                                                                            [ button [ class "mini-btn", onClick (SetItemSingleSkillBonus item.index prop.param (max 1 (prop.value - 1))) ] [ text "-1" ]
                                                                                            , button [ class "mini-btn", onClick (SetItemSingleSkillBonus item.index prop.param (min 7 (prop.value + 1))) ] [ text "+1" ]
                                                                                            ]
                                                                                        ]
                                                                                    ]
                                                                                ]

                                                                            SkillChargesProperty { skillId, level, current, maxCharges } ->
                                                                                [ div [ class "item-editor-prop-controls", attribute "data-testid" ("modal-charge-row-" ++ String.fromInt skillId) ]
                                                                                    [ div [ class "stepper-stack" ]
                                                                                        [ div [ class "stepper-input-row" ]
                                                                                            [ viewInlineIntInput ui
                                                                                                "item-editor-input item-editor-prop-num"
                                                                                                ("skill_charges:" ++ String.fromInt item.index ++ ":" ++ String.fromInt skillId ++ ":" ++ String.fromInt level)
                                                                                                current
                                                                                                ("modal-charge-input-" ++ String.fromInt skillId)
                                                                                            , span [ class "item-editor-param-label" ] [ text ("/ " ++ String.fromInt maxCharges ++ " charges (Lv." ++ String.fromInt level ++ ")") ]
                                                                                            ]
                                                                                        , div [ class "stepper-btn-row" ]
                                                                                            [ button [ class "mini-btn", onClick (SetItemSkillCharges item.index skillId level (max 0 (current - 1))) ] [ text "-1" ]
                                                                                            , button [ class "mini-btn", onClick (SetItemSkillCharges item.index skillId level (min maxCharges (current + 1))) ] [ text "+1" ]
                                                                                            ]
                                                                                        ]
                                                                                    ]
                                                                                ]

                                                                            StandardProperty ->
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
                                                                                                    (fieldKey "item_prop")
                                                                                                    prop.value
                                                                                                    ("modal-prop-input-" ++ rowId)
                                                                                                 , span [ class "item-editor-param-label" ]
                                                                                                    [ text
                                                                                                        (prop.valueLabel
                                                                                                            ++ " ("
                                                                                                            ++ String.fromInt effMin
                                                                                                            ++ ".."
                                                                                                            ++ String.fromInt effMax
                                                                                                            ++ (if isAffixClamped then
                                                                                                                    I18n.uiStr ui.languageMode I18n.UiForgeAffixSuffixTag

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
                                                                                                                    , attribute "data-testid" ("modal-prop-affix-range-toggle-" ++ rowId)
                                                                                                                    , title (I18n.uiStr ui.languageMode (if prop.affixRangeStrict then I18n.UiForgeLockAffixHint else I18n.UiForgeFreeRangeHint))
                                                                                                                    , onClick (SetAffixRangeStrict item.index prop.statId prop.param (not prop.affixRangeStrict))
                                                                                                                    ]
                                                                                                                    [ I18n.uiHtml ui.languageMode (if prop.affixRangeStrict then I18n.UiForgeFixBtn else I18n.UiForgeFreeBtn) ]
                                                                                                                ]

                                                                                                            _ ->
                                                                                                                []
                                                                                                       )
                                                                                                )
                                                                                            , div [ class "stepper-btn-row" ]
                                                                                                [ button [ class "mini-btn", disabled (isAffixClamped && prop.value - 1 < effMin), onClick (adjust -1) ] [ text "-1" ]
                                                                                                , button [ class "mini-btn", attribute "data-testid" ("modal-prop-increment-" ++ rowId), disabled (isAffixClamped && prop.value + 1 > effMax), onClick (adjust 1) ] [ text "+1" ]
                                                                                                , button [ class "mini-btn", disabled (isAffixClamped && prop.value - 10 < effMin), onClick (adjust -10) ] [ text "-10" ]
                                                                                                , button [ class "mini-btn", disabled (isAffixClamped && prop.value + 10 > effMax), onClick (adjust 10) ] [ text "+10" ]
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
                                                                                                            (fieldKey "item_param")
                                                                                                            ("modal-prop-param-input-" ++ rowId)
                                                                                                            0
                                                                                                            maxParam
                                                                                                            prop.param
                                                                                                            changeParam
                                                                                                in
                                                                                                viewParamRows
                                                                                                    ui
                                                                                                    session.paramCatalog
                                                                                                    prop.paramKind
                                                                                                    prop.paramLabel
                                                                                                    maxParam
                                                                                                    prop.param
                                                                                                    (fieldKey "item_param_lvl")
                                                                                                    ("modal-prop-param-input-" ++ rowId)
                                                                                                    changeParam
                                                                                                    rawInput
                                                                                                    prop.paramPreview
                                                                                                    prop.paramPreviewKo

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
                                , div
                                    [ classList
                                        [ ( "item-editor-col", True )
                                        , ( "item-editor-col-3", True )
                                        , ( "is-readonly-body", isQuantityOnly )
                                        ]
                                    ]
                                    [ div [ class "item-editor-col-title" ]
                                        [ span [] [ I18n.uiHtml ui.languageMode I18n.UiForgeSearchInject ]
                                        , span [ class "meta-line" ]
                                            [ I18n.uiHtmlWithPrefix ui.languageMode
                                                (String.fromInt (List.length filteredCatalog)
                                                    ++ " / "
                                                    ++ String.fromInt (List.length session.statCatalog)
                                                    ++ " "
                                                )
                                                I18n.UiForgeStatsUnit
                                            ]
                                        ]
                                    , div [ class "item-editor-search-box" ]
                                        [ input
                                            [ class "item-editor-input"
                                            , attribute "data-testid" "item-editor-stat-search"
                                            , placeholder (I18n.uiStr ui.languageMode I18n.UiForgeSearchStatPlaceholder)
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
                                                    [ span [] [ I18n.renderPairWithPrefix ui.languageMode ("#" ++ String.fromInt entry.statId ++ " ") ("stat:" ++ String.fromInt entry.statId) entry.name entry.labelKo ]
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
                                            div [ class "meta-line" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeSelectStatPrompt ]

                                        Just sel ->
                                            let
                                                maxParam =
                                                    ItemForge.maxParamForBits sel.paramBits

                                                injectParam =
                                                    ForgeState.injectParam ui.forge

                                                occupied =
                                                    List.any
                                                        (\prop ->
                                                            prop.statId == sel.statId
                                                                && (not (ItemForge.supportsPropertyKey session.itemDialect sel.paramBits) || prop.param == injectParam)
                                                        )
                                                        item.detailedProperties
                                            in
                                            div [ class "item-editor-injector-panel", attribute "data-testid" "item-editor-injector-panel" ]
                                                ([ div [ class "item-editor-prop-title" ]
                                                    [ I18n.renderPairWithPrefix ui.languageMode ("#" ++ String.fromInt sel.statId ++ " ") ("stat:" ++ String.fromInt sel.statId) sel.name sel.labelKo ]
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
                                                            , disabled occupied
                                                            , onClick (AddItemProperty item.index sel.statId (ForgeState.injectValue ui.forge) injectParam)
                                                            ]
                                                            [ I18n.uiHtml ui.languageMode I18n.UiForgeAddBtn ]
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
                                    [ I18n.uiHtml ui.languageMode
                                        (if isDraftDirty then
                                            I18n.UiForgeDraftDirty

                                         else
                                            I18n.UiForgeDraftReady
                                        )
                                    ]
                                , div [ class "row-actions" ]
                                    [ button
                                        [ class "mini-btn"
                                        , attribute "data-testid" "btn-forge-undo"
                                        , disabled (not canDraftUndo)
                                        , onClick ClickUndo
                                        ]
                                        [ I18n.uiHtmlWithPrefix ui.languageMode "↩ " I18n.UiUndo ]
                                    , button
                                        [ class "mini-btn"
                                        , attribute "data-testid" "btn-forge-redo"
                                        , disabled (not canDraftRedo)
                                        , onClick ClickRedo
                                        ]
                                        [ I18n.uiHtmlWithPrefix ui.languageMode "↪ " I18n.UiRedo ]
                                    , button
                                        [ class "mini-btn"
                                        , attribute "data-testid" "btn-forge-apply"
                                        , disabled (not isDraftDirty)
                                        , onClick ApplyItemForgeDraft
                                        ]
                                        [ I18n.uiHtml ui.languageMode I18n.UiForgeSaveBtn ]
                                    , button
                                        [ class "mini-btn"
                                        , attribute "data-testid" "btn-forge-discard"
                                        , onClick CloseItemEditorModal
                                        ]
                                        [ I18n.uiHtml ui.languageMode I18n.UiForgeDiscardBtn ]
                                    ]
                                ]
                            , viewUnidentifyConfirmDialog ui item
                            , viewQualityConfirmDialog ui item
                            , viewAffixGroupConfirmDialog ui
                            , viewForgeCloseConfirmDialog ui isDraftDirty
                            , if ForgeState.uniquePickerOpen ui.forge && not isFullyImmutable && not isQuantityOnly then
                                viewUniquePicker ui session item

                              else
                                text ""
                            ]
                        ]


viewUniquePicker : UiState -> SessionView -> ItemCardView -> Html Msg
viewUniquePicker ui session item =
    let
        isFree =
            ForgeState.uniqueFreeMode ui.forge

        itemBase =
            String.trim item.code

        queryLower =
            String.toLower (String.trim (ForgeState.uniqueSearchQuery ui.forge))

        baseFiltered =
            if isFree then
                session.uniqueCatalog

            else
                List.filter (\u -> String.trim u.baseCode == itemBase) session.uniqueCatalog

        filtered =
            if String.isEmpty queryLower then
                baseFiltered

            else
                List.filter
                    (\u ->
                        String.contains queryLower (String.toLower u.nameEn)
                            || String.contains queryLower (String.toLower u.nameKo)
                            || String.contains queryLower (String.toLower u.baseCode)
                            || String.contains queryLower (String.fromInt u.id)
                    )
                    baseFiltered

        renderUniqueOption entry =
            button
                [ type_ "button"
                , class "unique-picker-option"
                , attribute "data-testid" ("modal-unique-option-" ++ String.fromInt entry.id)
                , onClick (ConvertItemToUnique item.index entry.id isFree)
                ]
                [ span [ class "unique-picker-name" ] [ I18n.renderPair ui.languageMode ("unique_catalog:" ++ String.fromInt entry.id) entry.nameEn entry.nameKo ]
                , span [ class "unique-picker-meta" ]
                    [ text ("[" ++ entry.baseCode ++ "] · Lv " ++ String.fromInt entry.levelReq) ]
                ]

        stopPropDialog =
            custom "click" (Decode.succeed { message = NoOp, stopPropagation = True, preventDefault = False })
    in
    div [ class "unidentify-confirm-overlay", attribute "data-testid" "modal-unique-picker", onClick ToggleUniquePicker ]
        [ div [ class "unidentify-confirm-dialog unique-picker-dialog", stopPropDialog ]
            [ div [ class "unique-picker-header" ]
                [ div [ class "unidentify-confirm-title" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeUniqueModalTitle ]
                , button
                    [ type_ "button"
                    , class "btn-ghost"
                    , attribute "data-testid" "modal-unique-close"
                    , onClick ToggleUniquePicker
                    ]
                    [ text "✕" ]
                ]
            , div [ class "unique-picker-modes" ]
                [ button
                    [ type_ "button"
                    , classList [ ( "mini-btn", True ), ( "is-active", not isFree ) ]
                    , attribute "data-testid" "modal-unique-mode-legit"
                    , onClick (SetUniqueFreeMode False)
                    ]
                    [ I18n.uiHtml ui.languageMode I18n.UiForgeUniqueModeLegit ]
                , button
                    [ type_ "button"
                    , classList [ ( "mini-btn", True ), ( "is-active", isFree ) ]
                    , attribute "data-testid" "modal-unique-mode-free"
                    , onClick (SetUniqueFreeMode True)
                    ]
                    [ I18n.uiHtml ui.languageMode I18n.UiForgeUniqueModeFree ]
                ]
            , input
                [ type_ "text"
                , class "skill-combobox-search"
                , attribute "data-testid" "modal-unique-search"
                , placeholder (I18n.uiStr ui.languageMode I18n.UiForgeUniqueSearchPlaceholder)
                , value (ForgeState.uniqueSearchQuery ui.forge)
                , onInput SetUniqueSearchQuery
                ]
                []
            , if List.isEmpty baseFiltered && not isFree then
                div [ class "unique-picker-empty" ]
                    [ span [] [ I18n.uiHtml ui.languageMode I18n.UiForgeUniqueNoMatchLegit ]
                    , button
                        [ type_ "button"
                        , class "mini-btn"
                        , attribute "data-testid" "modal-unique-switch-free"
                        , onClick (SetUniqueFreeMode True)
                        ]
                        [ I18n.uiHtml ui.languageMode I18n.UiForgeUniqueSwitchFreeBtn ]
                    ]

              else
                div [ class "unique-picker-list" ]
                    (List.map renderUniqueOption (List.take 120 filtered))
            ]
        ]


