module Component.Containers.ShopAndMenus exposing (stashTabBtn, viewItemMenuOverlay, viewShopBody)

import Component.Containers.Shared exposing (..)
import Domain.I18n as I18n exposing (DisplayLanguageMode, UiKey(..))
import Generated.Protocol exposing (CharacterStatsView, ContainerCountsView, ContainerKind(..), ItemCardView, ItemQualityKind(..), MercSummaryView, PackedSkillSpecView, ParamCatalogView, ParamOptionView, SessionView, SetBonusView, ShopCatalogItemView, ShopGridSpecView, ShopRolledOfferView, SocketedItemView, StatCatalogEntryView, StatParamKind(..))
import Html exposing (Html, button, div, h2, h3, img, input, li, option, section, select, span, text, ul)
import Html.Attributes exposing (alt, attribute, checked, class, classList, disabled, id, placeholder, readonly, selected, src, style, title, type_, value)
import Html.Events exposing (custom, on, onBlur, onClick, onFocus, onInput, onMouseEnter, onMouseLeave)
import Json.Decode as Decode
import State.Spatial as SpatialState exposing (ItemMenuState(..), ItemViewMode(..))
import State.UiState as UiState exposing (StashTab(..), UiState)
import Update exposing (Msg(..))


viewItemMenuOverlay : UiState -> SessionView -> Html Msg
viewItemMenuOverlay ui session =
    div []
        [ viewItemMenuContent ui session
        , viewDeleteConfirmOverlay ui session
        ]


