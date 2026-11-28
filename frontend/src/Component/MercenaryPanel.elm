module Component.MercenaryPanel exposing (view)

import Domain.I18n as I18n exposing (DisplayLanguageMode, UiKey(..))
import Generated.Protocol exposing (ItemCardView, MercNameOptionView, MercStatsView, MercSubtypeOptionView, MercSummaryView)
import Html exposing (Html, button, div, h2, h3, input, section, span, text)
import Html.Attributes exposing (attribute, class, classList, disabled, placeholder, type_, value)
import Html.Events exposing (on, onClick, onInput)
import Json.Decode
import Update exposing (Msg(..))


view : DisplayLanguageMode -> MercSummaryView -> Bool -> String -> List ItemCardView -> List ItemCardView -> Html Msg
view langMode merc nameDropdownOpen nameQuery mercItems mercReplacedItems =
    section [ class "glass-panel merc-summary-card", attribute "data-testid" "merc-summary" ]
        [ div [ class "panel-header" ]
            [ div []
                [ div [ class "brand-title-row" ]
                    [ h2 [] [ I18n.uiHtml langMode UiMercSummary ]
                    , if merc.persistenceSupported then
                        span [ class "persisted-badge", attribute "data-testid" "merc-persisted-badge" ]
                            [ I18n.uiHtml langMode UiMercSavedBadge ]

                      else
                        span [ class "readonly-badge", attribute "data-testid" "merc-preview-badge" ]
                            [ I18n.uiHtml langMode UiMercPreviewBadge ]
                    ]
                , div [ class "meta-line", attribute "data-testid" "merc-identity" ]
                    [ if merc.hired then
                        let
                            nameNode =
                                if String.isEmpty merc.name then
                                    []

                                else
                                    [ I18n.renderPair langMode ("merc_name:" ++ String.fromInt merc.nameId) merc.name merc.nameKo
                                    , text " · "
                                    ]
                        in
                        span []
                            (nameNode
                                ++ [ text (merc.className ++ " · " ++ String.fromInt merc.equippedCount ++ " equipped") ]
                            )

                      else if merc.persistenceSupported then
                        I18n.uiHtml langMode UiMercUnhiredHire

                      else
                        I18n.uiHtml langMode UiMercUnhiredPreview
                    ]
                ]
            , viewLevelStepper merc.persistenceSupported merc.stats.level
            ]
        , case ( merc.persistenceSupported, merc.previewOnlyReason ) of
            ( False, Just reason ) ->
                div [ class "readonly-note", attribute "data-testid" "merc-preview-note" ]
                    [ text reason ]

            ( False, Nothing ) ->
                div [ class "readonly-note", attribute "data-testid" "merc-preview-note" ]
                    [ text "Read-only: mercenary changes are not saved to .d2s yet." ]

            ( True, _ ) ->
                text ""
        , div [ class "merc-act-bar", attribute "data-testid" "merc-act-selector" ]
            [ actButton langMode merc.persistenceSupported merc.actIndex 1 UiMercAct1
            , actButton langMode merc.persistenceSupported merc.actIndex 2 UiMercAct2
            , actButton langMode merc.persistenceSupported merc.actIndex 3 UiMercAct3
            , actButton langMode merc.persistenceSupported merc.actIndex 5 UiMercAct5
            ]
        , if not (List.isEmpty mercReplacedItems) then
            div [ class "merc-staging-warning", attribute "data-testid" "merc-summary-staging-warning" ]
                [ span []
                    [ text
                        ("⚠️ "
                            ++ String.fromInt (List.length mercReplacedItems)
                            ++ " item(s) moved to Replaced Staging. Restore here or open Equipment tab (Mercenary Station) to Reclaim / Discard before .d2s export."
                        )
                    ]
                , button
                    [ type_ "button"
                    , class "btn-restore-merc"
                    , attribute "data-testid" "merc-summary-restore-btn"
                    , disabled (not merc.persistenceSupported)
                    , onClick RestoreReplacedMerc
                    ]
                    [ text "↩️ Restore" ]
                ]

          else
            text ""
        , viewMercSubtypeSelector langMode merc
        , viewMercNameSelector langMode merc nameDropdownOpen nameQuery
        , viewMercStatBreakdown merc.stats
        , viewMercAuras langMode merc mercItems
        , viewMercResGrid1x4 langMode merc.stats
        ]


