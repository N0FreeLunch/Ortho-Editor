module Component.ProgressionPanel exposing (view, viewMarqueeOverlay, viewMarqueePreview, viewQuestsPanel, viewWaypointsPanel)

import Domain.I18n as I18n exposing (DisplayLanguageMode, UiKey(..))
import Generated.Protocol
    exposing
        ( DifficultyMode(..)
        , EditMode(..)
        , ProgressionSummaryView
        , QuestCatalogEntryView
        , QuestSemanticStatusView(..)
        , QuestStateEntryView
        , WaypointCatalogEntryView
        )
import Html exposing (Html, button, div, section, span, text)
import Html.Attributes exposing (attribute, class, classList, disabled, id, style, title)
import Html.Events exposing (custom, on, onClick)
import Json.Decode
import State.Progression as ProgressionState exposing (DragKind(..), MarqueeSelection, PaintMode(..), ProgressionState, QuestTarget)
import Update exposing (Msg(..))


view : DisplayLanguageMode -> ProgressionState -> ProgressionSummaryView -> Html Msg
view langMode progression prog =
    let
        paintMode =
            ProgressionState.paintMode progression

        panelMouseAttrs =
            case ProgressionState.marquee progression of
                Just _ ->
                    [ on "mouseup" (Json.Decode.succeed (CommitMarquee (ProgressionState.difficulty progression)))
                    , on "mouseleave" (Json.Decode.succeed CancelMarquee)
                    ]

                Nothing ->
                    []
    in
    section
        ([ classList
            [ ( "glass-panel", True )
            , ( "spec-progression-wrap", True )
            , ( "progression-panel", True )
            , ( "is-marquee-mode", paintMode /= Nothing )
            , ( "mode-activate", paintMode == Just Activate )
            , ( "mode-deactivate", paintMode == Just Deactivate )
            ]
         , attribute "data-testid" "progression-panel"
         ]
            ++ panelMouseAttrs
        )
        [ viewProgressionHeader langMode progression
        , viewQuestsPanel langMode progression prog
        , viewWaypointsPanel langMode progression prog
        ]


viewProgressionHeader : DisplayLanguageMode -> ProgressionState -> Html Msg
viewProgressionHeader langMode progression =
    let
        activeDiff =
            ProgressionState.difficulty progression

        paintMode =
            ProgressionState.paintMode progression

        activeQuestStatus =
            ProgressionState.paintQuestStatus progression

        isActivateMode =
            paintMode == Just Activate

        questStatusOption tid statusCls targetStatus labelId =
            button
                [ classList
                    [ ( "seg-btn quest-status-btn " ++ statusCls, True )
                    , ( "is-active", isActivateMode && activeQuestStatus == targetStatus )
                    ]
                , attribute "data-testid" tid
                , onClick (SetPaintQuestStatus targetStatus)
                ]
                [ I18n.uiHtml langMode labelId ]
    in
    div [ class "panel-header progression-shared-header", attribute "data-testid" "progression-header" ]
        [ div [ class "paint-toolbar-stack" ]
            [ div [ class "paint-toolbar", attribute "data-testid" "paint-toolbar" ]
                [ button
                    [ classList [ ( "paint-btn", True ), ( "paint-activate", True ), ( "is-active", isActivateMode ) ]
                    , attribute "data-testid" "paint-mode-activate"
                    , onClick (TogglePaintMode Activate)
                    ]
                    [ I18n.uiHtml langMode UiActivateBox ]
                , button
                    [ classList [ ( "paint-btn", True ), ( "paint-deactivate", True ), ( "is-active", paintMode == Just Deactivate ) ]
                    , attribute "data-testid" "paint-mode-deactivate"
                    , onClick (TogglePaintMode Deactivate)
                    ]
                    [ I18n.uiHtml langMode UiDeactivateBox ]
                ]
            , div
                [ classList [ ( "quest-paint-subbar", True ), ( "is-active-mode", isActivateMode ) ]
                , attribute "data-testid" "quest-paint-subbar"
                ]
                [ questStatusOption "quest-paint-status-unstarted" "status-unstarted" QuestUnstarted UiQuestUnstarted
                , questStatusOption "quest-paint-status-in-progress" "status-in-progress" QuestInProgress UiQuestInProgress
                , questStatusOption "quest-paint-status-reward-pending" "status-reward-pending" QuestRewardPending UiQuestRewardPending
                , questStatusOption "quest-paint-status-completed" "status-completed" QuestCompleted UiQuestCompleted
                ]
            ]
        , div [ class "segmented", attribute "data-testid" "progression-diff-tabs" ]
            [ progDiffButton langMode activeDiff Normal "Normal"
            , progDiffButton langMode activeDiff Nightmare "Nightmare"
            , progDiffButton langMode activeDiff Hell "Hell"
            ]
        ]


