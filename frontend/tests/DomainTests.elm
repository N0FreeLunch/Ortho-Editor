module DomainTests exposing (suite)

import Domain.FocusedInput as FocusedInput exposing (InputTarget(..))
import Domain.I18n as I18n exposing (DisplayLanguageMode(..), LocaleCode(..), ResolvedText(..))
import Domain.ItemForge as ItemForge
import Domain.Progression as Progression
import Domain.SessionSync as SessionSync exposing (RevisionDecision(..))
import Domain.ShortcutPolicy as ShortcutPolicy exposing (ShortcutDecision(..))
import Domain.SpatialPlacement as Spatial exposing (ContainerGeometry(..))
import Expect
import Generated.Protocol as Protocol
    exposing
        ( CharacterField(..)
        , ContainerKind(..)
        , DifficultyMode(..)
        , QuestSemanticStatusView(..)
        )
import State.ItemForge as ForgeState exposing (ModalNotice(..), UnidentifyConfirmMode(..))
import State.Progression as ProgressionState exposing (DragKind(..), PaintMode(..))
import State.Spatial as SpatialState exposing (ItemViewMode(..))
import State.UiState as UiState
import Test exposing (Test, describe, test)


suite : Test
suite =
    describe "Domain Abstraction Invariants"
        [ spatialPlacementTests
        , progressionTests
        , shortcutPolicyTests
        , itemForgeTests
        , focusedInputTests
        , sessionSyncTests
        , i18nTests
        ]


spatialPlacementTests : Test
spatialPlacementTests =
    describe "Domain.SpatialPlacement"
        [ test "equipmentBodyLocFromLabel and equipAcceptedLabels share a bidirectional SSoT across all 12 slots" <|
            \_ ->
                List.range 1 12
                    |> List.all
                        (\loc ->
                            let
                                aliases =
                                    Spatial.equipAcceptedLabels loc
                            in
                            not (List.isEmpty aliases)
                                && List.all (\lbl -> Spatial.equipmentBodyLocFromLabel lbl == Just loc) aliases
                        )
                    |> Expect.equal True
        , test "containerGeometry distinguishes Grid2D, BodySlot1D, and NonSpatial containers" <|
            \_ ->
                [ Spatial.containerGeometry Stash
                , Spatial.containerGeometry Equipment
                , Spatial.containerGeometry MercEquipment
                , Spatial.containerGeometry Shop
                ]
                    |> Expect.equal
                        [ Grid2D { cols = 10, rows = 10 }
                        , BodySlot1D
                        , BodySlot1D
                        , NonSpatial
                        ]
        , test "resolveGridDropAnchorWithSub centers 2x3 item and clamps within Inventory 10x4" <|
            \_ ->
                ( Spatial.resolveGridDropAnchorWithSub [] Inventory 2 3 0 0 ( 0, 0 )
                , Spatial.resolveGridDropAnchorWithSub [] Inventory 2 3 9 3 ( 1, 1 )
                )
                    |> Expect.equal ( ( 0, 0 ), ( 8, 1 ) )
        , test "preserveQuickMoveOriginOnTarget keeps origin inside vacated footprint and clears outside" <|
            \_ ->
                let
                    origin =
                        { itemIndex = 7
                        , destContainer = Stash
                        , container = Inventory
                        , x = 2
                        , y = 1
                        , width = 2
                        , height = 2
                        , sentRevision = 3
                        }
                in
                ( Spatial.preserveQuickMoveOriginOnTarget (Just { container = Inventory, x = 3, y = 2 }) (Just origin)
                , Spatial.preserveQuickMoveOriginOnTarget (Just { container = Inventory, x = 4, y = 2 }) (Just origin)
                , Spatial.preserveQuickMoveOriginOnTarget (Just { container = Stash, x = 2, y = 1 }) (Just origin)
                )
                    |> Expect.equal ( Just origin, Nothing, Nothing )
        ]


