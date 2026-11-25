module State.ItemForge exposing
    ( ItemForgeState
    , ModalNotice(..)
    , UnidentifyConfirm
    , UnidentifyConfirmMode(..)
    , affixApplyEffects
    , close
    , closeSkillDropdown
    , closeUnidentifyConfirm
    , init
    , injectParam
    , injectStatId
    , injectValue
    , isOpen
    , modalIndex
    , notice
    , open
    , openSkillDropdown
    , openUnidentifyConfirm
    , search
    , selectInjectStat
    , setInjectParam
    , setInjectValue
    , setNotice
    , setSearch
    , setSkillSearch
    , setSocketRuneCode
    , skillSearchQuery
    , socketRuneCode
    , toggleAffixApplyEffects
    , toggleSkillDropdown
    , unidentifyConfirm
    )

{-| Ephemeral UI state for the 3-Column Item Forge Studio modal.

Models the modal lifecycle explicitly (`Closed | Open ActiveModal`) so that
modal-scoped buffers (notices, confirmation prompts, search queries, dropdowns,
and stat-injection drafts) cannot exist or leak when the modal is closed.
`affixApplyEffects` persists across modal open/close cycles as an authoring preference.
-}

import Dict exposing (Dict)


type UnidentifyConfirmMode
    = UnidentifyLossless
    | UnidentifyLossy


type ModalNotice
    = NoticeInfo String
    | NoticeWarning String
    | NoticeError String


type alias UnidentifyConfirm =
    { itemIndex : Int
    , mode : UnidentifyConfirmMode
    }


type alias ActiveModal =
    { itemIndex : Int
    , search : String
    , skillQueries : Dict String String
    , openSkillDropdown : Maybe String
    , injectStatId : Maybe Int
    , injectValue : Int
    , injectParam : Int
    , socketRuneCode : String
    , unidentifyConfirm : Maybe UnidentifyConfirm
    , notice : Maybe ModalNotice
    }


type ModalLifecycle
    = Closed
    | Open ActiveModal


{-| Opaque Item Forge UI state owned by `UiState`. -}
type ItemForgeState
    = ItemForgeState
        { affixApplyEffects : Bool
        , modal : ModalLifecycle
        }


defaultInjectValue : Int
defaultInjectValue =
    10


defaultInjectParam : Int
defaultInjectParam =
    0


defaultSocketRuneCode : String
defaultSocketRuneCode =
    "r01"


init : ItemForgeState
init =
    ItemForgeState
        { affixApplyEffects = True
        , modal = Closed
        }


open : Int -> ItemForgeState -> ItemForgeState
open idx (ItemForgeState state) =
    ItemForgeState
        { state
            | modal =
                Open
                    { itemIndex = idx
                    , search = ""
                    , skillQueries = Dict.empty
                    , openSkillDropdown = Nothing
                    , injectStatId = Nothing
                    , injectValue = defaultInjectValue
                    , injectParam = defaultInjectParam
                    , socketRuneCode = defaultSocketRuneCode
                    , unidentifyConfirm = Nothing
                    , notice = Nothing
                    }
        }


close : ItemForgeState -> ItemForgeState
close (ItemForgeState state) =
    ItemForgeState { state | modal = Closed }


mapOpen : (ActiveModal -> ActiveModal) -> ItemForgeState -> ItemForgeState
mapOpen fn (ItemForgeState state) =
    case state.modal of
        Closed ->
            ItemForgeState state

        Open active ->
            ItemForgeState { state | modal = Open (fn active) }


isOpen : ItemForgeState -> Bool
isOpen (ItemForgeState state) =
    case state.modal of
        Closed ->
            False

        Open _ ->
            True


modalIndex : ItemForgeState -> Maybe Int
modalIndex (ItemForgeState state) =
    case state.modal of
        Closed ->
            Nothing

        Open active ->
            Just active.itemIndex


search : ItemForgeState -> String
search (ItemForgeState state) =
    case state.modal of
        Closed ->
            ""

        Open active ->
            active.search


setSearch : String -> ItemForgeState -> ItemForgeState
setSearch query =
    mapOpen (\active -> { active | search = query })


