module Component.ContainersPanel exposing (view)

import Component.Containers.ForgeModal exposing (viewItemEditorModal)
import Component.Containers.Shared exposing (..)
import Component.Containers.ShopAndMenus exposing (stashTabBtn, viewItemMenuOverlay, viewShopBody)
import Domain.I18n as I18n exposing (DisplayLanguageMode, UiKey(..))
import Generated.Protocol exposing (AdvancedStashSlotView, CharacterStatsView, ContainerCountsView, ContainerKind(..), ItemCardView, ItemQualityKind(..), MercSummaryView, PackedSkillSpecView, ParamCatalogView, ParamOptionView, SessionView, SetBonusView, SharedStashTabView, SharedStashView, ShopCatalogItemView, SocketedItemView, StatCatalogEntryView, StatParamKind(..))
import Html exposing (Html, button, div, h2, h3, img, input, li, option, section, select, span, text, ul)
import Html.Attributes exposing (alt, attribute, checked, class, classList, disabled, id, placeholder, readonly, selected, src, style, title, type_, value)
import Html.Events exposing (custom, on, onBlur, onClick, onFocus, onInput, onMouseEnter, onMouseLeave)
import Json.Decode as Decode
import State.ItemForge as ForgeState
import State.Spatial as SpatialState exposing (ItemMenuState(..), ItemViewMode(..))
import State.UiState as UiState exposing (StashTab(..), UiState)
import Update exposing (Msg(..))


view : UiState -> SessionView -> Html Msg
view ui session =
    let
        stashItems =
            List.filter (\it -> it.container == Stash) session.items

        inventoryItems =
            List.filter (\it -> it.container == Inventory) session.items

        cubeItems =
            List.filter (\it -> it.container == Cube) session.items

        beltItems =
            List.filter (\it -> it.container == Belt) session.items

        equippedItems =
            List.filter (\it -> it.container == Equipment) session.items

        tempInventoryItems =
            List.filter (\it -> it.container == TempInventory) session.items

        selectedMoveItem =
            findHeldItem session
    in
    let
        isHolding =
            selectedMoveItem /= Nothing

        trackMouse =
            (SpatialState.hoveredItemIndex ui.spatial) /= Nothing
                || ui.hoveredShopOfferId /= Nothing
                || ui.hoveredSharedStashItem /= Nothing
                || ui.hoveredSharedAdvancedCode /= Nothing
                || isHolding
    in
    div
        ([ classList
            [ ( "viewa-layout", True )
            , ( "is-holding-item", isHolding )
            ]
         , attribute "data-testid" "view-a-containers"
         ]
            ++ (if trackMouse then
                    [ on "mousemove"
                        (Decode.map4
                            (\cx cy maybeVw maybeVh ->
                                MoveTooltipHover
                                    (round cx)
                                    (round cy)
                                    (round (Maybe.withDefault 1440 maybeVw))
                                    (round (Maybe.withDefault 900 maybeVh))
                            )
                            (Decode.field "clientX" Decode.float)
                            (Decode.field "clientY" Decode.float)
                            (Decode.maybe (Decode.at [ "view", "innerWidth" ] Decode.float))
                            (Decode.maybe (Decode.at [ "view", "innerHeight" ] Decode.float))
                        )
                    ]

                else
                    []
               )
            ++ (if isHolding then
                    [ custom "contextmenu"
                        (Decode.succeed
                            { message = SelectItem Nothing
                            , stopPropagation = True
                            , preventDefault = True
                            }
                        )
                    ]

                else
                    []
               )
            ++ (if not isHolding && not (ForgeState.isOpen ui.forge) then
                    [ onClick CloseItemMenu ]

                else
                    []
               )
        )
        [ viewMoveModeBar ui.languageMode selectedMoveItem session.beltMoveRestrictedReason
        , div [ class "studio-grid" ]
            [ viewZone1LeftStack ui session stashItems cubeItems
            , viewZone2CenterStack ui session equippedItems tempInventoryItems
            , viewZone3RightStack ui session inventoryItems cubeItems beltItems
            ]
        , viewHeldItemGhost ui.languageMode (SpatialState.globalViewMode ui.spatial) selectedMoveItem (SpatialState.hoverMousePos ui.spatial)
        , if isHolding || (SpatialState.itemMenu ui.spatial) /= NoItemMenu then
            text ""

          else
            let
                allPlayerItems =
                    session.items ++ session.tempItems ++ session.mercItems ++ session.mercReplacedItems

                sharedNormalTabs =
                    session.sharedStash |> Maybe.map .normalTabs |> Maybe.withDefault []

                sharedNormalItems =
                    List.concatMap .items sharedNormalTabs

                sharedAdvancedSlots =
                    session.sharedStash |> Maybe.map .advancedSlots |> Maybe.withDefault []
            in
            div []
                [ viewHoverTooltip ui.languageMode (SpatialState.hoveredItemIndex ui.spatial) (SpatialState.hoverMousePos ui.spatial) (allPlayerItems ++ sharedNormalItems)
                , viewSharedStashHoverTooltip ui.languageMode ui.hoveredSharedStashItem (SpatialState.hoverMousePos ui.spatial) allPlayerItems sharedNormalTabs
                , viewAdvancedStashHoverTooltip ui.languageMode ui.hoveredSharedAdvancedCode (SpatialState.hoverMousePos ui.spatial) sharedAdvancedSlots
                , viewShopHoverTooltip ui.languageMode ui.hoveredShopOfferId (SpatialState.hoverMousePos ui.spatial) session.shopRolledItems session.shopCatalog
                ]
        , viewItemMenuOverlay ui session
        , viewItemEditorModal ui session
        ]




viewMoveModeBar : DisplayLanguageMode -> Maybe ItemCardView -> Maybe String -> Html Msg
viewMoveModeBar langMode maybeSelected beltRestrictedReason =
    case maybeSelected of
        Nothing ->
            div [ class "move-mode-bar is-idle", attribute "data-testid" "move-mode-bar" ]
                [ div [ class "move-mode-meta" ]
                    [ span [ class "meta-line" ]
                        [ text "Ready · Click any item to pick up, or click a slot to place / swap" ]
                    ]
                ]

        Just sel ->
            div [ class "move-mode-bar", attribute "data-testid" "move-mode-bar" ]
                [ div [ class "move-mode-meta" ]
                    [ Html.strong []
                        [ text "Holding: "
                        , I18n.renderPair langMode ("item:" ++ sel.code) sel.nameEn sel.nameKo
                        ]
                    , span [ class "meta-line" ]
                        [ text
                            ("("
                                ++ String.fromInt sel.width
                                ++ "x"
                                ++ String.fromInt sel.height
                                ++ ") · Click any slot to drop (Rust validates; Right-click to cancel)"
                            )
                        ]
                    , case beltRestrictedReason of
                        Just _ ->
                            span [ class "move-mode-restricted-pill", attribute "data-testid" "belt-restricted-pill" ]
                                [ text "Belt restricted (consumables only)" ]

                        Nothing ->
                            text ""
                    ]
                , div [ class "row-actions" ]
                    [ button [ class "btn-ghost", attribute "data-testid" "cancel-move-btn", onClick (SelectItem Nothing) ]
                        [ text "Cancel" ]
                    ]
                ]


