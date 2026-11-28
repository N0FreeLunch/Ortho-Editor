module Component.Workspace exposing (view)

import Component.CharacterPanel as CharacterPanel
import Component.ContainersPanel as ContainersPanel
import Component.MercenaryPanel as MercenaryPanel
import Component.ProgressionPanel as ProgressionPanel
import Domain.I18n as I18n exposing (DisplayLanguageMode(..), LocaleCode(..), UiKey(..))
import Generated.Protocol exposing (RejectionCode(..), SessionView, SuggestedRecovery(..))
import Html exposing (Html, button, div, h1, h2, input, label, option, p, section, select, span, text)
import Html.Attributes exposing (attribute, checked, class, classList, disabled, selected, title, type_, value)
import Html.Events exposing (onCheck, onClick, onInput)
import State.Progression as ProgressionState
import State.Spatial as SpatialState exposing (ItemViewMode(..))
import State.UiState exposing (ThemeMode(..), Toast, ViewTab(..))
import Update exposing (Model, Msg(..))


view : Model -> Html Msg
view model =
    div
        [ classList
            [ ( "ortho-shell", True )
            , ( "theme-light", model.ui.theme == Light )
            ]
        ]
        [ viewTopHeader model
        , viewToastNotification model.ui.toast
        , case model.ui.statusBanner of
            Just banner ->
                div [ class "status-banner", attribute "data-testid" "status-banner" ]
                    [ span [] [ text banner ]
                    , button [ class "btn-ghost", onClick ClearBanner ] [ I18n.uiHtml model.ui.languageMode UiDismiss ]
                    ]

            Nothing ->
                text ""
        , case model.session of
            Nothing ->
                section [ class "empty-state", attribute "data-testid" "empty-session" ]
                    [ h2 [] [ I18n.uiHtml model.ui.languageMode UiNoSaveLoaded ]
                    , p [] [ I18n.uiHtml model.ui.languageMode UiWaitingSession ]
                    ]

            Just session ->
                div [ class "main-workspace" ]
                    [ if not session.exportSupported then
                        div [ class "export-warning-banner", attribute "data-testid" "export-unsupported-notice" ]
                            [ text
                                (session.exportUnsupportedReason
                                    |> Maybe.withDefault
                                        ("Binary .d2s export is unavailable for save v"
                                            ++ String.fromInt session.saveVersion
                                            ++ "."
                                        )
                                )
                            ]

                      else
                        text ""
                    , case model.ui.activeView of
                        ViewA ->
                            ContainersPanel.view model.ui session

                        ViewB ->
                            Html.main_ [ class "spec-grid", attribute "data-testid" "view-b-workspace" ]
                                [ CharacterPanel.view model.ui session
                                , CharacterPanel.viewSkillTreePreview model.ui session
                                , div [ class "spec-lower-bento" ]
                                    [ div [ class "spec-lower-left" ]
                                        [ MercenaryPanel.view model.ui.languageMode session.merc model.ui.mercNameDropdownOpen model.ui.mercNameSearch session.mercItems session.mercReplacedItems
                                        , CharacterPanel.viewCombatLabAccordion model.ui session
                                        ]
                                    , ProgressionPanel.view model.ui.languageMode model.ui.progression session.progression
                                    ]
                                ]
                    ]
        , case ProgressionState.marquee model.ui.progression of
            Just box ->
                div [ class "marquee-floating-root" ]
                    [ ProgressionPanel.viewMarqueeOverlay box
                    , ProgressionPanel.viewMarqueePreview (ProgressionState.difficulty model.ui.progression) box
                    ]

            Nothing ->
                text ""
        ]