progressionTests : Test
progressionTests =
    describe "Domain.Progression"
        [ test "nextQuestStatus cycles through all 4 canonical semantic states" <|
            \_ ->
                [ QuestUnstarted, QuestInProgress, QuestRewardPending, QuestCompleted ]
                    |> List.map Progression.nextQuestStatus
                    |> Expect.equal [ QuestInProgress, QuestRewardPending, QuestCompleted, QuestUnstarted ]
        , test "commitQuestGroups groups mixed-difficulty marquee IDs in Normal, Nightmare, Hell order" <|
            \_ ->
                Progression.commitQuestGroups Normal True [ "hell:q6", "normal:q1", "q2", "nightmare:q3" ]
                    |> Expect.equal
                        [ Protocol.SetQuestsBatch { difficulty = Normal, keys = [ "q1", "q2" ], completed = True }
                        , Protocol.SetQuestsBatch { difficulty = Nightmare, keys = [ "q3" ], completed = True }
                        , Protocol.SetQuestsBatch { difficulty = Hell, keys = [ "q6" ], completed = True }
                        ]
        , test "clickQuestIntent switches between ToggleQuest and SetQuestsBatch based on PaintMode" <|
            \_ ->
                ( Progression.clickQuestIntent Nothing Hell "den_of_evil"
                , Progression.clickQuestIntent (Just Deactivate) Hell "den_of_evil"
                )
                    |> Expect.equal
                        ( Protocol.ToggleQuest { difficulty = Hell, key = "den_of_evil" }
                        , Protocol.SetQuestsBatch { difficulty = Hell, keys = [ "den_of_evil" ], completed = False }
                        )
        , test "cycleOrSelectQuest selects first, then cycles on second click" <|
            \_ ->
                let
                    ( stateAfterFirstClick, intent1 ) =
                        Progression.cycleOrSelectQuest Nothing Normal "den_of_evil" ProgressionState.init

                    ( _, intent2 ) =
                        Progression.cycleOrSelectQuest Nothing Normal "den_of_evil" stateAfterFirstClick
                in
                ( ProgressionState.selectedQuestTarget stateAfterFirstClick, intent1, intent2 )
                    |> Expect.equal
                        ( Just { difficulty = Normal, key = "den_of_evil" }
                        , Nothing
                        , Just (Protocol.SetQuestSemanticStatus { difficulty = Normal, key = "den_of_evil", status = QuestCompleted })
                        )
        ]


