module Component.Workspace exposing (view)

import Component.CharacterPanel as CharacterPanel
import Component.ContainersPanel as ContainersPanel
import Component.MercenaryPanel as MercenaryPanel
import Component.ProgressionPanel as ProgressionPanel
import Domain.I18n as I18n exposing (DisplayLanguageMode(..), LocaleCode(..), UiKey(..))
import Generated.Protocol exposing (RejectionCode(..), SessionView, SuggestedRecovery(..))
import Html exposing (Html, button, div, h1, h2, input, label, option, p, section, select, span, text)
import Html.Attributes exposing (attribute, checked, class, classList, disabled, selected, title, type_, value)
import Html.Events exposing (onCheck, onClick, onInput, stopPropagationOn)
import Json.Decode as Decode
import State.Progression as ProgressionState
import State.Spatial as SpatialState exposing (ItemViewMode(..))
import State.UiState exposing (ThemeMode(..), Toast, UiState, ViewTab(..))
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
        , viewSharedStashConnectModal model.ui model.session
        , viewSharedStashUnsavedConfirmModal model.ui model.session
        ]


viewTopHeader : Model -> Html Msg
viewTopHeader model =
    let
        isDirty =
            model.session
                |> Maybe.map
                    (\s ->
                        s.dirty
                            || (s.sharedStash
                                    |> Maybe.map .dirty
                                    |> Maybe.withDefault False
                               )
                    )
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


viewSharedStashConnectModal : UiState -> Maybe SessionView -> Html Msg
viewSharedStashConnectModal ui maybeSession =
    if not ui.sharedStashModal.isOpen then
        text ""

    else
        let
            isHardcore =
                maybeSession |> Maybe.map .isHardcore |> Maybe.withDefault False

            expectedName =
                ui.sharedStashModal.probe
                    |> Maybe.map .expectedFilename
                    |> Maybe.withDefault
                        (if isHardcore then
                            "ModernSharedStashHardCoreV2.d2i"

                         else
                            "ModernSharedStashSoftCoreV2.d2i"
                        )

            modeLabel =
                if isHardcore then
                    "Hardcore"

                else
                    "Softcore"

            probeExists =
                ui.sharedStashModal.probe |> Maybe.map .exists |> Maybe.withDefault False

            saveDirText =
                ui.sharedStashModal.probe
                    |> Maybe.andThen .saveDir
                    |> Maybe.withDefault "(default D2R save folder)"
        in
        div
            [ class "shared-stash-modal-backdrop"
            , attribute "data-testid" "shared-stash-connect-modal"
            , onClick CloseSharedStashConnectModal
            ]
            [ div
                [ class "shared-stash-modal-card"
                , stopPropagationOn "click" (Decode.succeed ( NoOp, True ))
                ]
                [ div [ class "panel-header" ]
                    [ div [ class "panel-title" ] [ text "Connect Shared Stash (.d2i)" ]
                    , button [ class "btn-ghost btn-xs", onClick CloseSharedStashConnectModal ] [ text "✕" ]
                    ]
                , div [ class "shared-stash-modal-body" ]
                    [ p []
                        [ text
                            ("Active save is "
                                ++ modeLabel
                                ++ ". Would you like to load the standard shared stash file '"
                                ++ expectedName
                                ++ "' from "
                                ++ saveDirText
                                ++ "?"
                            )
                        ]
                    , if ui.sharedStashModal.isProbing then
                        p [ class "meta-line" ] [ text "Checking save folder..." ]

                      else if probeExists then
                        p [ class "shared-stash-probe-ok" ] [ text ("✓ Found: " ++ expectedName) ]

                      else
                        p [ class "shared-stash-probe-missing" ] [ text ("Standard file '" ++ expectedName ++ "' was not found in that folder. You can choose another .d2i file below (a non-standard warning will be shown).") ]
                    ]
                , div [ class "shared-stash-modal-actions" ]
                    [ button
                        [ class "btn-ghost"
                        , attribute "data-testid" "shared-stash-modal-cancel"
                        , onClick CloseSharedStashConnectModal
                        ]
                        [ text "Cancel" ]
                    , button
                        [ class "btn-ghost"
                        , attribute "data-testid" "shared-stash-modal-browse"
                        , onClick ClickBrowseSharedStash
                        ]
                        [ text "Choose Another File..." ]
                    , button
                        [ class "btn-accent"
                        , attribute "data-testid" "shared-stash-modal-load-standard"
                        , disabled (ui.sharedStashModal.isProbing || not probeExists)
                        , onClick ClickLoadStandardSharedStash
                        ]
                        [ text ("Use " ++ expectedName) ]
                    ]
                ]
            ]