viewTopHeader : Model -> Html Msg
viewTopHeader model =
    let
        isDirty =
            model.session
                |> Maybe.map .dirty
                |> Maybe.withDefault False

        themeLabel =
            case model.ui.theme of
                Dark ->
                    I18n.uiHtml model.ui.languageMode UiThemeDark

                Light ->
                    I18n.uiHtml model.ui.languageMode UiThemeLight

        langMode =
            model.ui.languageMode

        activeLoc =
            I18n.activeLocale langMode

        bilingualChecked =
            I18n.isBilingual langMode

        heroBadge =
            case model.session of
                Nothing ->
                    div [ class "char-badge-container" ]
                        [ div [ class "char-class-icon" ] [ text "OE" ]
                        , div [ class "char-meta" ]
                            [ h1 [ class "brand-title" ]
                                [ text "Ortho Editor"
                                , span [ class "badge-gold" ] [ text "Rust-as-Store" ]
                                ]
                            , div [ class "char-subtitle" ]
                                [ text "Pure Elm Renderer · Waiting for SessionView snapshot" ]
                            ]
                        ]

                Just session ->
                    viewHeroCharacterBadge session isDirty
    in
    Html.header [ class "header-panel" ]
        [ heroBadge
        , div [ class "header-center" ]
            [ div [ class "view-tabs" ]
                [ button
                    [ classList
                        [ ( "view-tab-btn", True )
                        , ( "tab-btn", True )
                        , ( "active", model.ui.activeView == ViewA )
                        , ( "is-active", model.ui.activeView == ViewA )
                        ]
                    , attribute "data-testid" "tab-view-a"
                    , onClick (SwitchView ViewA)
                    ]
                    [ I18n.uiHtml langMode UiTabViewA ]
                , button
                    [ classList
                        [ ( "view-tab-btn", True )
                        , ( "tab-btn", True )
                        , ( "active", model.ui.activeView == ViewB )
                        , ( "is-active", model.ui.activeView == ViewB )
                        ]
                    , attribute "data-testid" "tab-view-b"
                    , onClick (SwitchView ViewB)
                    ]
                    [ I18n.uiHtml langMode UiTabViewB ]
                ]
            , div
                [ class "amulet-view-toggle global-item-view-toggle"
                , attribute "data-testid" "global-item-view-toggle"
                , attribute "role" "group"
                , attribute "aria-label" "Global item display mode"
                ]
                [ button
                    [ type_ "button"
                    , classList
                        [ ( "amulet-view-btn", True )
                        , ( "active", (SpatialState.globalViewMode model.ui.spatial) == ItemViewVectors )
                        ]
                    , attribute "data-testid" "btn-global-view-vectors"
                    , attribute "aria-pressed"
                        (if (SpatialState.globalViewMode model.ui.spatial) == ItemViewVectors then
                            "true"

                         else
                            "false"
                        )
                    , title "Switch all item containers to SVG/image mode (syncs Paperdoll)"
                    , onClick (SetGlobalItemViewMode ItemViewVectors)
                    ]
                    [ text "🎨 SVG" ]
                , button
                    [ type_ "button"
                    , classList
                        [ ( "amulet-view-btn", True )
                        , ( "active", (SpatialState.globalViewMode model.ui.spatial) == ItemViewText )
                        ]
                    , attribute "data-testid" "btn-global-view-text"
                    , attribute "aria-pressed"
                        (if (SpatialState.globalViewMode model.ui.spatial) == ItemViewText then
                            "true"

                         else
                            "false"
                        )
                    , title "Switch all item containers to text-first mode (syncs Paperdoll)"
                    , onClick (SetGlobalItemViewMode ItemViewText)
                    ]
                    [ text "📝 Text" ]
                ]
            ]
        , div [ class "header-right" ]
            [ div [ class "history-controls" ]
                [ button
                    [ attribute "data-testid" "undo-btn"
                    , disabled (not (model.session |> Maybe.map .canUndo |> Maybe.withDefault False))
                    , title "Undo last state change (Rust snapshot)"
                    , onClick ClickUndo
                    ]
                    [ I18n.uiHtml langMode UiUndo ]
                , button
                    [ attribute "data-testid" "redo-btn"
                    , disabled (not (model.session |> Maybe.map .canRedo |> Maybe.withDefault False))
                    , title "Redo last undone state change (Rust snapshot)"
                    , onClick ClickRedo
                    ]
                    [ I18n.uiHtml langMode UiRedo ]
                ]
            , div
                [ class "lang-selector-group"
                , attribute "data-testid" "language-mode-toggle"
                ]
                [ select
                    [ class "lang-select"
                    , attribute "data-testid" "language-select"
                    , attribute "aria-label" "Display language"
                    , onInput (\code -> SetLanguageMode (I18n.setLocale (I18n.localeFromCode code) langMode))
                    ]
                    (List.map
                        (\( loc, displayName ) ->
                            option
                                [ value (I18n.localeToCode loc)
                                , selected (activeLoc == loc)
                                ]
                                [ text displayName ]
                        )
                        I18n.supportedLocales
                    )
                , label
                    [ class "lang-bilingual-label"
                    , title "Show selected language alongside English"
                    ]
                    [ input
                        [ type_ "checkbox"
                        , attribute "data-testid" "language-bilingual-toggle"
                        , checked bilingualChecked
                        , disabled (activeLoc == LocaleEn)
                        , onCheck (\isChecked -> SetLanguageMode (I18n.setBilingual isChecked langMode))
                        ]
                        []
                    , span [] [ text "+EN" ]
                    ]
                ]
            , button
                [ class "theme-toggle-btn"
                , attribute "data-testid" "theme-toggle-btn"
                , onClick ToggleTheme
                ]
                [ themeLabel ]
            ]
        ]


