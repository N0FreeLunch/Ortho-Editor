module Component.Containers.Forge.Shared exposing (viewItemEditorNoticeBar, viewNumericStepper, viewNumericStepperWithAction, viewParamRows)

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


viewParamRows : UiState -> ParamCatalogView -> StatParamKind -> String -> Int -> Int -> String -> String -> (Int -> Msg) -> Html Msg -> Maybe String -> Maybe String -> List (Html Msg)
viewParamRows ui catalog kind paramLabel maxParam currentParam lvlFieldKey tid onSelect fallbackInput maybePreview maybePreviewKo =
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
                                [ text (I18n.resolvePair ui.languageMode ("param:" ++ String.fromInt opt.value) opt.label opt.labelKo |> I18n.textOf) ]
                        )
                        optionsList
                    )

        renderSearchableParamSelect searchPlaceholderKey emptyMsgKey i18nPrefix selectTid selectedVal optionsList onPick =
            if List.isEmpty optionsList then
                fallbackInput

            else
                let
                    isOpen =
                        ForgeState.openSkillDropdown ui.forge == Just selectTid

                    selectedOptionNode =
                        optionsList
                            |> List.filter (\opt -> opt.value == selectedVal)
                            |> List.head
                            |> Maybe.map (\opt -> I18n.renderPair ui.languageMode (i18nPrefix ++ String.fromInt opt.value) opt.label opt.labelKo)
                            |> Maybe.withDefault (text ("#" ++ String.fromInt selectedVal))

                    query =
                        ForgeState.skillSearchQuery selectTid ui.forge

                    trimmed =
                        String.toLower (String.trim query)

                    filtered =
                        if String.isEmpty trimmed then
                            optionsList

                        else
                            List.filter
                                (\opt ->
                                    String.contains trimmed (String.toLower opt.label)
                                        || String.contains trimmed (String.toLower opt.labelKo)
                                )
                                optionsList
                in
                div [ class "skill-combobox", attribute "data-testid" selectTid ]
                    [ button
                        [ type_ "button"
                        , classList [ ( "item-editor-input", True ), ( "skill-combobox-trigger", True ), ( "is-open", isOpen ) ]
                        , attribute "data-testid" (selectTid ++ "-toggle")
                        , onClick (ToggleItemEditorSkillDropdown selectTid)
                        ]
                        [ span [ class "skill-combobox-value" ] [ selectedOptionNode ]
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
                                    , placeholder (I18n.uiStr ui.languageMode searchPlaceholderKey)
                                    , value query
                                    , onInput (SetItemEditorSkillSearch selectTid)
                                    ]
                                    []
                                , span [ class "skill-param-search-count" ]
                                    [ text (String.fromInt (List.length filtered) ++ "/" ++ String.fromInt (List.length optionsList)) ]
                                ]
                            , div [ class "skill-combobox-list" ]
                                (if List.isEmpty filtered then
                                    [ div [ class "skill-combobox-empty" ] [ I18n.uiHtml ui.languageMode emptyMsgKey ] ]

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
                                                [ I18n.renderPair ui.languageMode (i18nPrefix ++ String.fromInt opt.value) opt.label opt.labelKo ]
                                        )
                                        filtered
                                )
                            ]

                      else
                        text ""
                    ]

        renderSearchableSkillSelect =
            renderSearchableParamSelect I18n.UiForgeSearchSkillPlaceholder I18n.UiForgeNoMatchingSkills "param_skill:"

        renderSearchableMonsterTypeSelect =
            renderSearchableParamSelect I18n.UiForgeSearchMonsterTypePlaceholder I18n.UiForgeNoMatchingMonsterTypes "param_montype:"

        previewOrRange =
            case maybePreview of
                Just preview ->
                    span [ class "item-editor-stat-id-badge" ]
                        [ I18n.renderPair ui.languageMode ("param_preview:" ++ tid) preview (Maybe.withDefault "" maybePreviewKo) ]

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

        ParamMonsterType ->
            singleRow (renderSearchableMonsterTypeSelect tid currentParam catalog.monsterTypes onSelect)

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
                    [ viewNumericStepperWithAction ui lvlFieldKey (tid ++ "-level") unpacked.level (\lvl -> onSelect (ItemForge.packSkillParam catalog.packedSkill unpacked.skillId lvl)) [ span [ class "item-editor-param-label" ] [ text (I18n.uiStr ui.languageMode I18n.UiForgeSkillLv ++ " (" ++ String.fromInt minLvl ++ ".." ++ String.fromInt maxLvl ++ ")") ] ]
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
        focusedProperty itemIndex statId savedParam =
            if itemIndex == item.index then
                ItemForge.findItemCardProperty item statId savedParam

            else
                Nothing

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

                            ItemPropertyValueTarget { itemIndex, statId, savedParam } ->
                                focusedProperty itemIndex statId savedParam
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

                            ItemPropertyParamTarget { itemIndex, statId, savedParam } ->
                                focusedProperty itemIndex statId savedParam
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

                            ItemPropertySkillLevelTarget { itemIndex, statId, savedParam } ->
                                focusedProperty itemIndex statId savedParam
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
                            ( "is-idle", I18n.uiStr ui.languageMode I18n.UiForgeNoticeTip )
    in
    div
        [ class ("item-editor-notice-bar " ++ levelClass)
        , attribute "data-testid" "item-editor-notice"
        ]
        [ text messageText ]