viewLevelStepper : Bool -> Int -> Html Msg
viewLevelStepper editable lvl =
    div [ class "stepper merc-level-stepper" ]
        [ input
            [ class "merc-lvl-input"
            , type_ "text"
            , attribute "inputmode" "numeric"
            , attribute "data-testid" "merc-level-input"
            , disabled (not editable)
            , value (String.fromInt lvl)
            , onInput
                (\raw ->
                    raw
                        |> String.toInt
                        |> Maybe.withDefault lvl
                        |> SetMercLevelExact
                )
            ]
            []
        , span [ class "step-val", attribute "data-testid" "merc-level-value" ]
            [ text ("Lv " ++ String.fromInt lvl) ]
        , button
            [ class "step-btn"
            , attribute "data-testid" "merc-lvl-minus"
            , disabled (not editable || lvl <= 1)
            , on "click" (stepClickDecoder False -1 -5)
            ]
            [ text "-1" ]
        , button
            [ class "step-btn"
            , attribute "data-testid" "merc-lvl-plus"
            , disabled (not editable || lvl >= 98)
            , on "click" (stepClickDecoder False 1 5)
            ]
            [ text "+1" ]
        , button
            [ class "step-btn"
            , attribute "data-testid" "merc-lvl-minus5"
            , disabled (not editable || lvl <= 1)
            , onClick (AdjustMercLevel -5)
            ]
            [ text "-5" ]
        , button
            [ class "step-btn"
            , attribute "data-testid" "merc-lvl-plus5"
            , disabled (not editable || lvl >= 98)
            , onClick (AdjustMercLevel 5)
            ]
            [ text "+5" ]
        ]


stepClickDecoder : Bool -> Int -> Int -> Json.Decode.Decoder Msg
stepClickDecoder _ normalDelta shiftDelta =
    Json.Decode.field "shiftKey" Json.Decode.bool
        |> Json.Decode.maybe
        |> Json.Decode.map (Maybe.withDefault False)
        |> Json.Decode.map
            (\isShift ->
                AdjustMercLevel
                    (if isShift then
                        shiftDelta

                     else
                        normalDelta
                    )
            )


actButton : DisplayLanguageMode -> Bool -> Int -> Int -> UiKey -> Html Msg
actButton langMode editable activeAct targetAct labelKey =
    button
        [ classList [ ( "seg-btn", True ), ( "is-active", activeAct == targetAct ) ]
        , attribute "data-testid" ("merc-act-" ++ String.fromInt targetAct)
        , disabled (not editable)
        , onClick (SelectMercAct targetAct)
        ]
        [ I18n.uiHtml langMode labelKey ]


viewMercSubtypeSelector : DisplayLanguageMode -> MercSummaryView -> Html Msg
viewMercSubtypeSelector langMode merc =
    if not merc.hired || List.isEmpty merc.availableSubtypes then
        text ""

    else
        div [ class "merc-subtype-bar", attribute "data-testid" "merc-subtype-selector" ]
            (List.map
                (\opt ->
                    button
                        [ classList
                            [ ( "seg-btn", True )
                            , ( "is-active", opt.subtypeId == merc.subtypeId )
                            ]
                        , attribute "data-testid" ("merc-subtype-" ++ String.fromInt opt.subtypeId)
                        , disabled (not merc.persistenceSupported)
                        , onClick (SelectMercSubtype merc.actIndex opt.subtypeId)
                        ]
                        [ I18n.renderPair langMode ("merc_sub:" ++ String.fromInt opt.subtypeId) opt.label opt.labelKo ]
                )
                merc.availableSubtypes
            )