shortcutPolicyTests : Test
shortcutPolicyTests =
    describe "Domain.ShortcutPolicy"
        [ test "isInput suppresses typing/Ctrl+Z shortcuts while still allowing Escape dismissal" <|
            \_ ->
                let
                    escInInput =
                        { key = "Escape", code = "Escape", ctrlKey = False, altKey = False, metaKey = False, isInput = True }

                    undoInInput =
                        { key = "z", code = "KeyZ", ctrlKey = True, altKey = False, metaKey = False, isInput = True }

                    modalOpenUi =
                        UiState.openItemEditorModal 0 UiState.init
                in
                ( ShortcutPolicy.decideShortcut escInInput Nothing modalOpenUi
                , ShortcutPolicy.decideShortcut undoInInput Nothing modalOpenUi
                )
                    |> Expect.equal ( DismissForgeModal, IgnoreShortcut )
        , test "Escape dismissal cascade prioritizes UnidentifyConfirm > SkillDropdown > ForgeModal > ItemMenu > IgnoreShortcut" <|
            \_ ->
                let
                    esc =
                        { key = "Escape", code = "Escape", ctrlKey = False, altKey = False, metaKey = False, isInput = False }

                    bothOpen =
                        UiState.init
                            |> UiState.openContextMenu 0 10 10
                            |> UiState.openItemEditorModal 0

                    dropdownOpen =
                        bothOpen
                            |> UiState.toggleSkillDropdown "modal-affix-slot-0"

                    confirmOpen =
                        dropdownOpen
                            |> UiState.openUnidentifyConfirm 0 UnidentifyLossy

                    closeConfirmOpen =
                        confirmOpen
                            |> UiState.openForgeCloseConfirm

                    onlyMenuOpen =
                        UiState.openContextMenu 0 10 10 UiState.init
                in
                ( ( ShortcutPolicy.decideShortcut esc Nothing closeConfirmOpen
                  , ShortcutPolicy.decideShortcut esc Nothing confirmOpen
                  , ShortcutPolicy.decideShortcut esc Nothing dropdownOpen
                  )
                , ( ShortcutPolicy.decideShortcut esc Nothing bothOpen
                  , ShortcutPolicy.decideShortcut esc Nothing onlyMenuOpen
                  , ShortcutPolicy.decideShortcut esc Nothing UiState.init
                  )
                )
                    |> Expect.equal
                        ( ( DismissForgeCloseConfirm, DismissUnidentifyConfirm, DismissSkillDropdown )
                        , ( DismissForgeModal, DismissItemMenu, IgnoreShortcut )
                        )
        , test "hotkeyTarget routes containers bidirectionally and keeps a/i inventory-only" <|
            \_ ->
                [ ShortcutPolicy.hotkeyTarget Inventory "s"
                , ShortcutPolicy.hotkeyTarget Stash "s"
                , ShortcutPolicy.hotkeyTarget Inventory "i"
                , ShortcutPolicy.hotkeyTarget MercReplaced "r"
                ]
                    |> Expect.equal [ Just Stash, Just Inventory, Nothing, Just Inventory ]
        , test "shared stash unsaved confirm takes Escape precedence over connect modal and captures S/A/D" <|
            \_ ->
                let
                    key k c =
                        { key = k, code = c, ctrlKey = False, altKey = False, metaKey = False, isInput = False }

                    esc =
                        key "Escape" "Escape"

                    layeredUi =
                        UiState.init
                            |> UiState.openSharedStashModal Nothing
                            |> UiState.openSharedStashUnsavedConfirm UiState.PendingUnloadSharedStash

                    afterFirstEsc =
                        ShortcutPolicy.handleKeyShortcut esc Nothing layeredUi
                            |> Tuple.first
                in
                [ ShortcutPolicy.decideShortcut esc Nothing layeredUi
                , ShortcutPolicy.decideShortcut esc Nothing afterFirstEsc
                , ShortcutPolicy.decideShortcut (key "s" "KeyS") Nothing layeredUi
                , ShortcutPolicy.decideShortcut (key "a" "KeyA") Nothing layeredUi
                , ShortcutPolicy.decideShortcut (key "d" "KeyD") Nothing layeredUi
                ]
                    |> Expect.equal
                        [ DismissSharedStashUnsavedConfirm
                        , DismissSharedStashModal
                        , SaveSharedStashUnsavedConfirm
                        , SaveAsSharedStashUnsavedConfirm
                        , DiscardSharedStashUnsavedConfirm
                        ]
        ]


itemForgeTests : Test
itemForgeTests =
    describe "Domain.ItemForge"
        [ test "effectivePropBoundsWithSource intersects affix bounds when strict and falls back when disjoint or free" <|
            \_ ->
                let
                    strictIntersect =
                        ItemForge.effectivePropBoundsWithSource
                            { minValue = 0, maxValue = 511, affixMinValue = Just 10, affixMaxValue = Just 20, affixRangeStrict = True }

                    strictDisjoint =
                        ItemForge.effectivePropBoundsWithSource
                            { minValue = 0, maxValue = 10, affixMinValue = Just 50, affixMaxValue = Just 60, affixRangeStrict = True }

                    freeMode =
                        ItemForge.effectivePropBoundsWithSource
                            { minValue = 0, maxValue = 511, affixMinValue = Just 10, affixMaxValue = Just 20, affixRangeStrict = False }
                in
                ( strictIntersect, strictDisjoint, freeMode )
                    |> Expect.equal
                        ( { minVal = 10, maxVal = 20, isAffixClamped = True }
                        , { minVal = 0, maxVal = 10, isAffixClamped = False }
                        , { minVal = 0, maxVal = 511, isAffixClamped = False }
                        )
        , test "packSkillParam and unpackSkillParam roundtrip cleanly with stride 64" <|
            \_ ->
                let
                    spec =
                        { stride = 64, minLevel = 1, maxLevel = 63 }

                    packed =
                        ItemForge.packSkillParam spec 47 12
                in
                ( packed, ItemForge.unpackSkillParam spec packed )
                    |> Expect.equal ( 47 * 64 + 12, { skillId = 47, level = 12 } )
        , test "maxParamForBits caps at 30 bits to prevent Elm Int overflow" <|
            \_ ->
                ( ItemForge.maxParamForBits 16, ItemForge.maxParamForBits 32 )
                    |> Expect.equal ( 65535, (2 ^ 30) - 1 )
        ]