viewHeroCharacterBadge : SessionView -> Bool -> Html Msg
viewHeroCharacterBadge session isDirty =
    let
        classGlyph =
            String.left 3 session.charClass

        expansionTag =
            if session.isExpansion then
                "Expansion"

            else
                "Classic"

        exportBadge =
            if session.exportSupported then
                span [ class "export-badge is-supported", attribute "data-testid" "export-support-badge" ]
                    [ text ("v" ++ String.fromInt session.saveVersion ++ " · .d2s Export Ready") ]

            else
                span [ class "export-badge is-unsupported", attribute "data-testid" "export-support-badge" ]
                    [ text ("Read-only v" ++ String.fromInt session.saveVersion ++ " · Export requires v105") ]
    in
    div [ class "char-badge-container" ]
        [ div [ class "char-class-icon" ] [ text classGlyph ]
        , div [ class "char-meta" ]
            [ h1 [ class "brand-title" ]
                [ text session.charName
                , span [ class "badge-gold" ] [ text ("Lv " ++ String.fromInt session.charLevel ++ " " ++ session.charClass) ]
                , exportBadge
                , if isDirty then
                    span [ class "unsaved-badge", attribute "data-testid" "unsaved-badge" ] [ text "Unsaved changes" ]

                  else
                    text ""
                ]
            , div [ class "char-subtitle" ]
                [ text
                    (expansionTag
                        ++ " · "
                        ++ session.itemDialect
                        ++ " · "
                        ++ session.fixtureLabel
                    )
                ]
            , div [ class "header-status-pills" ]
                [ span [ class "pill" ] [ text ("Inv Gold: " ++ String.fromInt session.stats.goldInventory) ]
                , span [ class "pill" ] [ text ("Stash Gold: " ++ String.fromInt session.stats.goldStash) ]
                , span [ class "pill" ] [ text ("Items: " ++ String.fromInt (List.length session.items)) ]
                ]
            ]
        ]


viewToastNotification : Maybe Toast -> Html Msg
viewToastNotification maybeToast =
    case maybeToast of
        Nothing ->
            text ""

        Just toast ->
            let
                codeLabel =
                    case toast.code of
                        RejectionInventoryFull ->
                            "Inventory Full"

                        RejectionSlotOccupied ->
                            "Slot Occupied"

                        RejectionInvalidPlacement ->
                            "Invalid Placement"

                        RejectionStatOutOfRange ->
                            "Out of Range"

                        RejectionSkillPrerequisiteNotMet ->
                            "Requirement Not Met"

                        RejectionOpaqueBitstreamViolation ->
                            "Bitstream Violation"

                        RejectionMercPersistenceNotSupported ->
                            "Merc Read-only"

                        RejectionNothingToUndo ->
                            "Nothing to Undo"

                        RejectionNothingToRedo ->
                            "Nothing to Redo"

                        RejectionShopSpawnFailed ->
                            "Shop Spawn Failed"

                        RejectionUnknown ->
                            "Notice"

                hasUndoAction =
                    case toast.suggestedAction of
                        Just SuggestUndo ->
                            True

                        _ ->
                            case toast.code of
                                RejectionInvalidPlacement ->
                                    True

                                RejectionSlotOccupied ->
                                    True

                                _ ->
                                    False
            in
            div [ class "toast-container", attribute "data-testid" "toast-container" ]
                [ div [ class "toast-notification is-rejection", attribute "data-testid" "rejection-toast" ]
                    [ div [ class "toast-header" ]
                        [ span [ class "toast-badge" ] [ text codeLabel ]
                        , button
                            [ class "toast-close-btn"
                            , attribute "data-testid" "toast-close-btn"
                            , onClick DismissToast
                            , title "Close notification"
                            ]
                            [ text "×" ]
                        ]
                    , div [ class "toast-body" ]
                        [ p [ class "toast-message" ] [ text toast.message ]
                        ]
                    , if hasUndoAction then
                        div [ class "toast-actions" ]
                            [ button
                                [ class "btn-undo-action"
                                , attribute "data-testid" "toast-undo-btn"
                                , onClick TriggerToastUndo
                                ]
                                [ text "Undo Action" ]
                            ]

                      else
                        text ""
                    ]
                ]
