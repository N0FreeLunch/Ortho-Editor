module Update exposing
    ( Model
    , Msg(..)
    , OutMsg(..)
    , allQuestsCompletedAllDiffs
    , allWaypointsActiveAllDiffs
    , applyEnvelope
    , init
    , paintModeToBool
    , update
    )

import Domain.FocusedInput as FocusedInput
import Domain.I18n exposing (DisplayLanguageMode)
import Domain.ItemForge as ItemForge
import Domain.Progression as Progression
import Domain.SessionSync as SessionSync
import Domain.ShortcutPolicy as ShortcutPolicy
import Domain.SpatialPlacement as Spatial
import Generated.Protocol as Protocol
    exposing
        ( ActionRejection
        , CharacterField(..)
        , ContainerKind(..)
        , DifficultyMode(..)
        , EditMode(..)
        , ItemCardView
        , ItemQualityKind(..)
        , ManufactureItemSpec
        , QuestSemanticStatusView(..)
        , SessionEnvelope
        , SessionView
        , ShopSpawnTarget(..)
        , UiIntent
        , sessionEnvelopeDecoder
        )
import Json.Decode
import State.ItemForge exposing (UnidentifyConfirmMode)
import State.Progression as ProgressionState exposing (DragKind, PaintMode, QuestTarget)
import State.Spatial as SpatialState exposing (ItemViewMode(..))
import State.UiState as UiState exposing (StashTab, UiState, ViewTab)


type alias KeyShortcutPayload =
    ShortcutPolicy.KeyShortcutPayload


type alias SharedStashSaveResultPayload =
    { ok : Bool
    , error : Maybe String
    }


type alias Model =
    { session : Maybe SessionView
    , ui : UiState
    , lastRejection : Maybe ActionRejection
    , lastDecodeError : Maybe String
    }


type Msg
    = ReceiveSessionEnvelope Json.Decode.Value
    | SwitchView ViewTab
    | SelectResDifficulty DifficultyMode
    | SelectSkillMode EditMode
    | SelectStatMode EditMode
    | SelectWaypointMode EditMode
    | AdjustMercLevel Int
    | SetMercLevelExact Int
    | SelectMercAct Int
    | SelectMercSubtype Int Int
    | SelectMercName Int
    | SetMercNameSearch String
    | ToggleMercNameDropdown
    | RestoreReplacedMerc
    | ClearReplacedMerc Bool
    | SelectProgressionDifficulty DifficultyMode
    | TogglePaintMode PaintMode
    | SetPaintQuestStatus QuestSemanticStatusView
    | ClickQuestTile DifficultyMode String
    | ClickWaypointTile DifficultyMode Int
    | BeginMarquee DragKind Float Float (List String)
    | MoveMarquee Float Float (List String)
    | ExtendMarquee DragKind String
    | CommitMarquee DifficultyMode
    | CancelMarquee
    | SetQuestsBatch DifficultyMode (List String) Bool
    | SetWaypointsBatch DifficultyMode (List Int) Bool
    | ToggleAllDiffQuests
    | ToggleAllDiffWaypoints
    | ToggleCurrentDiffQuests
    | ToggleCurrentDiffWaypoints
    | SelectQuestTarget (Maybe QuestTarget)
    | CycleOrSelectQuest DifficultyMode String
    | SetQuestSemanticStatus DifficultyMode String QuestSemanticStatusView
    | SelectContainerFilter (Maybe ContainerKind)
    | ClearTempInventory
    | SelectItem (Maybe Int)
    | MoveSelectedItemTo ContainerKind Int Int
    | ClickUndo
    | ClickRedo
    | HoverItem (Maybe Int)
    | HoverShopItem (Maybe String)
    | HoverSharedStashItem (Maybe ( Int, Int ))
    | HoverSharedAdvancedSlot (Maybe String)
    | HoverDropTarget (Maybe { container : ContainerKind, x : Int, y : Int })
    | HoverDropTargetSub (Maybe { container : ContainerKind, x : Int, y : Int }) ( Int, Int )
    | MoveTooltipHover Int Int Int Int
    | FocusField String String
    | EditFocusedInput String
    | CommitFocusedInput
    | CancelFocusedInput
    | StepCharacterField String Int
    | SetCharacterExperience Float
    | RestoreOriginalExperience
    | ClearBanner
    | ToggleTheme
    | SetLanguageMode DisplayLanguageMode
    | SelectStashTab StashTab
    | OpenSharedStashConnectModal (Maybe StashTab)
    | CloseSharedStashConnectModal
    | ReceiveSharedStashProbe UiState.SharedStashProbeInfo
    | ClickLoadStandardSharedStash
    | ClickBrowseSharedStash
    | ToggleZone1Cube
    | SetSharedPageIndex Int
    | AdjustSharedAdvancedQty String Int
    | SetSharedTabGoldExact Int Int
    | ClickSaveSharedStash
    | ClickSaveAsSharedStash
    | ClickUnloadSharedStash
    | ConfirmSharedStashSaveAndContinue
    | ConfirmSharedStashSaveAsAndContinue
    | ConfirmSharedStashDiscardAndContinue
    | CancelSharedStashUnsavedConfirm
    | ReceiveSharedStashSaveResult SharedStashSaveResultPayload
    | ToggleCombatLab
    | SelectSkillTreeTab String
    | HoverSkill (Maybe Int)
    | ClickToggleWeaponSwap
    | ClickDisposeHeldItem
    | ClickAdjustSkillRank Int Int
    | ClickResetSkills
    | ClickResetStats
    | ClickSyncStatPointsToRules
    | SelectShopQualityTab ItemQualityKind
    | SelectShopCategory String
    | ChangeShopPage Int
    | SetShopIlvlMin String
    | SetShopIlvlMax String
    | SetShopSetQuery String
    | SetShopSelectedSet String
    | ClickRerollShop
    | ClickBuyRolledShopItem String
    | ClickSpawnShopItem String
    | DismissToast
    | TriggerToastUndo
    | MutateItemBase Int (Maybe Int) (Maybe Int) (Maybe Int) (Maybe Int) (Maybe Bool)
    | MutateItemProperty Int Int Int
    | EditForgeProperty Int Int Int Protocol.ItemPropertyEdit
    | OpenActionPalette Int Int Int
    | OpenContextMenu Int Int Int
    | CloseItemMenu
    | QuickMoveItem Int ContainerKind
    | ContextEditItem Int
    | ContextDuplicateItem Int
    | ContextDeleteItem Int
    | ConfirmDeleteItem Int
    | CancelDeleteConfirm
    | OpenItemEditorModal Int
    | CloseItemEditorModal
    | SetItemEditorSearch String
    | SetItemEditorSkillSearch String String
    | ToggleItemEditorSkillDropdown String
    | SelectItemEditorInjectStat Int Int
    | SetItemEditorInjectValue String
    | SetItemEditorInjectParam String
    | AddItemProperty Int Int Int Int
    | SetItemPropertyParam Int Int Int
    | RemoveItemProperty Int Int
    | ManufactureItem Protocol.ManufactureItemSpec Protocol.ShopSpawnTarget
    | SetItemIdentified Int Bool Bool
    | OpenUnidentifyConfirm Int UnidentifyConfirmMode
    | CloseUnidentifyConfirm
    | SetItemSockets Int Int
    | SetItemEditorSocketRuneCode String
    | InsertSocketedRune Int String
    | ClearSocketedItems Int
    | SetItemSingleSkillBonus Int Int Int
    | SetItemSkillCharges Int Int Int Int
    | SetItemAffixSlot Int Int (Maybe Int) Bool
    | SelectItemEditorAffixCandidate String Int
    | SelectItemEditorAffixSlot Int
    | SetItemRareName Int Int Int
    | SetItemQuality Int ItemQualityKind
    | ToggleUniquePicker
    | SetUniqueSearchQuery String
    | SetUniqueFreeMode Bool
    | SetQualityFreeMode Bool
    | ConvertItemToUnique Int Int Bool
    | RestoreUniqueEffect Int (Maybe Int) (Maybe Int)
    | OpenQualityConfirm ItemQualityKind
    | CloseQualityConfirm
    | ConfirmConvertQuality Int ItemQualityKind Bool
    | OpenAffixGroupConfirm State.ItemForge.AffixGroupConfirm
    | CloseAffixGroupConfirm
    | ConfirmAffixGroupSlot Int Int Int Bool
    | SetAffixRangeStrict Int Int Int Bool
    | SetGlobalItemViewMode ItemViewMode
    | SetPaperdollItemViewMode ItemViewMode
    | ToggleItemEditorAffixApplyEffects
    | ToggleItemEditorAffixLegitOnly
    | ApplyItemForgeDraft
    | DiscardItemForgeDraft
    | DismissForgeCloseConfirm
    | HandleKeyShortcut KeyShortcutPayload
    | NoOp