viewSharedStashUnsavedConfirmModal : UiState -> Maybe SessionView -> Html Msg
viewSharedStashUnsavedConfirmModal ui maybeSession =
    case ui.sharedStashUnsavedConfirm of
        Nothing ->
            text ""

        Just pendingAction ->
            let
                stashLabel =
                    maybeSession
                        |> Maybe.andThen .sharedStash
                        |> Maybe.map .sourceLabel
                        |> Maybe.withDefault "shared_stash.d2i"

                isDirty =
                    maybeSession
                        |> Maybe.andThen .sharedStash
                        |> Maybe.map .dirty
                        |> Maybe.withDefault False

                actionLabel =
                    case pendingAction of
                        State.UiState.PendingUnloadSharedStash ->
                            "unloading"

                        State.UiState.PendingSwitchSharedStash _ ->
                            "switching away from"

                modalTitle =
                    if isDirty then
                        "Unsaved Shared Stash Changes"

                    else
                        "Unload Shared Stash"

                modalBody =
                    if isDirty then
                        "Shared stash '"
                            ++ stashLabel
                            ++ "' has unsaved changes. How would you like to save before "
                            ++ actionLabel
                            ++ "?"

                    else
                        "Unload shared stash '"
                            ++ stashLabel
                            ++ "'? You can save a copy first or unload now."

                discardBtnLabel =
                    if isDirty then
                        "Don't Save (D)"

                    else
                        "Unload (D)"
            in
            div
                [ class "shared-stash-modal-backdrop"
                , attribute "data-testid" "shared-stash-unsaved-modal"
                , onClick CancelSharedStashUnsavedConfirm
                ]
                [ div
                    [ class "shared-stash-modal-card"
                    , stopPropagationOn "click" (Decode.succeed ( NoOp, True ))
                    ]
                    [ div [ class "panel-header" ]
                        [ div [ class "panel-title" ] [ text modalTitle ]
                        , button [ class "btn-ghost btn-xs", onClick CancelSharedStashUnsavedConfirm ] [ text "✕" ]
                        ]
                    , div [ class "shared-stash-modal-body" ]
                        [ p [] [ text modalBody ]
                        ]
                    , div [ class "shared-stash-modal-actions" ]
                        [ button
                            [ class "btn-accent"
                            , attribute "data-testid" "shared-unsaved-save"
                            , onClick ConfirmSharedStashSaveAndContinue
                            ]
                            [ text "Save (S)" ]
                        , button
                            [ class "btn-ghost"
                            , attribute "data-testid" "shared-unsaved-save-as"
                            , onClick ConfirmSharedStashSaveAsAndContinue
                            ]
                            [ text "Save As... (A)" ]
                        , button
                            [ class "btn-danger-ghost"
                            , attribute "data-testid" "shared-unsaved-discard"
                            , onClick ConfirmSharedStashDiscardAndContinue
                            ]
                            [ text discardBtnLabel ]
                        , button
                            [ class "btn-ghost"
                            , attribute "data-testid" "shared-unsaved-cancel"
                            , onClick CancelSharedStashUnsavedConfirm
                            ]
                            [ text "Cancel (Esc)" ]
                        ]
                    ]
                ]