viewZone1LeftStack : UiState -> SessionView -> List ItemCardView -> List ItemCardView -> Html Msg
viewZone1LeftStack ui session stashItems cubeItems =
    let
        isHolding =
            session.selectedMoveItemIndex /= Nothing

        isShopDropHovered =
            case (SpatialState.hoveredDropTarget ui.spatial) of
                Just t ->
                    t.container == Shop

                Nothing ->
                    False

        isSharedLoaded =
            session.sharedStash /= Nothing

        isSharedTabActive =
            case ui.activeStashTab of
                SharedStash _ ->
                    True

                _ ->
                    False

        mainTabs =
            [ stashTabBtn ui.activeStashTab PersonalStash "Personal" False
            , stashTabBtn
                (if isSharedTabActive then
                    SharedStash ui.sharedPageIndex

                 else
                    ui.activeStashTab
                )
                (SharedStash ui.sharedPageIndex)
                "Shared"
                (not isSharedLoaded)
            , stashTabBtn ui.activeStashTab SharedGems "Gems" (not isSharedLoaded)
            , stashTabBtn ui.activeStashTab SharedMaterials "Materials" (not isSharedLoaded)
            , stashTabBtn ui.activeStashTab SharedRunes "Runes" (not isSharedLoaded)
            ]

        isAdvancedTabActive =
            case ( ui.activeStashTab, session.sharedStash ) of
                ( SharedGems, Just _ ) ->
                    True

                ( SharedMaterials, Just _ ) ->
                    True

                ( SharedRunes, Just _ ) ->
                    True

                _ ->
                    False
    in
    div [ class "studio-col1-stack" ]
        [ section [ class "glass-panel zone1-stash-panel" ]
            [ div [ class "panel-header" ]
                [ div [ class "panel-title" ] [ I18n.uiHtml ui.languageMode UiStashZone1 ]
                , div [ class "stash-tabs", attribute "data-testid" "zone1-stash-tabs" ]
                    mainTabs
                ]
            , case session.sharedStash of
                Just stash ->
                    viewSharedStashStatusBar stash

                Nothing ->
                    text ""
            , viewZone1StashBody ui session stashItems cubeItems
            , if isAdvancedTabActive then
                text ""

              else
                div [ class "zone1-cube-dock", attribute "data-testid" "zone1-synced-cube" ]
                    [ div [ class "zone1-cube-header" ]
                        [ span [ class "zone1-cube-title" ]
                            [ text ("Horadric Cube (3x4) · Synced (" ++ String.fromInt (List.length cubeItems) ++ ")") ]
                        , button
                            [ class "btn-ghost btn-xs"
                            , attribute "data-testid" "toggle-zone1-cube"
                            , onClick ToggleZone1Cube
                            ]
                            [ text
                                (if ui.zone1CubeOpen then
                                    "Hide"

                                 else
                                    "Show"
                                )
                            ]
                        ]
                    , if ui.zone1CubeOpen then
                        viewSpatialGrid Cube 3 4 "grid-3x4" ui session cubeItems

                      else
                        text ""
                    ]
            ]
        , section [ class "glass-panel zone1-shop-panel", attribute "data-testid" "item-shop-preview" ]
            [ div [ class "panel-header" ]
                [ div [ class "panel-title" ] [ I18n.uiHtml ui.languageMode UiItemShop ]
                , span [ class "shop-live-pill" ] [ text "Live Spawn · Click to Add" ]
                ]
            , viewShopBody ui session isHolding isShopDropHovered
            ]
        ]


viewSharedStashStatusBar : SharedStashView -> Html Msg
viewSharedStashStatusBar stash =
    div [ class "shared-stash-bar", attribute "data-testid" "shared-stash-bar" ]
        [ case stash.nonStandardWarning of
            Just warnMsg ->
                div [ class "shared-stash-warning", attribute "data-testid" "shared-stash-nonstandard-warning" ]
                    [ text ("⚠ " ++ warnMsg) ]

            Nothing ->
                text ""
        , div [ class "shared-stash-file-row" ]
            [ span [ class "shared-stash-file-pill", title (Maybe.withDefault stash.sourceLabel stash.sourcePath) ]
                [ text
                    (stash.sourceLabel
                        ++ (if stash.dirty then
                                " *"

                            else
                                ""
                           )
                    )
                ]
            , div [ class "shared-stash-file-actions" ]
                [ button [ class "btn-ghost btn-xs", onClick (OpenSharedStashConnectModal Nothing) ] [ text "Switch .d2i" ]
                , button [ class "btn-ghost btn-xs", disabled (not stash.dirty), onClick ClickSaveSharedStash ] [ text "Save .d2i" ]
                , button [ class "btn-ghost btn-xs", attribute "data-testid" "shared-stash-save-as-btn", onClick ClickSaveAsSharedStash ] [ text "Save As..." ]
                , button [ class "btn-ghost btn-xs", onClick ClickUnloadSharedStash ] [ text "Unload" ]
                ]
            ]
        ]


viewZone1StashBody : UiState -> SessionView -> List ItemCardView -> List ItemCardView -> Html Msg
viewZone1StashBody ui session stashItems cubeItems =
    case ( ui.activeStashTab, session.sharedStash ) of
        ( PersonalStash, _ ) ->
            div []
                [ div [ class "stash-meta-bar" ]
                    [ span [] [ I18n.uiHtml ui.languageMode UiPersonalStash ]
                    , viewGoldInlineEditor ui "gold_stash" "Gold" session.stats.goldStash session.schema.goldStashMax "viewa-input-gold-stash"
                    ]
                , viewSpatialGrid Stash 10 10 "grid-10x10" ui session stashItems
                ]

        ( SharedStash tabNum, Just stash ) ->
            let
                totalPages =
                    max 1 (List.length stash.normalTabs)

                clampedPage =
                    clamp 1 totalPages tabNum

                maybeTab =
                    stash.normalTabs
                        |> List.drop (clampedPage - 1)
                        |> List.head
            in
            case maybeTab of
                Just tab ->
                    div []
                        [ div [ class "stash-meta-bar" ]
                            [ span [] [ text (tab.label ++ " (10 x 10)") ]
                            , span [ class "pill" ] [ text ("Tab Gold: " ++ String.fromInt tab.gold) ]
                            ]
                        , viewSharedNormalGrid ui session tab
                        , div [ class "shared-pager-bar", attribute "data-testid" "shared-pager-bar" ]
                            [ button
                                [ class "btn-ghost btn-xs"
                                , attribute "data-testid" "shared-page-prev"
                                , disabled (clampedPage <= 1)
                                , onClick (SetSharedPageIndex (clampedPage - 1))
                                ]
                                [ text "<" ]
                            , span [ class "shared-pager-label", attribute "data-testid" "shared-page-label" ]
                                [ text ("Page " ++ String.fromInt clampedPage ++ "/" ++ String.fromInt totalPages) ]
                            , button
                                [ class "btn-ghost btn-xs"
                                , attribute "data-testid" "shared-page-next"
                                , disabled (clampedPage >= totalPages)
                                , onClick (SetSharedPageIndex (clampedPage + 1))
                                ]
                                [ text ">" ]
                            , span [ class "shared-unified-gold" ]
                                [ text ("Shared Gold: " ++ String.fromInt stash.totalGold ++ " / 12,500,000") ]
                            ]
                        ]

                Nothing ->
                    div [ class "empty-state" ] [ text "Shared tab not available in this .d2i file." ]

        ( SharedGems, Just stash ) ->
            viewRotwGemsTab ui session stash.advancedSlots cubeItems

        ( SharedMaterials, Just stash ) ->
            viewRotwMaterialsTab ui session stash.advancedSlots cubeItems

        ( SharedRunes, Just stash ) ->
            viewRotwRunesTab ui session stash.advancedSlots cubeItems

        ( _, Nothing ) ->
            div []
                [ div [ class "stash-meta-bar" ]
                    [ span [] [ I18n.uiHtml ui.languageMode UiPersonalStash ]
                    , viewGoldInlineEditor ui "gold_stash" "Gold" session.stats.goldStash session.schema.goldStashMax "viewa-input-gold-stash"
                    ]
                , viewSpatialGrid Stash 10 10 "grid-10x10" ui session stashItems
                ]


