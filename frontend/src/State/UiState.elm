module State.UiState exposing
    ( FocusedInput
    , ItemMenuState
    , ItemViewMode
    , ModalNotice
    , QuickMoveOrigin
    , SharedStashModalState
    , SharedStashPendingAction(..)
    , SharedStashProbeInfo
    , StashTab(..)
    , ThemeMode(..)
    , Toast
    , UiState
    , clearSharedStashPendingAfterSave
    , closeSharedStashModal
    , closeSharedStashUnsavedConfirm
    , openSharedStashModal
    , openSharedStashUnsavedConfirm
    , setSharedStashPendingAfterSave
    , setSharedStashProbe
    , setSharedPageIndex
    , toggleZone1Cube
    , UnidentifyConfirmMode
    , ViewTab(..)
    , beginFocusInput
    , clearFocusInput
    , clampDropAnchor
    , clearQuickMoveOrigin
    , clearToast
    , closeAffixGroupConfirm
    , closeDeleteConfirm
    , closeItemMenu
    , closeItemEditorModal
    , closeMercNameDropdown
    , closeQualityConfirm
    , closeSkillDropdown
    , closeUnidentifyConfirm
    , closeUniquePicker
    , containerLabel
    , dismissForgeCloseConfirm
    , focusedDraftValue
    , init
    , itemEditorSkillSearchQuery
    , openActionPalette
    , openAffixGroupConfirm
    , openContextMenu
    , openDeleteConfirm
    , openForgeCloseConfirm
    , openItemEditorModal
    , openQualityConfirm
    , openUnidentifyConfirm
    , qualityLabel
    , resolveGridDropAnchor
    , resolveGridDropAnchorWithSub
    , selectItemEditorAffixCandidate
    , selectItemEditorAffixSlot
    , selectItemEditorInjectStat
    , setContainerFilter
    , setGlobalItemViewMode
    , setHoverMousePos
    , setHoveredDropTarget
    , setHoveredDropTargetSub
    , setHoveredItem
    , setHoveredSharedAdvancedCode
    , setHoveredSharedStashItem
    , setHoveredShopOfferId
    , setHoveredSkill
    , setItemEditorInjectParam
    , setItemEditorInjectValue
    , setItemEditorNotice
    , setItemEditorSearch
    , setItemEditorSkillSearch
    , setItemEditorSocketRuneCode
    , setLanguageMode
    , setMercNameSearch
    , setPaperdollItemViewMode
    , setQuickMoveOrigin
    , setSelectedItem
    , setQualityFreeMode
    , setShopCategoryFilter
    , setShopIlvlMax
    , setShopIlvlMin
    , setShopPage
    , setShopSelectedSet
    , setShopSetQuery
    , setShopQualityTab
    , setSkillTreeTab
    , setStashTab
    , setStatusBanner
    , setToast
    , setUniqueFreeMode
    , setUniqueSearchQuery
    , setView
    , toggleCombatLab
    , toggleItemEditorAffixApplyEffects
    , toggleItemEditorAffixLegitOnly
    , toggleMercNameDropdown
    , toggleSkillDropdown
    , toggleTheme
    , toggleUniquePicker
    , updateFocusInput
    )

import Domain.I18n exposing (DisplayLanguageMode(..))
import Domain.SpatialPlacement as Spatial exposing (DropTarget, QuickMoveOrigin, SubCellOffset)
import Generated.Protocol exposing (ActionRejection, AllowedMoveTargetView, ContainerKind(..), ItemQualityKind(..), RejectionCode(..), SuggestedRecovery(..))
import State.ItemForge as ItemForge exposing (ItemForgeState)
import State.Progression as Progression exposing (ProgressionState)
import State.Spatial as SpatialState exposing (SpatialState)

{-| Ephemeral UI state owned exclusively by Elm (tabs, theme, stash tab preview,
progression editing, selected item, filter).
Domain state and game rules never live here.
-}


type ViewTab
    = ViewA
    | ViewB


type ThemeMode
    = Dark
    | Light


type alias ItemViewMode =
    SpatialState.ItemViewMode


type alias ItemMenuState =
    SpatialState.ItemMenuState


type alias UnidentifyConfirmMode =
    ItemForge.UnidentifyConfirmMode


type alias ModalNotice =
    ItemForge.ModalNotice


