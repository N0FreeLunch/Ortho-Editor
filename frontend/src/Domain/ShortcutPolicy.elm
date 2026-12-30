module Domain.ShortcutPolicy exposing
    ( KeyShortcutPayload
    , ShortcutDecision(..)
    , applyShortcutDecision
    , decideShortcut
    , handleKeyShortcut
    , hotkeyTarget
    )

{-| Keyboard shortcut & spatial hotkey arbitration domain.

Makes the global shortcut precedence hierarchy explicit as data (`ShortcutDecision`):
1. Input suppression (`payload.isInput` suppresses all global shortcuts).
2. Escape dismissal cascade (ForgeCloseConfirm -> UnidentifyConfirm -> SkillDropdown -> OpenForgeCloseConfirm (when dirty) / DismissForgeModal (when clean) -> DeleteConfirm -> ItemMenu -> HeldItem).
3. Modifier shortcuts (`Ctrl+Z` Undo, `Ctrl+Y` Redo).
4. Unmodified spatial actions:
   - `Space`: Drop held item at resolved covering-pocket anchor, or pick up hovered item.
   - `W`: Toggle weapon swap I/II.
   - `F`: Open Item Forge modal for hovered/selected item when not holding an item.
   - `C`: Duplicate hovered/selected item when not holding an item.
   - `D`: Delete hovered/selected item when not holding an item.
   - Spatial quick-move hotkeys (`S/A/I/T/E/R/M/Q`):
     - If repeating the same hotkey on a just-completed quick-move (`QuickMoveOrigin`),
       trigger Spatial Undo and restore hover to the item.
     - Otherwise resolve context-sensitive destination via `hotkeyTarget` and emit `QuickMoveItem`.
-}

import Domain.SpatialPlacement as Spatial
import Generated.Protocol as Protocol
    exposing
        ( ContainerKind(..)
        , ItemCardView
        , SessionView
        , ShopSpawnTarget(..)
        , UiIntent
        )
import State.ItemForge as ForgeState
import State.Spatial as SpatialState exposing (ItemMenuState(..))
import State.UiState as UiState exposing (UiState)


{-| Raw keyboard shortcut event delivered from the thin JS keydown port. -}
type alias KeyShortcutPayload =
    { key : String
    , code : String
    , ctrlKey : Bool
    , altKey : Bool
    , metaKey : Bool
    , isInput : Bool
    }


{-| Explicit domain decision produced by keyboard shortcut arbitration. -}
type ShortcutDecision
    = IgnoreShortcut
    | DismissForgeCloseConfirm
    | SaveForgeCloseConfirm
    | DiscardForgeCloseConfirm
    | OpenForgeCloseConfirm
    | DismissUnidentifyConfirm
    | DismissQualityConfirm
    | DismissAffixGroupConfirm
    | DismissUniquePicker
    | DismissSkillDropdown
    | DismissForgeModal
    | DismissSharedStashUnsavedConfirm
    | SaveSharedStashUnsavedConfirm
    | SaveAsSharedStashUnsavedConfirm
    | DiscardSharedStashUnsavedConfirm
    | DismissSharedStashModal
    | DismissDeleteConfirm
    | DismissItemMenu
    | ReleaseHeldItem
    | TriggerUndo
    | TriggerRedo
    | DropHeldItemAt { itemIndex : Int, targetContainer : ContainerKind, x : Int, y : Int }
    | PickUpHoveredItem Int
    | BuyShopCatalogItem String
    | BuyShopRolledOffer String
    | ToggleWeaponSwapShortcut
    | OpenForgeForItem Int
    | DuplicateHoveredItem Int
    | OpenDeleteConfirm Int
    | DeleteHoveredItem Int
    | SpatialUndoQuickMove { itemIndex : Int }
    | SpatialQuickMove { item : ItemCardView, destContainer : ContainerKind, sentRevision : Int }


{-| Context-sensitive container routing table for single-key spatial quick-move hotkeys.
When an item is already inside the hotkey's primary destination, the hotkey toggles it
back to `Inventory` (except `A`/`I`, which are Inventory-only).
-}
hotkeyTarget : ContainerKind -> String -> Maybe ContainerKind
hotkeyTarget currentContainer lowerKey =
    case lowerKey of
        "s" ->
            Just
                (case currentContainer of
                    Stash ->
                        Inventory

                    SharedStash1 ->
                        Inventory

                    SharedStash2 ->
                        Inventory

                    SharedStash3 ->
                        Inventory

                    SharedStash4 ->
                        Inventory

                    SharedStash5 ->
                        Inventory

                    _ ->
                        Stash
                )

        "a" ->
            if currentContainer == Inventory then
                Nothing

            else
                Just Inventory

        "i" ->
            if currentContainer == Inventory then
                Nothing

            else
                Just Inventory

        "t" ->
            Just
                (if currentContainer == TempInventory then
                    Inventory

                 else
                    TempInventory
                )

        "e" ->
            Just
                (if currentContainer == Equipment then
                    Inventory

                 else
                    Equipment
                )

        "r" ->
            Just
                (if currentContainer == MercEquipment || currentContainer == MercReplaced then
                    Inventory

                 else
                    MercEquipment
                )

        "m" ->
            Just
                (if currentContainer == MercEquipment || currentContainer == MercReplaced then
                    Inventory

                 else
                    MercEquipment
                )

        "q" ->
            Just
                (if currentContainer == Cube then
                    Inventory

                 else
                    Cube
                )

        _ ->
            Nothing