sharedContainerKind : Int -> ContainerKind
sharedContainerKind pageIdx =
    case pageIdx of
        0 ->
            SharedStash1

        1 ->
            SharedStash2

        2 ->
            SharedStash3

        3 ->
            SharedStash4

        _ ->
            SharedStash5


viewSharedNormalGrid : UiState -> SessionView -> SharedStashTabView -> Html Msg
viewSharedNormalGrid ui session tab =
    div [ attribute "data-testid" ("shared-tab-grid-" ++ String.fromInt tab.pageIndex) ]
        [ viewSpatialGrid (sharedContainerKind tab.pageIndex) 10 10 "grid-10x10" ui session tab.items
        ]


viewEmbeddedCubePanel : UiState -> SessionView -> List ItemCardView -> Html Msg
viewEmbeddedCubePanel ui session cubeItems =
    div [ class "rotw-embedded-cube", attribute "data-testid" "zone1-synced-cube" ]
        [ div [ class "rotw-embedded-cube-label" ]
            [ text ("Horadric Cube (3x4) · Synced (" ++ String.fromInt (List.length cubeItems) ++ ")") ]
        , viewSpatialGrid Cube 3 4 "grid-3x4" ui session cubeItems
        ]


viewRotwSlotCell : AdvancedStashSlotView -> Html Msg
viewRotwSlotCell slot =
    let
        isEmpty =
            not slot.present || slot.quantity <= 0

        gridStyle =
            if slot.col > 0 && slot.row > 0 then
                [ style "grid-column" (String.fromInt slot.col)
                , style "grid-row" (String.fromInt slot.row ++ " / span " ++ String.fromInt (max 1 slot.height))
                ]

            else
                []

        shortLabel =
            if slot.category == "runes" then
                slot.name |> String.replace " Rune" ""

            else
                slot.code
    in
    div
        ([ classList
            [ ( "rotw-slot-cell", True )
            , ( "is-empty", isEmpty )
            , ( "is-tall", slot.height > 1 )
            ]
         , attribute "data-code" slot.code
         , onMouseEnter (HoverSharedAdvancedSlot (Just slot.code))
         , onMouseLeave (HoverSharedAdvancedSlot Nothing)
         ]
            ++ gridStyle
        )
        [ div [ class "rotw-slot-sprite-wrap" ]
            [ case slot.imageUrl of
                Just url ->
                    img [ class "item-sprite rotw-slot-img", src url, alt slot.name ] []

                Nothing ->
                    span [ class "item-code-fallback" ] [ text shortLabel ]
            ]
        , span [ class "rotw-slot-badge" ] [ text (String.fromInt slot.quantity) ]
        , if slot.present then
            div [ class "rotw-split-overlay" ]
                [ button
                    [ type_ "button"
                    , class "rotw-half-zone rotw-half-left"
                    , attribute "data-testid" ("rotw-dec-" ++ slot.code)
                    , title "Decrease quantity (-1)"
                    , disabled (slot.quantity <= 0)
                    , onClick (AdjustSharedAdvancedQty slot.code (slot.quantity - 1))
                    ]
                    [ span [ class "rotw-zone-glyph" ] [ text "-" ] ]
                , button
                    [ type_ "button"
                    , class "rotw-half-zone rotw-half-right"
                    , attribute "data-testid" ("rotw-inc-" ++ slot.code)
                    , title "Increase quantity (+1)"
                    , disabled (slot.quantity >= 99)
                    , onClick (AdjustSharedAdvancedQty slot.code (slot.quantity + 1))
                    ]
                    [ span [ class "rotw-zone-glyph" ] [ text "+" ] ]
                ]

          else
            text ""
        ]


viewRotwGemsTab : UiState -> SessionView -> List AdvancedStashSlotView -> List ItemCardView -> Html Msg
viewRotwGemsTab ui session slots cubeItems =
    let
        gemSlots =
            List.filter (\s -> s.category == "gems") slots
    in
    div [ class "rotw-tab-body", attribute "data-testid" "advanced-stash-gems" ]
        [ div [ class "stash-meta-bar" ]
            [ span [] [ text "Gems (7 × 5 · Diamond · Emerald · Ruby · Topaz · Amethyst · Sapphire · Skull)" ]
            , span [ class "pill" ] [ text (String.fromInt (List.length gemSlots) ++ " slots") ]
            ]
        , div [ class "rotw-gems-grid" ] (List.map viewRotwSlotCell gemSlots)
        , div [ class "rotw-cube-below" ] [ viewEmbeddedCubePanel ui session cubeItems ]
        ]


viewRotwMaterialsTab : UiState -> SessionView -> List AdvancedStashSlotView -> List ItemCardView -> Html Msg
viewRotwMaterialsTab ui session slots cubeItems =
    let
        matSlots =
            List.filter (\s -> s.category == "materials") slots

        leftSlots =
            List.filter (\s -> s.group == "left") matSlots

        rightSlots =
            List.filter (\s -> s.group == "right") matSlots

        extraSlots =
            List.filter (\s -> s.group == "extra") matSlots
    in
    div [ class "rotw-tab-body", attribute "data-testid" "advanced-stash-materials" ]
        [ div [ class "stash-meta-bar" ]
            [ span [] [ text "Materials (Keys · Organs · Potions | Statues · Shards · Essences)" ]
            , span [ class "pill" ] [ text (String.fromInt (List.length matSlots) ++ " slots") ]
            ]
        , div [ class "rotw-materials-layout" ]
            [ div [ class "rotw-materials-left" ] (List.map viewRotwSlotCell leftSlots)
            , div [ class "rotw-materials-right" ] (List.map viewRotwSlotCell rightSlots)
            ]
        , if List.isEmpty extraSlots then
            text ""

          else
            div [ class "rotw-materials-extra" ] (List.map viewRotwSlotCell extraSlots)
        , div [ class "rotw-cube-below" ] [ viewEmbeddedCubePanel ui session cubeItems ]
        ]