viewItemMenuContent : UiState -> SessionView -> Html Msg
viewItemMenuContent ui session =
    let
        sharedNormalItems =
            session.sharedStash
                |> Maybe.map (.normalTabs >> List.concatMap .items)
                |> Maybe.withDefault []

        allItems =
            session.items ++ session.tempItems ++ session.mercItems ++ session.mercReplacedItems ++ sharedNormalItems

        findItem idx =
            allItems |> List.filter (\it -> it.index == idx) |> List.head

        stopClick =
            custom "click" (Decode.succeed { message = CloseItemMenu, stopPropagation = True, preventDefault = False })
    in
    case SpatialState.itemMenu ui.spatial of
        NoItemMenu ->
            text ""

        ActionPaletteMenu { itemIndex, x, y } ->
            case findItem itemIndex of
                Nothing ->
                    text ""

                Just item ->
                    let
                        posLeft =
                            String.fromInt (max 10 (min x (Maybe.map (\m -> m.vw - 235) (SpatialState.hoverMousePos ui.spatial) |> Maybe.withDefault 1100))) ++ "px"

                        posTop =
                            String.fromInt (max 10 (min y (Maybe.map (\m -> m.vh - 280) (SpatialState.hoverMousePos ui.spatial) |> Maybe.withDefault 620))) ++ "px"

                        actionRow testSlug icon labelKey kbdText clickMsg =
                            div
                                [ class "action-palette-item"
                                , attribute "data-testid" ("palette-action-" ++ testSlug)
                                , onClick clickMsg
                                ]
                                [ div [ class "action-palette-left" ]
                                    [ span [] [ text icon ]
                                    , span [] [ I18n.uiHtml ui.languageMode labelKey ]
                                    ]
                                , span [ class "action-kbd" ] [ text kbdText ]
                                ]

                        destRow testSlug icon labelKey kbdText clickMsg =
                            div
                                [ class "action-palette-item"
                                , attribute "data-testid" ("palette-action-" ++ testSlug)
                                , onClick clickMsg
                                ]
                                [ div [ class "action-palette-left" ]
                                    [ span [] [ text icon ]
                                    , span [] [ I18n.uiHtml ui.languageMode labelKey ]
                                    ]
                                , span [ class "action-kbd" ] [ text kbdText ]
                                ]

                        destActions =
                            case item.container of
                                Inventory ->
                                    [ destRow "stash" "📦" UiMoveToStash "S" (QuickMoveItem item.index Stash)
                                    , destRow "temp" "📥" UiMoveToTempInv "T" (QuickMoveItem item.index TempInventory)
                                    , destRow "equip" "🥋" UiEquipToChar "E" (QuickMoveItem item.index Equipment)
                                    , destRow "merc" "🛡️" UiEquipToMerc "R" (QuickMoveItem item.index MercEquipment)
                                    , destRow "cube" "🔮" UiMoveToCube "Q" (QuickMoveItem item.index Cube)
                                    ]

                                Stash ->
                                    [ destRow "inventory" "🎒" UiMoveToInventory "A / S" (QuickMoveItem item.index Inventory)
                                    , destRow "temp" "📥" UiMoveToTempInv "T" (QuickMoveItem item.index TempInventory)
                                    , destRow "equip" "🥋" UiEquipToChar "E" (QuickMoveItem item.index Equipment)
                                    , destRow "merc" "🛡️" UiEquipToMerc "R" (QuickMoveItem item.index MercEquipment)
                                    , destRow "cube" "🔮" UiMoveToCube "Q" (QuickMoveItem item.index Cube)
                                    ]

                                Equipment ->
                                    [ destRow "inventory" "🎒" UiUnequipToInv "A / E" (QuickMoveItem item.index Inventory)
                                    , destRow "stash" "📦" UiMoveToStash "S" (QuickMoveItem item.index Stash)
                                    , destRow "temp" "📥" UiMoveToTempInv "T" (QuickMoveItem item.index TempInventory)
                                    , destRow "merc" "🛡️" UiGiveToMerc "R" (QuickMoveItem item.index MercEquipment)
                                    ]

                                MercEquipment ->
                                    [ destRow "inventory" "🎒" UiReclaimToInv "A / R" (QuickMoveItem item.index Inventory)
                                    , destRow "stash" "📦" UiMoveToStash "S" (QuickMoveItem item.index Stash)
                                    , destRow "temp" "📥" UiMoveToTempInv "T" (QuickMoveItem item.index TempInventory)
                                    , destRow "equip" "🥋" UiEquipToChar "E" (QuickMoveItem item.index Equipment)
                                    ]

                                MercReplaced ->
                                    [ destRow "inventory" "🎒" UiReclaimToInv "A / R" (QuickMoveItem item.index Inventory)
                                    , destRow "stash" "📦" UiMoveToStash "S" (QuickMoveItem item.index Stash)
                                    , destRow "temp" "📥" UiMoveToTempInv "T" (QuickMoveItem item.index TempInventory)
                                    , destRow "equip" "🥋" UiEquipToChar "E" (QuickMoveItem item.index Equipment)
                                    ]

                                Cube ->
                                    [ destRow "inventory" "🎒" UiTakeToInv "A / Q" (QuickMoveItem item.index Inventory)
                                    , destRow "stash" "📦" UiMoveToStash "S" (QuickMoveItem item.index Stash)
                                    , destRow "temp" "📥" UiMoveToTempInv "T" (QuickMoveItem item.index TempInventory)
                                    ]

                                Belt ->
                                    [ destRow "inventory" "🎒" UiMoveToInventory "A" (QuickMoveItem item.index Inventory)
                                    , destRow "stash" "📦" UiMoveToStash "S" (QuickMoveItem item.index Stash)
                                    , destRow "temp" "📥" UiMoveToTempInv "T" (QuickMoveItem item.index TempInventory)
                                    ]

                                TempInventory ->
                                    [ destRow "stash" "📦" UiMoveToStash "S" (QuickMoveItem item.index Stash)
                                    , destRow "inventory" "🎒" UiMoveToInventory "A / T" (QuickMoveItem item.index Inventory)
                                    , destRow "equip" "🥋" UiEquipToChar "E" (QuickMoveItem item.index Equipment)
                                    , destRow "merc" "🛡️" UiEquipToMerc "R" (QuickMoveItem item.index MercEquipment)
                                    , destRow "cube" "🔮" UiMoveToCube "Q" (QuickMoveItem item.index Cube)
                                    ]

                                _ ->
                                    [ destRow "inventory" "🎒" UiMoveToInventory "A" (QuickMoveItem item.index Inventory) ]
                    in
                    div
                        [ class "action-palette"
                        , attribute "data-testid" "item-action-palette"
                        , style "left" posLeft
                        , style "top" posTop
                        , custom "click" (Decode.succeed { message = CloseItemMenu, stopPropagation = True, preventDefault = False })
                        ]
                        (div [ class "action-palette-header" ]
                            [ span [] [ I18n.uiHtml ui.languageMode UiQuickActions ]
                            , span [ style "font-size" "10px", style "color" "var(--text-muted)", style "font-family" "monospace" ]
                                [ text (String.toUpper (UiState.containerLabel item.container)) ]
                            ]
                            :: actionRow "pick" "🖐️" UiPickUpItem "Space" (SelectItem (Just item.index))
                            :: actionRow "forge" "⚒️" UiForgeItem "F" (ContextEditItem item.index)
                            :: actionRow "duplicate" "📋" UiDuplicateItem "C" (ContextDuplicateItem item.index)
                            :: actionRow "delete" "🗑️" UiDeleteItem "D" (ContextDeleteItem item.index)
                            :: destActions
                        )

        ContextItemMenu { itemIndex, x, y } ->
            let
                posLeft =
                    String.fromInt (max 10 (min x (Maybe.map (\m -> m.vw - 175) (SpatialState.hoverMousePos ui.spatial) |> Maybe.withDefault 1200))) ++ "px"

                posTop =
                    String.fromInt (max 10 (min y (Maybe.map (\m -> m.vh - 140) (SpatialState.hoverMousePos ui.spatial) |> Maybe.withDefault 720))) ++ "px"

                _ =
                    stopClick
            in
            div
                [ class "context-menu"
                , attribute "data-testid" "item-context-menu"
                , style "left" posLeft
                , style "top" posTop
                , custom "click" (Decode.succeed { message = CloseItemMenu, stopPropagation = True, preventDefault = False })
                ]
                [ div
                    [ class "context-menu-item"
                    , attribute "data-testid" "context-action-edit"
                    , onClick (ContextEditItem itemIndex)
                    ]
                    [ text "⚒️ Forge Item (F)" ]
                , div
                    [ class "context-menu-item"
                    , attribute "data-testid" "context-action-duplicate"
                    , onClick (ContextDuplicateItem itemIndex)
                    ]
                    [ text "📋 Duplicate Item" ]
                , div
                    [ class "context-menu-item danger"
                    , attribute "data-testid" "context-action-delete"
                    , onClick (ContextDeleteItem itemIndex)
                    ]
                    [ text "🗑️ Delete Item" ]
                ]


