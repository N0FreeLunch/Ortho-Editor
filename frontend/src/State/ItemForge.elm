module State.ItemForge exposing
    ( AffixGroupConfirm
    , ItemForgeState
    , ModalNotice(..)
    , UnidentifyConfirm
    , UnidentifyConfirmMode(..)
    , affixApplyEffects
    , affixGroupConfirm
    , affixLegitOnly
    , close
    , closeAffixGroupConfirm
    , closeConfirm
    , closeQualityConfirm
    , closeSkillDropdown
    , closeUnidentifyConfirm
    , closeUniquePicker
    , dismissCloseConfirm
    , init
    , injectParam
    , injectStatId
    , injectValue
    , isOpen
    , modalIndex
    , notice
    , open
    , openAffixGroupConfirm
    , openCloseConfirm
    , openQualityConfirm
    , openSkillDropdown
    , openUnidentifyConfirm
    , qualityConfirmTarget
    , search
    , selectAffixCandidate
    , selectInjectStat
    , selectedAffixCandidate
    , selectedAffixSlot
    , selectAffixSlot
    , setInjectParam
    , setInjectValue
    , setNotice
    , setSearch
    , setSkillSearch
    , setSocketRuneCode
    , skillSearchQuery
    , socketRuneCode
    , toggleAffixApplyEffects
    , toggleAffixLegitOnly
    , toggleSkillDropdown
    , toggleUniquePicker
    , unidentifyConfirm
    , uniqueFreeMode
    , uniquePickerOpen
    , uniqueSearchQuery
    , qualityFreeMode
    , setQualityFreeMode
    , setUniqueFreeMode
    , setUniqueSearchQuery
    )

{-| Ephemeral UI state for the 3-Column Item Forge Studio modal.

Models the modal lifecycle explicitly (`Closed | Open ActiveModal`) so that
modal-scoped buffers (notices, confirmation prompts, search queries, dropdowns,
and stat-injection drafts) cannot exist or leak when the modal is closed.
`affixApplyEffects` persists across modal open/close cycles as an authoring preference.
-}

import Dict exposing (Dict)
import Generated.Protocol exposing (ItemQualityKind)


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


type alias AffixGroupConfirm =
    { itemIndex : Int
    , slotIndex : Int
    , affixId : Int
    , affixName : String
    , affixNameKo : String
    , groupSummary : String
    }


type alias ActiveModal =
    { itemIndex : Int
    , search : String
    , skillQueries : Dict String String
    , selectedAffixCandidates : Dict String Int
    , selectedAffixSlot : Maybe Int
    , openSkillDropdown : Maybe String
    , injectStatId : Maybe Int
    , injectValue : Int
    , injectParam : Int
    , socketRuneCode : String
    , unidentifyConfirm : Maybe UnidentifyConfirm
    , closeConfirmOpen : Bool
    , qualityConfirmTarget : Maybe ItemQualityKind
    , affixGroupConfirm : Maybe AffixGroupConfirm
    , uniquePickerOpen : Bool
    , uniqueSearchQuery : String
    , uniqueFreeMode : Bool
    , qualityFreeMode : Bool
    , notice : Maybe ModalNotice
    }


type ModalLifecycle
    = Closed
    | Open ActiveModal