viewRotwRunesTab : UiState -> SessionView -> List AdvancedStashSlotView -> List ItemCardView -> Html Msg
viewRotwRunesTab ui session slots cubeItems =
    let
        runeSlots =
            List.filter (\s -> s.category == "runes") slots
    in
    div [ class "rotw-tab-body", attribute "data-testid" "advanced-stash-runes" ]
        [ div [ class "stash-meta-bar" ]
            [ span [] [ text "Runes (9 × 5 · El #1 – Zod #33 · Cube Center)" ]
            , span [ class "pill" ] [ text (String.fromInt (List.length runeSlots) ++ " slots") ]
            ]
        , div [ class "rotw-runes-grid" ]
            (List.map viewRotwSlotCell runeSlots
                ++ [ div [ class "rotw-runes-cube-center" ]
                        [ viewEmbeddedCubePanel ui session cubeItems ]
                   ]
            )
        ]




viewZone2CenterStack : UiState -> SessionView -> List ItemCardView -> List ItemCardView -> Html Msg
viewZone2CenterStack ui session equippedItems tempInventoryItems =
    let
        allTempCount =
            List.length tempInventoryItems + List.length session.tempItems

        tempGridView =
            if List.isEmpty tempInventoryItems && not (List.isEmpty session.tempItems) then
                viewTempSpatialGrid ui.languageMode (SpatialState.globalViewMode ui.spatial) (SpatialState.selectedItemIndex ui.spatial) session.tempItems

            else
                viewSpatialGrid TempInventory 9 4 "grid-9x4" ui session tempInventoryItems
    in
    div [ class "studio-col2-stack" ]
        [ section [ class "glass-panel zone2-paperdoll-panel", attribute "data-testid" "paperdoll-panel" ]
            [ div [ class "panel-header" ]
                [ div [ class "panel-title" ] [ text "Equipped Gear (Zone 2)" ]
                , span [ class "preview-only-pill" ] [ text (String.fromInt (List.length equippedItems) ++ " equipped") ]
                ]
            , viewPaperdollGrid ui session equippedItems
            , viewGearSummaryBar session.stats session.containerCounts
            ]
        , section [ class "glass-panel zone2-temp-inv-panel", attribute "data-testid" "temp-inventory-panel" ]
            [ div [ class "panel-header" ]
                [ div [ class "panel-title" ]
                    [ text "Temp Inventory (9x4)"
                    , span [ class "temp-inv-badge", attribute "data-testid" "temp-capacity-badge" ]
                        [ text (String.fromInt allTempCount ++ " / 36 slots occupied") ]
                    ]
                , button
                    [ class "btn-danger-ghost"
                    , attribute "data-testid" "clear-temp-btn"
                    , disabled (allTempCount == 0)
                    , onClick ClearTempInventory
                    ]
                    [ text "Clear" ]
                ]
            , div [ class "temp-inv-meta-bar" ]
                [ span [] [ text "Drop staging area (9x4). Move items individually or Clear." ] ]
            , tempGridView
            ]
        ]


viewPaperdollGrid : UiState -> SessionView -> List ItemCardView -> Html Msg
viewPaperdollGrid ui session equippedItems =
    let
        slotCard =
            paperdollSlot ui session equippedItems
    in
    div
        ([ class "paperdoll-layout" ]
            ++ (if session.selectedMoveItemIndex /= Nothing then
                    [ onMouseLeave (HoverDropTarget Nothing) ]

                else
                    []
               )
        )
        [ div
            [ class "doll-slot"
            , style "grid-column" "1 / span 2"
            , style "grid-row" "1 / span 2"
            , style "padding" "0"
            ]
            [ button
                [ classList
                    [ ( "doll-swap-btn", True )
                    , ( "is-swap-active", session.activeWeaponSet == 2 )
                    ]
                , attribute "data-testid" "weapon-swap-preview-btn"
                , onClick ClickToggleWeaponSwap
                , title "Toggle Weapon Set I / II"
                ]
                [ text "Swap I / II"
                , span [ class "meta-line", attribute "data-testid" "active-weapon-set-label" ]
                    [ text
                        (if session.activeWeaponSet == 2 then
                            "Set II"

                         else
                            "Set I"
                        )
                    ]
                ]
            ]
        , slotCard Slot2x2 1 "3 / span 2" "1 / span 2" "Head (2x2)" [ "Head", "Helm" ]
        , div
            [ style "grid-column" "5 / span 2"
            , style "grid-row" "1 / span 1"
            ]
            [ div
                [ classList
                    [ ( "amulet-view-toggle", True )
                    , ( "is-synced-global", not (SpatialState.isPaperdollOverridden ui.spatial) )
                    ]
                , attribute "data-testid" "paperdoll-view-toggle"
                , attribute "role" "group"
                , attribute "aria-label" "Equipped gear item display mode"
                ]
                [ button
                    [ type_ "button"
                    , classList
                        [ ( "amulet-view-btn", True )
                        , ( "active", (SpatialState.isPaperdollOverridden ui.spatial) && (SpatialState.effectivePaperdollViewMode ui.spatial) == ItemViewVectors )
                        ]
                    , attribute "data-testid" "btn-doll-view-vectors"
                    , attribute "aria-pressed"
                        (if (SpatialState.isPaperdollOverridden ui.spatial) && (SpatialState.effectivePaperdollViewMode ui.spatial) == ItemViewVectors then
                            "true"

                         else
                            "false"
                        )
                    , title
                        (if (SpatialState.isPaperdollOverridden ui.spatial) then
                            "Equipped Gear only: pure SVG mode (local override active)"

                         else
                            "Synced with global mode · Click to override Equipped Gear to SVG mode"
                        )
                    , onClick (SetPaperdollItemViewMode ItemViewVectors)
                    ]
                    [ text "🎨 SVG" ]
                , button
                    [ type_ "button"
                    , classList
                        [ ( "amulet-view-btn", True )
                        , ( "active", (SpatialState.isPaperdollOverridden ui.spatial) && (SpatialState.effectivePaperdollViewMode ui.spatial) == ItemViewText )
                        ]
                    , attribute "data-testid" "btn-doll-view-text"
                    , attribute "aria-pressed"
                        (if (SpatialState.isPaperdollOverridden ui.spatial) && (SpatialState.effectivePaperdollViewMode ui.spatial) == ItemViewText then
                            "true"

                         else
                            "false"
                        )
                    , title
                        (if (SpatialState.isPaperdollOverridden ui.spatial) then
                            "Equipped Gear only: text mode (local override active)"

                         else
                            "Synced with global mode · Click to override Equipped Gear to text mode"
                        )
                    , onClick (SetPaperdollItemViewMode ItemViewText)
                    ]
                    [ text "📝 Text" ]
                ]
            ]
        , slotCard Slot1x1 2 "5 / span 1" "2 / span 1" "Amulet" [ "Amulet", "Neck" ]
        , if session.activeWeaponSet == 2 then
            slotCard Slot2x4 11 "1 / span 2" "3 / span 4" "Weapon II (2x4)" [ "Weapon1Swap" ]

          else
            slotCard Slot2x4 4 "1 / span 2" "3 / span 4" "Weapon (2x4)" [ "Weapon1", "Right Hand" ]
        , slotCard Slot2x4 3 "3 / span 2" "3 / span 4" "Armor (2x4)" [ "Armor", "Torso", "Body" ]
        , if session.activeWeaponSet == 2 then
            slotCard Slot2x4 12 "5 / span 2" "3 / span 4" "Off-Hand II (2x4)" [ "Weapon2Swap" ]

          else
            slotCard Slot2x4 5 "5 / span 2" "3 / span 4" "Off-Hand (2x4)" [ "Weapon2", "Left Hand", "Shield" ]
        , slotCard Slot2x2 10 "1 / span 2" "7 / span 2" "Gloves (2x2)" [ "Gloves", "Hands" ]
        , slotCard Slot2x1 8 "3 / span 2" "7 / span 1" "Belt (2x1)" [ "Belt", "Waist" ]
        , slotCard Slot1x1 6 "3 / span 1" "8 / span 1" "Ring 1" [ "Ring1", "Left Finger" ]
        , slotCard Slot1x1 7 "4 / span 1" "8 / span 1" "Ring 2" [ "Ring2", "Right Finger" ]
        , slotCard Slot2x2 9 "5 / span 2" "7 / span 2" "Boots (2x2)" [ "Boots", "Feet" ]
        ]