viewQuestsPanel : DisplayLanguageMode -> ProgressionState -> ProgressionSummaryView -> Html Msg
viewQuestsPanel langMode progression prog =
    let
        activeDiff =
            ProgressionState.difficulty progression

        paintMode =
            ProgressionState.paintMode progression
    in
    section [ class "progression-section quests-panel", attribute "data-testid" "quests-panel" ]
        [ div [ class "progression-section-header" ]
            [ div [ class "progression-section-title" ]
                [ if prog.isExpansion then
                    I18n.uiHtml langMode UiQuestsTitle5

                  else
                    I18n.uiHtml langMode UiQuestsTitle4
                ]
            , div [ class "progression-section-actions" ]
                [ span [ class "meta-line" ]
                    [ text
                        ((I18n.difficultyLabel langMode activeDiff |> I18n.textOf)
                            ++ " · "
                            ++ String.fromInt (List.length (questsForDiff activeDiff prog))
                            ++ "/"
                            ++ String.fromInt (List.length prog.questCatalog)
                        )
                    ]
                , button
                    [ class "seg-btn"
                    , attribute "data-testid" "all-diff-quests-btn"
                    , title ("Toggle all quests in " ++ diffLabel activeDiff)
                    , onClick ToggleCurrentDiffQuests
                    ]
                    [ I18n.uiHtml langMode UiDiffQuests ]
                ]
            ]
        , div
            ([ classList
                [ ( "quests-matrix-stack", True )
                , ( "is-marquee-mode", paintMode /= Nothing )
                ]
             , attribute "data-testid" "quest-matrix"
             , attribute "data-marquee-container" "quests"
             ]
                ++ containerMarqueeAttrs paintMode DragQuests
            )
            [ viewQuestDiffCard langMode progression prog Normal "diff-normal"
            , viewQuestDiffCard langMode progression prog Nightmare "diff-nm"
            , viewQuestDiffCard langMode progression prog Hell "diff-hell"
            ]
        , viewQuestDetailBar langMode progression prog
        ]


viewQuestDiffCard : DisplayLanguageMode -> ProgressionState -> ProgressionSummaryView -> DifficultyMode -> String -> Html Msg
viewQuestDiffCard langMode progression prog diff diffClass =
    let
        completed =
            questsForDiff diff prog

        questStates =
            questStatesForDiff diff prog

        isActiveDiff =
            ProgressionState.difficulty progression == diff

        acts =
            if prog.isExpansion then
                [ 1, 2, 3, 4, 5 ]

            else
                [ 1, 2, 3, 4 ]
    in
    div
        [ classList
            [ ( "quest-diff-card", True )
            , ( diffClass, True )
            , ( "is-active-diff", isActiveDiff )
            ]
        ]
        [ div [ class "quest-diff-header" ]
            [ span [] [ I18n.renderText (I18n.difficultyLabel langMode diff) ]
            , span [] [ text (String.fromInt (List.length completed) ++ "/" ++ String.fromInt (List.length prog.questCatalog)) ]
            ]
        , div [ class "quest-matrix" ]
            (List.map (viewQuestActRow langMode diff isActiveDiff (ProgressionState.paintMode progression) completed questStates (ProgressionState.selectedQuestTarget progression) (ProgressionState.marquee progression) prog.questCatalog) acts)
        ]