type OutMsg
    = NoOut
    | EmitIntent UiIntent
    | EmitIntents (List UiIntent)
    | ReportDecodeError String
    | RequestSharedStashProbe
    | RequestSharedStashLoadPath String
    | RequestSharedStashBrowse (Maybe String)
    | RequestSharedStashSave
    | RequestSharedStashSaveAs (Maybe String)


init : Model
init =
    { session = Nothing
    , ui = UiState.init
    , lastRejection = Nothing
    , lastDecodeError = Nothing
    }


intentsToOutMsg : List UiIntent -> OutMsg
intentsToOutMsg intents =
    case intents of
        [] ->
            NoOut

        [ single ] ->
            EmitIntent single

        many ->
            EmitIntents many


maybeIntentToOutMsg : Maybe UiIntent -> OutMsg
maybeIntentToOutMsg maybeIntent =
    case maybeIntent of
        Nothing ->
            NoOut

        Just intent ->
            EmitIntent intent


paintModeToBool : PaintMode -> Bool
paintModeToBool =
    Progression.paintModeToBool


allQuestsCompletedAllDiffs : SessionView -> Bool
allQuestsCompletedAllDiffs =
    Progression.allQuestsCompletedAllDiffs


allWaypointsActiveAllDiffs : SessionView -> Bool
allWaypointsActiveAllDiffs =
    Progression.allWaypointsActiveAllDiffs