paperdollSlot : UiState -> SessionView -> List ItemCardView -> EquipSlotSize -> Int -> String -> String -> String -> List String -> Html Msg
paperdollSlot ui session items slotSize bodyLoc colSpec rowSpec emptyLabel acceptedLabels =
    let
        selectedIdx =
            (SpatialState.selectedItemIndex ui.spatial)

        moveActive =
            session.selectedMoveItemIndex /= Nothing

        isValidEquipTarget =
            moveActive
                && List.any
                    (\t -> t.container == Equipment && t.x == bodyLoc && t.y == 0)
                    session.allowedMoveTargets

        isHoveredEquipSlot =
            case (SpatialState.hoveredDropTarget ui.spatial) of
                Just target ->
                    target.container == Equipment && target.x == bodyLoc

                Nothing ->
                    False

        matched =
            items
                |> List.filter
                    (\it ->
                        case it.slotLabel of
                            Just lbl ->
                                List.member lbl acceptedLabels

                            Nothing ->
                                False
                    )
                |> List.head

        equipHoverAttrs =
            if moveActive then
                [ onMouseEnter (HoverDropTarget (Just { container = Equipment, x = bodyLoc, y = 0 })) ]

            else
                []
    in
    case matched of
        Nothing ->
            div
                ([ classList
                    [ ( "doll-slot", True )
                    , ( slotSizeClass slotSize, True )
                    , ( "footprint-valid", isHoveredEquipSlot && isValidEquipTarget )
                    , ( "footprint-invalid", moveActive && isHoveredEquipSlot && not isValidEquipTarget )
                    ]
                 , attribute "data-testid" ("equip-slot-" ++ String.fromInt bodyLoc)
                 , style "grid-column" colSpec
                 , style "grid-row" rowSpec
                 ]
                    ++ (if moveActive then
                            onClick (MoveSelectedItemTo Equipment bodyLoc 0) :: equipHoverAttrs

                        else
                            []
                       )
                )
                [ span [ class "doll-slot-tag" ] [ text emptyLabel ] ]

        Just item ->
            let
                isSelected =
                    selectedIdx == Just item.index

                isHeldSource =
                    session.selectedMoveItemIndex == Just item.index

                slotActionAttrs =
                    case session.selectedMoveItemIndex of
                        Just heldIdx ->
                            if heldIdx == item.index then
                                [ onClick (SelectItem Nothing) ]

                            else
                                [ onClick (MoveSelectedItemTo Equipment bodyLoc 0) ]

                        Nothing ->
                            itemMenuTriggerAttrs item.index
            in
            div
                ([ classList
                    [ ( "doll-slot", True )
                    , ( slotSizeClass slotSize, True )
                    , ( "filled", True )
                    , ( "pure-svg", (SpatialState.effectivePaperdollViewMode ui.spatial) == ItemViewVectors )
                    , ( "is-selected", isSelected )
                    , ( "is-held-source", isHeldSource )
                    , ( "footprint-valid", isHoveredEquipSlot && isValidEquipTarget )
                    , ( "footprint-invalid", moveActive && isHoveredEquipSlot && not isValidEquipTarget )
                    , ( qualityClass item.quality, True )
                    , ( "is-ethereal", item.isEthereal )
                    ]
                 , attribute "data-testid" ("equip-slot-" ++ String.fromInt bodyLoc)
                 , style "grid-column" colSpec
                 , style "grid-row" rowSpec
                 ]
                    ++ slotActionAttrs
                    ++ (if moveActive then
                            equipHoverAttrs

                        else
                            [ onMouseEnter (HoverItem (Just item.index))
                            , onMouseLeave (HoverItem Nothing)
                            ]
                       )
                )
                (span [ class "doll-slot-tag" ] [ text emptyLabel ] :: [ viewSizedEquipGraphic ui.languageMode (SpatialState.effectivePaperdollViewMode ui.spatial) slotSize 40 40 item ])


viewGearSummaryBar : CharacterStatsView -> ContainerCountsView -> Html Msg
viewGearSummaryBar stats counts =
    div [ class "gear-breakpoint-summary-bar", attribute "data-testid" "gear-breakpoint-bar" ]
        [ bpMetricCell "bp-fcr" "FCR" (String.fromInt stats.fcr ++ "%")
        , bpMetricCell "bp-fhr" "FHR" (String.fromInt stats.fhr ++ "%")
        , bpMetricCell "bp-frw" "FRW" (String.fromInt stats.frw ++ "%")
        , bpMetricCell "bp-ias" "IAS" (String.fromInt stats.ias ++ "%")
        , bpMetricCell "bp-mf" "MF" (String.fromInt stats.magicFind ++ "%")
        , bpMetricCell "bp-skills" "+Skills" ("+" ++ String.fromInt stats.allSkillsBonus)
        , summaryCell "Equip" counts.equipment
        , summaryCell "Inv" counts.inventory
        , summaryCell "Belt" counts.belt
        , summaryCell "Stash" counts.stash
        , summaryCell "Cube" counts.cube
        , summaryCell "Temp" counts.tempInventory
        ]


bpMetricCell : String -> String -> String -> Html Msg
bpMetricCell testIdStr label valStr =
    div [ class "bp-item bp-metric", attribute "data-testid" testIdStr ]
        [ span [ class "bp-label" ] [ text label ]
        , span [ class "bp-val" ] [ text valStr ]
        ]


summaryCell : String -> Int -> Html Msg
summaryCell label val =
    div [ class "bp-item" ]
        [ span [ class "bp-label" ] [ text label ]
        , span [ class "bp-val" ] [ text (String.fromInt val) ]
        ]


viewZone3RightStack :
    UiState
    -> SessionView
    -> List ItemCardView
    -> List ItemCardView
    -> List ItemCardView
    -> Html Msg