viewQuestDetailBar : DisplayLanguageMode -> ProgressionState -> ProgressionSummaryView -> Html Msg
viewQuestDetailBar langMode progression prog =
    case ProgressionState.selectedQuestTarget progression of
        Nothing ->
            div [ class "quest-detail-bar is-empty", attribute "data-testid" "quest-detail-bar" ]
                [ div [ class "quest-detail-bar-empty" ]
                    [ I18n.uiHtml langMode UiQuestDetailEmpty ]
                ]

        Just target ->
            let
                maybeEntry =
                    prog.questCatalog
                        |> List.filter (\q -> q.key == target.key)
                        |> List.head
            in
            case maybeEntry of
                Nothing ->
                    div [ class "quest-detail-bar is-empty", attribute "data-testid" "quest-detail-bar" ]
                        [ div [ class "quest-detail-bar-empty" ]
                            [ I18n.uiHtml langMode UiQuestDetailEmpty ]
                        ]

                Just entry ->
                    let
                        maybeState =
                            questStatesForDiff target.difficulty prog
                                |> List.filter (\s -> s.key == entry.key)
                                |> List.head

                        currentStatus =
                            Maybe.map .status maybeState
                                |> Maybe.withDefault
                                    (if List.member entry.key (questsForDiff target.difficulty prog) then
                                        QuestCompleted

                                     else
                                        QuestUnstarted
                                    )

                        hexLabel =
                            case maybeState of
                                Just st ->
                                    "0x" ++ toHex4 st.rawState

                                Nothing ->
                                    "-"

                        diffCardClass =
                            case target.difficulty of
                                Normal ->
                                    "diff-normal"

                                Nightmare ->
                                    "diff-nm"

                                Hell ->
                                    "diff-hell"
                    in
                    div [ class ("quest-detail-bar " ++ diffCardClass), attribute "data-testid" "quest-detail-bar" ]
                        [ div [ class "quest-detail-bar-head" ]
                            [ div [ class "quest-detail-bar-title" ]
                                [ I18n.renderText (I18n.difficultyLabel langMode target.difficulty)
                                , text (" · " ++ entry.key ++ " · ")
                                , I18n.renderPair langMode ("quest:" ++ entry.key) entry.name entry.nameKo
                                , span [ class "meta-line" ] [ text (" [" ++ hexLabel ++ "]") ]
                                ]
                            , button
                                [ class "btn-ghost btn-tiny"
                                , attribute "data-testid" "quest-detail-close"
                                , onClick (SelectQuestTarget Nothing)
                                ]
                                [ text "×" ]
                            ]
                        , if String.isEmpty (String.trim entry.descEn) && String.isEmpty (String.trim entry.descKo) then
                            text ""

                          else
                            div [ class "quest-detail-bar-desc" ]
                                [ I18n.renderPair langMode ("quest_desc:" ++ entry.key) entry.descEn entry.descKo ]
                        , div [ class "quest-detail-bar-actions" ]
                            [ button
                                [ classList [ ( "seg-btn quest-status-btn status-unstarted", True ), ( "is-active", currentStatus == QuestUnstarted ) ]
                                , attribute "data-testid" "quest-status-unstarted"
                                , onClick (SetQuestSemanticStatus target.difficulty entry.key QuestUnstarted)
                                ]
                                [ I18n.uiHtml langMode UiQuestUnstarted ]
                            , button
                                [ classList [ ( "seg-btn quest-status-btn status-in-progress", True ), ( "is-active", currentStatus == QuestInProgress ) ]
                                , attribute "data-testid" "quest-status-in-progress"
                                , onClick (SetQuestSemanticStatus target.difficulty entry.key QuestInProgress)
                                ]
                                [ I18n.uiHtml langMode UiQuestInProgress ]
                            , button
                                [ classList [ ( "seg-btn quest-status-btn status-reward-pending", True ), ( "is-active", currentStatus == QuestRewardPending ) ]
                                , attribute "data-testid" "quest-status-reward-pending"
                                , title "Set Reward Pending (0x0002)"
                                , onClick (SetQuestSemanticStatus target.difficulty entry.key QuestRewardPending)
                                ]
                                [ I18n.uiHtml langMode UiQuestRewardPending ]
                            , button
                                [ classList [ ( "seg-btn quest-status-btn status-completed", True ), ( "is-active", currentStatus == QuestCompleted ) ]
                                , attribute "data-testid" "quest-status-completed"
                                , onClick (SetQuestSemanticStatus target.difficulty entry.key QuestCompleted)
                                ]
                                [ I18n.uiHtml langMode UiQuestCompleted ]
                            ]
                        ]