update : Msg -> Model -> ( Model, OutMsg )
update msg model =
    let
        ui =
            model.ui

        progression =
            ui.progression

        withProgression next =
            { model | ui = { ui | progression = next } }
    in
    case msg of
        ReceiveSessionEnvelope rawValue ->
            case Json.Decode.decodeValue sessionEnvelopeDecoder rawValue of
                Ok envelope ->
                    let
                        applied =
                            applyEnvelope envelope model

                        hasSharedStash =
                            (applied.session |> Maybe.andThen .sharedStash) /= Nothing

                        nextUi =
                            if hasSharedStash && applied.ui.sharedStashModal.isOpen then
                                let
                                    targetTab =
                                        applied.ui.sharedStashModal.pendingTab
                                            |> Maybe.withDefault (UiState.SharedStash 1)
                                in
                                applied.ui
                                    |> UiState.closeSharedStashModal
                                    |> UiState.setStashTab targetTab

                            else if not hasSharedStash && applied.ui.activeStashTab /= UiState.PersonalStash then
                                UiState.setStashTab UiState.PersonalStash applied.ui

                            else
                                applied.ui
                    in
                    ( { applied | ui = nextUi }, NoOut )

                Err err ->
                    let
                        detail =
                            Json.Decode.errorToString err
                    in
                    ( { model
                        | lastDecodeError = Just detail
                        , ui = UiState.setStatusBanner (Just ("Protocol decode error: " ++ detail)) model.ui
                      }
                    , ReportDecodeError detail
                    )

        SwitchView tab ->
            ( { model | ui = UiState.setView tab model.ui }, NoOut )

        SelectResDifficulty difficulty ->
            ( model, EmitIntent (Protocol.SelectResDifficulty { difficulty = difficulty }) )

        SelectSkillMode mode ->
            ( model, EmitIntent (Protocol.SelectSkillMode { mode = mode }) )

        SelectStatMode mode ->
            ( model, EmitIntent (Protocol.SelectStatMode { mode = mode }) )

        SelectWaypointMode mode ->
            ( model, EmitIntent (Protocol.SelectWaypointMode { mode = mode }) )

        AdjustMercLevel delta ->
            let
                currentLevel =
                    model.session
                        |> Maybe.map (\s -> s.merc.stats.level)
                        |> Maybe.withDefault 1

                nextLevel =
                    clamp 1 98 (currentLevel + delta)
            in
            ( model, EmitIntent (Protocol.SetMercLevel { level = nextLevel }) )

        SetMercLevelExact level ->
            ( model, EmitIntent (Protocol.SetMercLevel { level = clamp 1 98 level }) )

        SelectMercAct actIndex ->
            ( { model | ui = UiState.closeMercNameDropdown model.ui }
            , EmitIntent (Protocol.SelectMercAct { actIndex = actIndex })
            )

        SelectMercSubtype actIndex subtypeId ->
            ( model
            , EmitIntent (Protocol.SelectMercSubtype { actIndex = actIndex, subtypeId = subtypeId })
            )

        SelectMercName nameId ->
            ( { model | ui = UiState.closeMercNameDropdown model.ui }
            , EmitIntent (Protocol.SelectMercName { nameId = nameId })
            )

        SetMercNameSearch query ->
            ( { model | ui = UiState.setMercNameSearch query model.ui }, NoOut )

        ToggleMercNameDropdown ->
            ( { model | ui = UiState.toggleMercNameDropdown model.ui }, NoOut )

        SelectProgressionDifficulty diff ->
            ( withProgression (ProgressionState.selectDifficulty diff progression), NoOut )

        TogglePaintMode mode ->
            ( withProgression (ProgressionState.togglePaintMode mode progression), NoOut )

        SetPaintQuestStatus status ->
            ( withProgression (ProgressionState.setPaintQuestStatus status progression), NoOut )

        ClickQuestTile difficulty key ->
            ( model
            , EmitIntent
                (Progression.clickQuestIntentWithStatus
                    (ProgressionState.paintMode progression)
                    (ProgressionState.paintQuestStatus progression)
                    difficulty
                    key
                )
            )

        ClickWaypointTile difficulty bit ->
            ( model, EmitIntent (Progression.clickWaypointIntent (ProgressionState.paintMode progression) difficulty bit) )

        BeginMarquee kind x y initialIds ->
            ( withProgression (ProgressionState.beginMarquee kind x y initialIds progression), NoOut )

        MoveMarquee x y ids ->
            ( withProgression (ProgressionState.moveMarquee x y ids progression), NoOut )

        ExtendMarquee kind tileId ->
            ( withProgression (ProgressionState.extendMarquee kind tileId progression), NoOut )

        CommitMarquee difficulty ->
            case ProgressionState.marquee progression of
                Nothing ->
                    ( model, NoOut )

                Just box ->
                    ( withProgression (ProgressionState.endMarquee progression)
                    , intentsToOutMsg (Progression.commitMarqueeIntents difficulty (ProgressionState.paintQuestStatus progression) box)
                    )

        CancelMarquee ->
            ( withProgression (ProgressionState.endMarquee progression), NoOut )

        SetQuestsBatch difficulty keys completed ->
            ( withProgression (ProgressionState.endMarquee progression)
            , EmitIntent
                (Protocol.SetQuestsBatch
                    { difficulty = difficulty
                    , keys = keys
                    , completed = completed
                    }
                )
            )

        SetWaypointsBatch difficulty bits active ->
            ( withProgression (ProgressionState.endMarquee progression)
            , EmitIntent
                (Protocol.SetWaypointsBatch
                    { difficulty = difficulty
                    , bits = bits
                    , active = active
                    }
                )
            )

        ToggleAllDiffQuests ->
            ( model, EmitIntent (Progression.toggleAllDiffQuestsIntent model.session) )

        ToggleAllDiffWaypoints ->
            ( model, EmitIntent (Progression.toggleAllDiffWaypointsIntent model.session) )

        ToggleCurrentDiffQuests ->
            ( model
            , EmitIntent (Progression.toggleCurrentDiffQuestsIntent model.session (ProgressionState.difficulty progression))
            )

        ToggleCurrentDiffWaypoints ->
            ( model
            , EmitIntent (Progression.toggleCurrentDiffWaypointsIntent model.session (ProgressionState.difficulty progression))
            )

        SelectQuestTarget maybeTarget ->
            ( withProgression (ProgressionState.selectQuestTarget maybeTarget progression), NoOut )

        CycleOrSelectQuest diff key ->
            let
                ( nextProgression, maybeIntent ) =
                    Progression.cycleOrSelectQuest model.session diff key progression
            in
            ( withProgression nextProgression, maybeIntentToOutMsg maybeIntent )

        SetQuestSemanticStatus diff key status ->
            ( model
            , EmitIntent
                (Protocol.SetQuestSemanticStatus
                    { difficulty = diff
                    , key = key
                    , status = status
                    }
                )
            )

        SelectContainerFilter filterKey ->
            ( { model | ui = UiState.setContainerFilter filterKey model.ui }, NoOut )

        ClearTempInventory ->
            ( model, EmitIntent Protocol.ClearTempInventory )

        RestoreReplacedMerc ->
            ( model, EmitIntent Protocol.RestoreReplacedMerc )

        ClearReplacedMerc reclaim ->
            ( model, EmitIntent (Protocol.ClearReplacedMerc { reclaimToStorage = reclaim }) )

        SelectItem maybeIdx ->
            let
                nextUi =
                    case maybeIdx of
                        Just idx ->
                            model.ui
                                |> UiState.setSelectedItem (Just idx)
                                |> applyInitialDropTarget model.session idx

                        Nothing ->
                            model.ui
                                |> UiState.setSelectedItem Nothing
                                |> UiState.setHoveredDropTarget Nothing
            in
            ( { model | ui = nextUi }
            , EmitIntent (Protocol.SelectItemForMove { itemIndex = maybeIdx })
            )

        FocusField key initialRaw ->
            ( { model | ui = UiState.beginFocusInput key initialRaw model.ui }, NoOut )

        EditFocusedInput raw ->
            ( { model | ui = UiState.updateFocusInput raw model.ui }, NoOut )

        CancelFocusedInput ->
            ( { model | ui = UiState.clearFocusInput model.ui }, NoOut )

        CommitFocusedInput ->
            let
                ( nextUi, maybeIntent ) =
                    FocusedInput.commitFocusedInput model.session model.ui
            in
            ( { model | ui = nextUi }, maybeIntentToOutMsg maybeIntent )

        StepCharacterField key delta ->
            let
                ( nextUi, maybeIntent ) =
                    FocusedInput.stepCharacterField model.session model.ui key delta
            in
            ( { model | ui = nextUi }, maybeIntentToOutMsg maybeIntent )

        SetCharacterExperience xp ->
            ( { model | ui = UiState.clearFocusInput model.ui }
            , EmitIntent (Protocol.SetCharacterExperience { experience = xp })
            )

        RestoreOriginalExperience ->
            ( { model | ui = UiState.clearFocusInput model.ui }
            , EmitIntent Protocol.RestoreOriginalExperience
            )

        ClearBanner ->
            ( { model | lastRejection = Nothing, ui = UiState.setStatusBanner Nothing model.ui }, NoOut )

        ToggleTheme ->
            ( { model | ui = UiState.toggleTheme model.ui }, NoOut )

        SetLanguageMode mode ->
            ( { model | ui = UiState.setLanguageMode mode model.ui }, NoOut )

        SelectStashTab tab ->
            let
                hasSharedStash =
                    (model.session |> Maybe.andThen .sharedStash) /= Nothing
            in
            case tab of
                UiState.PersonalStash ->
                    ( { model | ui = UiState.setStashTab UiState.PersonalStash model.ui }, NoOut )

                _ ->
                    if hasSharedStash then
                        ( { model | ui = UiState.setStashTab tab model.ui }, NoOut )

                    else
                        ( { model | ui = UiState.openSharedStashModal (Just tab) model.ui }
                        , RequestSharedStashProbe
                        )

        OpenSharedStashConnectModal maybeTab ->
            if isSharedStashDirty model.session then
                ( { model | ui = UiState.openSharedStashUnsavedConfirm (UiState.PendingSwitchSharedStash maybeTab) model.ui }
                , NoOut
                )

            else
                ( { model | ui = UiState.openSharedStashModal maybeTab model.ui }
                , RequestSharedStashProbe
                )

        CloseSharedStashConnectModal ->
            ( { model | ui = UiState.closeSharedStashModal model.ui }, NoOut )

        ReceiveSharedStashProbe payload ->
            ( { model | ui = UiState.setSharedStashProbe payload model.ui }, NoOut )

        ClickLoadStandardSharedStash ->
            case model.ui.sharedStashModal.probe |> Maybe.andThen .expectedPath of
                Just path ->
                    ( model, RequestSharedStashLoadPath path )

                Nothing ->
                    ( model, RequestSharedStashBrowse (model.ui.sharedStashModal.probe |> Maybe.andThen .saveDir) )

        ClickBrowseSharedStash ->
            ( { model | ui = UiState.closeSharedStashModal model.ui }
            , RequestSharedStashBrowse (model.ui.sharedStashModal.probe |> Maybe.andThen .saveDir)
            )

        ToggleZone1Cube ->
            ( { model | ui = UiState.toggleZone1Cube model.ui }, NoOut )

        SetSharedPageIndex idx ->
            ( { model
                | ui =
                    model.ui
                        |> UiState.setSharedPageIndex idx
                        |> UiState.setStashTab (UiState.SharedStash (clamp 1 5 idx))
              }
            , NoOut
            )

        AdjustSharedAdvancedQty code nextQty ->
            ( model
            , EmitIntent
                (Protocol.SetSharedAdvancedQuantity
                    { code = code
                    , quantity = clamp 0 99 nextQty
                    }
                )
            )

        SetSharedTabGoldExact pageIndex gold ->
            ( model
            , EmitIntent
                (Protocol.SetSharedStashGold
                    { pageIndex = pageIndex
                    , gold = clamp 0 12500000 gold
                    }
                )
            )

        ClickSaveSharedStash ->
            ( model, RequestSharedStashSave )

        ClickSaveAsSharedStash ->
            ( model
            , RequestSharedStashSaveAs (model.ui.sharedStashModal.probe |> Maybe.andThen .saveDir)
            )

        ClickUnloadSharedStash ->
            ( { model | ui = UiState.openSharedStashUnsavedConfirm UiState.PendingUnloadSharedStash model.ui }
            , NoOut
            )

        ConfirmSharedStashSaveAndContinue ->
            ( { model
                | ui =
                    model.ui
                        |> UiState.setSharedStashPendingAfterSave model.ui.sharedStashUnsavedConfirm
                        |> UiState.closeSharedStashUnsavedConfirm
              }
            , RequestSharedStashSave
            )

        ConfirmSharedStashSaveAsAndContinue ->
            ( { model
                | ui =
                    model.ui
                        |> UiState.setSharedStashPendingAfterSave model.ui.sharedStashUnsavedConfirm
                        |> UiState.closeSharedStashUnsavedConfirm
              }
            , RequestSharedStashSaveAs (model.ui.sharedStashModal.probe |> Maybe.andThen .saveDir)
            )

        ConfirmSharedStashDiscardAndContinue ->
            case model.ui.sharedStashUnsavedConfirm of
                Just action ->
                    executeSharedStashPendingAction action model

                Nothing ->
                    ( model, NoOut )

        CancelSharedStashUnsavedConfirm ->
            ( { model
                | ui =
                    model.ui
                        |> UiState.closeSharedStashUnsavedConfirm
                        |> UiState.clearSharedStashPendingAfterSave
              }
            , NoOut
            )

        ReceiveSharedStashSaveResult res ->
            if res.ok then
                case model.ui.sharedStashPendingAfterSave of
                    Just action ->
                        executeSharedStashPendingAction action model

                    Nothing ->
                        ( { model | ui = UiState.clearSharedStashPendingAfterSave model.ui }, NoOut )

            else
                let
                    nextUi =
                        model.ui
                            |> UiState.clearSharedStashPendingAfterSave
                            |> (\u ->
                                    case res.error of
                                        Just err ->
                                            UiState.setStatusBanner (Just ("Shared stash save failed: " ++ err)) u

                                        Nothing ->
                                            u
                               )
                in
                ( { model | ui = nextUi }, NoOut )

        ToggleCombatLab ->
            ( { model | ui = UiState.toggleCombatLab model.ui }, NoOut )

        SelectSkillTreeTab treeId ->
            ( { model | ui = UiState.setSkillTreeTab treeId model.ui }, NoOut )

        HoverSkill maybeSkillId ->
            ( { model | ui = UiState.setHoveredSkill maybeSkillId model.ui }, NoOut )

        ClickToggleWeaponSwap ->
            ( model, EmitIntent Protocol.ToggleWeaponSwap )

        ClickDisposeHeldItem ->
            ( model, EmitIntent Protocol.DisposeHeldItem )

        ClickAdjustSkillRank skillId delta ->
            ( model
            , EmitIntent
                (Protocol.AdjustSkillRank
                    { skillId = skillId
                    , delta = delta
                    }
                )
            )

        ClickResetSkills ->
            ( model, EmitIntent Protocol.ResetSkills )

        ClickResetStats ->
            ( model, EmitIntent Protocol.ResetStats )

        ClickSyncStatPointsToRules ->
            ( model, EmitIntent Protocol.SyncStatPointsToRules )

        HoverItem maybeIdx ->
            let
                nextUi =
                    case maybeIdx of
                        Just _ ->
                            model.ui
                                |> UiState.setHoveredItem maybeIdx
                                |> UiState.setHoveredSharedStashItem Nothing
                                |> UiState.setHoveredSharedAdvancedCode Nothing

                        Nothing ->
                            UiState.setHoveredItem Nothing model.ui
            in
            ( { model | ui = nextUi }, NoOut )

        HoverSharedStashItem maybeTarget ->
            let
                nextUi =
                    case maybeTarget of
                        Just _ ->
                            model.ui
                                |> UiState.setHoveredSharedStashItem maybeTarget
                                |> UiState.setHoveredSharedAdvancedCode Nothing
                                |> UiState.setHoveredShopOfferId Nothing
                                |> UiState.setHoveredItem Nothing

                        Nothing ->
                            UiState.setHoveredSharedStashItem Nothing model.ui
            in
            ( { model | ui = nextUi }, NoOut )

        HoverSharedAdvancedSlot maybeCode ->
            let
                nextUi =
                    case maybeCode of
                        Just _ ->
                            model.ui
                                |> UiState.setHoveredSharedAdvancedCode maybeCode
                                |> UiState.setHoveredSharedStashItem Nothing
                                |> UiState.setHoveredShopOfferId Nothing
                                |> UiState.setHoveredItem Nothing

                        Nothing ->
                            UiState.setHoveredSharedAdvancedCode Nothing model.ui
            in
            ( { model | ui = nextUi }, NoOut )

        HoverShopItem maybeOfferId ->
            let
                nextUi =
                    case maybeOfferId of
                        Just _ ->
                            if SpatialState.itemMenu model.ui.spatial == SpatialState.NoItemMenu then
                                model.ui
                                    |> UiState.setHoveredShopOfferId maybeOfferId
                                    |> UiState.setHoveredSharedStashItem Nothing
                                    |> UiState.setHoveredSharedAdvancedCode Nothing
                                    |> UiState.setSelectedItem Nothing
                                    |> UiState.setHoveredItem Nothing

                            else
                                model.ui
                                    |> UiState.setHoveredShopOfferId maybeOfferId
                                    |> UiState.setHoveredSharedStashItem Nothing
                                    |> UiState.setHoveredSharedAdvancedCode Nothing

                        Nothing ->
                            UiState.setHoveredShopOfferId Nothing model.ui
            in
            ( { model | ui = nextUi }, NoOut )

        HoverDropTarget maybeTarget ->
            ( { model | ui = UiState.setHoveredDropTarget maybeTarget model.ui }, NoOut )

        HoverDropTargetSub maybeTarget sub ->
            ( { model | ui = UiState.setHoveredDropTargetSub maybeTarget sub model.ui }, NoOut )

        MoveSelectedItemTo targetContainer x y ->
            case Maybe.andThen .selectedMoveItemIndex model.session of
                Just idx ->
                    ( model
                    , EmitIntent
                        (Protocol.MoveItem
                            { itemIndex = idx
                            , targetContainer = targetContainer
                            , x = x
                            , y = y
                            }
                        )
                    )

                Nothing ->
                    ( model, NoOut )

        ClickUndo ->
            ( model, EmitIntent Protocol.Undo )

        ClickRedo ->
            ( model, EmitIntent Protocol.Redo )

        MoveTooltipHover x y vw vh ->
            ( { model | ui = UiState.setHoverMousePos x y vw vh model.ui }, NoOut )

        SelectShopQualityTab tab ->
            ( { model | ui = UiState.setShopQualityTab tab model.ui }, NoOut )

        SelectShopCategory cat ->
            ( { model | ui = UiState.setShopCategoryFilter cat model.ui }, NoOut )

        ChangeShopPage delta ->
            ( { model | ui = UiState.setShopPage (model.ui.shopPage + delta) model.ui }, NoOut )

        SetShopIlvlMin raw ->
            ( { model | ui = UiState.setShopIlvlMin raw model.ui }, NoOut )

        SetShopIlvlMax raw ->
            ( { model | ui = UiState.setShopIlvlMax raw model.ui }, NoOut )

        SetShopSetQuery query ->
            ( { model | ui = UiState.setShopSetQuery query model.ui }, NoOut )

        SetShopSelectedSet setName ->
            ( { model | ui = UiState.setShopSelectedSet setName model.ui }, NoOut )

        ClickRerollShop ->
            let
                fallbackMin =
                    model.session |> Maybe.map .shopIlvlMin |> Maybe.withDefault 70

                fallbackMax =
                    model.session |> Maybe.map .shopIlvlMax |> Maybe.withDefault 90

                parsedMin =
                    model.ui.shopIlvlMin
                        |> String.trim
                        |> String.toInt
                        |> Maybe.withDefault fallbackMin
                        |> clamp 1 99

                parsedMax =
                    model.ui.shopIlvlMax
                        |> String.trim
                        |> String.toInt
                        |> Maybe.withDefault fallbackMax
                        |> clamp parsedMin 99

                nextUi =
                    model.ui
                        |> UiState.setShopIlvlMin (String.fromInt parsedMin)
                        |> UiState.setShopIlvlMax (String.fromInt parsedMax)
                        |> UiState.setShopPage 0
            in
            ( { model | ui = nextUi }
            , EmitIntent
                (Protocol.RerollShop
                    { ilvlMin = parsedMin
                    , ilvlMax = parsedMax
                    , quality = Just model.ui.shopQualityTab
                    }
                )
            )

        ClickBuyRolledShopItem offerId ->
            ( model
            , EmitIntent
                (Protocol.BuyRolledShopItem
                    { offerId = offerId
                    , targetContainer = SpawnTempInventory
                    }
                )
            )

        ClickSpawnShopItem catalogId ->
            ( model
            , EmitIntent
                (Protocol.SpawnShopItem
                    { catalogId = catalogId
                    , targetContainer = SpawnTempInventory
                    }
                )
            )

        DismissToast ->
            ( { model | ui = UiState.clearToast model.ui }, NoOut )

        TriggerToastUndo ->
            ( { model | ui = UiState.clearToast model.ui }, EmitIntent Protocol.Undo )

        MutateItemBase itemIndex defense currentDurability maxDurability quantity isEthereal ->
            let
                ( nextUi, intent ) =
                    ItemForge.mutateItemBase
                        model.session
                        model.ui
                        { itemIndex = itemIndex
                        , defense = defense
                        , currentDurability = currentDurability
                        , maxDurability = maxDurability
                        , quantity = quantity
                        , isEthereal = isEthereal
                        }
            in
            ( { model | ui = nextUi }, EmitIntent intent )

        MutateItemProperty itemIndex statId delta ->
            let
                ( nextUi, maybeIntent ) =
                    ItemForge.mutateItemProperty model.session model.ui itemIndex statId Nothing delta
            in
            ( { model | ui = nextUi }, maybeIntentToOutMsg maybeIntent )

        EditForgeProperty itemIndex statId param edit ->
            let
                ( nextUi, maybeIntent ) =
                    case edit of
                        Protocol.AdjustPropertyValue { delta } ->
                            ItemForge.mutateItemProperty model.session model.ui itemIndex statId (Just param) delta

                        Protocol.ChangePropertyParam { newParam } ->
                            ItemForge.setItemPropertyParam model.session model.ui itemIndex statId (Just param) newParam

                        Protocol.RemoveProperty ->
                            ( model.ui, Just (ItemForge.propertyEditIntent itemIndex statId (Just param) edit) )
            in
            ( { model | ui = nextUi }, maybeIntentToOutMsg maybeIntent )

        OpenActionPalette itemIndex x y ->
            ( { model | ui = UiState.openActionPalette itemIndex x y model.ui }, NoOut )

        OpenContextMenu itemIndex x y ->
            ( { model | ui = UiState.openContextMenu itemIndex x y model.ui }, NoOut )

        CloseItemMenu ->
            ( { model | ui = UiState.closeItemMenu model.ui }, NoOut )

        QuickMoveItem itemIndex targetContainer ->
            ( { model | ui = UiState.closeItemMenu model.ui }
            , EmitIntent
                (Protocol.QuickMoveItem
                    { itemIndex = itemIndex
                    , targetContainer = targetContainer
                    }
                )
            )

        ContextEditItem itemIndex ->
            let
                openedUi =
                    UiState.openItemEditorModal itemIndex model.ui

                initialFree =
                    model.session
                        |> Maybe.andThen (ItemForge.findForgeTargetItem itemIndex)
                        |> Maybe.map ItemForge.isOutOfGameQuality
                        |> Maybe.withDefault False

                nextUi =
                    if initialFree then
                        UiState.setQualityFreeMode True openedUi

                    else
                        openedUi
            in
            ( { model | ui = nextUi }
            , EmitIntent (Protocol.OpenItemForgeDraft { itemIndex = itemIndex })
            )

        OpenItemEditorModal itemIndex ->
            let
                openedUi =
                    UiState.openItemEditorModal itemIndex model.ui

                initialFree =
                    model.session
                        |> Maybe.andThen (ItemForge.findForgeTargetItem itemIndex)
                        |> Maybe.map ItemForge.isOutOfGameQuality
                        |> Maybe.withDefault False

                nextUi =
                    if initialFree then
                        UiState.setQualityFreeMode True openedUi

                    else
                        openedUi
            in
            ( { model | ui = nextUi }
            , EmitIntent (Protocol.OpenItemForgeDraft { itemIndex = itemIndex })
            )

        CloseItemEditorModal ->
            let
                isDraftDirty =
                    case ( State.ItemForge.modalIndex model.ui.forge, Maybe.andThen .activeItemDraft model.session ) of
                        ( Just targetIdx, Just draft ) ->
                            draft.itemIndex == targetIdx && draft.dirty

                        _ ->
                            False
            in
            if isDraftDirty then
                ( { model | ui = UiState.openForgeCloseConfirm model.ui }
                , NoOut
                )

            else
                ( { model | ui = UiState.closeItemEditorModal model.ui }
                , EmitIntent Protocol.DiscardItemForgeDraft
                )

        DismissForgeCloseConfirm ->
            ( { model | ui = UiState.dismissForgeCloseConfirm model.ui }
            , NoOut
            )

        NoOp ->
            ( model, NoOut )

        ApplyItemForgeDraft ->
            ( { model | ui = UiState.closeItemEditorModal model.ui }
            , EmitIntent Protocol.ApplyItemForgeDraft
            )

        DiscardItemForgeDraft ->
            ( { model | ui = UiState.closeItemEditorModal model.ui }
            , EmitIntent Protocol.DiscardItemForgeDraft
            )

        SetItemEditorSearch query ->
            ( { model | ui = UiState.setItemEditorSearch query model.ui }
            , NoOut
            )

        SetItemEditorSkillSearch tid query ->
            ( { model | ui = UiState.setItemEditorSkillSearch tid query model.ui }
            , NoOut
            )

        ToggleItemEditorSkillDropdown tid ->
            ( { model | ui = UiState.toggleSkillDropdown tid model.ui }
            , NoOut
            )

        SelectItemEditorInjectStat statId defaultVal ->
            ( { model | ui = UiState.selectItemEditorInjectStat statId defaultVal model.ui }
            , NoOut
            )

        SetItemEditorInjectValue raw ->
            ( { model | ui = ItemForge.setInjectValue model.session model.ui raw }, NoOut )

        SetItemEditorInjectParam raw ->
            ( { model | ui = ItemForge.setInjectParam model.session model.ui raw }, NoOut )

        AddItemProperty itemIndex statId value param ->
            ( model
            , EmitIntent
                (Protocol.AddItemProperty
                    { itemIndex = itemIndex
                    , statId = statId
                    , value = value
                    , param = param
                    }
                )
            )

        SetItemPropertyParam itemIndex statId param ->
            let
                ( nextUi, maybeIntent ) =
                    ItemForge.setItemPropertyParam model.session model.ui itemIndex statId Nothing param
            in
            ( { model | ui = nextUi }, maybeIntentToOutMsg maybeIntent )

        RemoveItemProperty itemIndex statId ->
            ( model
            , EmitIntent
                (Protocol.RemoveItemProperty
                    { itemIndex = itemIndex
                    , statId = statId
                    }
                )
            )

        ManufactureItem spec targetContainer ->
            ( model
            , EmitIntent
                (Protocol.ManufactureItem
                    { spec = spec
                    , targetContainer = targetContainer
                    }
                )
            )

        SetItemIdentified itemIndex isIdentified lossy ->
            ( { model | ui = UiState.closeUnidentifyConfirm model.ui }
            , EmitIntent
                (Protocol.SetItemIdentified
                    { itemIndex = itemIndex
                    , isIdentified = isIdentified
                    , lossy = lossy
                    }
                )
            )

        OpenUnidentifyConfirm itemIndex mode ->
            ( { model | ui = UiState.openUnidentifyConfirm itemIndex mode model.ui }, NoOut )

        CloseUnidentifyConfirm ->
            ( { model | ui = UiState.closeUnidentifyConfirm model.ui }, NoOut )

        SetItemSockets itemIndex sockets ->
            ( model
            , EmitIntent
                (Protocol.SetItemSockets
                    { itemIndex = itemIndex
                    , sockets = sockets
                    }
                )
            )

        SetItemEditorSocketRuneCode code ->
            ( { model | ui = model.ui |> UiState.setItemEditorSocketRuneCode code |> UiState.closeSkillDropdown }, NoOut )

        InsertSocketedRune itemIndex runeCode ->
            ( model
            , EmitIntent
                (Protocol.InsertSocketedRune
                    { itemIndex = itemIndex
                    , runeCode = runeCode
                    }
                )
            )

        ClearSocketedItems itemIndex ->
            ( model
            , EmitIntent
                (Protocol.ClearSocketedItems
                    { itemIndex = itemIndex
                    }
                )
            )

        SetItemSingleSkillBonus itemIndex skillId bonus ->
            ( model
            , EmitIntent
                (Protocol.SetItemSingleSkillBonus
                    { itemIndex = itemIndex
                    , skillId = skillId
                    , bonus = bonus
                    }
                )
            )

        SetItemSkillCharges itemIndex skillId level current ->
            ( model
            , EmitIntent
                (Protocol.SetItemSkillCharges
                    { itemIndex = itemIndex
                    , skillId = skillId
                    , level = level
                    , current = current
                    }
                )
            )

        SetItemAffixSlot itemIndex slotIndex maybeAffixId applyEffects ->
            ( { model | ui = UiState.closeSkillDropdown model.ui }
            , EmitIntent
                (Protocol.SetItemAffixSlot
                    { itemIndex = itemIndex
                    , slotIndex = slotIndex
                    , affixId = maybeAffixId
                    , applyEffects = applyEffects
                    }
                )
            )

        SelectItemEditorAffixCandidate tid affixId ->
            ( { model | ui = UiState.selectItemEditorAffixCandidate tid affixId model.ui }, NoOut )

        SelectItemEditorAffixSlot slotIdx ->
            ( { model | ui = UiState.selectItemEditorAffixSlot slotIdx model.ui }, NoOut )

        SetItemRareName itemIndex rareName1 rareName2 ->
            ( { model | ui = UiState.closeSkillDropdown model.ui }
            , EmitIntent
                (Protocol.SetItemRareName
                    { itemIndex = itemIndex
                    , rareName1 = rareName1
                    , rareName2 = rareName2
                    }
                )
            )

        SetItemQuality itemIndex quality ->
            let
                allowFree =
                    model.session
                        |> Maybe.andThen (ItemForge.findForgeTargetItem itemIndex)
                        |> Maybe.map (ItemForge.isQualityFreeActive model.ui.forge)
                        |> Maybe.withDefault (State.ItemForge.qualityFreeMode model.ui.forge)
            in
            ( { model | ui = UiState.closeSkillDropdown model.ui }
            , EmitIntent
                (Protocol.SetItemQuality
                    { itemIndex = itemIndex
                    , quality = quality
                    , allowFreeQuality = allowFree
                    }
                )
            )

        SetQualityFreeMode enabled ->
            if enabled then
                ( { model | ui = model.ui |> UiState.setQualityFreeMode True |> UiState.setItemEditorNotice Nothing }, NoOut )

            else
                let
                    currentItem =
                        case ( State.ItemForge.modalIndex model.ui.forge, model.session ) of
                            ( Just idx, Just session ) ->
                                ItemForge.findForgeTargetItem idx session

                            _ ->
                                Nothing
                in
                case currentItem of
                    Just item ->
                        if ItemForge.isOutOfGameQuality item then
                            let
                                allowedText =
                                    item.allowedQualityTargets
                                        |> List.map (\q -> Domain.I18n.textOf (Domain.I18n.qualityLabelLocalized model.ui.languageMode q))
                                        |> String.join ", "

                                warningMsg =
                                    Domain.I18n.uiStr model.ui.languageMode (Domain.I18n.UiForgeQualityLegitBlockedNotice allowedText)
                            in
                            ( { model | ui = UiState.setItemEditorNotice (Just (State.ItemForge.NoticeWarning warningMsg)) model.ui }
                            , NoOut
                            )

                        else
                            ( { model | ui = model.ui |> UiState.setQualityFreeMode False |> UiState.setItemEditorNotice Nothing }, NoOut )

                    Nothing ->
                        ( { model | ui = model.ui |> UiState.setQualityFreeMode False |> UiState.setItemEditorNotice Nothing }, NoOut )

        ToggleUniquePicker ->
            ( { model | ui = UiState.toggleUniquePicker model.ui }, NoOut )

        SetUniqueSearchQuery query ->
            ( { model | ui = UiState.setUniqueSearchQuery query model.ui }, NoOut )

        SetUniqueFreeMode enabled ->
            ( { model | ui = UiState.setUniqueFreeMode enabled model.ui }, NoOut )

        ConvertItemToUnique itemIndex uniqueId allowAnyBase ->
            ( { model | ui = model.ui |> UiState.closeSkillDropdown |> UiState.closeUniquePicker }
            , EmitIntent
                (Protocol.ConvertItemToUnique
                    { itemIndex = itemIndex
                    , uniqueId = uniqueId
                    , allowAnyBase = allowAnyBase
                    }
                )
            )

        RestoreUniqueEffect itemIndex maybeStatId maybeParam ->
            ( { model | ui = UiState.closeSkillDropdown model.ui }
            , EmitIntent
                (Protocol.RestoreUniqueEffect
                    { itemIndex = itemIndex
                    , statId = maybeStatId
                    , param = maybeParam
                    }
                )
            )

        OpenQualityConfirm targetQ ->
            ( { model | ui = UiState.openQualityConfirm targetQ model.ui }, NoOut )

        CloseQualityConfirm ->
            ( { model | ui = UiState.closeQualityConfirm model.ui }, NoOut )

        ConfirmConvertQuality itemIndex targetQ preserveOptions ->
            let
                allowFree =
                    model.session
                        |> Maybe.andThen (ItemForge.findForgeTargetItem itemIndex)
                        |> Maybe.map (ItemForge.isQualityFreeActive model.ui.forge)
                        |> Maybe.withDefault (State.ItemForge.qualityFreeMode model.ui.forge)
            in
            ( { model | ui = model.ui |> UiState.closeSkillDropdown |> UiState.closeQualityConfirm }
            , EmitIntent
                (Protocol.ConvertItemQuality
                    { itemIndex = itemIndex
                    , quality = targetQ
                    , preserveOptions = preserveOptions
                    , allowFreeQuality = allowFree
                    }
                )
            )

        OpenAffixGroupConfirm cfg ->
            ( { model | ui = model.ui |> UiState.closeSkillDropdown |> UiState.openAffixGroupConfirm cfg }, NoOut )

        CloseAffixGroupConfirm ->
            ( { model | ui = UiState.closeAffixGroupConfirm model.ui }, NoOut )

        ConfirmAffixGroupSlot itemIndex slotIndex affixId applyEffects ->
            ( { model | ui = model.ui |> UiState.closeSkillDropdown |> UiState.closeAffixGroupConfirm }
            , EmitIntent
                (Protocol.SetItemAffixSlot
                    { itemIndex = itemIndex
                    , slotIndex = slotIndex
                    , affixId = Just affixId
                    , applyEffects = applyEffects
                    }
                )
            )

        SetAffixRangeStrict itemIndex statId param strict ->
            ( model
            , EmitIntent
                (Protocol.SetAffixRangeStrict
                    { itemIndex = itemIndex
                    , statId = statId
                    , param = param
                    , strict = strict
                    }
                )
            )

        ToggleItemEditorAffixApplyEffects ->
            ( { model | ui = UiState.toggleItemEditorAffixApplyEffects model.ui }, NoOut )

        ToggleItemEditorAffixLegitOnly ->
            ( { model | ui = UiState.toggleItemEditorAffixLegitOnly model.ui }, NoOut )

        SetGlobalItemViewMode mode ->
            ( { model | ui = UiState.setGlobalItemViewMode mode model.ui }, NoOut )

        SetPaperdollItemViewMode mode ->
            ( { model | ui = UiState.setPaperdollItemViewMode mode model.ui }, NoOut )

        ContextDuplicateItem itemIndex ->
            if Maybe.andThen .selectedMoveItemIndex model.session /= Nothing then
                ( { model | ui = UiState.closeItemMenu model.ui }, NoOut )

            else
                ( { model | ui = UiState.closeItemMenu model.ui }
                , EmitIntent (Protocol.DuplicateItem { itemIndex = itemIndex })
                )

        ContextDeleteItem itemIndex ->
            ( { model | ui = model.ui |> UiState.closeItemMenu |> UiState.setHoveredItem Nothing }
            , EmitIntent (Protocol.DeleteItem { itemIndex = itemIndex })
            )

        ConfirmDeleteItem itemIndex ->
            ( { model | ui = model.ui |> UiState.closeDeleteConfirm |> UiState.closeItemMenu |> UiState.setHoveredItem Nothing }
            , EmitIntent (Protocol.DeleteItem { itemIndex = itemIndex })
            )

        CancelDeleteConfirm ->
            ( { model | ui = UiState.closeDeleteConfirm model.ui }, NoOut )

        HandleKeyShortcut payload ->
            case ShortcutPolicy.decideShortcut payload model.session model.ui of
                ShortcutPolicy.SaveSharedStashUnsavedConfirm ->
                    update ConfirmSharedStashSaveAndContinue model

                ShortcutPolicy.SaveAsSharedStashUnsavedConfirm ->
                    update ConfirmSharedStashSaveAsAndContinue model

                ShortcutPolicy.DiscardSharedStashUnsavedConfirm ->
                    update ConfirmSharedStashDiscardAndContinue model

                _ ->
                    let
                        ( nextUi, maybeIntent ) =
                            ShortcutPolicy.handleKeyShortcut payload model.session model.ui
                    in
                    ( { model | ui = nextUi }, maybeIntentToOutMsg maybeIntent )



