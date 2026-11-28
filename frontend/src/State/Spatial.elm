module State.Spatial exposing
    ( ItemMenuState(..)
    , ItemViewMode(..)
    , MousePos
    , PaperdollViewMode(..)
    , SpatialState
    , clearQuickMoveOrigin
    , closeDeleteConfirm
    , closeItemMenu
    , containerFilter
    , effectivePaperdollViewMode
    , focusForForgeModal
    , globalViewMode
    , hoverMousePos
    , hoveredDropSub
    , hoveredDropTarget
    , hoveredItemIndex
    , init
    , isPaperdollOverridden
    , itemMenu
    , openActionPalette
    , openContextMenu
    , openDeleteConfirm
    , pendingDeleteItem
    , quickMoveOrigin
    , resetForViewSwitch
    , selectedItemIndex
    , setContainerFilter
    , setGlobalViewMode
    , setHoverMousePos
    , setHoveredDropTarget
    , setHoveredDropTargetSub
    , setHoveredItem
    , setPaperdollViewMode
    , setQuickMoveOrigin
    , setSelectedItem
    )

{-| Ephemeral spatial interaction, hover, context menu, and item view-mode state.

Replaces 11 flat `UiState` fields with an opaque `SpatialState` that enforces:
1. `PaperdollViewMode = InheritGlobal | Override ItemViewMode` eliminates the
   dual-truth between `paperdollViewMode` and `paperdollViewOverride : Bool`.
2. `setHoveredItem Nothing` clears `hoverMousePos` while `setHoverMousePos` still
   tracks cursor coordinates for the held-item ghost over empty grid cells.
-}

import Domain.SpatialPlacement as Spatial exposing (DropTarget, QuickMoveOrigin, SubCellOffset)
import Generated.Protocol exposing (ContainerKind(..))


type ItemViewMode
    = ItemViewVectors
    | ItemViewText


type PaperdollViewMode
    = InheritGlobal
    | Override ItemViewMode


type alias MousePos =
    { x : Int
    , y : Int
    , vw : Int
    , vh : Int
    }


type ItemMenuState
    = NoItemMenu
    | ActionPaletteMenu { itemIndex : Int, x : Int, y : Int }
    | ContextItemMenu { itemIndex : Int, x : Int, y : Int }


{-| Opaque spatial interaction state owned by `UiState`. -}
type SpatialState
    = SpatialState
        { containerFilter : Maybe ContainerKind
        , selectedItemIndex : Maybe Int
        , hoveredItemIndex : Maybe Int
        , hoverMousePos : Maybe MousePos
        , hoveredDropTarget : Maybe DropTarget
        , hoveredDropSub : SubCellOffset
        , quickMoveOrigin : Maybe QuickMoveOrigin
        , itemMenu : ItemMenuState
        , pendingDeleteItemIndex : Maybe Int
        , globalViewMode : ItemViewMode
        , paperdollView : PaperdollViewMode
        }


init : SpatialState
init =
    SpatialState
        { containerFilter = Nothing
        , selectedItemIndex = Nothing
        , hoveredItemIndex = Nothing
        , hoverMousePos = Nothing
        , hoveredDropTarget = Nothing
        , hoveredDropSub = ( 1, 1 )
        , quickMoveOrigin = Nothing
        , itemMenu = NoItemMenu
        , pendingDeleteItemIndex = Nothing
        , globalViewMode = ItemViewVectors
        , paperdollView = InheritGlobal
        }


resetForViewSwitch : SpatialState -> SpatialState
resetForViewSwitch (SpatialState state) =
    SpatialState
        { state
            | hoveredItemIndex = Nothing
            , hoverMousePos = Nothing
            , hoveredDropTarget = Nothing
            , hoveredDropSub = ( 1, 1 )
            , quickMoveOrigin = Nothing
            , itemMenu = NoItemMenu
            , pendingDeleteItemIndex = Nothing
        }


focusForForgeModal : Int -> SpatialState -> SpatialState
focusForForgeModal idx (SpatialState state) =
    SpatialState
        { state
            | selectedItemIndex = Just idx
            , itemMenu = NoItemMenu
            , pendingDeleteItemIndex = Nothing
        }


containerFilter : SpatialState -> Maybe ContainerKind
containerFilter (SpatialState state) =
    state.containerFilter


setContainerFilter : Maybe ContainerKind -> SpatialState -> SpatialState
setContainerFilter filterKey (SpatialState state) =
    SpatialState { state | containerFilter = filterKey }


selectedItemIndex : SpatialState -> Maybe Int
selectedItemIndex (SpatialState state) =
    state.selectedItemIndex


setSelectedItem : Maybe Int -> SpatialState -> SpatialState
setSelectedItem maybeIdx (SpatialState state) =
    SpatialState { state | selectedItemIndex = maybeIdx }


hoveredItemIndex : SpatialState -> Maybe Int
hoveredItemIndex (SpatialState state) =
    state.hoveredItemIndex