{-| Pure decision function evaluating shortcut precedence without mutating state. -}
decideShortcut : KeyShortcutPayload -> Maybe SessionView -> UiState -> ShortcutDecision
decideShortcut payload maybeSession ui =
    let
        lowerKey =
            String.toLower payload.key

        isSpace =
            payload.key == " " || payload.code == "Space"

        heldIdx =
            Maybe.andThen .selectedMoveItemIndex maybeSession

        isForgeDraftDirty =
            case ( ForgeState.modalIndex ui.forge, Maybe.andThen .activeItemDraft maybeSession ) of
                ( Just targetIdx, Just draft ) ->
                    draft.itemIndex == targetIdx && draft.dirty

                _ ->
                    False
    in
    if payload.key == "Escape" then
        if ForgeState.isOpen ui.forge then
            if ForgeState.closeConfirm ui.forge then
                DismissForgeCloseConfirm

            else if ForgeState.unidentifyConfirm ui.forge /= Nothing then
                DismissUnidentifyConfirm

            else if ForgeState.qualityConfirmTarget ui.forge /= Nothing then
                DismissQualityConfirm

            else if ForgeState.affixGroupConfirm ui.forge /= Nothing then
                DismissAffixGroupConfirm

            else if ForgeState.uniquePickerOpen ui.forge then
                DismissUniquePicker

            else if ForgeState.openSkillDropdown ui.forge /= Nothing then
                DismissSkillDropdown

            else if isForgeDraftDirty then
                OpenForgeCloseConfirm

            else
                DismissForgeModal

        else if ui.sharedStashUnsavedConfirm /= Nothing then
            DismissSharedStashUnsavedConfirm

        else if ui.sharedStashModal.isOpen then
            DismissSharedStashModal

        else if SpatialState.pendingDeleteItem ui.spatial /= Nothing then
            DismissDeleteConfirm

        else if SpatialState.itemMenu ui.spatial /= NoItemMenu then
            DismissItemMenu

        else if heldIdx /= Nothing then
            ReleaseHeldItem

        else
            IgnoreShortcut

    else if ForgeState.isOpen ui.forge && ForgeState.closeConfirm ui.forge && not payload.ctrlKey && not payload.altKey && not payload.metaKey then
        if lowerKey == "s" then
            SaveForgeCloseConfirm

        else if lowerKey == "d" then
            DiscardForgeCloseConfirm

        else
            IgnoreShortcut

    else if ui.sharedStashUnsavedConfirm /= Nothing && not payload.ctrlKey && not payload.altKey && not payload.metaKey then
        if lowerKey == "s" then
            SaveSharedStashUnsavedConfirm

        else if lowerKey == "a" then
            SaveAsSharedStashUnsavedConfirm

        else if lowerKey == "d" then
            DiscardSharedStashUnsavedConfirm

        else
            IgnoreShortcut

    else if payload.isInput then
        IgnoreShortcut

    else if payload.ctrlKey && not payload.altKey && not payload.metaKey then
        if lowerKey == "z" then
            TriggerUndo

        else if lowerKey == "y" then
            TriggerRedo

        else
            IgnoreShortcut

    else if not payload.ctrlKey && not payload.altKey && not payload.metaKey then
        case SpatialState.pendingDeleteItem ui.spatial of
            Just confirmIdx ->
                if lowerKey == "d" then
                    DeleteHoveredItem confirmIdx

                else
                    IgnoreShortcut

            Nothing ->
                if isSpace then
                    decideSpaceAction maybeSession ui heldIdx

                else if lowerKey == "w" then
                    ToggleWeaponSwapShortcut

                else if (lowerKey == "f" || lowerKey == "c" || lowerKey == "d") && heldIdx == Nothing && not (ForgeState.isOpen ui.forge) then
                    let
                        targetIdx =
                            case SpatialState.hoveredItemIndex ui.spatial of
                                Just hovIdx ->
                                    Just hovIdx

                                Nothing ->
                                    SpatialState.selectedItemIndex ui.spatial
                    in
                    case targetIdx of
                        Just idx ->
                            if lowerKey == "f" then
                                OpenForgeForItem idx

                            else if lowerKey == "c" then
                                DuplicateHoveredItem idx

                            else
                                OpenDeleteConfirm idx

                        Nothing ->
                            IgnoreShortcut

                else if heldIdx == Nothing then
                    decideSpatialQuickMove lowerKey maybeSession ui

                else
                    IgnoreShortcut

    else
        IgnoreShortcut