viewZone3RightStack ui session inventoryItems cubeItems beltItems =
    div [ class "studio-col3-stack" ]
        [ section [ class "glass-panel zone3-inventory-panel" ]
            [ div [ class "panel-header" ]
                [ div [ class "panel-title" ] [ text "Inventory (10 x 4)" ]
                , div [ class "inv-header-meta" ]
                    [ viewGoldInlineEditor ui "gold_character" "Gold" session.stats.goldInventory session.schema.goldCharacterMax "viewa-input-gold-inventory"
                    , span [ class "meta-line" ] [ text ("Items: " ++ String.fromInt (List.length inventoryItems)) ]
                    ]
                ]
            , viewSpatialGrid Inventory 10 4 "grid-10x4" ui session inventoryItems
            ]
        , section [ class "glass-panel zone3-utility-panel" ]
            [ div [ class "panel-header" ]
                [ div [ class "panel-title" ] [ text "Utility Dock" ]
                , span [ class "meta-line" ] [ text "Cube & Belt" ]
                ]
            , div [ class "utility-dock" ]
                [ div [ class "dock-card" ]
                    [ div [ class "dock-card-header" ] [ text "Horadric Cube (3x4)" ]
                    , viewSpatialGrid Cube 3 4 "grid-3x4" ui session cubeItems
                    ]
                , div [ class "dock-card" ]
                    [ div [ class "dock-card-header" ] [ text "Belt (4x4)" ]
                    , viewSpatialGrid Belt 4 4 "grid-4x4" ui session beltItems
                    ]
                ]
            ]
        , viewZone4MercenaryDualStage ui session
        ]


viewZone4MercenaryDualStage : UiState -> SessionView -> Html Msg
viewZone4MercenaryDualStage ui session =
    let
        merc =
            session.merc

        hasReplaced =
            merc.dismissed /= Nothing || not (List.isEmpty session.mercReplacedItems)

        hasReplacedItems =
            not (List.isEmpty session.mercReplacedItems)

        actToggleBtn actVal labelText tooltipText =
            let
                isActive =
                    merc.hired && merc.actIndex == actVal
            in
            button
                [ type_ "button"
                , classList
                    [ ( "seg-btn", True )
                    , ( "merc-act-toggle-btn", True )
                    , ( "is-active", isActive )
                    ]
                , attribute "data-testid" ("merc-station-act-" ++ String.fromInt actVal)
                , attribute "aria-pressed"
                    (if isActive then
                        "true"

                     else
                        "false"
                    )
                , title tooltipText
                , onClick (SelectMercAct actVal)
                ]
                [ text labelText ]
    in
    section [ class "glass-panel merc-dual-column", attribute "data-testid" "view-a-merc-panel" ]
        [ div [ class "panel-header" ]
            [ div [ class "panel-title" ] [ text "Mercenary Station (Zone 4)" ]
            , span [ class "merc-stage-badge badge-active-target" ] [ text "Interactive" ]
            ]
        , div [ class "merc-stages-horizontal" ]
            [ div [ class "merc-stage-card stage-active" ]
                [ div [ class "merc-stage-header" ]
                    [ span [ class "merc-stage-title" ] [ text "Active Mercenary" ]
                    , span [ class "merc-stage-badge badge-active-target" ] [ text "Active" ]
                    ]
                , div [ style "display" "flex", style "flex-direction" "column", style "gap" "4px" ]
                    [ div
                        [ class "merc-act-toggle-bar"
                        , attribute "data-testid" "merc-station-act-selector"
                        , attribute "role" "group"
                        , attribute "aria-label" "Mercenary Act"
                        ]
                        [ actToggleBtn 1 "A1 Rogue" "Act 1 Rogue · Bow"
                        , actToggleBtn 2 "A2 Desert" "Act 2 Desert Mercenary · Polearm / Spear"
                        , actToggleBtn 3 "A3 Iron Wolf" "Act 3 Iron Wolf · Sword & Shield"
                        , actToggleBtn 5 "A5 Barbarian" "Act 5 Barbarian · Sword"
                        ]
                    , div [ class "merc-stage-desc" ]
                        [ text
                            (if merc.hired then
                                let
                                    namePrefix =
                                        if String.isEmpty merc.name then
                                            ""

                                        else
                                            I18n.textOf (I18n.resolvePair ui.languageMode ("merc_name:" ++ String.fromInt merc.nameId) merc.name merc.nameKo) ++ " · "
                                in
                                namePrefix ++ "Lv " ++ String.fromInt merc.stats.level ++ " " ++ merc.className

                             else
                                "No mercenary hired — select an Act above to hire"
                            )
                        ]
                    ]
                , viewMercGridProportional ui session False session.mercItems
                ]
            , div
                [ classList
                    [ ( "merc-stage-card", True )
                    , ( "stage-dismissed", True )
                    , ( "has-items", hasReplacedItems )
                    ]
                , attribute "data-testid" "merc-replaced-stage"
                ]
                [ div [ class "merc-stage-header" ]
                    [ span [ class "merc-stage-title" ] [ text "Replaced Staging" ]
                    , div [ class "merc-stage-actions" ]
                        [ button
                            [ type_ "button"
                            , class "btn-restore-merc"
                            , attribute "data-testid" "btn-restore-merc"
                            , disabled (not hasReplaced)
                            , onClick RestoreReplacedMerc
                            ]
                            [ text "↩️ Restore" ]
                        , button
                            [ type_ "button"
                            , class "btn-restore-merc"
                            , attribute "data-testid" "btn-reclaim-merc"
                            , disabled (not hasReplaced)
                            , onClick (ClearReplacedMerc True)
                            ]
                            [ text "📦 Reclaim" ]
                        , button
                            [ type_ "button"
                            , class "btn-delete-merc"
                            , attribute "data-testid" "btn-delete-merc"
                            , disabled (not hasReplaced)
                            , onClick (ClearReplacedMerc False)
                            ]
                            [ text "🗑️ Discard" ]
                        ]
                    ]
                , div [ class "merc-stage-desc" ]
                    [ text
                        (case merc.dismissed of
                            Just oldMerc ->
                                "Prev: Lv "
                                    ++ String.fromInt oldMerc.level
                                    ++ " "
                                    ++ oldMerc.className
                                    ++ " · Remaining gear: "
                                    ++ String.fromInt (List.length session.mercReplacedItems)

                            Nothing ->
                                "When switching mercenary Acts, previous gear moves here for recovery."
                        )
                    ]
                , if hasReplacedItems then
                    div [ class "merc-discard-warning" ]
                        [ text "⚠️ Unreclaimed gear in Replaced Staging! Move to storage, restore, or clear before .d2s export." ]

                  else
                    text ""
                , viewMercGridProportional ui session True session.mercReplacedItems
                ]
            ]
        ]