type StashTab
    = PersonalStash
    | SharedStash Int
    | SharedGems
    | SharedRunes
    | SharedMaterials


type alias SharedStashProbeInfo =
    { saveDir : Maybe String
    , isHardcore : Bool
    , expectedFilename : String
    , expectedPath : Maybe String
    , exists : Bool
    }


type SharedStashPendingAction
    = PendingUnloadSharedStash
    | PendingSwitchSharedStash (Maybe StashTab)


type alias SharedStashModalState =
    { isOpen : Bool
    , isProbing : Bool
    , pendingTab : Maybe StashTab
    , probe : Maybe SharedStashProbeInfo
    }


type alias FocusedInput =
    { key : String
    , raw : String
    }


type alias Toast =
    { code : RejectionCode
    , rawCode : String
    , message : String
    , targetId : Maybe String
    , suggestedAction : Maybe SuggestedRecovery
    }


type alias UiState =
    { activeView : ViewTab
    , theme : ThemeMode
    , activeStashTab : StashTab
    , progression : ProgressionState
    , spatial : SpatialState
    , statusBanner : Maybe String
    , toast : Maybe Toast
    , focusedInput : Maybe FocusedInput
    , combatLabOpen : Bool
    , skillTreeTab : String
    , hoveredSkillId : Maybe Int
    , shopQualityTab : ItemQualityKind
    , shopCategoryFilter : String
    , shopPage : Int
    , shopIlvlMin : String
    , shopIlvlMax : String
    , shopSetQuery : String
    , shopSelectedSet : String
    , hoveredShopOfferId : Maybe String
    , hoveredSharedStashItem : Maybe ( Int, Int )
    , hoveredSharedAdvancedCode : Maybe String
    , forge : ItemForgeState
    , mercNameSearch : String
    , mercNameDropdownOpen : Bool
    , languageMode : DisplayLanguageMode
    , sharedStashModal : SharedStashModalState
    , sharedStashUnsavedConfirm : Maybe SharedStashPendingAction
    , sharedStashPendingAfterSave : Maybe SharedStashPendingAction
    , sharedPageIndex : Int
    , zone1CubeOpen : Bool
    }


init : UiState
init =
    { activeView = ViewB
    , theme = Dark
    , activeStashTab = PersonalStash
    , progression = Progression.init
    , spatial = SpatialState.init
    , statusBanner = Nothing
    , toast = Nothing
    , focusedInput = Nothing
    , combatLabOpen = False
    , skillTreeTab = "tree0"
    , hoveredSkillId = Nothing
    , shopQualityTab = QualityUnique
    , shopCategoryFilter = "all"
    , shopPage = 0
    , shopIlvlMin = "70"
    , shopIlvlMax = "90"
    , shopSetQuery = ""
    , shopSelectedSet = ""
    , hoveredShopOfferId = Nothing
    , hoveredSharedStashItem = Nothing
    , hoveredSharedAdvancedCode = Nothing
    , forge = ItemForge.init
    , mercNameSearch = ""
    , mercNameDropdownOpen = False
    , languageMode = LangEnOnly
    , sharedStashModal =
        { isOpen = False
        , isProbing = False
        , pendingTab = Nothing
        , probe = Nothing
        }
    , sharedStashUnsavedConfirm = Nothing
    , sharedStashPendingAfterSave = Nothing
    , sharedPageIndex = 1
    , zone1CubeOpen = True
    }


setView : ViewTab -> UiState -> UiState
setView tab ui =
    { ui
        | activeView = tab
        , hoveredSkillId = Nothing
        , hoveredSharedStashItem = Nothing
        , hoveredSharedAdvancedCode = Nothing
        , spatial = SpatialState.resetForViewSwitch ui.spatial
    }


openActionPalette : Int -> Int -> Int -> UiState -> UiState
openActionPalette idx x y ui =
    { ui | spatial = SpatialState.openActionPalette idx x y ui.spatial }


openContextMenu : Int -> Int -> Int -> UiState -> UiState
openContextMenu idx x y ui =
    { ui | spatial = SpatialState.openContextMenu idx x y ui.spatial }


closeItemMenu : UiState -> UiState
closeItemMenu ui =
    { ui | spatial = SpatialState.closeItemMenu ui.spatial }