{-| Opaque Item Forge UI state owned by `UiState`. -}
type ItemForgeState
    = ItemForgeState
        { affixApplyEffects : Bool
        , affixLegitOnly : Bool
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
        , affixLegitOnly = False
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
                    , selectedAffixCandidates = Dict.empty
                    , selectedAffixSlot = Nothing
                    , openSkillDropdown = Nothing
                    , injectStatId = Nothing
                    , injectValue = defaultInjectValue
                    , injectParam = defaultInjectParam
                    , socketRuneCode = defaultSocketRuneCode
                    , unidentifyConfirm = Nothing
                    , closeConfirmOpen = False
                    , qualityConfirmTarget = Nothing
                    , affixGroupConfirm = Nothing
                    , uniquePickerOpen = False
                    , uniqueSearchQuery = ""
                    , uniqueFreeMode = False
                    , qualityFreeMode = False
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


affixLegitOnly : ItemForgeState -> Bool
affixLegitOnly (ItemForgeState state) =
    state.affixLegitOnly


toggleAffixLegitOnly : ItemForgeState -> ItemForgeState
toggleAffixLegitOnly (ItemForgeState state) =
    ItemForgeState { state | affixLegitOnly = not state.affixLegitOnly }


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


closeConfirm : ItemForgeState -> Bool
closeConfirm (ItemForgeState state) =
    case state.modal of
        Closed ->
            False

        Open active ->
            active.closeConfirmOpen


openCloseConfirm : ItemForgeState -> ItemForgeState
openCloseConfirm =
    mapOpen (\active -> { active | closeConfirmOpen = True })


dismissCloseConfirm : ItemForgeState -> ItemForgeState
dismissCloseConfirm =
    mapOpen (\active -> { active | closeConfirmOpen = False })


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


uniquePickerOpen : ItemForgeState -> Bool
uniquePickerOpen (ItemForgeState state) =
    case state.modal of
        Closed ->
            False

        Open active ->
            active.uniquePickerOpen


toggleUniquePicker : ItemForgeState -> ItemForgeState
toggleUniquePicker =
    mapOpen (\active -> { active | uniquePickerOpen = not active.uniquePickerOpen })


closeUniquePicker : ItemForgeState -> ItemForgeState
closeUniquePicker =
    mapOpen (\active -> { active | uniquePickerOpen = False })


uniqueSearchQuery : ItemForgeState -> String
uniqueSearchQuery (ItemForgeState state) =
    case state.modal of
        Closed ->
            ""

        Open active ->
            active.uniqueSearchQuery


setUniqueSearchQuery : String -> ItemForgeState -> ItemForgeState
setUniqueSearchQuery query =
    mapOpen (\active -> { active | uniqueSearchQuery = query })


uniqueFreeMode : ItemForgeState -> Bool
uniqueFreeMode (ItemForgeState state) =
    case state.modal of
        Closed ->
            False

        Open active ->
            active.uniqueFreeMode


setUniqueFreeMode : Bool -> ItemForgeState -> ItemForgeState
setUniqueFreeMode enabled =
    mapOpen (\active -> { active | uniqueFreeMode = enabled })


qualityFreeMode : ItemForgeState -> Bool
qualityFreeMode (ItemForgeState state) =
    case state.modal of
        Closed ->
            False

        Open active ->
            active.qualityFreeMode


setQualityFreeMode : Bool -> ItemForgeState -> ItemForgeState
setQualityFreeMode enabled =
    mapOpen (\active -> { active | qualityFreeMode = enabled })


qualityConfirmTarget : ItemForgeState -> Maybe ItemQualityKind
qualityConfirmTarget (ItemForgeState state) =
    case state.modal of
        Closed ->
            Nothing

        Open active ->
            active.qualityConfirmTarget


openQualityConfirm : ItemQualityKind -> ItemForgeState -> ItemForgeState
openQualityConfirm targetQ =
    mapOpen (\active -> { active | qualityConfirmTarget = Just targetQ })


closeQualityConfirm : ItemForgeState -> ItemForgeState
closeQualityConfirm =
    mapOpen (\active -> { active | qualityConfirmTarget = Nothing })


affixGroupConfirm : ItemForgeState -> Maybe AffixGroupConfirm
affixGroupConfirm (ItemForgeState state) =
    case state.modal of
        Closed ->
            Nothing

        Open active ->
            active.affixGroupConfirm


openAffixGroupConfirm : AffixGroupConfirm -> ItemForgeState -> ItemForgeState
openAffixGroupConfirm cfg =
    mapOpen (\active -> { active | affixGroupConfirm = Just cfg })


closeAffixGroupConfirm : ItemForgeState -> ItemForgeState
closeAffixGroupConfirm =
    mapOpen (\active -> { active | affixGroupConfirm = Nothing })


selectedAffixCandidate : String -> ItemForgeState -> Maybe Int
selectedAffixCandidate tid (ItemForgeState state) =
    case state.modal of
        Closed ->
            Nothing

        Open active ->
            Dict.get tid active.selectedAffixCandidates


selectAffixCandidate : String -> Int -> ItemForgeState -> ItemForgeState
selectAffixCandidate tid affixId =
    mapOpen
        (\active ->
            { active
                | selectedAffixCandidates = Dict.insert tid affixId active.selectedAffixCandidates
                , openSkillDropdown = Nothing
            }
        )


selectedAffixSlot : ItemForgeState -> Maybe Int
selectedAffixSlot (ItemForgeState state) =
    case state.modal of
        Closed ->
            Nothing

        Open active ->
            active.selectedAffixSlot


selectAffixSlot : Int -> ItemForgeState -> ItemForgeState
selectAffixSlot slotIdx =
    mapOpen
        (\active ->
            { active
                | selectedAffixSlot =
                    if active.selectedAffixSlot == Just slotIdx then
                        Nothing

                    else
                        Just slotIdx
            }
        )
