module State.UiState exposing
    ( FocusedInput
    , ItemMenuState(..)
    , ItemViewMode(..)
    , ModalNotice
    , QuickMoveOrigin
    , StashTab(..)
    , ThemeMode(..)
    , Toast
    , UiState
    , UnidentifyConfirmMode
    , ViewTab(..)
    , beginFocusInput
    , clearFocusInput
    , clampDropAnchor
    , clearQuickMoveOrigin
    , clearToast
    , closeItemMenu
    , closeItemEditorModal
    , closeMercNameDropdown
    , closeSkillDropdown
    , closeUnidentifyConfirm
    , containerLabel
    , focusedDraftValue
    , init
    , itemEditorSkillSearchQuery
    , openActionPalette
    , openContextMenu
    , openItemEditorModal
    , openUnidentifyConfirm
    , qualityLabel
    , resolveGridDropAnchor
    , resolveGridDropAnchorWithSub
    , selectItemEditorInjectStat
    , setContainerFilter
    , setGlobalItemViewMode
    , setHoverMousePos
    , setHoveredDropTarget
    , setHoveredDropTargetSub
    , setHoveredItem
    , setHoveredSkill
    , setItemEditorInjectParam
    , setItemEditorInjectValue
    , setItemEditorNotice
    , setItemEditorSearch
    , setItemEditorSkillSearch
    , setItemEditorSocketRuneCode
    , setMercNameSearch
    , setPaperdollItemViewMode
    , setQuickMoveOrigin
    , setSelectedItem
    , setShopCategoryFilter
    , setShopPage
    , setShopQualityTab
    , setSkillTreeTab
    , setStashTab
    , setStatusBanner
    , setToast
    , setView
    , toggleCombatLab
    , toggleItemEditorAffixApplyEffects
    , toggleMercNameDropdown
    , toggleSkillDropdown
    , toggleTheme
    , updateFocusInput
    )

import Domain.SpatialPlacement as Spatial exposing (DropTarget, QuickMoveOrigin, SubCellOffset)
import Generated.Protocol exposing (ActionRejection, AllowedMoveTargetView, ContainerKind(..), ItemQualityKind(..), RejectionCode(..), SuggestedRecovery(..))
import State.ItemForge as ItemForge exposing (ItemForgeState)
import State.Progression as Progression exposing (ProgressionState)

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


type ItemViewMode
    = ItemViewVectors
    | ItemViewText


type alias UnidentifyConfirmMode =
    ItemForge.UnidentifyConfirmMode


type alias ModalNotice =
    ItemForge.ModalNotice


type StashTab
    = PersonalStash
    | SharedStash Int


type alias FocusedInput =
    { key : String
    , raw : String
    }


type ItemMenuState
    = NoItemMenu
    | ActionPaletteMenu { itemIndex : Int, x : Int, y : Int }
    | ContextItemMenu { itemIndex : Int, x : Int, y : Int }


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
    , selectedContainerFilter : Maybe ContainerKind
    , selectedItemIndex : Maybe Int
    , hoveredItemIndex : Maybe Int
    , hoverMousePos : Maybe { x : Int, y : Int, vw : Int, vh : Int }
    , hoveredDropTarget : Maybe { container : ContainerKind, x : Int, y : Int }
    , hoveredDropSub : ( Int, Int )
    , quickMoveOrigin : Maybe QuickMoveOrigin
    , statusBanner : Maybe String
    , toast : Maybe Toast
    , focusedInput : Maybe FocusedInput
    , combatLabOpen : Bool
    , skillTreeTab : String
    , hoveredSkillId : Maybe Int
    , shopQualityTab : ItemQualityKind
    , shopCategoryFilter : String
    , shopPage : Int
    , itemMenu : ItemMenuState
    , forge : ItemForgeState
    , itemViewMode : ItemViewMode
    , paperdollViewMode : ItemViewMode
    , paperdollViewOverride : Bool
    , mercNameSearch : String
    , mercNameDropdownOpen : Bool
    }


init : UiState
init =
    { activeView = ViewB
    , theme = Dark
    , activeStashTab = PersonalStash
    , progression = Progression.init
    , selectedContainerFilter = Nothing
    , selectedItemIndex = Nothing
    , hoveredItemIndex = Nothing
    , hoverMousePos = Nothing
    , hoveredDropTarget = Nothing
    , hoveredDropSub = ( 1, 1 )
    , quickMoveOrigin = Nothing
    , statusBanner = Nothing
    , toast = Nothing
    , focusedInput = Nothing
    , combatLabOpen = False
    , skillTreeTab = "tree0"
    , hoveredSkillId = Nothing
    , shopQualityTab = QualityUnique
    , shopCategoryFilter = "all"
    , shopPage = 0
    , itemMenu = NoItemMenu
    , forge = ItemForge.init
    , itemViewMode = ItemViewVectors
    , paperdollViewMode = ItemViewVectors
    , paperdollViewOverride = False
    , mercNameSearch = ""
    , mercNameDropdownOpen = False
    }