viewDeleteConfirmOverlay : UiState -> SessionView -> Html Msg
viewDeleteConfirmOverlay ui session =
    let
        sharedNormalItems =
            session.sharedStash
                |> Maybe.map (.normalTabs >> List.concatMap .items)
                |> Maybe.withDefault []

        allItems =
            session.items ++ session.tempItems ++ session.mercItems ++ session.mercReplacedItems ++ sharedNormalItems

        findItem idx =
            allItems |> List.filter (\it -> it.index == idx) |> List.head

        stopClick =
            custom "click" (Decode.succeed { message = CloseItemMenu, stopPropagation = True, preventDefault = False })
    in
    case SpatialState.pendingDeleteItem ui.spatial |> Maybe.andThen findItem of
        Nothing ->
            text ""

        Just item ->
            let
                ( posLeft, posTop ) =
                    case SpatialState.hoverMousePos ui.spatial of
                        Just m ->
                            ( String.fromInt (max 12 (min (m.x + 12) (m.vw - 340))) ++ "px"
                            , String.fromInt (max 12 (min (m.y + 12) (m.vh - 160))) ++ "px"
                            )

                        Nothing ->
                            ( "calc(50% - 160px)", "42%" )
            in
            div
                [ class "delete-confirm-backdrop"
                , attribute "data-testid" "delete-confirm-dialog"
                , custom "click" (Decode.succeed { message = CancelDeleteConfirm, stopPropagation = True, preventDefault = False })
                ]
                [ div
                    [ class "unidentify-confirm-dialog delete-confirm-popover"
                    , style "left" posLeft
                    , style "top" posTop
                    , stopClick
                    ]
                    [ div [ class "unidentify-confirm-title" ] [ I18n.uiHtml ui.languageMode UiDeleteItemTitle ]
                    , div [ class "unidentify-confirm-desc" ]
                        [ text ("Delete " ++ (I18n.resolvePair ui.languageMode ("item:" ++ item.code) item.nameEn item.nameKo |> I18n.textOf) ++ " (" ++ item.code ++ ")? Press D again or click Delete to confirm.") ]
                    , div [ class "unidentify-confirm-actions" ]
                        [ button
                            [ type_ "button"
                            , class "btn-danger"
                            , attribute "data-testid" "delete-confirm-apply"
                            , onClick (ConfirmDeleteItem item.index)
                            ]
                            [ I18n.uiHtml ui.languageMode UiDeleteConfirmBtn ]
                        , button
                            [ type_ "button"
                            , class "btn-ghost"
                            , attribute "data-testid" "delete-confirm-cancel"
                            , onClick CancelDeleteConfirm
                            ]
                            [ I18n.uiHtml ui.languageMode UiCancelEscBtn ]
                        ]
                    ]
                ]




