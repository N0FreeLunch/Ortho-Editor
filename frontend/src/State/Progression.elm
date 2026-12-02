module State.Progression exposing
    ( DragKind(..)
    , MarqueeSelection
    , PaintMode(..)
    , ProgressionState
    , QuestTarget
    , beginMarquee
    , difficulty
    , endMarquee
    , extendMarquee
    , init
    , marquee
    , moveMarquee
    , paintMode
    , paintQuestStatus
    , selectDifficulty
    , selectQuestTarget
    , selectedQuestTarget
    , setPaintQuestStatus
    , togglePaintMode
    )

{-| Local quest and waypoint editing interactions. SessionView holds the saved progression.
-}

import Generated.Protocol exposing (DifficultyMode(..), QuestSemanticStatusView(..))


type PaintMode
    = Activate
    | Deactivate


type DragKind
    = DragQuests
    | DragWaypoints


type alias QuestTarget =
    { difficulty : DifficultyMode, key : String }


type alias MarqueeSelection =
    { kind : DragKind
    , mode : PaintMode
    , anchorX : Float
    , anchorY : Float
    , currentX : Float
    , currentY : Float
    , candidateIds : List String
    }


type Interaction
    = Click
    | PaintReady PaintMode
    | Painting MarqueeSelection


type ProgressionState
    = ProgressionState
        { difficulty : DifficultyMode
        , selectedQuestTarget : Maybe QuestTarget
        , interaction : Interaction
        , paintQuestStatus : QuestSemanticStatusView
        }


init : ProgressionState
init =
    ProgressionState
        { difficulty = Normal
        , selectedQuestTarget = Nothing
        , interaction = Click
        , paintQuestStatus = QuestCompleted
        }


difficulty : ProgressionState -> DifficultyMode
difficulty (ProgressionState state) =
    state.difficulty


selectedQuestTarget : ProgressionState -> Maybe QuestTarget
selectedQuestTarget (ProgressionState state) =
    state.selectedQuestTarget


selectQuestTarget : Maybe QuestTarget -> ProgressionState -> ProgressionState
selectQuestTarget target (ProgressionState state) =
    ProgressionState { state | selectedQuestTarget = target }


selectDifficulty : DifficultyMode -> ProgressionState -> ProgressionState
selectDifficulty nextDifficulty (ProgressionState state) =
    endMarquee (ProgressionState { state | difficulty = nextDifficulty })


paintMode : ProgressionState -> Maybe PaintMode
paintMode (ProgressionState state) =
    case state.interaction of
        Click ->
            Nothing

        PaintReady mode ->
            Just mode

        Painting selection ->
            Just selection.mode


paintQuestStatus : ProgressionState -> QuestSemanticStatusView
paintQuestStatus (ProgressionState state) =
    state.paintQuestStatus


setPaintQuestStatus : QuestSemanticStatusView -> ProgressionState -> ProgressionState
setPaintQuestStatus nextStatus (ProgressionState state) =
    let
        nextInteraction =
            case state.interaction of
                Click ->
                    PaintReady Activate

                PaintReady _ ->
                    PaintReady Activate

                Painting selection ->
                    Painting { selection | mode = Activate }
    in
    ProgressionState
        { state
            | paintQuestStatus = nextStatus
            , interaction = nextInteraction
        }


marquee : ProgressionState -> Maybe MarqueeSelection
marquee (ProgressionState state) =
    case state.interaction of
        Painting selection ->
            Just selection

        _ ->
            Nothing


togglePaintMode : PaintMode -> ProgressionState -> ProgressionState
togglePaintMode mode ((ProgressionState state) as progression) =
    ProgressionState
        { state
            | interaction =
                if paintMode progression == Just mode then
                    Click

                else
                    PaintReady mode
        }


beginMarquee : DragKind -> Float -> Float -> List String -> ProgressionState -> ProgressionState
beginMarquee kind x y ids ((ProgressionState state) as progression) =
    case paintMode progression of
        Nothing ->
            progression

        Just mode ->
            ProgressionState
                { state
                    | interaction =
                        Painting
                            { kind = kind
                            , mode = mode
                            , anchorX = x
                            , anchorY = y
                            , currentX = x
                            , currentY = y
                            , candidateIds = ids
                            }
                }


moveMarquee : Float -> Float -> List String -> ProgressionState -> ProgressionState
moveMarquee x y ids ((ProgressionState state) as progression) =
    case state.interaction of
        Painting selection ->
            ProgressionState
                { state | interaction = Painting { selection | currentX = x, currentY = y, candidateIds = ids } }

        _ ->
            progression


extendMarquee : DragKind -> String -> ProgressionState -> ProgressionState
extendMarquee kind candidateId ((ProgressionState state) as progression) =
    case state.interaction of
        Painting selection ->
            if selection.kind == kind && not (List.member candidateId selection.candidateIds) then
                ProgressionState
                    { state | interaction = Painting { selection | candidateIds = selection.candidateIds ++ [ candidateId ] } }

            else
                progression

        _ ->
            progression


endMarquee : ProgressionState -> ProgressionState
endMarquee ((ProgressionState state) as progression) =
    case state.interaction of
        Painting selection ->
            ProgressionState { state | interaction = PaintReady selection.mode }

        _ ->
            progression