viewMercGridProportional : UiState -> SessionView -> Bool -> List ItemCardView -> Html Msg
viewMercGridProportional ui session isReplaced items =
    let
        isHolding =
            session.selectedMoveItemIndex /= Nothing

        targetContainer =
            if isReplaced then
                MercReplaced

            else
                MercEquipment

        mercSlot slotSize bodyLoc colSpec rowSpec emptyLabel acceptedLabels =
            let
                matched =
                    items
                        |> List.filter
                            (\it ->
                                it.x == bodyLoc
                                    || (case it.slotLabel of
                                            Just lbl ->
                                                List.member lbl acceptedLabels

                                            Nothing ->
                                                False
                                       )
                            )
                        |> List.head

                isAllowedTarget =
                    List.any
                        (\t -> t.container == targetContainer && t.x == bodyLoc && t.y == 0)
                        session.allowedMoveTargets

                isHovered =
                    case (SpatialState.hoveredDropTarget ui.spatial) of
                        Just tgt ->
                            tgt.container == targetContainer && tgt.x == bodyLoc && tgt.y == 0

                        Nothing ->
                            False
            in
            case matched of
                Nothing ->
                    div
                        ([ classList
                            [ ( "merc-slot", True )
                            , ( slotSizeClass slotSize, True )
                            , ( "footprint-valid", isHolding && isAllowedTarget )
                            , ( "footprint-invalid", isHolding && not isAllowedTarget && isHovered )
                            ]
                         , style "grid-column" colSpec
                         , style "grid-row" rowSpec
                         , attribute "data-testid" ((if isReplaced then "merc-replaced-slot-" else "merc-slot-") ++ String.fromInt bodyLoc)
                         ]
                            ++ (if isHolding then
                                    [ onClick (MoveSelectedItemTo targetContainer bodyLoc 0)
                                    , onMouseEnter (HoverDropTarget (Just { container = targetContainer, x = bodyLoc, y = 0 }))
                                    ]

                                else
                                    []
                               )
                        )
                        [ span [ class "doll-slot-tag" ] [ text emptyLabel ] ]

                Just item ->
                    let
                        isSelected =
                            session.selectedMoveItemIndex == Just item.index

                        filledActionAttrs =
                            if isHolding then
                                if isSelected then
                                    [ onClick (SelectItem Nothing) ]

                                else
                                    [ onClick (MoveSelectedItemTo targetContainer bodyLoc 0) ]

                            else
                                itemMenuTriggerAttrs item.index

                        filledHoverAttrs =
                            if isHolding then
                                [ onMouseEnter (HoverDropTarget (Just { container = targetContainer, x = bodyLoc, y = 0 })) ]

                            else
                                [ onMouseEnter (HoverItem (Just item.index))
                                , onMouseLeave (HoverItem Nothing)
                                ]
                    in
                    div
                        ([ classList
                            [ ( "merc-slot", True )
                            , ( slotSizeClass slotSize, True )
                            , ( "filled", True )
                            , ( "pure-svg", (SpatialState.globalViewMode ui.spatial) == ItemViewVectors )
                            , ( qualityClass item.quality, True )
                            , ( "is-ethereal", item.isEthereal )
                            , ( "is-held-source", isSelected )
                            , ( "footprint-valid", isHolding && not isSelected && isAllowedTarget )
                            , ( "footprint-invalid", isHolding && not isSelected && not isAllowedTarget && isHovered )
                            ]
                         , style "grid-column" colSpec
                         , style "grid-row" rowSpec
                         , attribute "data-testid" ((if isReplaced then "merc-replaced-slot-" else "merc-slot-") ++ String.fromInt bodyLoc)
                         ]
                            ++ filledActionAttrs
                            ++ filledHoverAttrs
                        )
                        [ viewSizedEquipGraphic ui.languageMode (SpatialState.globalViewMode ui.spatial) slotSize 36 28 item ]
    in
    div
        ([ class "merc-grid-proportional" ]
            ++ (if isHolding then
                    [ onMouseLeave (HoverDropTarget Nothing) ]

                else
                    []
               )
        )
        [ mercSlot Slot2x2 1 "1 / span 2" "1 / span 2" "Helm" [ "Helm", "Head" ]
        , mercSlot Slot2x4 4 "1 / span 2" "3 / span 4" "Weapon" [ "Weapon1", "Right Hand" ]
        , mercSlot Slot2x4 3 "3 / span 2" "1 / span 4" "Armor" [ "Armor", "Torso", "Body" ]
        , mercSlot Slot2x4 5 "3 / span 2" "5 / span 4" "Off-Hand" [ "Weapon2", "Left Hand", "Shield" ]
        ]