focusedInputTests : Test
focusedInputTests =
    describe "Domain.FocusedInput"
        [ test "parseInputTarget maps all canonical DOM input key formats into typed InputTarget variants" <|
            \_ ->
                [ FocusedInput.parseInputTarget "char_name"
                , FocusedInput.parseInputTarget "level"
                , FocusedInput.parseInputTarget "gold_stash"
                , FocusedInput.parseInputTarget "item_prop:3:7"
                , FocusedInput.parseInputTarget "item_param:3:107"
                , FocusedInput.parseInputTarget "item_param_lvl:3:195"
                , FocusedInput.parseInputTarget "item_prop:3:83:0"
                , FocusedInput.parseInputTarget "item_param:3:83:4"
                , FocusedInput.parseInputTarget "inject_val:9"
                , FocusedInput.parseInputTarget "inject_param:9"
                , FocusedInput.parseInputTarget "inject_param_lvl:9"
                , FocusedInput.parseInputTarget "item_def:4"
                , FocusedInput.parseInputTarget "item_dur:4"
                , FocusedInput.parseInputTarget "item_qty:4"
                , FocusedInput.parseInputTarget "single_skill:4:54"
                , FocusedInput.parseInputTarget "skill_charges:4:54:5"
                , FocusedInput.parseInputTarget "unknown_key"
                ]
                    |> Expect.equal
                        [ Just CharNameTarget
                        , Just (CharFieldTarget Level)
                        , Just (CharFieldTarget GoldStash)
                        , Just (ItemPropertyValueTarget { itemIndex = 3, statId = 7, savedParam = Nothing })
                        , Just (ItemPropertyParamTarget { itemIndex = 3, statId = 107, savedParam = Nothing })
                        , Just (ItemPropertySkillLevelTarget { itemIndex = 3, statId = 195, savedParam = Nothing })
                        , Just (ItemPropertyValueTarget { itemIndex = 3, statId = 83, savedParam = Just 0 })
                        , Just (ItemPropertyParamTarget { itemIndex = 3, statId = 83, savedParam = Just 4 })
                        , Just (InjectStatValueTarget { statId = 9 })
                        , Just (InjectStatParamTarget { statId = 9 })
                        , Just (InjectStatSkillLevelTarget { statId = 9 })
                        , Just (ItemDefenseTarget { itemIndex = 4 })
                        , Just (ItemDurabilityTarget { itemIndex = 4 })
                        , Just (ItemQuantityTarget { itemIndex = 4 })
                        , Just (SingleSkillBonusTarget { itemIndex = 4, skillId = 54 })
                        , Just (SkillChargesTarget { itemIndex = 4, skillId = 54, level = 5 })
                        , Nothing
                        ]
        ]