openDeleteConfirm : Int -> UiState -> UiState
openDeleteConfirm idx ui =
    { ui | spatial = SpatialState.openDeleteConfirm idx ui.spatial }


closeDeleteConfirm : UiState -> UiState
closeDeleteConfirm ui =
    { ui | spatial = SpatialState.closeDeleteConfirm ui.spatial }


openItemEditorModal : Int -> UiState -> UiState
openItemEditorModal idx ui =
    { ui
        | spatial = SpatialState.focusForForgeModal idx ui.spatial
        , forge = ItemForge.open idx ui.forge
        , progression = Progression.selectQuestTarget Nothing ui.progression
        , mercNameSearch = ""
        , mercNameDropdownOpen = False
    }


closeItemEditorModal : UiState -> UiState
closeItemEditorModal ui =
    { ui | forge = ItemForge.close ui.forge }


openUnidentifyConfirm : Int -> UnidentifyConfirmMode -> UiState -> UiState
openUnidentifyConfirm itemIndex mode ui =
    { ui | forge = ItemForge.openUnidentifyConfirm itemIndex mode ui.forge }


closeUnidentifyConfirm : UiState -> UiState
closeUnidentifyConfirm ui =
    { ui | forge = ItemForge.closeUnidentifyConfirm ui.forge }


openForgeCloseConfirm : UiState -> UiState
openForgeCloseConfirm ui =
    { ui | forge = ItemForge.openCloseConfirm ui.forge }


dismissForgeCloseConfirm : UiState -> UiState
dismissForgeCloseConfirm ui =
    { ui | forge = ItemForge.dismissCloseConfirm ui.forge }


openQualityConfirm : ItemQualityKind -> UiState -> UiState
openQualityConfirm targetQ ui =
    { ui | forge = ItemForge.openQualityConfirm targetQ ui.forge }


closeQualityConfirm : UiState -> UiState
closeQualityConfirm ui =
    { ui | forge = ItemForge.closeQualityConfirm ui.forge }


openAffixGroupConfirm : ItemForge.AffixGroupConfirm -> UiState -> UiState
openAffixGroupConfirm cfg ui =
    { ui | forge = ItemForge.openAffixGroupConfirm cfg ui.forge }


closeAffixGroupConfirm : UiState -> UiState
closeAffixGroupConfirm ui =
    { ui | forge = ItemForge.closeAffixGroupConfirm ui.forge }


selectItemEditorAffixCandidate : String -> Int -> UiState -> UiState
selectItemEditorAffixCandidate tid affixId ui =
    { ui | forge = ItemForge.selectAffixCandidate tid affixId ui.forge }


selectItemEditorAffixSlot : Int -> UiState -> UiState
selectItemEditorAffixSlot slotIdx ui =
    { ui | forge = ItemForge.selectAffixSlot slotIdx ui.forge }


toggleUniquePicker : UiState -> UiState
toggleUniquePicker ui =
    { ui | forge = ItemForge.toggleUniquePicker ui.forge }


closeUniquePicker : UiState -> UiState
closeUniquePicker ui =
    { ui | forge = ItemForge.closeUniquePicker ui.forge }


setUniqueSearchQuery : String -> UiState -> UiState
setUniqueSearchQuery query ui =
    { ui | forge = ItemForge.setUniqueSearchQuery query ui.forge }


setUniqueFreeMode : Bool -> UiState -> UiState
setUniqueFreeMode enabled ui =
    { ui | forge = ItemForge.setUniqueFreeMode enabled ui.forge }


setQualityFreeMode : Bool -> UiState -> UiState
setQualityFreeMode enabled ui =
    { ui | forge = ItemForge.setQualityFreeMode enabled ui.forge }


setItemEditorNotice : Maybe ModalNotice -> UiState -> UiState
setItemEditorNotice notice ui =
    { ui | forge = ItemForge.setNotice notice ui.forge }


setItemEditorSearch : String -> UiState -> UiState
setItemEditorSearch query ui =
    { ui | forge = ItemForge.setSearch query ui.forge }


setMercNameSearch : String -> UiState -> UiState
setMercNameSearch query ui =
    { ui | mercNameSearch = query }


toggleMercNameDropdown : UiState -> UiState
toggleMercNameDropdown ui =
    { ui | mercNameDropdownOpen = not ui.mercNameDropdownOpen }


