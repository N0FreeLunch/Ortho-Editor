module Domain.Progression exposing
    ( allQuestsCompletedAllDiffs
    , allQuestsCompletedInDiff
    , allWaypointsActiveAllDiffs
    , allWaypointsActiveInDiff
    , clickQuestIntent
    , clickQuestIntentWithStatus
    , clickWaypointIntent
    , commitMarqueeIntents
    , commitQuestGroups
    , cycleOrSelectQuest
    , nextQuestStatus
    , paintModeToBool
    , parseQuestCandidate
    , questStatesForDiff
    , questsInDiff
    , resolveNextQuestStatus
    , toggleAllDiffQuestsIntent
    , toggleAllDiffWaypointsIntent
    , toggleCurrentDiffQuestsIntent
    , toggleCurrentDiffWaypointsIntent
    , waypointsInDiff
    )

{-| Progression domain (Quests, Waypoints, 3-Difficulty Toggles, and Marquee Painting).

Owns all progression interaction decisions:
- 4-state quest semantic lifecycle cycling (`QuestUnstarted -> QuestInProgress -> QuestRewardPending -> QuestCompleted -> QuestUnstarted`).
- Click-to-select vs click-again-to-cycle interaction rule (`cycleOrSelectQuest`).
- Paint mode override (single click becomes explicit Activate/Deactivate batch when paint mode is active).
- Multi-difficulty marquee candidate parsing (`"normal:key"`, `"nightmare:key"`, `"hell:key"`) and per-difficulty batch grouping.
- Completion/activation predicates across a single difficulty or all 3 difficulties.
-}

import Generated.Protocol as Protocol
    exposing
        ( DifficultyMode(..)
        , ProgressionSummaryView
        , QuestSemanticStatusView(..)
        , QuestStateEntryView
        , SessionView
        , UiIntent
        )
import State.Progression as ProgressionState exposing (DragKind(..), MarqueeSelection, PaintMode(..), ProgressionState)


{-| Convert UI `PaintMode` to its boolean completion/activation target. -}
paintModeToBool : PaintMode -> Bool
paintModeToBool mode =
    case mode of
        Activate ->
            True

        Deactivate ->
            False


{-| Parse a marquee quest candidate ID (`"normal:q1"`, `"nightmare:q1"`, `"hell:q1"`,
or bare `"q1"` falling back to `fallbackDiff`).
-}
parseQuestCandidate : DifficultyMode -> String -> ( DifficultyMode, String )
parseQuestCandidate fallbackDiff rawId =
    case String.split ":" rawId of
        [ "normal", key ] ->
            ( Normal, key )

        [ "nightmare", key ] ->
            ( Nightmare, key )

        [ "hell", key ] ->
            ( Hell, key )

        _ ->
            ( fallbackDiff, rawId )


{-| Group marquee quest candidate IDs by difficulty and emit one `SetQuestsBatch` intent per
non-empty difficulty bucket in canonical `[ Normal, Nightmare, Hell ]` order.
-}
commitQuestGroups : DifficultyMode -> Bool -> List String -> List UiIntent
commitQuestGroups fallbackDiff completed candidateIds =
    let
        tagged =
            List.map (parseQuestCandidate fallbackDiff) candidateIds

        forDiff targetDiff =
            tagged
                |> List.filter (\( d, _ ) -> d == targetDiff)
                |> List.map Tuple.second
    in
    [ Normal, Nightmare, Hell ]
        |> List.filterMap
            (\d ->
                let
                    keys =
                        forDiff d
                in
                if List.isEmpty keys then
                    Nothing

                else
                    Just
                        (Protocol.SetQuestsBatch
                            { difficulty = d
                            , keys = keys
                            , completed = completed
                            }
                        )
            )


{-| Resolve the intents emitted when committing an active marquee drag selection. -}
commitMarqueeIntents : DifficultyMode -> QuestSemanticStatusView -> MarqueeSelection -> List UiIntent
commitMarqueeIntents difficulty questStatus box =
    let
        targetState =
            paintModeToBool box.mode
    in
    case box.kind of
        DragQuests ->
            case ( box.mode, questStatus ) of
                ( Activate, Protocol.QuestCompleted ) ->
                    commitQuestGroups difficulty True box.candidateIds

                ( Activate, _ ) ->
                    box.candidateIds
                        |> List.map (parseQuestCandidate difficulty)
                        |> List.map
                            (\( d, k ) ->
                                Protocol.SetQuestSemanticStatus
                                    { difficulty = d
                                    , key = k
                                    , status = questStatus
                                    }
                            )

                ( Deactivate, _ ) ->
                    commitQuestGroups difficulty False box.candidateIds

        DragWaypoints ->
            let
                bits =
                    List.filterMap String.toInt box.candidateIds
            in
            if List.isEmpty bits then
                []

            else
                [ Protocol.SetWaypointsBatch
                    { difficulty = difficulty
                    , bits = bits
                    , active = targetState
                    }
                ]