hoverMousePos : SpatialState -> Maybe MousePos
hoverMousePos (SpatialState state) =
    state.hoverMousePos


setHoveredItem : Maybe Int -> SpatialState -> SpatialState
setHoveredItem maybeIdx (SpatialState state) =
    SpatialState
        { state
            | hoveredItemIndex = maybeIdx
            , selectedItemIndex =
                case ( maybeIdx, state.itemMenu ) of
                    ( Just idx, NoItemMenu ) ->
                        Just idx

                    _ ->
                        state.selectedItemIndex
            , quickMoveOrigin = Spatial.preserveQuickMoveOriginOnHover maybeIdx state.quickMoveOrigin
            , hoverMousePos =
                case maybeIdx of
                    Nothing ->
                        Nothing

                    Just _ ->
                        state.hoverMousePos
        }


setHoverMousePos : Int -> Int -> Int -> Int -> SpatialState -> SpatialState
setHoverMousePos x y vw vh (SpatialState state) =
    SpatialState { state | hoverMousePos = Just { x = x, y = y, vw = vw, vh = vh } }


hoveredDropTarget : SpatialState -> Maybe DropTarget
hoveredDropTarget (SpatialState state) =
    state.hoveredDropTarget


hoveredDropSub : SpatialState -> SubCellOffset
hoveredDropSub (SpatialState state) =
    state.hoveredDropSub


setHoveredDropTarget : Maybe DropTarget -> SpatialState -> SpatialState
setHoveredDropTarget target =
    setHoveredDropTargetSub target ( 1, 1 )


setHoveredDropTargetSub : Maybe DropTarget -> SubCellOffset -> SpatialState -> SpatialState
setHoveredDropTargetSub target sub (SpatialState state) =
    SpatialState
        { state
            | hoveredDropTarget = target
            , hoveredDropSub = sub
            , quickMoveOrigin = Spatial.preserveQuickMoveOriginOnTarget target state.quickMoveOrigin
        }


quickMoveOrigin : SpatialState -> Maybe QuickMoveOrigin
quickMoveOrigin (SpatialState state) =
    state.quickMoveOrigin


setQuickMoveOrigin : QuickMoveOrigin -> SpatialState -> SpatialState
setQuickMoveOrigin origin (SpatialState state) =
    SpatialState { state | quickMoveOrigin = Just origin }


clearQuickMoveOrigin : SpatialState -> SpatialState
clearQuickMoveOrigin (SpatialState state) =
    SpatialState { state | quickMoveOrigin = Nothing }


itemMenu : SpatialState -> ItemMenuState
itemMenu (SpatialState state) =
    state.itemMenu


openActionPalette : Int -> Int -> Int -> SpatialState -> SpatialState
openActionPalette idx x y (SpatialState state) =
    SpatialState
        { state
            | selectedItemIndex = Just idx
            , itemMenu = ActionPaletteMenu { itemIndex = idx, x = x, y = y }
        }


openContextMenu : Int -> Int -> Int -> SpatialState -> SpatialState
openContextMenu idx x y (SpatialState state) =
    SpatialState
        { state
            | selectedItemIndex = Just idx
            , itemMenu = ContextItemMenu { itemIndex = idx, x = x, y = y }
        }


closeItemMenu : SpatialState -> SpatialState
closeItemMenu (SpatialState state) =
    SpatialState
        { state
            | itemMenu = NoItemMenu
            , selectedItemIndex = Nothing
        }


pendingDeleteItem : SpatialState -> Maybe Int
pendingDeleteItem (SpatialState state) =
    state.pendingDeleteItemIndex


openDeleteConfirm : Int -> SpatialState -> SpatialState
openDeleteConfirm idx (SpatialState state) =
    SpatialState
        { state
            | itemMenu = NoItemMenu
            , pendingDeleteItemIndex = Just idx
        }


closeDeleteConfirm : SpatialState -> SpatialState
closeDeleteConfirm (SpatialState state) =
    SpatialState { state | pendingDeleteItemIndex = Nothing }


globalViewMode : SpatialState -> ItemViewMode
globalViewMode (SpatialState state) =
    state.globalViewMode


effectivePaperdollViewMode : SpatialState -> ItemViewMode
effectivePaperdollViewMode (SpatialState state) =
    case state.paperdollView of
        InheritGlobal ->
            state.globalViewMode

        Override mode ->
            mode


isPaperdollOverridden : SpatialState -> Bool
isPaperdollOverridden (SpatialState state) =
    case state.paperdollView of
        InheritGlobal ->
            False

        Override _ ->
            True


setGlobalViewMode : ItemViewMode -> SpatialState -> SpatialState
setGlobalViewMode mode (SpatialState state) =
    SpatialState
        { state
            | globalViewMode = mode
            , paperdollView = InheritGlobal
        }


setPaperdollViewMode : ItemViewMode -> SpatialState -> SpatialState
setPaperdollViewMode mode (SpatialState state) =
    SpatialState { state | paperdollView = Override mode }