closeMercNameDropdown : UiState -> UiState
closeMercNameDropdown ui =
    { ui | mercNameDropdownOpen = False, mercNameSearch = "" }


itemEditorSkillSearchQuery : String -> UiState -> String
itemEditorSkillSearchQuery tid ui =
    ItemForge.skillSearchQuery tid ui.forge


setItemEditorSkillSearch : String -> String -> UiState -> UiState
setItemEditorSkillSearch tid query ui =
    { ui | forge = ItemForge.setSkillSearch tid query ui.forge }


toggleSkillDropdown : String -> UiState -> UiState
toggleSkillDropdown tid ui =
    { ui | forge = ItemForge.toggleSkillDropdown tid ui.forge }


closeSkillDropdown : UiState -> UiState
closeSkillDropdown ui =
    { ui | forge = ItemForge.closeSkillDropdown ui.forge }


selectItemEditorInjectStat : Int -> Int -> UiState -> UiState
selectItemEditorInjectStat statId defaultVal ui =
    { ui | forge = ItemForge.selectInjectStat statId defaultVal ui.forge }


setItemEditorInjectValue : Int -> UiState -> UiState
setItemEditorInjectValue val ui =
    { ui | forge = ItemForge.setInjectValue val ui.forge }


setItemEditorInjectParam : Int -> UiState -> UiState
setItemEditorInjectParam param ui =
    { ui | forge = ItemForge.setInjectParam param ui.forge }


setItemEditorSocketRuneCode : String -> UiState -> UiState
setItemEditorSocketRuneCode code ui =
    { ui | forge = ItemForge.setSocketRuneCode code ui.forge }


toggleItemEditorAffixApplyEffects : UiState -> UiState
toggleItemEditorAffixApplyEffects ui =
    { ui | forge = ItemForge.toggleAffixApplyEffects ui.forge }


toggleItemEditorAffixLegitOnly : UiState -> UiState
toggleItemEditorAffixLegitOnly ui =
    { ui | forge = ItemForge.toggleAffixLegitOnly ui.forge }


setGlobalItemViewMode : ItemViewMode -> UiState -> UiState
setGlobalItemViewMode mode ui =
    { ui | spatial = SpatialState.setGlobalViewMode mode ui.spatial }


setPaperdollItemViewMode : ItemViewMode -> UiState -> UiState
setPaperdollItemViewMode mode ui =
    { ui | spatial = SpatialState.setPaperdollViewMode mode ui.spatial }


setContainerFilter : Maybe ContainerKind -> UiState -> UiState
setContainerFilter filterKey ui =
    { ui | spatial = SpatialState.setContainerFilter filterKey ui.spatial }


setSelectedItem : Maybe Int -> UiState -> UiState
setSelectedItem maybeIdx ui =
    { ui | spatial = SpatialState.setSelectedItem maybeIdx ui.spatial }


setStatusBanner : Maybe String -> UiState -> UiState
setStatusBanner maybeBanner ui =
    { ui | statusBanner = maybeBanner }


setToast : ActionRejection -> UiState -> UiState
setToast rej ui =
    { ui
        | toast =
            Just
                { code = rej.code
                , rawCode = rej.rawCode
                , message = rej.message
                , targetId = rej.targetId
                , suggestedAction = rej.suggestedAction
                }
    }


clearToast : UiState -> UiState
clearToast ui =
    { ui | toast = Nothing }


beginFocusInput : String -> String -> UiState -> UiState
beginFocusInput key raw ui =
    { ui | focusedInput = Just { key = key, raw = raw }, forge = ItemForge.setNotice Nothing ui.forge }


updateFocusInput : String -> UiState -> UiState
updateFocusInput raw ui =
    case ui.focusedInput of
        Nothing ->
            ui

        Just focused ->
            { ui | focusedInput = Just { focused | raw = raw } }


clearFocusInput : UiState -> UiState
clearFocusInput ui =
    { ui | focusedInput = Nothing }


toggleTheme : UiState -> UiState
toggleTheme ui =
    { ui
        | theme =
            case ui.theme of
                Dark ->
                    Light

                Light ->
                    Dark
    }


setLanguageMode : DisplayLanguageMode -> UiState -> UiState
setLanguageMode mode ui =
    { ui | languageMode = mode }


