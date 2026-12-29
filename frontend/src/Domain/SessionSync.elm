module Domain.SessionSync exposing
    ( RevisionDecision(..)
    , applyEnvelope
    , decideSessionRevision
    , isStaleWithinSession
    , mergeStaticCatalogs
    , reconcilePostMoveHover
    , reconcileRejection
    )

{-| Session envelope synchronization domain.

Owns the client-side reconciliation contract when Rust emits a `SessionEnvelope`:
1. Monotonic revision guard (`isStaleWithinSession`) to drop out-of-order dirty responses.
2. Static catalog continuity (`mergeStaticCatalogs`) preserving the 6 static game catalogs
   omitted by Rust's delta `project_after_intent` responses.
3. Rejection routing (`reconcileRejection`) to status banner, floating toast, and open Forge modal.
4. Post-move hover re-anchoring (`reconcilePostMoveHover`) when a held item is placed.
-}

import Domain.SpatialPlacement as Spatial
import Generated.Protocol exposing (ActionRejection, SessionEnvelope, SessionView)
import State.ItemForge as ForgeState exposing (ModalNotice(..))
import State.Spatial as SpatialState
import State.UiState as UiState exposing (UiState)


{-| Explicit decision for reconciling an incoming `Maybe SessionView` against the current session. -}
type RevisionDecision
    = AcceptFreshSession SessionView
    | DropStaleRevision
    | RetainCurrentSession


{-| Determine whether an incoming `SessionView` is an out-of-order stale response
within the same dirty editing session.
-}
isStaleWithinSession : SessionView -> SessionView -> Bool
isStaleWithinSession currentSession newSession =
    newSession.fixtureLabel
        == currentSession.fixtureLabel
        && currentSession.dirty
        && newSession.dirty
        && newSession.revision
        > 0
        && currentSession.revision
        > 0
        && newSession.revision
        < currentSession.revision


{-| Preserve cached static catalogs from `currentSession` whenever `newSession` omits them
(empty lists emitted by Rust `project_after_intent` for incremental updates).
-}
mergeStaticCatalogs : SessionView -> SessionView -> SessionView
mergeStaticCatalogs currentSession newSession =
    { newSession
        | shopCatalog =
            if List.isEmpty newSession.shopCatalog then
                currentSession.shopCatalog

            else
                newSession.shopCatalog
        , statCatalog =
            if List.isEmpty newSession.statCatalog then
                currentSession.statCatalog

            else
                newSession.statCatalog
        , paramCatalog =
            if List.isEmpty newSession.paramCatalog.skills then
                currentSession.paramCatalog

            else
                newSession.paramCatalog
        , affixCatalog =
            if List.isEmpty newSession.affixCatalog then
                currentSession.affixCatalog

            else
                newSession.affixCatalog
        , rareNameCatalog =
            if List.isEmpty newSession.rareNameCatalog then
                currentSession.rareNameCatalog

            else
                newSession.rareNameCatalog
        , runeCatalog =
            if List.isEmpty newSession.runeCatalog then
                currentSession.runeCatalog

            else
                newSession.runeCatalog
        , uniqueCatalog =
            if List.isEmpty newSession.uniqueCatalog then
                currentSession.uniqueCatalog

            else
                newSession.uniqueCatalog
    }


{-| Decide how to reconcile an incoming `Maybe SessionView` with the current `Maybe SessionView`. -}
decideSessionRevision : Maybe SessionView -> Maybe SessionView -> RevisionDecision
decideSessionRevision currentMaybe incomingMaybe =
    case ( currentMaybe, incomingMaybe ) of
        ( _, Nothing ) ->
            RetainCurrentSession

        ( Nothing, Just newSession ) ->
            AcceptFreshSession newSession

        ( Just currentSession, Just newSession ) ->
            if isStaleWithinSession currentSession newSession then
                DropStaleRevision

            else
                AcceptFreshSession (mergeStaticCatalogs currentSession newSession)