viewShopBody : UiState -> SessionView -> Bool -> Bool -> Html Msg
viewShopBody ui session isHolding isShopDropHovered =
    let
        rolledByQuality =
            List.filter (\it -> it.quality == ui.shopQualityTab) session.shopRolledItems

        rolledFiltered =
            if ui.shopCategoryFilter == "all" then
                rolledByQuality

            else
                List.filter (\it -> it.category == ui.shopCategoryFilter) rolledByQuality

        canRerollQuality =
            List.member ui.shopQualityTab [ QualityMagic, QualityRare, QualityCrafted, QualityUnique ]

        useRolledOffers =
            canRerollQuality && not (List.isEmpty rolledByQuality)

        catalogByQuality =
            List.filter (\it -> it.quality == ui.shopQualityTab) session.shopCatalog

        setNameOf it =
            if String.startsWith "Set · " it.summary then
                String.dropLeft 6 it.summary

            else
                ""

        allSetNames =
            if ui.shopQualityTab == QualitySet then
                catalogByQuality
                    |> List.map setNameOf
                    |> List.filter (not << String.isEmpty)
                    |> List.foldl
                        (\name acc ->
                            if List.member name acc then
                                acc

                            else
                                acc ++ [ name ]
                        )
                        []

            else
                []

        setQueryLower =
            String.toLower (String.trim ui.shopSetQuery)

        matchingSetNames =
            if String.isEmpty setQueryLower then
                allSetNames

            else
                List.filter
                    (\sName ->
                        String.contains setQueryLower (String.toLower sName)
                            || List.any
                                (\it ->
                                    setNameOf it
                                        == sName
                                        && (String.contains setQueryLower (String.toLower it.nameEn)
                                                || String.contains setQueryLower (String.toLower it.nameKo)
                                           )
                                )
                                catalogByQuality
                    )
                    allSetNames

        isRunesGemsTab =
            ui.shopQualityTab == QualityNormal && ui.shopCategoryFilter == "runes_gems"

        isConsumablesTab =
            ui.shopQualityTab == QualityNormal && ui.shopCategoryFilter == "consumables"

        isOtherBasesTab =
            ui.shopQualityTab == QualityNormal && ui.shopCategoryFilter == "other_bases"

        isDedicatedCategoryTab =
            isRunesGemsTab || isConsumablesTab || isOtherBasesTab

        isWhiteQualityTab =
            ui.shopQualityTab == QualityLow || ui.shopQualityTab == QualityNormal || ui.shopQualityTab == QualitySuperior

        filteredCatalog =
            if ui.shopQualityTab == QualitySet then
                if not (String.isEmpty ui.shopSelectedSet) then
                    List.filter (\it -> setNameOf it == ui.shopSelectedSet) catalogByQuality

                else if not (String.isEmpty setQueryLower) then
                    List.filter (\it -> List.member (setNameOf it) matchingSetNames) catalogByQuality

                else if ui.shopCategoryFilter == "all" then
                    catalogByQuality

                else
                    List.filter (\it -> it.category == ui.shopCategoryFilter) catalogByQuality

            else if ui.shopCategoryFilter == "all" || (isWhiteQualityTab && ui.shopCategoryFilter == "jewelry_charms") then
                List.filter
                    (\it -> it.category /= "runes_gems" && it.category /= "consumables" && it.category /= "other_bases")
                    catalogByQuality

            else
                List.filter (\it -> it.category == ui.shopCategoryFilter) catalogByQuality

        displayEntries : List ShopEntry
        displayEntries =
            if useRolledOffers then
                List.map RolledEntry rolledFiltered

            else
                List.map CatalogEntry filteredCatalog

        grid : ShopGridSpecView
        grid =
            session.shopGrid

        pages =
            if isRunesGemsTab then
                packRunesAndGems grid.width grid.height displayEntries

            else
                packShopEntries grid.width grid.height displayEntries

        totalPages =
            max 1 (List.length pages)

        clampedPage =
            clamp 0 (totalPages - 1) ui.shopPage

        currentPageItems =
            pages
                |> List.drop clampedPage
                |> List.head
                |> Maybe.withDefault []

        qualityTabs =
            [ ( QualityLow, "Low" )
            , ( QualityNormal, "Normal" )
            , ( QualitySuperior, "Superior" )
            , ( QualityMagic, "Magic" )
            , ( QualityRare, "Rare" )
            , ( QualityCrafted, "Crafted" )
            , ( QualitySet, "Set" )
            , ( QualityUnique, "Unique" )
            ]

        categoryPills =
            [ ( "all", "All" )
            , ( "weapons", "Weapons" )
            , ( "armor", "Armor" )
            , ( "jewelry_charms", "Jewelry & Charms" )
            ]

        visibleCategoryPills =
            if isWhiteQualityTab then
                List.filter (\( cKey, _ ) -> cKey /= "jewelry_charms") categoryPills

            else
                categoryPills
    in
    div [ class "shop-interactive-body" ]
        [ div [ class "shop-quality-tabs" ]
            (List.map
                (\( qKey, qLabel ) ->
                    button
                        [ classList
                            [ ( "shop-tab-btn", True )
                            , ( "active", ui.shopQualityTab == qKey && not isDedicatedCategoryTab )
                            ]
                        , attribute "data-testid" ("shop-tab-" ++ String.toLower qLabel)
                        , onClick (SelectShopQualityTab qKey)
                        ]
                        [ text qLabel ]
                )
                qualityTabs
                ++ [ button
                        [ classList
                            [ ( "shop-tab-btn", True )
                            , ( "active", isRunesGemsTab )
                            ]
                        , attribute "data-testid" "shop-tab-runes-gems"
                        , onClick (SelectShopCategory "runes_gems")
                        ]
                        [ text "Runes & Gems" ]
                   , button
                        [ classList
                            [ ( "shop-tab-btn", True )
                            , ( "active", isConsumablesTab )
                            ]
                        , attribute "data-testid" "shop-tab-consumables"
                        , onClick (SelectShopCategory "consumables")
                        ]
                        [ text "Consumables" ]
                   , button
                        [ classList
                            [ ( "shop-tab-btn", True )
                            , ( "active", isOtherBasesTab )
                            ]
                        , attribute "data-testid" "shop-tab-other-bases"
                        , title "In-game rule exception bases (Normal Jewelry & Charms)"
                        , onClick (SelectShopCategory "other_bases")
                        ]
                        [ text "Other Bases" ]
                   ]
            )
        , div [ class "shop-controls-bar" ]
            [ if not isDedicatedCategoryTab then
                div [ class "shop-tier-pills" ]
                    (List.map
                        (\( cKey, cLabel ) ->
                            button
                                [ classList
                                    [ ( "pill-btn", True )
                                    , ( "active", ui.shopCategoryFilter == cKey )
                                    ]
                                , attribute "data-testid" ("shop-cat-" ++ cKey)
                                , onClick (SelectShopCategory cKey)
                                ]
                                [ text cLabel ]
                        )
                        visibleCategoryPills
                    )

              else
                text ""
            , if ui.shopQualityTab == QualitySet then
                div [ class "shop-set-picker", attribute "data-testid" "shop-set-controls" ]
                    [ div [ class "shop-set-search-row" ]
                        [ input
                            [ type_ "text"
                            , class "item-editor-input shop-set-search-input"
                            , attribute "data-testid" "shop-set-search"
                            , placeholder "Search Set or piece..."
                            , value ui.shopSetQuery
                            , onInput SetShopSetQuery
                            ]
                            []
                        ]
                    , div [ class "item-editor-search-results-list shop-set-results-list", attribute "data-testid" "shop-set-results" ]
                        (div
                            [ classList [ ( "item-editor-search-item", True ), ( "selected", ui.shopSelectedSet == "" ) ]
                            , attribute "data-testid" "shop-set-option-all"
                            , onClick (SetShopSelectedSet "")
                            ]
                            [ span [] [ I18n.uiHtml ui.languageMode UiAllSets ]
                            , span [ class "meta-line" ] [ text (String.fromInt (List.length allSetNames) ++ " sets") ]
                            ]
                            :: List.map
                                (\sName ->
                                    let
                                        pieceCount =
                                            catalogByQuality
                                                |> List.filter (\it -> setNameOf it == sName)
                                                |> List.length
                                    in
                                    div
                                        [ classList [ ( "item-editor-search-item", True ), ( "selected", ui.shopSelectedSet == sName ) ]
                                        , attribute "data-testid" ("shop-set-option-" ++ String.replace " " "-" (String.toLower sName))
                                        , onClick (SetShopSelectedSet sName)
                                        ]
                                        [ span [] [ text sName ]
                                        , span [ class "meta-line" ] [ text (String.fromInt pieceCount ++ " pcs") ]
                                        ]
                                )
                                matchingSetNames
                        )
                    ]

              else
                text ""
            , div [ class "shop-reroll-controls" ]
                [ span [ class "meta-line" ] [ text "iLvl" ]
                , input
                    [ type_ "text"
                    , class "shop-ilvl-input"
                    , attribute "data-testid" "shop-ilvl-min-input"
                    , value ui.shopIlvlMin
                    , disabled (not canRerollQuality)
                    , title "Min Item Level (1..99)"
                    , onInput SetShopIlvlMin
                    ]
                    []
                , span [ class "meta-line" ] [ text "~" ]
                , input
                    [ type_ "text"
                    , class "shop-ilvl-input"
                    , attribute "data-testid" "shop-ilvl-max-input"
                    , value ui.shopIlvlMax
                    , disabled (not canRerollQuality)
                    , title "Max Item Level (1..99)"
                    , onInput SetShopIlvlMax
                    ]
                    []
                , button
                    [ type_ "button"
                    , class "mini-btn shop-reroll-btn"
                    , attribute "data-testid" "shop-reroll-btn"
                    , disabled (not canRerollQuality)
                    , title
                        (if canRerollQuality then
                            "Reroll offers for the selected quality tab within the iLvl range"

                         else
                            "Reroll is disabled for Low, Normal, Superior, and Set tabs"
                        )
                    , onClick ClickRerollShop
                    ]
                    [ I18n.uiHtml ui.languageMode UiReroll ]
                ]
            ]
        , div [ class "d2-grid-wrap" ]
            [ div
                ([ attribute "data-testid" "shop-dispose-grid"
                 , classList
                    [ ( "d2-grid", True )
                    , ( "grid-10x6", True )
                    , ( "shop-sell-drop-active", isHolding && isShopDropHovered )
                    ]
                 , style "width" (String.fromInt (grid.width * grid.cellPx) ++ "px")
                 , style "height" (String.fromInt (grid.height * grid.cellPx) ++ "px")
                 , style "grid-template-columns" ("repeat(" ++ String.fromInt grid.width ++ ", " ++ String.fromInt grid.cellPx ++ "px)")
                 , style "grid-template-rows" ("repeat(" ++ String.fromInt grid.height ++ ", " ++ String.fromInt grid.cellPx ++ "px)")
                 ]
                    ++ (if isHolding then
                            [ onClick ClickDisposeHeldItem
                            , onMouseEnter (HoverDropTarget (Just { container = Shop, x = 0, y = 0 }))
                            , onMouseLeave (HoverDropTarget Nothing)
                            ]

                        else
                            []
                       )
                )
                (gridBackgroundCells grid.width grid.height
                    ++ List.map (viewShopCatalogTile ui.languageMode (SpatialState.globalViewMode ui.spatial) grid.cellPx isHolding) currentPageItems
                    ++ (if isHolding then
                            [ div [ class "shop-sell-overlay", attribute "data-testid" "shop-sell-overlay" ]
                                [ text "Drop Held Item Here to Dispose / Sell (Undo Supported)" ]
                            ]

                        else
                            []
                       )
                )
            ]
        , div [ class "shop-pagination-bar" ]
            [ span [ class "meta-line", attribute "data-testid" "shop-page-indicator" ]
                [ text
                    ("Page "
                        ++ String.fromInt (clampedPage + 1)
                        ++ " / "
                        ++ String.fromInt totalPages
                        ++ " ("
                        ++ String.fromInt (List.length displayEntries)
                        ++ " items)"
                    )
                ]
            , div [ class "shop-page-actions" ]
                [ button
                    [ class "btn-ghost btn-tiny"
                    , attribute "data-testid" "shop-prev-btn"
                    , disabled (clampedPage <= 0)
                    , onClick (ChangeShopPage (clampedPage - 1 - ui.shopPage))
                    ]
                    [ text "Prev" ]
                , button
                    [ class "btn-ghost btn-tiny"
                    , attribute "data-testid" "shop-next-btn"
                    , disabled (clampedPage >= totalPages - 1)
                    , onClick (ChangeShopPage (clampedPage + 1 - ui.shopPage))
                    ]
                    [ text "Next" ]
                ]
            ]
        ]