setStashTab : StashTab -> UiState -> UiState
setStashTab tab ui =
    { ui
        | activeStashTab = tab
        , hoveredSharedStashItem = Nothing
        , hoveredSharedAdvancedCode = Nothing
    }


openSharedStashModal : Maybe StashTab -> UiState -> UiState
openSharedStashModal pendingTab ui =
    { ui
        | sharedStashModal =
            { isOpen = True
            , isProbing = True
            , pendingTab = pendingTab
            , probe = Nothing
            }
    }


closeSharedStashModal : UiState -> UiState
closeSharedStashModal ui =
    let
        modal =
            ui.sharedStashModal
    in
    { ui
        | sharedStashModal =
            { modal | isOpen = False, isProbing = False }
    }


openSharedStashUnsavedConfirm : SharedStashPendingAction -> UiState -> UiState
openSharedStashUnsavedConfirm pending ui =
    { ui | sharedStashUnsavedConfirm = Just pending }


closeSharedStashUnsavedConfirm : UiState -> UiState
closeSharedStashUnsavedConfirm ui =
    { ui | sharedStashUnsavedConfirm = Nothing }


setSharedStashPendingAfterSave : Maybe SharedStashPendingAction -> UiState -> UiState
setSharedStashPendingAfterSave pending ui =
    { ui | sharedStashPendingAfterSave = pending }


clearSharedStashPendingAfterSave : UiState -> UiState
clearSharedStashPendingAfterSave ui =
    { ui | sharedStashPendingAfterSave = Nothing }


setSharedStashProbe : SharedStashProbeInfo -> UiState -> UiState
setSharedStashProbe probe ui =
    let
        modal =
            ui.sharedStashModal
    in
    { ui
        | sharedStashModal =
            { modal | isProbing = False, probe = Just probe }
    }


setSharedPageIndex : Int -> UiState -> UiState
setSharedPageIndex idx ui =
    { ui | sharedPageIndex = clamp 1 5 idx }


toggleZone1Cube : UiState -> UiState
toggleZone1Cube ui =
    { ui | zone1CubeOpen = not ui.zone1CubeOpen }


toggleCombatLab : UiState -> UiState
toggleCombatLab ui =
    { ui | combatLabOpen = not ui.combatLabOpen }


setSkillTreeTab : String -> UiState -> UiState
setSkillTreeTab treeId ui =
    { ui | skillTreeTab = treeId }


setHoveredSkill : Maybe Int -> UiState -> UiState
setHoveredSkill maybeSkillId ui =
    { ui | hoveredSkillId = maybeSkillId }


setShopQualityTab : ItemQualityKind -> UiState -> UiState
setShopQualityTab tab ui =
    let
        isWhite q =
            q == QualityLow || q == QualityNormal || q == QualitySuperior

        keepPage =
            isWhite ui.shopQualityTab
                && isWhite tab
                && ui.shopCategoryFilter
                /= "runes_gems"
                && ui.shopCategoryFilter
                /= "consumables"
                && ui.shopCategoryFilter
                /= "other_bases"
                && ui.shopCategoryFilter
                /= "jewelry_charms"
    in
    if keepPage then
        { ui | shopQualityTab = tab }

    else
        { ui | shopQualityTab = tab, shopCategoryFilter = "all", shopPage = 0 }


setShopCategoryFilter : String -> UiState -> UiState
setShopCategoryFilter cat ui =
    let
        nextTab =
            if cat == "runes_gems" || cat == "consumables" || cat == "other_bases" then
                QualityNormal

            else
                ui.shopQualityTab
    in
    { ui | shopQualityTab = nextTab, shopCategoryFilter = cat, shopPage = 0 }


setShopPage : Int -> UiState -> UiState
setShopPage page ui =
    { ui | shopPage = max 0 page }


setShopIlvlMin : String -> UiState -> UiState
setShopIlvlMin raw ui =
    { ui | shopIlvlMin = raw }


setShopIlvlMax : String -> UiState -> UiState
setShopIlvlMax raw ui =
    { ui | shopIlvlMax = raw }


setHoveredShopOfferId : Maybe String -> UiState -> UiState
setHoveredShopOfferId maybeOfferId ui =
    { ui | hoveredShopOfferId = maybeOfferId }