{-| Decide the intent for clicking a quest tile:
plain click toggles the quest; active `PaintMode` forces explicit batch state.
-}
clickQuestIntent : Maybe PaintMode -> DifficultyMode -> String -> UiIntent
clickQuestIntent maybePaintMode difficulty key =
    clickQuestIntentWithStatus maybePaintMode Protocol.QuestCompleted difficulty key


{-| Decide the intent for clicking a quest tile with an explicit semantic quest status target. -}
clickQuestIntentWithStatus : Maybe PaintMode -> QuestSemanticStatusView -> DifficultyMode -> String -> UiIntent
clickQuestIntentWithStatus maybePaintMode questStatus difficulty key =
    case maybePaintMode of
        Nothing ->
            Protocol.ToggleQuest { difficulty = difficulty, key = key }

        Just Activate ->
            if questStatus == Protocol.QuestCompleted then
                Protocol.SetQuestsBatch
                    { difficulty = difficulty
                    , keys = [ key ]
                    , completed = True
                    }

            else
                Protocol.SetQuestSemanticStatus
                    { difficulty = difficulty
                    , key = key
                    , status = questStatus
                    }

        Just Deactivate ->
            Protocol.SetQuestsBatch
                { difficulty = difficulty
                , keys = [ key ]
                , completed = False
                }


{-| Decide the intent for clicking a waypoint tile:
plain click toggles the waypoint; active `PaintMode` forces explicit batch state.
-}
clickWaypointIntent : Maybe PaintMode -> DifficultyMode -> Int -> UiIntent
clickWaypointIntent maybePaintMode difficulty bit =
    case maybePaintMode of
        Nothing ->
            Protocol.ToggleWaypoint { difficulty = difficulty, bit = bit }

        Just mode ->
            Protocol.SetWaypointsBatch
                { difficulty = difficulty
                , bits = [ bit ]
                , active = paintModeToBool mode
                }


{-| Return completed quest keys for a specific difficulty. -}
questsInDiff : DifficultyMode -> ProgressionSummaryView -> List String
questsInDiff diff prog =
    case diff of
        Normal ->
            prog.normalQuestsCompleted

        Nightmare ->
            prog.nightmareQuestsCompleted

        Hell ->
            prog.hellQuestsCompleted


{-| Return semantic quest state entries for a specific difficulty. -}
questStatesForDiff : DifficultyMode -> ProgressionSummaryView -> List QuestStateEntryView
questStatesForDiff diff prog =
    case diff of
        Normal ->
            prog.normalQuestStates

        Nightmare ->
            prog.nightmareQuestStates

        Hell ->
            prog.hellQuestStates


{-| Return active waypoint bits for a specific difficulty. -}
waypointsInDiff : DifficultyMode -> ProgressionSummaryView -> List Int
waypointsInDiff diff prog =
    case diff of
        Normal ->
            prog.normalWaypointsActive

        Nightmare ->
            prog.nightmareWaypointsActive

        Hell ->
            prog.hellWaypointsActive


{-| Canonical 4-state semantic lifecycle for Diablo II quest progression. -}
nextQuestStatus : QuestSemanticStatusView -> QuestSemanticStatusView
nextQuestStatus current =
    case current of
        Protocol.QuestUnstarted ->
            Protocol.QuestInProgress

        Protocol.QuestInProgress ->
            Protocol.QuestRewardPending

        Protocol.QuestRewardPending ->
            Protocol.QuestCompleted

        Protocol.QuestCompleted ->
            Protocol.QuestUnstarted


{-| Compute the next semantic status for a quest given the current session projection. -}
resolveNextQuestStatus : Maybe SessionView -> DifficultyMode -> String -> QuestSemanticStatusView
resolveNextQuestStatus maybeSession diff key =
    case maybeSession of
        Nothing ->
            Protocol.QuestCompleted

        Just session ->
            let
                currentStatus =
                    questStatesForDiff diff session.progression
                        |> List.filter (\s -> s.key == key)
                        |> List.head
                        |> Maybe.map .status
                        |> Maybe.withDefault
                            (if List.member key (questsInDiff diff session.progression) then
                                Protocol.QuestCompleted

                             else
                                Protocol.QuestUnstarted
                            )
            in
            nextQuestStatus currentStatus