viewTempSpatialGrid : DisplayLanguageMode -> ItemViewMode -> Maybe Int -> List ItemCardView -> Html Msg
viewTempSpatialGrid langMode viewMode selectedIdx items =
    let
        renderAt i item =
            let
                gx =
                    if item.x >= 0 && item.x < 9 then
                        item.x

                    else
                        modBy 9 i

                gy =
                    if item.y >= 0 && item.y < 4 then
                        item.y

                    else
                        clamp 0 3 (i // 9)

                wCells =
                    clamp 1 (9 - gx) (max 1 item.width)

                hCells =
                    clamp 1 (4 - gy) (max 1 item.height)

                isSelected =
                    selectedIdx == Just item.index
            in
            div
                [ classList
                    [ ( "placed-item", True )
                    , ( "is-selected", isSelected )
                    , ( qualityClass item.quality, True )
                    , ( "is-ethereal", item.isEthereal )
                    ]
                 , style "left" (String.fromInt (gx * 40 + 2) ++ "px")
                , style "top" (String.fromInt (gy * 40 + 2) ++ "px")
                , style "width" (String.fromInt (wCells * 40 - 4) ++ "px")
                , style "height" (String.fromInt (hCells * 40 - 4) ++ "px")
                , attribute "data-testid" ("temp-item-" ++ String.fromInt item.index)
                , custom "click"
                    (Decode.succeed
                        { message = SelectItem (Just item.index)
                        , stopPropagation = True
                        , preventDefault = False
                        }
                    )
                , onMouseEnter (HoverItem (Just item.index))
                , onMouseLeave (HoverItem Nothing)
                ]
                (viewItemTileGraphic langMode viewMode item)
    in
    div [ class "d2-grid-wrap" ]
        [ div [ class "d2-grid grid-9x4" ]
            (gridBackgroundCells 9 4
                ++ (if List.isEmpty items then
                        [ div [ class "temp-empty-overlay" ]
                            [ text "Staging buffer empty (9x4)" ]
                        ]

                    else
                        List.indexedMap renderAt items
                   )
            )
        ]


viewSpatialGrid : ContainerKind -> Int -> Int -> String -> UiState -> SessionView -> List ItemCardView -> Html Msg
viewSpatialGrid containerTag cols rows gridClass ui session items =
    let
        containerSlug =
            UiState.containerLabel containerTag

        selectedIdx =
            (SpatialState.selectedItemIndex ui.spatial)

        heldItem =
            findHeldItem session

        moveActive =
            heldItem /= Nothing

        beltRestricted =
            moveActive && containerTag == Belt && session.beltMoveRestrictedReason /= Nothing

        isAllowedTarget col logicalY =
            List.any
                (\t -> t.container == containerTag && t.x == col && t.y == logicalY)
                session.allowedMoveTargets

        hoverFootprint =
            case ( heldItem, (SpatialState.hoveredDropTarget ui.spatial) ) of
                ( Just item, Just target ) ->
                    if target.container == containerTag then
                        let
                            w =
                                max 1 item.width

                            h =
                                max 1 item.height

                            ( gx, gy ) =
                                UiState.resolveGridDropAnchorWithSub session.allowedMoveTargets containerTag w h target.x target.y (SpatialState.hoveredDropSub ui.spatial)

                            fitsBounds =
                                gx + w <= cols && gy + h <= rows

                            valid =
                                fitsBounds && not beltRestricted && isAllowedTarget gx gy
                        in
                        Just { gx = gx, gy = gy, w = w, h = h, fitsBounds = fitsBounds, valid = valid }

                    else
                        Nothing

                _ ->
                    Nothing

        renderCell row col =
            let
                logicalY =
                    if containerTag == Belt then
                        rows - 1 - row

                    else
                        row
            in
            if moveActive then
                let
                    cellTestId =
                        attribute "data-testid" ("grid-cell-" ++ containerSlug ++ "-" ++ String.fromInt col ++ "-" ++ String.fromInt logicalY)

                    dropAnchor =
                        case hoverFootprint of
                            Just fp ->
                                ( fp.gx, fp.gy )

                            Nothing ->
                                case heldItem of
                                    Just item ->
                                        UiState.resolveGridDropAnchorWithSub
                                            session.allowedMoveTargets
                                            containerTag
                                            (max 1 item.width)
                                            (max 1 item.height)
                                            col
                                            logicalY
                                            (SpatialState.hoveredDropSub ui.spatial)

                                    Nothing ->
                                        ( col, logicalY )

                    dropClick =
                        onClick (MoveSelectedItemTo containerTag (Tuple.first dropAnchor) (Tuple.second dropAnchor))

                    hoverEnter =
                        onMouseEnter (HoverDropTarget (Just { container = containerTag, x = col, y = logicalY }))

                    inFootprint =
                        case hoverFootprint of
                            Just fp ->
                                col >= fp.gx && col < fp.gx + fp.w && logicalY >= fp.gy && logicalY < fp.gy + fp.h

                            Nothing ->
                                False

                    fpValid =
                        Maybe.map .valid hoverFootprint |> Maybe.withDefault False
                in
                div
                    [ classList
                        [ ( "grid-cell", True )
                        , ( "is-restricted-target", beltRestricted )
                        , ( "is-valid-target", not beltRestricted && isAllowedTarget col logicalY )
                        , ( "is-blocked-target", not beltRestricted && not (isAllowedTarget col logicalY) )
                        , ( "cell-footprint-valid", inFootprint && fpValid )
                        , ( "cell-footprint-invalid", inFootprint && not fpValid )
                        ]
                    , cellTestId
                    , dropClick
                    , hoverEnter
                    ]
                    [ div [ class "grid-quad-overlay" ]
                        [ div
                            [ class "grid-quad-zone"
                            , onMouseEnter (HoverDropTargetSub (Just { container = containerTag, x = col, y = logicalY }) ( 0, 0 ))
                            ]
                            []
                        , div
                            [ class "grid-quad-zone"
                            , onMouseEnter (HoverDropTargetSub (Just { container = containerTag, x = col, y = logicalY }) ( 1, 0 ))
                            ]
                            []
                        , div
                            [ class "grid-quad-zone"
                            , onMouseEnter (HoverDropTargetSub (Just { container = containerTag, x = col, y = logicalY }) ( 0, 1 ))
                            ]
                            []
                        , div
                            [ class "grid-quad-zone"
                            , onMouseEnter (HoverDropTargetSub (Just { container = containerTag, x = col, y = logicalY }) ( 1, 1 ))
                            ]
                            []
                        ]
                    ]

            else
                div [ class "grid-cell" ] []

        footprintPreviewNodes =
            case hoverFootprint of
                Just fp ->
                    if fp.fitsBounds then
                        let
                            visualY =
                                if containerTag == Belt then
                                    rows - 1 - (fp.gy + fp.h - 1)

                                else
                                    fp.gy
                        in
                        [ div
                            [ classList
                                [ ( "grid-footprint-preview", True )
                                , ( "valid", fp.valid )
                                , ( "invalid", not fp.valid )
                                ]
                            , attribute "data-testid" ("grid-footprint-preview-" ++ containerSlug)
                            , style "left" (String.fromInt (fp.gx * 40 + 1) ++ "px")
                            , style "top" (String.fromInt (visualY * 40 + 1) ++ "px")
                            , style "width" (String.fromInt (fp.w * 40 - 2) ++ "px")
                            , style "height" (String.fromInt (fp.h * 40 - 2) ++ "px")
                            ]
                            []
                        ]

                    else
                        []

                Nothing ->
                    []

        interactiveCells =
            List.concatMap
                (\row -> List.map (renderCell row) (List.range 0 (cols - 1)))
                (List.range 0 (rows - 1))

        renderPlaced item =
            let
                gx =
                    clamp 0 (cols - 1) item.x

                gy =
                    clamp 0 (rows - 1) item.y

                visualY =
                    if containerTag == Belt then
                        rows - 1 - gy

                    else
                        gy

                wCells =
                    clamp 1 (cols - gx) (max 1 item.width)

                hCells =
                    clamp 1 (rows - gy) (max 1 item.height)

                isSelected =
                    selectedIdx == Just item.index

                isHeldSource =
                    session.selectedMoveItemIndex == Just item.index

                itemActionAttrs =
                    case session.selectedMoveItemIndex of
                        Just heldIdx ->
                            if heldIdx == item.index then
                                [ onClick (SelectItem Nothing) ]

                            else
                                [ onClick (MoveSelectedItemTo containerTag item.x item.y) ]

                        Nothing ->
                            itemMenuTriggerAttrs item.index
            in
            div
                ([ classList
                    [ ( "placed-item", True )
                    , ( "is-selected", isSelected )
                    , ( "is-held-source", isHeldSource )
                    , ( qualityClass item.quality, True )
                    , ( "is-ethereal", item.isEthereal )
                    ]
                 , style "left" (String.fromInt (gx * 40 + 2) ++ "px")
                 , style "top" (String.fromInt (visualY * 40 + 2) ++ "px")
                 , style "width" (String.fromInt (wCells * 40 - 4) ++ "px")
                 , style "height" (String.fromInt (hCells * 40 - 4) ++ "px")
                 , attribute "data-testid" ("grid-item-" ++ String.fromInt item.index)
                 , onMouseEnter (HoverItem (Just item.index))
                 , onMouseLeave (HoverItem Nothing)
                 ]
                    ++ itemActionAttrs
                )
                (viewItemTileGraphic ui.languageMode (SpatialState.globalViewMode ui.spatial) item)
    in
    div [ class "d2-grid-wrap" ]
        [ div
            [ classList
                [ ( "d2-grid", True )
                , ( gridClass, True )
                , ( "is-restricted", beltRestricted )
                ]
            , attribute "data-testid" ("spatial-grid-" ++ containerSlug)
            , onMouseLeave (HoverDropTarget Nothing)
            ]
            (interactiveCells ++ List.map renderPlaced items ++ footprintPreviewNodes)
        ]