{-| Apply rejection feedback policy:
- Clears spatial `quickMoveOrigin` so stale hotkey undo does not fire after a failed move.
- Surfaces a floating `Toast` and updates `statusBanner`.
- Routes an error `ModalNotice` into the Item Forge modal if it is currently open.
-}
reconcileRejection : Maybe ActionRejection -> UiState -> UiState
reconcileRejection maybeRejection ui =
    case maybeRejection of
        Just rej ->
            let
                bannerText =
                    rej.rawCode ++ ": " ++ rej.message
            in
            ui
                |> UiState.clearQuickMoveOrigin
                |> UiState.setToast rej
                |> UiState.setStatusBanner (Just bannerText)
                |> UiState.setItemEditorNotice (Just (NoticeError bannerText))

        Nothing ->
            ui


{-| Close an optimistically opened Item Forge modal if a rejection arrives and
the modal's target item cannot be resolved in the active draft or player/merc pools.
This prevents an invisible zombie `Open` state from blocking subsequent shortcuts.
-}
reconcileZombieForgeModal : Maybe ActionRejection -> Maybe SessionView -> UiState -> UiState
reconcileZombieForgeModal maybeRejection maybeSession ui =
    case ( maybeRejection, ForgeState.modalIndex ui.forge ) of
        ( Just _, Just targetIdx ) ->
            let
                hasDraft =
                    maybeSession
                        |> Maybe.andThen .activeItemDraft
                        |> Maybe.map (\d -> d.itemIndex == targetIdx)
                        |> Maybe.withDefault False

                hasRenderableItem =
                    maybeSession
                        |> Maybe.map (\s -> Spatial.findStoredItem s targetIdx /= Nothing)
                        |> Maybe.withDefault False
            in
            if not hasDraft && not hasRenderableItem then
                UiState.closeItemEditorModal ui

            else
                ui

        _ ->
            ui


{-| Re-anchor hover state after a held item transitions from moving to placed,
so subsequent keyboard shortcuts immediately target the item at the drop location.
-}
reconcilePostMoveHover : Maybe SessionView -> Maybe SessionView -> UiState -> UiState
reconcilePostMoveHover prevSession nextSession ui =
    let
        wasMoving =
            Maybe.andThen .selectedMoveItemIndex prevSession /= Nothing

        isNowMoving =
            Maybe.andThen .selectedMoveItemIndex nextSession /= Nothing
    in
    if wasMoving && not isNowMoving then
        case ( nextSession, SpatialState.hoveredDropTarget ui.spatial ) of
            ( Just s, Just tgt ) ->
                ui
                    |> UiState.setHoveredItem (Spatial.findItemAtDropTarget s tgt)
                    |> UiState.setHoveredDropTarget Nothing

            _ ->
                ui

    else
        ui


{-| Apply an incoming Rust `SessionEnvelope` to the application model according to
the revision, catalog continuity, rejection routing, and post-move hover policies.
-}
applyEnvelope :
    SessionEnvelope
    -> { a | session : Maybe SessionView, ui : UiState, lastRejection : Maybe ActionRejection, lastDecodeError : Maybe String }
    -> { a | session : Maybe SessionView, ui : UiState, lastRejection : Maybe ActionRejection, lastDecodeError : Maybe String }
applyEnvelope envelope model =
    let
        nextSession =
            case decideSessionRevision model.session envelope.session of
                AcceptFreshSession merged ->
                    Just merged

                DropStaleRevision ->
                    model.session

                RetainCurrentSession ->
                    model.session

        itemCountDecreased =
            case ( model.session, nextSession ) of
                ( Just prev, Just next ) ->
                    List.length next.items < List.length prev.items

                _ ->
                    False

        nextUi =
            model.ui
                |> reconcileRejection envelope.rejection
                |> reconcileZombieForgeModal envelope.rejection nextSession
                |> reconcilePostMoveHover model.session nextSession
                |> (\u ->
                        if itemCountDecreased then
                            UiState.setHoveredItem Nothing u

                        else
                            u
                   )
    in
    { model
        | session = nextSession
        , lastRejection = envelope.rejection
        , lastDecodeError = Nothing
        , ui = nextUi
    }