decideSpaceAction : Maybe SessionView -> UiState -> Maybe Int -> ShortcutDecision
decideSpaceAction maybeSession ui heldIdx =
    case ( heldIdx, SpatialState.hoveredDropTarget ui.spatial, SpatialState.hoveredItemIndex ui.spatial ) of
        ( Just idx, Just tgt, _ ) ->
            let
                ( heldW, heldH, allowedTargets ) =
                    case maybeSession of
                        Just s ->
                            let
                                ( w, h ) =
                                    Spatial.findStoredItem s idx
                                        |> Maybe.map (\it -> ( it.width, it.height ))
                                        |> Maybe.withDefault ( 1, 1 )
                            in
                            ( w, h, s.allowedMoveTargets )

                        Nothing ->
                            ( 1, 1, [] )

                ( dropX, dropY ) =
                    Spatial.resolveGridDropAnchorWithSub allowedTargets tgt.container heldW heldH tgt.x tgt.y (SpatialState.hoveredDropSub ui.spatial)
            in
            DropHeldItemAt
                { itemIndex = idx
                , targetContainer = tgt.container
                , x = dropX
                , y = dropY
                }

        ( Nothing, _, Just hovIdx ) ->
            PickUpHoveredItem hovIdx

        ( Nothing, _, Nothing ) ->
            case ui.hoveredShopOfferId of
                Just shopKey ->
                    if String.startsWith "cat:" shopKey then
                        BuyShopCatalogItem (String.dropLeft 4 shopKey)

                    else
                        BuyShopRolledOffer shopKey

                Nothing ->
                    IgnoreShortcut

        _ ->
            IgnoreShortcut


decideSpatialQuickMove : String -> Maybe SessionView -> UiState -> ShortcutDecision
decideSpatialQuickMove lowerKey maybeSession ui =
    case maybeSession of
        Nothing ->
            IgnoreShortcut

        Just session ->
            let
                undoableOrigin =
                    SpatialState.quickMoveOrigin ui.spatial
                        |> Maybe.andThen
                            (\origin ->
                                if
                                    session.revision
                                        /= origin.sentRevision
                                        && session.canUndo
                                        && (hotkeyTarget origin.container lowerKey == Just origin.destContainer)
                                then
                                    Just origin

                                else
                                    Nothing
                            )
            in
            case undoableOrigin of
                Just origin ->
                    SpatialUndoQuickMove { itemIndex = origin.itemIndex }

                Nothing ->
                    let
                        targetHoverIdx =
                            case SpatialState.hoveredItemIndex ui.spatial of
                                Just idx ->
                                    Just idx

                                Nothing ->
                                    Maybe.map .itemIndex (SpatialState.quickMoveOrigin ui.spatial)
                    in
                    case targetHoverIdx |> Maybe.andThen (Spatial.findSessionItem (Just session)) of
                        Just item ->
                            case hotkeyTarget item.container lowerKey of
                                Just dest ->
                                    SpatialQuickMove
                                        { item = item
                                        , destContainer = dest
                                        , sentRevision = session.revision
                                        }

                                Nothing ->
                                    IgnoreShortcut

                        Nothing ->
                            IgnoreShortcut