skillSearchQuery : String -> ItemForgeState -> String
skillSearchQuery tid (ItemForgeState state) =
    case state.modal of
        Closed ->
            ""

        Open active ->
            Dict.get tid active.skillQueries |> Maybe.withDefault ""


setSkillSearch : String -> String -> ItemForgeState -> ItemForgeState
setSkillSearch tid query =
    mapOpen (\active -> { active | skillQueries = Dict.insert tid query active.skillQueries })


openSkillDropdown : ItemForgeState -> Maybe String
openSkillDropdown (ItemForgeState state) =
    case state.modal of
        Closed ->
            Nothing

        Open active ->
            active.openSkillDropdown


toggleSkillDropdown : String -> ItemForgeState -> ItemForgeState
toggleSkillDropdown tid =
    mapOpen
        (\active ->
            { active
                | openSkillDropdown =
                    if active.openSkillDropdown == Just tid then
                        Nothing

                    else
                        Just tid
            }
        )


closeSkillDropdown : ItemForgeState -> ItemForgeState
closeSkillDropdown =
    mapOpen (\active -> { active | openSkillDropdown = Nothing })


injectStatId : ItemForgeState -> Maybe Int
injectStatId (ItemForgeState state) =
    case state.modal of
        Closed ->
            Nothing

        Open active ->
            active.injectStatId


injectValue : ItemForgeState -> Int
injectValue (ItemForgeState state) =
    case state.modal of
        Closed ->
            defaultInjectValue

        Open active ->
            active.injectValue


injectParam : ItemForgeState -> Int
injectParam (ItemForgeState state) =
    case state.modal of
        Closed ->
            defaultInjectParam

        Open active ->
            active.injectParam


selectInjectStat : Int -> Int -> ItemForgeState -> ItemForgeState
selectInjectStat statId defaultVal =
    mapOpen
        (\active ->
            { active
                | injectStatId = Just statId
                , injectValue = defaultVal
                , injectParam = 0
            }
        )


setInjectValue : Int -> ItemForgeState -> ItemForgeState
setInjectValue val =
    mapOpen (\active -> { active | injectValue = val })


setInjectParam : Int -> ItemForgeState -> ItemForgeState
setInjectParam param =
    mapOpen (\active -> { active | injectParam = param })


socketRuneCode : ItemForgeState -> String
socketRuneCode (ItemForgeState state) =
    case state.modal of
        Closed ->
            defaultSocketRuneCode

        Open active ->
            active.socketRuneCode


setSocketRuneCode : String -> ItemForgeState -> ItemForgeState
setSocketRuneCode code =
    mapOpen (\active -> { active | socketRuneCode = code })


affixApplyEffects : ItemForgeState -> Bool
affixApplyEffects (ItemForgeState state) =
    state.affixApplyEffects


toggleAffixApplyEffects : ItemForgeState -> ItemForgeState
toggleAffixApplyEffects (ItemForgeState state) =
    ItemForgeState { state | affixApplyEffects = not state.affixApplyEffects }


unidentifyConfirm : ItemForgeState -> Maybe UnidentifyConfirm
unidentifyConfirm (ItemForgeState state) =
    case state.modal of
        Closed ->
            Nothing

        Open active ->
            active.unidentifyConfirm


openUnidentifyConfirm : Int -> UnidentifyConfirmMode -> ItemForgeState -> ItemForgeState
openUnidentifyConfirm itemIndex mode =
    mapOpen (\active -> { active | unidentifyConfirm = Just { itemIndex = itemIndex, mode = mode } })


closeUnidentifyConfirm : ItemForgeState -> ItemForgeState
closeUnidentifyConfirm =
    mapOpen (\active -> { active | unidentifyConfirm = Nothing })


notice : ItemForgeState -> Maybe ModalNotice
notice (ItemForgeState state) =
    case state.modal of
        Closed ->
            Nothing

        Open active ->
            active.notice


setNotice : Maybe ModalNotice -> ItemForgeState -> ItemForgeState
setNotice nextNotice =
    mapOpen (\active -> { active | notice = nextNotice })