viewQuestActRow :
    DisplayLanguageMode
    -> DifficultyMode
    -> Bool
    -> Maybe PaintMode
    -> List String
    -> List QuestStateEntryView
    -> Maybe QuestTarget
    -> Maybe MarqueeSelection
    -> List QuestCatalogEntryView
    -> Int
    -> Html Msg
viewQuestActRow langMode diff isActiveDiff paintMode completed questStates selectedTarget maybeMarquee catalog actNum =
    let
        actEntries =
            catalog
                |> List.filter (\q -> q.act == actNum)
                |> List.sortBy .index

        padCount =
            max 0 (6 - List.length actEntries)
    in
    div [ class "quest-matrix-row" ]
        [ span [ class "quest-matrix-act-label" ] [ text ("Act " ++ String.fromInt actNum) ]
        , div [ class "quest-matrix-cells" ]
            (List.map (viewQuestDot langMode diff isActiveDiff paintMode completed questStates selectedTarget maybeMarquee) actEntries
                ++ List.repeat padCount (div [ class "quest-cell-dot empty" ] [])
            )
        ]


viewQuestDot :
    DisplayLanguageMode
    -> DifficultyMode
    -> Bool
    -> Maybe PaintMode
    -> List String
    -> List QuestStateEntryView
    -> Maybe QuestTarget
    -> Maybe MarqueeSelection
    -> QuestCatalogEntryView
    -> Html Msg
viewQuestDot langMode diff isActiveDiff paintMode completed questStates selectedTarget maybeMarquee entry =
    let
        maybeState =
            questStates
                |> List.filter (\s -> s.key == entry.key)
                |> List.head

        isCompleted =
            List.member entry.key completed

        isRewardPending =
            not isCompleted && (Maybe.map .status maybeState == Just QuestRewardPending)

        isInProgress =
            not isCompleted && (Maybe.map .status maybeState == Just QuestInProgress)

        isSelected =
            selectedTarget == Just { difficulty = diff, key = entry.key }

        marqueeId =
            diffSlug diff ++ ":" ++ entry.key

        marqueeMatch =
            case maybeMarquee of
                Just box ->
                    if box.kind == DragQuests && (List.member marqueeId box.candidateIds || (isActiveDiff && List.member entry.key box.candidateIds)) then
                        Just box.mode

                    else
                        Nothing

                Nothing ->
                    Nothing

        inMarquee =
            marqueeMatch /= Nothing

        interactionId =
            if isActiveDiff then
                entry.key

            else
                marqueeId

        testIdAttr =
            if isActiveDiff then
                "quest-tile-" ++ entry.key

            else
                "quest-tile-" ++ diffSlug diff ++ "-" ++ entry.key
    in
    button
        ([ classList
            [ ( "matrix-tile", True )
            , ( "quest-cell-dot", True )
            , ( "is-completed", isCompleted )
            , ( "completed", isCompleted )
            , ( "is-reward-pending", isRewardPending )
            , ( "is-in-progress", isInProgress )
            , ( "is-selected", isSelected )
            , ( "is-marquee-target", inMarquee )
            , ( "marquee-hit-activate", marqueeMatch == Just Activate )
            , ( "marquee-hit-deactivate", marqueeMatch == Just Deactivate )
            ]
         , attribute "data-testid" testIdAttr
         , attribute "data-marquee-kind" "quests"
         , attribute "data-marquee-id" marqueeId
         , title (formatQuestTooltip langMode entry maybeState isCompleted)
         ]
            ++ tileInteractionAttrs paintMode diff DragQuests interactionId (CycleOrSelectQuest diff entry.key)
        )
        [ text ("Q" ++ String.fromInt entry.index) ]