type ShopEntry
    = CatalogEntry ShopCatalogItemView
    | RolledEntry ShopRolledOfferView


entryDims : ShopEntry -> ( Int, Int )
entryDims entry =
    case entry of
        CatalogEntry c ->
            ( c.width, c.height )

        RolledEntry r ->
            ( r.width, r.height )


type alias PlacedShopTile =
    { item : ShopEntry
    , x : Int
    , y : Int
    }


packShopEntries : Int -> Int -> List ShopEntry -> List (List PlacedShopTile)
packShopEntries gridW gridH items =
    packShopPagesStep gridW gridH items [] []


entryCode : ShopEntry -> String
entryCode entry =
    case entry of
        CatalogEntry c ->
            c.code

        RolledEntry r ->
            r.code


isRuneEntry : ShopEntry -> Bool
isRuneEntry entry =
    let
        code =
            String.trim (entryCode entry)
    in
    String.startsWith "r" code
        && String.length code
        == 3
        && (String.dropLeft 1 code |> String.toInt |> (/=) Nothing)


gemFamilyOf : ShopEntry -> String
gemFamilyOf entry =
    let
        code =
            String.trim (entryCode entry)
    in
    if String.startsWith "sk" code then
        "skull"

    else if String.startsWith "g" code && String.length code == 3 then
        String.right 1 code

    else
        code