{-| First click selects the quest target; clicking the already-selected quest
cycles its semantic status and emits `SetQuestSemanticStatus`.
-}
cycleOrSelectQuest : Maybe SessionView -> DifficultyMode -> String -> ProgressionState -> ( ProgressionState, Maybe UiIntent )
cycleOrSelectQuest maybeSession diff key progression =
    let
        target =
            Just { difficulty = diff, key = key }
    in
    if ProgressionState.selectedQuestTarget progression /= target then
        ( ProgressionState.selectQuestTarget target progression, Nothing )

    else
        ( progression
        , Just
            (Protocol.SetQuestSemanticStatus
                { difficulty = diff
                , key = key
                , status = resolveNextQuestStatus maybeSession diff key
                }
            )
        )


{-| True when every catalog quest is completed in Normal, Nightmare, and Hell. -}
allQuestsCompletedAllDiffs : SessionView -> Bool
allQuestsCompletedAllDiffs session =
    let
        total =
            List.length session.progression.questCatalog
    in
    total
        > 0
        && (List.length session.progression.normalQuestsCompleted >= total)
        && (List.length session.progression.nightmareQuestsCompleted >= total)
        && (List.length session.progression.hellQuestsCompleted >= total)


{-| True when every catalog waypoint is active in Normal, Nightmare, and Hell. -}
allWaypointsActiveAllDiffs : SessionView -> Bool
allWaypointsActiveAllDiffs session =
    let
        total =
            List.length session.progression.waypointCatalog
    in
    total
        > 0
        && (List.length session.progression.normalWaypointsActive >= total)
        && (List.length session.progression.nightmareWaypointsActive >= total)
        && (List.length session.progression.hellWaypointsActive >= total)


{-| True when every catalog quest is completed in the given difficulty. -}
allQuestsCompletedInDiff : DifficultyMode -> SessionView -> Bool
allQuestsCompletedInDiff diff session =
    let
        total =
            List.length session.progression.questCatalog
    in
    total > 0 && (List.length (questsInDiff diff session.progression) >= total)


{-| True when every catalog waypoint is active in the given difficulty. -}
allWaypointsActiveInDiff : DifficultyMode -> SessionView -> Bool
allWaypointsActiveInDiff diff session =
    let
        total =
            List.length session.progression.waypointCatalog
    in
    total > 0 && (List.length (waypointsInDiff diff session.progression) >= total)


{-| Toggle all quests across all 3 difficulties (complete all unless already 100% complete). -}
toggleAllDiffQuestsIntent : Maybe SessionView -> UiIntent
toggleAllDiffQuestsIntent maybeSession =
    let
        targetCompleted =
            maybeSession
                |> Maybe.map (not << allQuestsCompletedAllDiffs)
                |> Maybe.withDefault True
    in
    Protocol.SetAllDiffQuests { completed = targetCompleted }


{-| Toggle all waypoints across all 3 difficulties (activate all unless already 100% active). -}
toggleAllDiffWaypointsIntent : Maybe SessionView -> UiIntent
toggleAllDiffWaypointsIntent maybeSession =
    let
        targetActive =
            maybeSession
                |> Maybe.map (not << allWaypointsActiveAllDiffs)
                |> Maybe.withDefault True
    in
    Protocol.SetAllDiffWaypoints { active = targetActive }


{-| Toggle all quests in the currently selected difficulty. -}
toggleCurrentDiffQuestsIntent : Maybe SessionView -> DifficultyMode -> UiIntent
toggleCurrentDiffQuestsIntent maybeSession diff =
    let
        keys =
            maybeSession
                |> Maybe.map (.progression >> .questCatalog >> List.map .key)
                |> Maybe.withDefault []

        targetCompleted =
            maybeSession
                |> Maybe.map (not << allQuestsCompletedInDiff diff)
                |> Maybe.withDefault True
    in
    Protocol.SetQuestsBatch
        { difficulty = diff
        , keys = keys
        , completed = targetCompleted
        }


{-| Toggle all waypoints in the currently selected difficulty. -}
toggleCurrentDiffWaypointsIntent : Maybe SessionView -> DifficultyMode -> UiIntent
toggleCurrentDiffWaypointsIntent maybeSession diff =
    let
        bits =
            maybeSession
                |> Maybe.map (.progression >> .waypointCatalog >> List.map .bit)
                |> Maybe.withDefault []

        targetActive =
            maybeSession
                |> Maybe.map (not << allWaypointsActiveInDiff diff)
                |> Maybe.withDefault True
    in
    Protocol.SetWaypointsBatch
        { difficulty = diff
        , bits = bits
        , active = targetActive
        }