formatQuestTooltip : DisplayLanguageMode -> QuestCatalogEntryView -> Maybe QuestStateEntryView -> Bool -> String
formatQuestTooltip langMode entry maybeState isCompleted =
    let
        nameStr =
            I18n.resolvePair langMode ("quest:" ++ entry.key) entry.name entry.nameKo |> I18n.textOf

        titleLine =
            entry.key ++ " · " ++ nameStr

        statusText =
            case Maybe.map .status maybeState of
                Just QuestCompleted ->
                    I18n.uiStr langMode UiQuestCompleted

                Just QuestRewardPending ->
                    I18n.uiStr langMode UiQuestRewardPending

                Just QuestInProgress ->
                    I18n.uiStr langMode UiQuestInProgress

                Just QuestUnstarted ->
                    I18n.uiStr langMode UiQuestUnstarted

                Nothing ->
                    if isCompleted then
                        I18n.uiStr langMode UiQuestCompleted

                    else
                        I18n.uiStr langMode UiQuestUnstarted

        rawHex =
            case maybeState of
                Just st ->
                    " (0x" ++ toHex4 st.rawState ++ ")"

                Nothing ->
                    ""

        descLine =
            if String.isEmpty (String.trim entry.descEn) && String.isEmpty (String.trim entry.descKo) then
                []

            else
                [ I18n.resolvePair langMode ("quest_desc:" ++ entry.key) entry.descEn entry.descKo |> I18n.textOf ]
    in
    String.join "\n"
        ([ titleLine
         , "Status: " ++ statusText ++ rawHex
         ]
            ++ descLine
        )