packRunesAndGems : Int -> Int -> List ShopEntry -> List (List PlacedShopTile)
packRunesAndGems gridW gridH entries =
    let
        ( runes, gems ) =
            List.partition isRuneEntry entries

        runeRows =
            chunkBy gridW runes

        gemRows =
            groupAdjacentBy gemFamilyOf gems
                |> List.concatMap (chunkBy gridW)

        placePage rows =
            rows
                |> List.indexedMap
                    (\y row ->
                        List.indexedMap
                            (\x item -> { item = item, x = x, y = y })
                            row
                    )
                |> List.concat

        runePages =
            if List.isEmpty runeRows then
                []

            else
                chunkBy gridH runeRows |> List.map placePage

        gemPages =
            if List.isEmpty gemRows then
                []

            else
                chunkBy gridH gemRows |> List.map placePage

        allPages =
            runePages ++ gemPages
    in
    if List.isEmpty allPages then
        [ [] ]

    else
        allPages


chunkBy : Int -> List a -> List (List a)
chunkBy size list =
    let
        safeSize =
            max 1 size
    in
    if List.isEmpty list then
        []

    else
        List.take safeSize list :: chunkBy safeSize (List.drop safeSize list)


groupAdjacentBy : (a -> comparable) -> List a -> List (List a)
groupAdjacentBy keyFn list =
    case list of
        [] ->
            []

        first :: rest ->
            let
                k =
                    keyFn first

                ( same, remaining ) =
                    takeWhile (\item -> keyFn item == k) rest
            in
            (first :: same) :: groupAdjacentBy keyFn remaining