setView : ViewTab -> UiState -> UiState
setView tab ui =
    { ui | activeView = tab, hoveredItemIndex = Nothing, hoveredSkillId = Nothing, hoverMousePos = Nothing, hoveredDropTarget = Nothing, hoveredDropSub = ( 1, 1 ), quickMoveOrigin = Nothing, itemMenu = NoItemMenu }


openActionPalette : Int -> Int -> Int -> UiState -> UiState
openActionPalette idx x y ui =
    { ui | selectedItemIndex = Just idx, itemMenu = ActionPaletteMenu { itemIndex = idx, x = x, y = y } }


openContextMenu : Int -> Int -> Int -> UiState -> UiState
openContextMenu idx x y ui =
    { ui | selectedItemIndex = Just idx, itemMenu = ContextItemMenu { itemIndex = idx, x = x, y = y } }


closeItemMenu : UiState -> UiState
closeItemMenu ui =
    { ui | itemMenu = NoItemMenu }


openItemEditorModal : Int -> UiState -> UiState
openItemEditorModal idx ui =
    { ui
        | selectedItemIndex = Just idx
        , itemMenu = NoItemMenu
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


setGlobalItemViewMode : ItemViewMode -> UiState -> UiState
setGlobalItemViewMode mode ui =
    { ui
        | itemViewMode = mode
        , paperdollViewMode = mode
        , paperdollViewOverride = False
    }


setPaperdollItemViewMode : ItemViewMode -> UiState -> UiState
setPaperdollItemViewMode mode ui =
    { ui
        | paperdollViewMode = mode
        , paperdollViewOverride = True
    }


setContainerFilter : Maybe ContainerKind -> UiState -> UiState
setContainerFilter filterKey ui =
    { ui | selectedContainerFilter = filterKey }


setSelectedItem : Maybe Int -> UiState -> UiState
setSelectedItem maybeIdx ui =
    { ui | selectedItemIndex = maybeIdx }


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


setStashTab : StashTab -> UiState -> UiState
setStashTab tab ui =
    { ui | activeStashTab = tab }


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
    { ui | shopQualityTab = tab, shopCategoryFilter = "all", shopPage = 0 }


setShopCategoryFilter : String -> UiState -> UiState
setShopCategoryFilter cat ui =
    { ui | shopCategoryFilter = cat, shopPage = 0 }


setShopPage : Int -> UiState -> UiState
setShopPage page ui =
    { ui | shopPage = max 0 page }


type alias QuickMoveOrigin =
    Spatial.QuickMoveOrigin


setQuickMoveOrigin : QuickMoveOrigin -> UiState -> UiState
setQuickMoveOrigin origin ui =
    { ui | quickMoveOrigin = Just origin }


clearQuickMoveOrigin : UiState -> UiState
clearQuickMoveOrigin ui =
    { ui | quickMoveOrigin = Nothing }


setHoveredItem : Maybe Int -> UiState -> UiState
setHoveredItem maybeIdx ui =
    { ui
        | hoveredItemIndex = maybeIdx
        , quickMoveOrigin = Spatial.preserveQuickMoveOriginOnHover maybeIdx ui.quickMoveOrigin
        , hoverMousePos =
            case maybeIdx of
                Nothing ->
                    Nothing

                Just _ ->
                    ui.hoverMousePos
    }


setHoverMousePos : Int -> Int -> Int -> Int -> UiState -> UiState
setHoverMousePos x y vw vh ui =
    { ui | hoverMousePos = Just { x = x, y = y, vw = vw, vh = vh } }


setHoveredDropTarget : Maybe DropTarget -> UiState -> UiState
setHoveredDropTarget target ui =
    setHoveredDropTargetSub target ( 1, 1 ) ui


setHoveredDropTargetSub : Maybe DropTarget -> SubCellOffset -> UiState -> UiState
setHoveredDropTargetSub target sub ui =
    { ui
        | hoveredDropTarget = target
        , hoveredDropSub = sub
        , quickMoveOrigin = Spatial.preserveQuickMoveOriginOnTarget target ui.quickMoveOrigin
    }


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