{-| Apply a `ShortcutDecision` to `UiState` and produce the optional `UiIntent`. -}
applyShortcutDecision : Maybe SessionView -> UiState -> ShortcutDecision -> ( UiState, Maybe UiIntent )
applyShortcutDecision maybeSession ui decision =
    case decision of
        IgnoreShortcut ->
            ( ui, Nothing )

        DismissForgeCloseConfirm ->
            ( UiState.dismissForgeCloseConfirm ui, Nothing )

        SaveForgeCloseConfirm ->
            ( UiState.closeItemEditorModal ui
            , Just Protocol.ApplyItemForgeDraft
            )

        DiscardForgeCloseConfirm ->
            ( UiState.closeItemEditorModal ui
            , Just Protocol.DiscardItemForgeDraft
            )

        OpenForgeCloseConfirm ->
            ( UiState.openForgeCloseConfirm ui, Nothing )

        DismissUnidentifyConfirm ->
            ( UiState.closeUnidentifyConfirm ui, Nothing )

        DismissQualityConfirm ->
            ( UiState.closeQualityConfirm ui, Nothing )

        DismissAffixGroupConfirm ->
            ( UiState.closeAffixGroupConfirm ui, Nothing )

        DismissUniquePicker ->
            ( UiState.closeUniquePicker ui, Nothing )

        DismissSkillDropdown ->
            ( UiState.closeSkillDropdown ui, Nothing )

        DismissForgeModal ->
            ( UiState.closeItemEditorModal ui
            , Just Protocol.DiscardItemForgeDraft
            )

        DismissSharedStashUnsavedConfirm ->
            ( UiState.closeSharedStashUnsavedConfirm ui, Nothing )

        SaveSharedStashUnsavedConfirm ->
            ( ui, Nothing )

        SaveAsSharedStashUnsavedConfirm ->
            ( ui, Nothing )

        DiscardSharedStashUnsavedConfirm ->
            ( ui, Nothing )

        DismissSharedStashModal ->
            ( UiState.closeSharedStashModal ui, Nothing )

        DismissDeleteConfirm ->
            ( UiState.closeDeleteConfirm ui, Nothing )

        DismissItemMenu ->
            ( UiState.closeItemMenu ui, Nothing )

        ReleaseHeldItem ->
            ( UiState.setSelectedItem Nothing ui
            , Just (Protocol.SelectItemForMove { itemIndex = Nothing })
            )

        TriggerUndo ->
            ( UiState.closeItemMenu ui, Just Protocol.Undo )

        TriggerRedo ->
            ( UiState.closeItemMenu ui, Just Protocol.Redo )

        DropHeldItemAt target ->
            ( UiState.closeItemMenu ui
            , Just (Protocol.MoveItem target)
            )

        PickUpHoveredItem hovIdx ->
            let
                initialDropTarget =
                    maybeSession
                        |> Maybe.andThen (\s -> Spatial.findStoredItem s hovIdx)
                        |> Maybe.andThen Spatial.dropTargetFromItem
            in
            ( ui
                |> UiState.setSelectedItem (Just hovIdx)
                |> UiState.closeItemMenu
                |> UiState.setHoveredDropTarget initialDropTarget
            , Just (Protocol.SelectItemForMove { itemIndex = Just hovIdx })
            )

        BuyShopCatalogItem catalogId ->
            ( ui, Just (Protocol.SpawnShopItem { catalogId = catalogId, targetContainer = SpawnTempInventory }) )

        BuyShopRolledOffer offerId ->
            ( ui, Just (Protocol.BuyRolledShopItem { offerId = offerId, targetContainer = SpawnTempInventory }) )

        ToggleWeaponSwapShortcut ->
            ( ui, Just Protocol.ToggleWeaponSwap )

        OpenForgeForItem idx ->
            ( UiState.openItemEditorModal idx ui
            , Just (Protocol.OpenItemForgeDraft { itemIndex = idx })
            )

        DuplicateHoveredItem idx ->
            ( UiState.closeItemMenu ui
            , Just (Protocol.DuplicateItem { itemIndex = idx })
            )

        OpenDeleteConfirm idx ->
            ( ui |> UiState.closeItemMenu |> UiState.openDeleteConfirm idx
            , Nothing
            )

        DeleteHoveredItem idx ->
            ( ui |> UiState.closeDeleteConfirm |> UiState.closeItemMenu |> UiState.setHoveredItem Nothing
            , Just (Protocol.DeleteItem { itemIndex = idx })
            )

        SpatialUndoQuickMove { itemIndex } ->
            ( ui
                |> UiState.clearQuickMoveOrigin
                |> UiState.setHoveredItem (Just itemIndex)
                |> UiState.closeItemMenu
            , Just Protocol.Undo
            )

        SpatialQuickMove { item, destContainer, sentRevision } ->
            ( ui
                |> UiState.setQuickMoveOrigin
                    { itemIndex = item.index
                    , destContainer = destContainer
                    , container = item.container
                    , x = item.x
                    , y = item.y
                    , width = item.width
                    , height = item.height
                    , sentRevision = sentRevision
                    }
                |> UiState.closeItemMenu
            , Just (Protocol.QuickMoveItem { itemIndex = item.index, targetContainer = destContainer })
            )


{-| End-to-end handler combining `decideShortcut` and `applyShortcutDecision`. -}
handleKeyShortcut : KeyShortcutPayload -> Maybe SessionView -> UiState -> ( UiState, Maybe UiIntent )
handleKeyShortcut payload maybeSession ui =
    decideShortcut payload maybeSession ui
        |> applyShortcutDecision maybeSession ui