toHex4 : Int -> String
toHex4 val =
    let
        hexDigit n =
            case n of
                10 -> "A"
                11 -> "B"
                12 -> "C"
                13 -> "D"
                14 -> "E"
                15 -> "F"
                _ -> String.fromInt n

        clamped =
            modBy 65536 (max 0 val)
    in
    hexDigit (modBy 16 (clamped // 4096))
        ++ hexDigit (modBy 16 (clamped // 256))
        ++ hexDigit (modBy 16 (clamped // 16))
        ++ hexDigit (modBy 16 clamped)


questStatesForDiff : DifficultyMode -> ProgressionSummaryView -> List QuestStateEntryView
questStatesForDiff diff prog =
    case diff of
        Normal ->
            prog.normalQuestStates

        Nightmare ->
            prog.nightmareQuestStates

        Hell ->
            prog.hellQuestStates


viewWaypointsPanel : DisplayLanguageMode -> ProgressionState -> ProgressionSummaryView -> Html Msg
viewWaypointsPanel langMode progression prog =
    let
        activeDiff =
            ProgressionState.difficulty progression

        paintMode =
            ProgressionState.paintMode progression

        activeWaypoints =
            waypointsForDiff activeDiff prog

        acts =
            if prog.isExpansion then
                [ 1, 2, 3, 4, 5 ]

            else
                [ 1, 2, 3, 4 ]
    in
    section [ class "progression-section waypoints-panel", attribute "data-testid" "waypoint-matrix" ]
        [ div [ class "progression-section-header" ]
            [ div [ class "progression-section-title" ]
                [ if prog.isExpansion then
                    I18n.uiHtml langMode UiWaypointsTitle5

                  else
                    I18n.uiHtml langMode UiWaypointsTitle4
                ]
            , div [ class "progression-section-actions" ]
                [ span [ class "meta-line" ]
                    [ text
                        ((I18n.difficultyLabel langMode activeDiff |> I18n.textOf)
                            ++ " · "
                            ++ String.fromInt (List.length activeWaypoints)
                            ++ "/"
                            ++ String.fromInt (List.length prog.waypointCatalog)
                        )
                    ]
                , div [ class "mode-toggle-group" ]
                    [ button
                        [ classList [ ( "seg-btn", True ), ( "active", prog.waypointMode == Legit ) ]
                        , attribute "data-testid" "wp-mode-legit"
                        , onClick (SelectWaypointMode Legit)
                        ]
                        [ text "Legit" ]
                    , button
                        [ classList [ ( "seg-btn", True ), ( "active", prog.waypointMode == Free ) ]
                        , attribute "data-testid" "wp-mode-free"
                        , onClick (SelectWaypointMode Free)
                        ]
                        [ text "Free" ]
                    ]
                , button
                    [ class "seg-btn"
                    , attribute "data-testid" "all-diff-waypoints-btn"
                    , title ("Toggle all waypoints in " ++ diffLabel activeDiff)
                    , onClick ToggleCurrentDiffWaypoints
                    ]
                    [ I18n.uiHtml langMode UiDiffWaypoints ]
                ]
            ]
        , div
            ([ classList
                [ ( "waypoint-box", True )
                , ( "is-classic", not prog.isExpansion )
                , ( "is-marquee-mode", paintMode /= Nothing )
                ]
             , attribute "data-marquee-container" "waypoints"
             ]
                ++ containerMarqueeAttrs paintMode DragWaypoints
            )
            (List.map (viewWaypointActCard langMode activeDiff paintMode activeWaypoints (ProgressionState.marquee progression) prog.waypointCatalog) acts)
        ]


viewWaypointActCard :
    DisplayLanguageMode
    -> DifficultyMode
    -> Maybe PaintMode
    -> List Int
    -> Maybe MarqueeSelection
    -> List WaypointCatalogEntryView
    -> Int
    -> Html Msg
viewWaypointActCard langMode diff paintMode activeBits maybeMarquee catalog actNum =
    let
        entries =
            catalog
                |> List.filter (\w -> w.act == actNum)
                |> List.sortBy .index

        activeCount =
            entries
                |> List.filter (\w -> List.member w.bit activeBits)
                |> List.length
    in
    div [ class ("wp-act-card act" ++ String.fromInt actNum) ]
        [ div [ class "wp-act-header" ]
            [ span [] [ text ("Act " ++ String.fromInt actNum) ]
            , span [ class "meta-line" ] [ text (String.fromInt activeCount ++ "/" ++ String.fromInt (List.length entries)) ]
            ]
        , div [ class "wp-act-container" ]
            (List.map (viewWaypointTile langMode diff paintMode activeBits maybeMarquee) entries)
        ]


viewMarqueePreview : DifficultyMode -> MarqueeSelection -> Html Msg
viewMarqueePreview activeDiff box =
    div
        [ classList
            [ ( "marquee-box", True )
            , ( "marquee-green", box.mode == Activate )
            , ( "marquee-red", box.mode == Deactivate )
            ]
        , attribute "data-testid" "marquee-box"
        ]
        [ span []
            [ text
                ("Marquee Targets: "
                    ++ String.fromInt (List.length box.candidateIds)
                )
            ]
        , button
            [ class "seg-btn"
            , attribute "data-testid" "commit-marquee-btn"
            , onClick (CommitMarquee activeDiff)
            ]
            [ text "Apply Selection" ]
        , button
            [ class "btn-ghost"
            , attribute "data-testid" "cancel-marquee-btn"
            , onClick CancelMarquee
            ]
            [ text "Cancel" ]
        ]


viewMarqueeOverlay : MarqueeSelection -> Html Msg
viewMarqueeOverlay box =
    let
        left =
            min box.anchorX box.currentX

        top =
            min box.anchorY box.currentY

        width =
            abs (box.currentX - box.anchorX)

        height =
            abs (box.currentY - box.anchorY)

        isMoved =
            width >= 4 || height >= 4
    in
    div
        [ id "drag-marquee-box"
        , classList
            [ ( "marquee-selection-box", True )
            , ( "is-deactivate", box.mode == Deactivate )
            ]
        , attribute "data-testid" "drag-marquee-box"
        , style "display"
            (if isMoved then
                "block"

             else
                "none"
            )
        , style "left" (String.fromFloat left ++ "px")
        , style "top" (String.fromFloat top ++ "px")
        , style "width" (String.fromFloat width ++ "px")
        , style "height" (String.fromFloat height ++ "px")
        ]
        []


marqueeMouseDownDecoder : (Float -> Float -> Msg) -> Bool -> Json.Decode.Decoder { message : Msg, stopPropagation : Bool, preventDefault : Bool }
marqueeMouseDownDecoder toMsg stopProp =
    Json.Decode.map3
        (\_ x y ->
            { message = toMsg x y
            , stopPropagation = stopProp
            , preventDefault = True
            }
        )
        (Json.Decode.oneOf [ Json.Decode.field "button" Json.Decode.int, Json.Decode.succeed 0 ]
            |> Json.Decode.andThen
                (\btn ->
                    if btn == 0 then
                        Json.Decode.succeed ()

                    else
                        Json.Decode.fail "Not left mouse button"
                )
        )
        (Json.Decode.oneOf [ Json.Decode.field "clientX" Json.Decode.float, Json.Decode.succeed 0 ])
        (Json.Decode.oneOf [ Json.Decode.field "clientY" Json.Decode.float, Json.Decode.succeed 0 ])


containerMarqueeAttrs : Maybe PaintMode -> DragKind -> List (Html.Attribute Msg)
containerMarqueeAttrs paintMode kind =
    case paintMode of
        Nothing ->
            []

        Just _ ->
            [ custom "mousedown" (marqueeMouseDownDecoder (\x y -> BeginMarquee kind x y []) False) ]


tileInteractionAttrs : Maybe PaintMode -> DifficultyMode -> DragKind -> String -> Msg -> List (Html.Attribute Msg)
tileInteractionAttrs paintMode diff kind tileId clickMsg =
    case paintMode of
        Nothing ->
            [ onClick clickMsg ]

        Just _ ->
            [ custom "mousedown" (marqueeMouseDownDecoder (\x y -> BeginMarquee kind x y [ tileId ]) True)
            , on "mouseenter" (Json.Decode.succeed (ExtendMarquee kind tileId))
            , custom "mouseup"
                (Json.Decode.succeed
                    { message = CommitMarquee diff
                    , stopPropagation = True
                    , preventDefault = False
                    }
                )
            ]


viewWaypointTile : DisplayLanguageMode -> DifficultyMode -> Maybe PaintMode -> List Int -> Maybe MarqueeSelection -> WaypointCatalogEntryView -> Html Msg
viewWaypointTile langMode diff paintMode activeBits maybeMarquee entry =
    let
        isActive =
            List.member entry.bit activeBits

        bitKey =
            String.fromInt entry.bit

        marqueeMatch =
            case maybeMarquee of
                Just box ->
                    if box.kind == DragWaypoints && List.member bitKey box.candidateIds then
                        Just box.mode

                    else
                        Nothing

                Nothing ->
                    Nothing

        inMarquee =
            marqueeMatch /= Nothing

        titleStr =
            I18n.resolvePair langMode ("wp:" ++ bitKey) entry.name entry.nameKo |> I18n.textOf
    in
    button
        ([ classList
            [ ( "matrix-tile", True )
            , ( "wp-node", True )
            , ( "is-completed", isActive )
            , ( "active", isActive )
            , ( "is-marquee-target", inMarquee )
            , ( "marquee-hit-activate", marqueeMatch == Just Activate )
            , ( "marquee-hit-deactivate", marqueeMatch == Just Deactivate )
            ]
         , attribute "data-testid" ("wp-tile-" ++ bitKey)
         , attribute "data-marquee-kind" "waypoints"
         , attribute "data-marquee-id" bitKey
         , title titleStr
         ]
            ++ tileInteractionAttrs paintMode diff DragWaypoints bitKey (ClickWaypointTile diff entry.bit)
        )
        [ span [ class "wp-dot" ] []
        , span [ class "tile-name" ] [ I18n.renderPair langMode ("wp:" ++ bitKey) entry.name entry.nameKo ]
        ]


progDiffButton : DisplayLanguageMode -> DifficultyMode -> DifficultyMode -> String -> Html Msg
progDiffButton langMode active target label =
    button
        [ classList [ ( "seg-btn", True ), ( "is-active", active == target ) ]
        , attribute "data-testid" ("prog-diff-" ++ String.toLower label)
        , onClick (SelectProgressionDifficulty target)
        ]
        [ I18n.renderText (I18n.difficultyLabel langMode target) ]


diffLabel : DifficultyMode -> String
diffLabel diff =
    case diff of
        Normal ->
            "Normal"

        Nightmare ->
            "Nightmare"

        Hell ->
            "Hell"


diffSlug : DifficultyMode -> String
diffSlug diff =
    case diff of
        Normal ->
            "normal"

        Nightmare ->
            "nightmare"

        Hell ->
            "hell"


questsForDiff : DifficultyMode -> ProgressionSummaryView -> List String
questsForDiff diff prog =
    case diff of
        Normal ->
            prog.normalQuestsCompleted

        Nightmare ->
            prog.nightmareQuestsCompleted

        Hell ->
            prog.hellQuestsCompleted


waypointsForDiff : DifficultyMode -> ProgressionSummaryView -> List Int
waypointsForDiff diff prog =
    case diff of
        Normal ->
            prog.normalWaypointsActive

        Nightmare ->
            prog.nightmareWaypointsActive

        Hell ->
            prog.hellWaypointsActive