takeWhile : (a -> Bool) -> List a -> ( List a, List a )
takeWhile pred list =
    case list of
        [] ->
            ( [], [] )

        x :: xs ->
            if pred x then
                let
                    ( matched, rest ) =
                        takeWhile pred xs
                in
                ( x :: matched, rest )

            else
                ( [], list )


packShopPagesStep : Int -> Int -> List ShopEntry -> List PlacedShopTile -> List (List PlacedShopTile) -> List (List PlacedShopTile)
packShopPagesStep gridW gridH remaining currentPage accPages =
    case remaining of
        [] ->
            if List.isEmpty currentPage && not (List.isEmpty accPages) then
                List.reverse accPages

            else
                List.reverse (List.reverse currentPage :: accPages)

        item :: rest ->
            let
                ( w, h ) =
                    entryDims item
            in
            case findShopFreeSlot gridW gridH w h currentPage of
                Just ( px, py ) ->
                    packShopPagesStep gridW gridH rest ({ item = item, x = px, y = py } :: currentPage) accPages

                Nothing ->
                    if List.isEmpty currentPage then
                        -- Oversized fallback: drop item to avoid infinite recursion
                        packShopPagesStep gridW gridH rest [] accPages

                    else
                        packShopPagesStep gridW gridH remaining [] (List.reverse currentPage :: accPages)