viewMercNameSelector : DisplayLanguageMode -> MercSummaryView -> Bool -> String -> Html Msg
viewMercNameSelector langMode merc isOpen nameQuery =
    if not merc.hired || List.isEmpty merc.availableNames then
        text ""

    else
        let
            trimmed =
                String.trim (String.toLower nameQuery)

            matchesQuery opt =
                String.isEmpty trimmed
                    || String.contains trimmed (String.toLower opt.name)
                    || String.contains trimmed (String.toLower opt.nameKo)

            filtered =
                List.filter matchesQuery merc.availableNames

            selectedNode =
                if String.isEmpty merc.name then
                    I18n.uiHtml langMode UiMercSelectName

                else
                    I18n.renderPair langMode ("merc_name:" ++ String.fromInt merc.nameId) merc.name merc.nameKo
        in
        div [ class "skill-combobox", attribute "data-testid" "merc-name-selector" ]
            [ button
                [ type_ "button"
                , classList
                    [ ( "item-editor-input", True )
                    , ( "skill-combobox-trigger", True )
                    , ( "is-open", isOpen )
                    ]
                , attribute "data-testid" "merc-name-toggle"
                , disabled (not merc.persistenceSupported)
                , onClick ToggleMercNameDropdown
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
                div [ class "skill-combobox-popover", attribute "data-testid" "merc-name-popover" ]
                    [ div [ class "skill-param-search-row" ]
                        [ input
                            [ type_ "text"
                            , class "item-editor-input skill-param-search-input"
                            , attribute "data-testid" "merc-name-search"
                            , placeholder "🔍 Search merc name (EN / KR)..."
                            , value nameQuery
                            , onInput SetMercNameSearch
                            ]
                            []
                        , span [ class "skill-param-search-count" ]
                            [ text
                                (String.fromInt (List.length filtered)
                                    ++ "/"
                                    ++ String.fromInt (List.length merc.availableNames)
                                )
                            ]
                        ]
                    , div [ class "skill-combobox-list", attribute "data-testid" "merc-name-list" ]
                        (if List.isEmpty filtered then
                            [ div [ class "skill-combobox-empty" ] [ text "No matching mercenary names." ] ]

                         else
                            List.map
                                (\opt ->
                                    button
                                        [ type_ "button"
                                        , classList
                                            [ ( "skill-combobox-option", True )
                                            , ( "is-selected", opt.id == merc.nameId )
                                            ]
                                        , attribute "data-testid" ("merc-name-opt-" ++ String.fromInt opt.id)
                                        , onClick (SelectMercName opt.id)
                                        ]
                                        [ I18n.renderPair langMode ("merc_name:" ++ String.fromInt opt.id) opt.name opt.nameKo ]
                                )
                                filtered
                        )
                    ]

              else
                text ""
            ]


viewMercStatBreakdown : MercStatsView -> Html Msg
viewMercStatBreakdown stats =
    div [ class "merc-stats-grid", attribute "data-testid" "merc-stat-breakdown" ]
        [ mercStatChip "STR" stats.baseStr stats.bonusStr
        , mercStatChip "DEX" stats.baseDex stats.bonusDex
        , mercStatChip "LIFE" stats.baseLife stats.bonusLife
        , mercStatChip "DEF" stats.baseDef stats.bonusDef
        ]


mercStatChip : String -> Int -> Int -> Html Msg
mercStatChip label baseVal bonusVal =
    div [ class "stat-chip" ]
        [ span [ class "stat-label" ] [ text label ]
        , span [ class "stat-val" ] [ text (String.fromInt (baseVal + bonusVal)) ]
        , span [ class "stat-sub" ] [ text (String.fromInt baseVal ++ "+" ++ String.fromInt bonusVal) ]
        ]


viewMercAuras : DisplayLanguageMode -> MercSummaryView -> List ItemCardView -> Html Msg
viewMercAuras langMode merc mercItems =
    let
        stats =
            merc.stats

        matchedSubtype =
            merc.availableSubtypes
                |> List.filter (\opt -> opt.subtypeId == merc.subtypeId)
                |> List.head

        innateAuraNode =
            case matchedSubtype of
                Just opt ->
                    I18n.renderPair langMode ("merc_skill:" ++ String.fromInt merc.subtypeId) opt.skill opt.skillKo

                Nothing ->
                    text stats.innateAura
    in
    div [ class "merc-aura-box", attribute "data-testid" "merc-auras" ]
        [ div [ class "aura-row" ]
            [ span [ class "aura-tag tag-innate" ] [ I18n.uiHtml langMode UiMercInnate ]
            , span [ class "aura-name" ] [ innateAuraNode ]
            ]
        , div [ class "aura-row" ]
            [ span [ class "aura-tag tag-gear" ] [ I18n.uiHtml langMode UiMercGear ]
            , span [ class "aura-name" ]
                [ if List.isEmpty stats.equipmentAuras then
                    I18n.uiHtml langMode UiMercNone

                  else
                    text (String.join ", " stats.equipmentAuras)
                ]
            ]
        , if List.isEmpty mercItems then
            text ""

          else
            div [ class "gear-tag-list" ]
                (List.map
                    (\item ->
                        span [ class "gear-chip" ]
                            [ text ((Maybe.withDefault "Slot" item.slotLabel) ++ ": ")
                            , I18n.renderPair langMode ("item:" ++ item.code) item.nameEn item.nameKo
                            ]
                    )
                    mercItems
                )
        ]


viewMercResGrid1x4 : DisplayLanguageMode -> MercStatsView -> Html Msg
viewMercResGrid1x4 langMode stats =
    div []
        [ h3 [ class "subhead" ] [ I18n.uiHtml langMode UiMercResistances ]
        , div [ class "merc-res-grid merc-res-grid-1x4", attribute "data-testid" "merc-res-grid" ]
            [ mercResBox langMode "fire" UiResFire stats.fireRes
            , mercResBox langMode "cold" UiResCold stats.coldRes
            , mercResBox langMode "light" UiResLight stats.lightRes
            , mercResBox langMode "poison" UiResPoison stats.poisonRes
            ]
        ]


mercResBox : DisplayLanguageMode -> String -> UiKey -> Int -> Html Msg
mercResBox langMode key labelKey value =
    div
        [ classList [ ( "res-card", True ), ( "merc-res-card", True ), ( "is-gold-res", value >= 75 ) ]
        , attribute "data-testid" ("merc-res-" ++ key)
        ]
        [ span [ class "res-label" ] [ I18n.uiHtml langMode labelKey ]
        , span [ class "res-value" ] [ text (String.fromInt value ++ "%") ]
        ]