setHoveredSharedStashItem : Maybe ( Int, Int ) -> UiState -> UiState
setHoveredSharedStashItem maybeTarget ui =
    { ui | hoveredSharedStashItem = maybeTarget }


setHoveredSharedAdvancedCode : Maybe String -> UiState -> UiState
setHoveredSharedAdvancedCode maybeCode ui =
    { ui | hoveredSharedAdvancedCode = maybeCode }


setShopSetQuery : String -> UiState -> UiState
setShopSetQuery query ui =
    { ui | shopSetQuery = query, shopPage = 0 }


setShopSelectedSet : String -> UiState -> UiState
setShopSelectedSet setName ui =
    { ui | shopSelectedSet = setName, shopPage = 0 }


type alias QuickMoveOrigin =
    Spatial.QuickMoveOrigin


setQuickMoveOrigin : QuickMoveOrigin -> UiState -> UiState
setQuickMoveOrigin origin ui =
    { ui | spatial = SpatialState.setQuickMoveOrigin origin ui.spatial }


clearQuickMoveOrigin : UiState -> UiState
clearQuickMoveOrigin ui =
    { ui | spatial = SpatialState.clearQuickMoveOrigin ui.spatial }


setHoveredItem : Maybe Int -> UiState -> UiState
setHoveredItem maybeIdx ui =
    { ui | spatial = SpatialState.setHoveredItem maybeIdx ui.spatial }


setHoverMousePos : Int -> Int -> Int -> Int -> UiState -> UiState
setHoverMousePos x y vw vh ui =
    { ui | spatial = SpatialState.setHoverMousePos x y vw vh ui.spatial }


setHoveredDropTarget : Maybe DropTarget -> UiState -> UiState
setHoveredDropTarget target ui =
    { ui | spatial = SpatialState.setHoveredDropTarget target ui.spatial }


setHoveredDropTargetSub : Maybe DropTarget -> SubCellOffset -> UiState -> UiState
setHoveredDropTargetSub target sub ui =
    { ui | spatial = SpatialState.setHoveredDropTargetSub target sub ui.spatial }


clampDropAnchor : ContainerKind -> Int -> Int -> Int -> Int -> ( Int, Int )
clampDropAnchor =
    Spatial.clampDropAnchor


resolveGridDropAnchor : List AllowedMoveTargetView -> ContainerKind -> Int -> Int -> Int -> Int -> ( Int, Int )
resolveGridDropAnchor =
    Spatial.resolveGridDropAnchor


resolveGridDropAnchorWithSub : List AllowedMoveTargetView -> ContainerKind -> Int -> Int -> Int -> Int -> SubCellOffset -> ( Int, Int )
resolveGridDropAnchorWithSub =
    Spatial.resolveGridDropAnchorWithSub


containerLabel : ContainerKind -> String
containerLabel kind =
    case kind of
        Stash ->
            "stash"

        SharedStash1 ->
            "shared_stash_1"

        SharedStash2 ->
            "shared_stash_2"

        SharedStash3 ->
            "shared_stash_3"

        SharedStash4 ->
            "shared_stash_4"

        SharedStash5 ->
            "shared_stash_5"

        Inventory ->
            "inventory"

        TempInventory ->
            "temp_inventory"

        Cube ->
            "cube"

        Belt ->
            "belt"

        Equipment ->
            "equipment"

        MercEquipment ->
            "merc_equipment"

        MercReplaced ->
            "merc_replaced"

        Cursor ->
            "cursor"

        Shop ->
            "shop"

        UnknownContainer ->
            "unknown"


qualityLabel : ItemQualityKind -> String
qualityLabel quality =
    case quality of
        QualityLow ->
            "Low"

        QualityNormal ->
            "Normal"

        QualitySuperior ->
            "Superior"

        QualityMagic ->
            "Magic"

        QualitySet ->
            "Set"

        QualityRare ->
            "Rare"

        QualityUnique ->
            "Unique"

        QualityCrafted ->
            "Crafted"

        QualityRuneword ->
            "Runeword"

        QualityUnknown ->
            "Unknown"


focusedDraftValue : UiState -> String -> String -> String
focusedDraftValue ui key serverVal =
    case ui.focusedInput of
        Just focused ->
            if focused.key == key then
                focused.raw

            else
                serverVal

        Nothing ->
            serverVal