findShopFreeSlot : Int -> Int -> Int -> Int -> List PlacedShopTile -> Maybe ( Int, Int )
findShopFreeSlot gridW gridH w h placed =
    let
        coords =
            List.concatMap (\y -> List.map (\x -> ( x, y )) (List.range 0 (gridW - w))) (List.range 0 (gridH - h))

        fits ( x, y ) =
            not
                (List.any
                    (\p ->
                        let
                            ( pw, ph ) =
                                entryDims p.item
                        in
                        x < p.x + pw
                            && x + w > p.x
                            && y < p.y + ph
                            && y + h > p.y
                    )
                    placed
                )
    in
    coords |> List.filter fits |> List.head


viewShopCatalogTile : DisplayLanguageMode -> ItemViewMode -> Int -> Bool -> PlacedShopTile -> Html Msg
viewShopCatalogTile langMode viewMode cellPx isHolding { item, x, y } =
    let

        ( w, h ) =
            entryDims item

        meta =
            case item of
                CatalogEntry c ->
                    let
                        displayName =
                            I18n.resolvePair langMode ("shop_item:" ++ c.code) c.nameEn c.nameKo |> I18n.textOf
                    in
                    { nameEn = c.nameEn
                    , nameKo = c.nameKo
                    , displayName = displayName
                    , code = c.code
                    , quality = c.quality
                    , imageUrl = c.imageUrl
                    , testIdVal = "shop-item-" ++ c.catalogId
                    , clickMsg = ClickSpawnShopItem c.catalogId
                    , hoverAttrs =
                        [ onMouseEnter (HoverShopItem (Just ("cat:" ++ c.catalogId)))
                        , onMouseLeave (HoverShopItem Nothing)
                        ]
                    }

                RolledEntry r ->
                    let
                        displayName =
                            I18n.resolvePair langMode ("shop_item:" ++ r.code) r.nameEn r.nameKo |> I18n.textOf
                    in
                    { nameEn = r.nameEn
                    , nameKo = r.nameKo
                    , displayName = displayName
                    , code = r.code
                    , quality = r.quality
                    , imageUrl = r.imageUrl
                    , testIdVal = "shop-rolled-" ++ r.offerId
                    , clickMsg = ClickBuyRolledShopItem r.offerId
                    , hoverAttrs =
                        [ onMouseEnter (HoverShopItem (Just r.offerId))
                        , onMouseLeave (HoverShopItem Nothing)
                        ]
                    }

        tileNameHtml =
            I18n.renderPair langMode ("shop_item:" ++ meta.code) meta.nameEn meta.nameKo

        tileTextContent =
            if w <= 1 && h <= 1 then
                [ div [ class "item-tile-name is-compact-1x1" ] [ tileNameHtml ] ]

            else
                [ div [ class "item-tile-name" ] [ tileNameHtml ]
                ]

        tileContent =
            case viewMode of
                ItemViewText ->
                    tileTextContent

                ItemViewVectors ->
                    case meta.imageUrl of
                        Just url ->
                            [ img [ class "item-tile-img", src url, alt meta.displayName ] []
                            ]

                        Nothing ->
                            tileTextContent
    in
    div
        ([ classList
            [ ( "placed-item", True )
            , ( "shop-catalog-tile", True )
            , ( qualityClass meta.quality, True )
            ]
         , attribute "data-testid" meta.testIdVal
         , style "left" (String.fromInt (x * cellPx + 2) ++ "px")
         , style "top" (String.fromInt (y * cellPx + 2) ++ "px")
         , style "width" (String.fromInt (w * cellPx - 4) ++ "px")
         , style "height" (String.fromInt (h * cellPx - 4) ++ "px")
         ]
            ++ meta.hoverAttrs
            ++ (if isHolding then
                    []

                else
                    [ onClick meta.clickMsg ]
               )
        )
        tileContent


stashTabBtn : StashTab -> StashTab -> String -> Bool -> Html Msg
stashTabBtn activeTab targetTab label isUnloaded =
    let
        isShared =
            targetTab /= PersonalStash
    in
    button
        [ classList
            [ ( "stash-tab-btn", True )
            , ( "tab-personal", targetTab == PersonalStash )
            , ( "tab-shared", isShared )
            , ( "is-unloaded", isUnloaded )
            , ( "active", activeTab == targetTab )
            ]
        , title
            (if isUnloaded then
                "Click to connect a shared stash (.d2i) file"

             else if isShared then
                "Loaded shared stash tab"

             else
                "Active save personal stash"
            )
        , onClick (SelectStashTab targetTab)
        ]
        [ text label ]