isSharedStashDirty : Maybe SessionView -> Bool
isSharedStashDirty maybeSession =
    maybeSession
        |> Maybe.andThen .sharedStash
        |> Maybe.map .dirty
        |> Maybe.withDefault False


executeSharedStashPendingAction : UiState.SharedStashPendingAction -> Model -> ( Model, OutMsg )
executeSharedStashPendingAction action model =
    let
        clearedUi =
            model.ui
                |> UiState.closeSharedStashUnsavedConfirm
                |> UiState.clearSharedStashPendingAfterSave
    in
    case action of
        UiState.PendingUnloadSharedStash ->
            ( { model | ui = UiState.setStashTab UiState.PersonalStash clearedUi }
            , EmitIntent Protocol.UnloadSharedStash
            )

        UiState.PendingSwitchSharedStash pendingTab ->
            ( { model | ui = UiState.openSharedStashModal pendingTab clearedUi }
            , RequestSharedStashProbe
            )



applyInitialDropTarget : Maybe SessionView -> Int -> UiState -> UiState
applyInitialDropTarget maybeSession itemIdx ui =
    let
        maybeTarget =
            maybeSession
                |> Maybe.andThen (\s -> Spatial.findStoredItem s itemIdx)
                |> Maybe.andThen Spatial.dropTargetFromItem
    in
    UiState.setHoveredDropTarget maybeTarget ui


applyEnvelope : SessionEnvelope -> Model -> Model
applyEnvelope =
    SessionSync.applyEnvelope