sessionSyncTests : Test
sessionSyncTests =
    describe "Domain.SessionSync"
        [ test "reconcileRejection routes NoticeError to Forge modal only when open and always clears quickMoveOrigin" <|
            \_ ->
                let
                    rej =
                        { code = Protocol.RejectionStatOutOfRange
                        , rawCode = "err_bounds"
                        , message = "Out of range"
                        , targetId = Nothing
                        , suggestedAction = Nothing
                        }

                    origin =
                        { itemIndex = 1
                        , destContainer = Stash
                        , container = Inventory
                        , x = 0
                        , y = 0
                        , width = 1
                        , height = 1
                        , sentRevision = 1
                        }

                    uiClosed =
                        UiState.init
                            |> UiState.setQuickMoveOrigin origin
                            |> SessionSync.reconcileRejection (Just rej)

                    uiOpen =
                        UiState.init
                            |> UiState.openItemEditorModal 1
                            |> UiState.setQuickMoveOrigin origin
                            |> SessionSync.reconcileRejection (Just rej)
                in
                ( SpatialState.quickMoveOrigin uiClosed.spatial
                , ForgeState.notice uiClosed.forge
                , ForgeState.notice uiOpen.forge
                )
                    |> Expect.equal
                        ( Nothing
                        , Nothing
                        , Just (NoticeError "err_bounds: Out of range")
                        )
        , test "State.ItemForge enforces Closed/Open modal lifecycle and prevents leaked notices/confirms" <|
            \_ ->
                let
                    closedWithAttemptedNotice =
                        ForgeState.init
                            |> ForgeState.setNotice (Just (NoticeError "stale"))
                            |> ForgeState.openUnidentifyConfirm 0 UnidentifyLossy

                    openedThenClosed =
                        ForgeState.init
                            |> ForgeState.open 3
                            |> ForgeState.setNotice (Just (NoticeInfo "ok"))
                            |> ForgeState.openUnidentifyConfirm 3 UnidentifyLossless
                            |> ForgeState.toggleAffixApplyEffects
                            |> ForgeState.close
                in
                ( ( ForgeState.isOpen closedWithAttemptedNotice
                  , ForgeState.notice closedWithAttemptedNotice
                  , ForgeState.unidentifyConfirm closedWithAttemptedNotice
                  )
                , ( ForgeState.isOpen openedThenClosed
                  , ForgeState.notice openedThenClosed
                  , ForgeState.affixApplyEffects openedThenClosed
                  )
                )
                    |> Expect.equal
                        ( ( False, Nothing, Nothing )
                        , ( False, Nothing, False )
                        )
        , test "State.Spatial enforces InheritGlobal/Override paperdoll view mode and clears mousePos on hover exit" <|
            \_ ->
                let
                    overridden =
                        SpatialState.init
                            |> SpatialState.setGlobalViewMode ItemViewText
                            |> SpatialState.setPaperdollViewMode ItemViewVectors

                    resynced =
                        overridden
                            |> SpatialState.setGlobalViewMode ItemViewVectors

                    hoverExited =
                        SpatialState.init
                            |> SpatialState.setHoveredItem (Just 2)
                            |> SpatialState.setHoverMousePos 100 200 1280 800
                            |> SpatialState.setHoveredItem Nothing
                in
                ( ( SpatialState.isPaperdollOverridden overridden
                  , SpatialState.effectivePaperdollViewMode overridden
                  , SpatialState.isPaperdollOverridden resynced
                  )
                , ( SpatialState.hoveredItemIndex hoverExited
                  , SpatialState.hoverMousePos hoverExited
                  )
                )
                    |> Expect.equal
                        ( ( True, ItemViewVectors, False )
                        , ( Nothing, Nothing )
                        )
        ]


i18nTests : Test
i18nTests =
    describe "Domain.I18n"
        [ test "setLocale switches cleanly between EN, KO, and future locales" <|
            \_ ->
                let
                    koOnly =
                        LangEnOnly |> I18n.setLocale LocaleKo

                    enFromKo =
                        koOnly |> I18n.setLocale LocaleEn

                    otherLoc =
                        LangEnOnly |> I18n.setLocale (LocaleOther "ja")
                in
                ( koOnly, enFromKo, otherLoc )
                    |> Expect.equal
                        ( LangLocaleOnly LocaleKo
                        , LangEnOnly
                        , LangLocaleOnly (LocaleOther "ja")
                        )
        , test "resolvePair and difficultyLabel handle EN, KO, and empty OpaqueFallback" <|
            \_ ->
                ( ( I18n.resolvePair LangEnOnly "k1" "Den of Evil" "악의 소굴"
                  , I18n.resolvePair (LangLocaleOnly LocaleKo) "k1" "Den of Evil" "악의 소굴"
                  )
                , ( I18n.resolvePair (LangLocaleOnly LocaleKo) "k2" "Missing Key" "  "
                  , I18n.difficultyLabel (LangLocaleOnly LocaleKo) Nightmare
                  , I18n.difficultyLabel LangEnOnly Hell
                  )
                )
                    |> Expect.equal
                        ( ( Translated "Den of Evil"
                          , Translated "악의 소굴"
                          )
                        , ( OpaqueFallback { key = "k2", english = "Missing Key" }
                          , Translated "악몽"
                          , Translated "Hell"
                          )
                        )
        ]
