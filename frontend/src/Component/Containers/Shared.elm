module Component.Containers.Shared exposing (..)

import Domain.I18n as I18n exposing (DisplayLanguageMode, UiKey(..))
import Generated.Protocol exposing (AdvancedStashSlotView, CharacterStatsView, ContainerCountsView, ContainerKind(..), ItemCardView, ItemQualityKind(..), MercSummaryView, PackedSkillSpecView, ParamCatalogView, ParamOptionView, SessionView, SetBonusView, SharedStashTabView, ShopCatalogItemView, ShopRolledOfferView, SocketedItemView, StatCatalogEntryView, StatParamKind(..))
import Html exposing (Html, button, div, h2, h3, img, input, li, option, section, select, span, text, ul)
import Html.Attributes exposing (alt, attribute, checked, class, classList, disabled, id, placeholder, readonly, selected, src, style, title, type_, value)
import Html.Events exposing (custom, on, onBlur, onClick, onFocus, onInput, onMouseEnter, onMouseLeave)
import Json.Decode as Decode
import State.Spatial as SpatialState exposing (ItemMenuState(..), ItemViewMode(..))
import State.UiState as UiState exposing (StashTab(..), UiState)
import Update exposing (Msg(..))


findHeldItem : SessionView -> Maybe ItemCardView
findHeldItem session =
    let
        sharedNormalItems =
            session.sharedStash
                |> Maybe.map (.normalTabs >> List.concatMap .items)
                |> Maybe.withDefault []
    in
    session.selectedMoveItemIndex
        |> Maybe.andThen
            (\idx ->
                (session.items ++ session.mercItems ++ session.mercReplacedItems ++ sharedNormalItems)
                    |> List.filter (\it -> it.index == idx)
                    |> List.head
            )




itemMenuTriggerAttrs : Int -> List (Html.Attribute Msg)
itemMenuTriggerAttrs itemIndex =
    let
        coordDecoder toMsg =
            Decode.map2
                (\maybeX maybeY ->
                    { message =
                        toMsg
                            itemIndex
                            (round (Maybe.withDefault 240 maybeX))
                            (round (Maybe.withDefault 180 maybeY))
                    , stopPropagation = True
                    , preventDefault = False
                    }
                )
                (Decode.maybe (Decode.field "clientX" Decode.float))
                (Decode.maybe (Decode.field "clientY" Decode.float))

        contextDecoder =
            Decode.map2
                (\maybeX maybeY ->
                    { message =
                        OpenContextMenu
                            itemIndex
                            (round (Maybe.withDefault 240 maybeX))
                            (round (Maybe.withDefault 180 maybeY))
                    , stopPropagation = True
                    , preventDefault = True
                    }
                )
                (Decode.maybe (Decode.field "clientX" Decode.float))
                (Decode.maybe (Decode.field "clientY" Decode.float))
    in
    [ custom "click" (coordDecoder OpenActionPalette)
    , custom "contextmenu" contextDecoder
    ]




type EquipSlotSize
    = Slot1x1
    | Slot2x1
    | Slot2x2
    | Slot2x4


slotSizeClass : EquipSlotSize -> String
slotSizeClass size =
    case size of
        Slot1x1 ->
            "slot-size-1x1"

        Slot2x1 ->
            "slot-size-2x1"

        Slot2x2 ->
            "slot-size-2x2"

        Slot2x4 ->
            "slot-size-2x4"


qualityClass : ItemQualityKind -> String
qualityClass quality =
    case quality of
        QualityLow ->
            "q-low"

        QualitySuperior ->
            "q-superior"

        QualityMagic ->
            "q-magic"

        QualityRare ->
            "q-rare"

        QualityCrafted ->
            "q-crafted"

        QualityUnique ->
            "q-unique"

        QualitySet ->
            "q-set"

        QualityRuneword ->
            "q-runeword"

        QualityUnknown ->
            "q-unknown"

        _ ->
            "q-normal"


viewSizedEquipGraphic : DisplayLanguageMode -> ItemViewMode -> EquipSlotSize -> Int -> Int -> ItemCardView -> Html Msg
viewSizedEquipGraphic langMode viewMode slotSize cellW cellH item =
    let
        displayTitleStr =
            I18n.resolvePair langMode ("item:" ++ item.code) item.nameEn item.nameKo |> I18n.textOf

        qualityStr =
            I18n.qualityLabelLocalized langMode item.quality |> I18n.textOf

        displayNameHtml =
            I18n.renderPair langMode ("item:" ++ item.code) item.nameEn item.nameKo
    in
    case viewMode of
        ItemViewVectors ->
            let
                wPx =
                    max 1 item.width * cellW - 4

                hPx =
                    max 1 item.height * cellH - 4

                graphicBody =
                    case item.imageUrl of
                        Just url ->
                            [ img
                                [ class "item-tile-img"
                                , src url
                                , alt displayTitleStr
                                , title (displayTitleStr ++ " (" ++ qualityStr ++ ")")
                                ]
                                []
                            ]

                        Nothing ->
                            [ div [ class "doll-item-name" ] [ displayNameHtml ] ]
            in
            div
                [ class "equip-item-box"
                , style "width" (String.fromInt wPx ++ "px")
                , style "height" (String.fromInt hPx ++ "px")
                ]
                graphicBody

        ItemViewText ->
            let
                baseStatHtml =
                    case List.head item.baseAttributes of
                        Just enBase ->
                            let
                                koBase =
                                    List.head item.baseAttributesKo |> Maybe.withDefault ""
                            in
                            I18n.renderPair langMode ("item_base:" ++ String.fromInt item.index ++ ":0") enBase koBase

                        Nothing ->
                            I18n.renderText (I18n.qualityLabelLocalized langMode item.quality)

                summaryNodes =
                    if List.isEmpty item.properties then
                        []

                    else
                        [ div [ class "doll-item-summary" ]
                            (I18n.renderPairedLines langMode
                                ("item_prop:" ++ String.fromInt item.index)
                                (List.take 2 item.properties)
                                (List.take 2 item.propertiesKo)
                                |> List.map (\node -> div [] [ node ])
                            )
                        ]

                innerNodes =
                    case slotSize of
                        Slot1x1 ->
                            [ div [ class "doll-item-name" ] [ displayNameHtml ] ]

                        Slot2x1 ->
                            [ div [ class "doll-item-text-col" ]
                                [ div [ class "doll-item-name" ] [ displayNameHtml ]
                                , div [ class "doll-item-basestat" ] [ baseStatHtml ]
                                ]
                            ]

                        Slot2x2 ->
                            [ div [ class "doll-item-name" ] [ displayNameHtml ]
                            , div [ class "doll-item-basestat" ] [ baseStatHtml ]
                            ]

                        Slot2x4 ->
                            [ div [ class "doll-item-name" ] [ displayNameHtml ]
                            , div [ class "doll-item-basestat" ] [ baseStatHtml ]
                            ]
                                ++ summaryNodes
            in
            div [ class "item-slot-inner" ] innerNodes


viewItemTileText : DisplayLanguageMode -> ItemCardView -> List (Html Msg)
viewItemTileText langMode item =
    let
        nameHtml =
            I18n.renderPair langMode ("item:" ++ item.code) item.nameEn item.nameKo
    in
    if item.width <= 1 && item.height <= 1 then
        [ div [ class "item-tile-name is-compact-1x1" ] [ nameHtml ] ]

    else
        [ div [ class "item-tile-name" ] [ nameHtml ]
        , div [ class "item-tile-type" ] [ I18n.renderText (I18n.qualityLabelLocalized langMode item.quality) ]
        ]


viewItemTileGraphic : DisplayLanguageMode -> ItemViewMode -> ItemCardView -> List (Html Msg)
viewItemTileGraphic langMode viewMode item =
    let
        titleStr =
            I18n.resolvePair langMode ("item:" ++ item.code) item.nameEn item.nameKo |> I18n.textOf

        qualityStr =
            I18n.qualityLabelLocalized langMode item.quality |> I18n.textOf
    in
    case viewMode of
        ItemViewText ->
            viewItemTileText langMode item

        ItemViewVectors ->
            case item.imageUrl of
                Just url ->
                    [ img
                        [ class "item-tile-img"
                        , src url
                        , alt titleStr
                        , title (titleStr ++ " (" ++ qualityStr ++ ")")
                        ]
                        []
                    ]

                Nothing ->
                    viewItemTileText langMode item


viewHeldItemGhost : DisplayLanguageMode -> ItemViewMode -> Maybe ItemCardView -> Maybe { x : Int, y : Int, vw : Int, vh : Int } -> Html Msg
viewHeldItemGhost langMode viewMode maybeItem maybePos =
    case ( maybeItem, maybePos ) of
        ( Just item, Just pos ) ->
            let
                wPx =
                    max 1 item.width * 40 - 4

                hPx =
                    max 1 item.height * 40 - 4
            in
            div
                [ classList
                    [ ( "held-item-ghost", True )
                    , ( qualityClass item.quality, True )
                    , ( "is-ethereal", item.isEthereal )
                    ]
                , attribute "data-testid" "held-item-ghost"
                , style "left" (String.fromInt pos.x ++ "px")
                , style "top" (String.fromInt pos.y ++ "px")
                , style "width" (String.fromInt wPx ++ "px")
                , style "height" (String.fromInt hPx ++ "px")
                ]
                (viewItemTileGraphic langMode viewMode item)

        _ ->
            text ""


viewHoverTooltip : DisplayLanguageMode -> Maybe Int -> Maybe { x : Int, y : Int, vw : Int, vh : Int } -> List ItemCardView -> Html Msg
viewHoverTooltip langMode maybeIdx maybePos items =
    case maybeIdx |> Maybe.andThen (\idx -> List.filter (\it -> it.index == idx) items |> List.head) of
        Nothing ->
            text ""

        Just item ->
            viewItemCardTooltip langMode "item-hover-tooltip" maybePos items item


viewSharedStashHoverTooltip : DisplayLanguageMode -> Maybe ( Int, Int ) -> Maybe { x : Int, y : Int, vw : Int, vh : Int } -> List ItemCardView -> List SharedStashTabView -> Html Msg
viewSharedStashHoverTooltip langMode maybeTarget maybePos allEquippedItems normalTabs =
    let
        maybeItem =
            maybeTarget
                |> Maybe.andThen
                    (\( pageIdx, itemIdx ) ->
                        normalTabs
                            |> List.filter (\tab -> tab.pageIndex == pageIdx)
                            |> List.head
                            |> Maybe.andThen (\tab -> List.filter (\it -> it.index == itemIdx) tab.items |> List.head)
                    )
    in
    case maybeItem of
        Nothing ->
            text ""

        Just item ->
            viewItemCardTooltip langMode "shared-stash-hover-tooltip" maybePos allEquippedItems item


viewAdvancedStashHoverTooltip : DisplayLanguageMode -> Maybe String -> Maybe { x : Int, y : Int, vw : Int, vh : Int } -> List AdvancedStashSlotView -> Html Msg
viewAdvancedStashHoverTooltip _ maybeCode maybePos slots =
    case maybeCode |> Maybe.andThen (\code -> List.filter (\s -> s.code == code) slots |> List.head) of
        Nothing ->
            text ""

        Just slot ->
            let
                posAttrs =
                    case maybePos of
                        Just pos ->
                            let
                                approxWidth =
                                    280

                                estimatedHeight =
                                    108

                                horizontalAttrs =
                                    if pos.x + 16 + approxWidth <= pos.vw - 10 then
                                        [ style "left" (String.fromInt (pos.x + 16) ++ "px") ]

                                    else if pos.x - 16 - approxWidth >= 10 then
                                        [ style "right" (String.fromInt (max 10 (pos.vw - pos.x + 16)) ++ "px") ]

                                    else
                                        [ style "left" (String.fromInt (max 10 (pos.vw - approxWidth - 10)) ++ "px") ]

                                verticalAttrs =
                                    if pos.y + 16 + estimatedHeight <= pos.vh - 10 then
                                        [ style "top" (String.fromInt (max 10 (pos.y + 16)) ++ "px") ]

                                    else if pos.y - 14 - estimatedHeight >= 10 then
                                        [ style "bottom" (String.fromInt (max 10 (pos.vh - pos.y + 14)) ++ "px") ]

                                    else
                                        [ style "top" "10px" ]
                            in
                            horizontalAttrs ++ verticalAttrs

                        Nothing ->
                            []

                statusLine =
                    if slot.present && slot.quantity > 0 then
                        "Quantity: " ++ String.fromInt slot.quantity ++ " / 99"

                    else
                        "Empty slot (0 / 99)"

                categoryLabel =
                    slot.category ++ " · " ++ slot.group
            in
            div ([ class "item-tooltip", attribute "data-testid" "shared-advanced-hover-tooltip" ] ++ posAttrs)
                [ div [ class "tooltip-title quality-normal" ]
                    [ text slot.name ]
                , div [ class "tooltip-base" ]
                    [ text (categoryLabel ++ " · " ++ slot.code) ]
                , div [ class "tooltip-prop" ]
                    [ text statusLine ]
                ]


viewItemCardTooltip : DisplayLanguageMode -> String -> Maybe { x : Int, y : Int, vw : Int, vh : Int } -> List ItemCardView -> ItemCardView -> Html Msg
viewItemCardTooltip langMode testIdAttr maybePos items item =
    let
        posAttrs =
            case maybePos of
                Just pos ->
                    let
                        approxWidth =
                            360

                        bonusSectionHeight bonus =
                            44 + (List.length bonus.lines * 20)

                        setGroupOverhead =
                            case ( item.setName, List.isEmpty item.setBonuses, List.isEmpty item.setPieces ) of
                                ( Nothing, True, True ) ->
                                    0

                                _ ->
                                    24
                                        + (if item.setName == Nothing then
                                            0

                                           else
                                            24
                                          )
                                        + List.sum (List.map bonusSectionHeight item.setBonuses)
                                        + (if List.isEmpty item.setPieces then
                                            0

                                           else
                                            24 + (((List.length item.setPieces + 1) // 2) * 24)
                                          )

                        estimatedHeight =
                            68
                                + (List.length item.baseAttributes * 18)
                                + (if List.isEmpty item.socketedNames then
                                    0

                                   else
                                    24
                                  )
                                + (List.length item.properties * 18)
                                + List.sum (List.map bonusSectionHeight item.pieceSetBonuses)
                                + setGroupOverhead

                        horizontalAttrs =
                            if pos.x + 16 + approxWidth <= pos.vw - 10 then
                                [ style "left" (String.fromInt (pos.x + 16) ++ "px") ]

                            else if pos.x - 16 - approxWidth >= 10 then
                                [ style "right" (String.fromInt (max 10 (pos.vw - pos.x + 16)) ++ "px") ]

                            else
                                [ style "left" (String.fromInt (max 10 (pos.vw - approxWidth - 10)) ++ "px") ]

                        verticalAttrs =
                            if pos.y + 16 + estimatedHeight <= pos.vh - 10 then
                                [ style "top" (String.fromInt (max 10 (pos.y + 16)) ++ "px") ]

                            else if pos.y - 14 - estimatedHeight >= 10 then
                                [ style "bottom" (String.fromInt (max 10 (pos.vh - pos.y + 14)) ++ "px") ]

                            else
                                [ style "bottom" "10px" ]
                    in
                    horizontalAttrs ++ verticalAttrs

                Nothing ->
                    [ style "right" "22px"
                    , style "bottom" "22px"
                    ]

        baseStatsNodes =
            if List.isEmpty item.baseAttributes then
                []

            else
                [ div [ class "tooltip-basestat" ]
                    (I18n.renderPairedLines langMode
                        ("item_base:" ++ String.fromInt item.index)
                        item.baseAttributes
                        item.baseAttributesKo
                        |> List.map (\node -> div [] [ node ])
                    )
                ]

        socketedNodes =
            if not (List.isEmpty item.socketedItems) then
                [ div [ class "tooltip-runes" ]
                    (I18n.uiHtml langMode UiSocketedPrefix
                        :: List.intersperse (text ", ")
                            (List.map
                                (\ch -> I18n.renderPair langMode ("socketed:" ++ ch.code) ch.nameEn ch.nameKo)
                                item.socketedItems
                            )
                    )
                ]

            else if List.isEmpty item.socketedNames then
                []

            else
                [ div [ class "tooltip-runes" ]
                    [ I18n.uiHtmlWithSuffix langMode UiSocketedPrefix (String.join ", " item.socketedNames)
                    ]
                ]

        unidentifiedNodes =
            if item.isIdentified then
                []

            else
                [ div [ class "tooltip-unidentified", attribute "data-testid" "tooltip-unidentified" ] [ I18n.uiHtml langMode UiUnidentified ] ]

        setDetailNodes =
            viewSetDetails langMode items item

        propNodes =
            I18n.renderPairedLines langMode
                ("item_prop:" ++ String.fromInt item.index)
                item.properties
                item.propertiesKo
                |> List.map (\propNode -> div [ class "tooltip-prop" ] [ propNode ])
    in
    div ([ class "item-tooltip", attribute "data-testid" testIdAttr ] ++ posAttrs)
        ([ div [ class ("tooltip-title " ++ qualityClass item.quality) ]
            [ I18n.renderPair langMode ("item:" ++ item.code) item.nameEn item.nameKo ]
         ]
            ++ unidentifiedNodes
            ++ [ div [ class "tooltip-base" ]
                    [ I18n.renderText (I18n.qualityLabelLocalized langMode item.quality)
                    , text
                        (" · ilvl "
                            ++ String.fromInt item.itemLevel
                            ++ " · "
                            ++ item.code
                            ++ " ("
                            ++ UiState.containerLabel item.container
                            ++ " "
                            ++ String.fromInt item.x
                            ++ ","
                            ++ String.fromInt item.y
                            ++ ")"
                        )
                    ]
               ]
            ++ baseStatsNodes
            ++ socketedNodes
            ++ propNodes
            ++ setDetailNodes
        )


viewShopHoverTooltip : DisplayLanguageMode -> Maybe String -> Maybe { x : Int, y : Int, vw : Int, vh : Int } -> List ShopRolledOfferView -> List ShopCatalogItemView -> Html Msg
viewShopHoverTooltip langMode maybeHoverKey maybePos offers catalog =
    let
        resolved =
            case maybeHoverKey of
                Nothing ->
                    Nothing

                Just key ->
                    if String.startsWith "cat:" key then
                        let
                            cid =
                                String.dropLeft 4 key
                        in
                        catalog
                            |> List.filter (\c -> c.catalogId == cid)
                            |> List.head
                            |> Maybe.map
                                (\c ->
                                    { nameEn = c.nameEn
                                    , nameKo = c.nameKo
                                    , code = c.code
                                    , quality = c.quality
                                    , summary = c.summary
                                    , properties = c.properties
                                    , propertiesKo = c.propertiesKo
                                    }
                                )

                    else
                        offers
                            |> List.filter (\o -> o.offerId == key)
                            |> List.head
                            |> Maybe.map
                                (\o ->
                                    { nameEn = o.nameEn
                                    , nameKo = o.nameKo
                                    , code = o.code
                                    , quality = o.quality
                                    , summary = o.summary
                                    , properties = o.properties
                                    , propertiesKo = o.propertiesKo
                                    }
                                )
    in
    case resolved of
        Nothing ->
            text ""

        Just offer ->
            let
                posAttrs =
                    case maybePos of
                        Just pos ->
                            let
                                approxWidth =
                                    340

                                estimatedHeight =
                                    90 + (List.length offer.properties * 18)

                                horizontalAttrs =
                                    if pos.x + 16 + approxWidth <= pos.vw - 10 then
                                        [ style "left" (String.fromInt (pos.x + 16) ++ "px") ]

                                    else if pos.x - 16 - approxWidth >= 10 then
                                        [ style "right" (String.fromInt (max 10 (pos.vw - pos.x + 16)) ++ "px") ]

                                    else
                                        [ style "left" (String.fromInt (max 10 (pos.vw - approxWidth - 10)) ++ "px") ]

                                verticalAttrs =
                                    if pos.y + 16 + estimatedHeight <= pos.vh - 10 then
                                        [ style "top" (String.fromInt (max 10 (pos.y + 16)) ++ "px") ]

                                    else if pos.y - 14 - estimatedHeight >= 10 then
                                        [ style "bottom" (String.fromInt (max 10 (pos.vh - pos.y + 14)) ++ "px") ]

                                    else
                                        [ style "top" "10px" ]
                            in
                            horizontalAttrs ++ verticalAttrs

                        Nothing ->
                            []

                propNodes =
                    I18n.renderPairedLines langMode
                        ("shop_prop:" ++ offer.code)
                        offer.properties
                        offer.propertiesKo
                        |> List.map (\propNode -> div [ class "tooltip-prop" ] [ propNode ])
            in
            div ([ class "item-tooltip", attribute "data-testid" "shop-hover-tooltip" ] ++ posAttrs)
                ([ div [ class ("tooltip-title " ++ qualityClass offer.quality) ]
                    [ I18n.renderPair langMode ("shop_item:" ++ offer.code) offer.nameEn offer.nameKo ]
                 , div [ class "tooltip-base" ]
                    [ I18n.renderText (I18n.qualityLabelLocalized langMode offer.quality)
                    , text
                        (" · "
                            ++ offer.summary
                            ++ " · "
                            ++ offer.code
                        )
                    ]
                 ]
                    ++ propNodes
                    ++ [ div [ class "tooltip-base", style "margin-top" "4px" ] [ I18n.uiHtml langMode UiClickToBuy ] ]
                )


viewSetDetails : DisplayLanguageMode -> List ItemCardView -> ItemCardView -> List (Html msg)
viewSetDetails langMode allItems item =
    let
        equippedNames =
            allItems
                |> List.filter (\entry -> entry.container == Equipment || entry.container == MercEquipment)
                |> List.map .nameEn

        isPieceEquipped pieceName =
            List.any (\eqName -> eqName == pieceName || String.contains pieceName eqName) equippedNames

        renderBonusGroup unitKey bonus =
            let
                groupClass =
                    if bonus.active then
                        "item-set-bonus is-active"

                    else
                        "item-set-bonus"

                stateNode =
                    if bonus.active then
                        I18n.uiHtml langMode UiSetActive

                    else
                        I18n.uiHtml langMode UiSetInactive

                optionClass =
                    if bonus.active then
                        "item-detail-set"

                    else
                        "item-detail-set item-detail-set-inactive"
            in
            Html.node "section"
                [ class groupClass ]
                [ div [ class "item-set-bonus-header" ]
                    [ div [ class "item-set-count" ]
                        [ I18n.uiHtmlWithPrefix langMode (String.fromInt bonus.requiredCount ++ " ") unitKey
                        ]
                    , div [ class "item-detail-set-state" ] [ stateNode ]
                    ]
                , div [ class "item-set-options" ]
                    (I18n.renderPairedLines langMode
                        ("set_bonus:" ++ item.code ++ ":" ++ String.fromInt bonus.requiredCount)
                        bonus.lines
                        bonus.linesKo
                        |> List.map (\lineNode -> div [ class optionClass ] [ lineNode ])
                    )
                ]

        pieceBonusNodes =
            List.map (renderBonusGroup UiSetItemsUnit) item.pieceSetBonuses

        setGroupNodes =
            case ( item.setName, List.isEmpty item.setBonuses, List.isEmpty item.setPieces ) of
                ( Nothing, True, True ) ->
                    []

                _ ->
                    let
                        headerNodes =
                            case item.setName of
                                Just name ->
                                    [ div [ class "tooltip-set-name" ]
                                        [ I18n.renderPair langMode ("set_name:" ++ item.code) name (Maybe.withDefault "" item.setNameKo) ]
                                    ]

                                Nothing ->
                                    []

                        bonusNodes =
                            List.map (renderBonusGroup UiSetBonusUnit) item.setBonuses

                        pairedPieces =
                            let
                                pairStep enRest koRest acc =
                                    case enRest of
                                        [] ->
                                            List.reverse acc

                                        enP :: enTail ->
                                            let
                                                ( koP, koTail ) =
                                                    case koRest of
                                                        k :: kt ->
                                                            ( k, kt )

                                                        [] ->
                                                            ( "", [] )
                                            in
                                            pairStep enTail koTail (( enP, koP ) :: acc)
                            in
                            pairStep item.setPieces item.setPiecesKo []

                        pieceNodes =
                            if List.isEmpty item.setPieces then
                                []

                            else
                                [ div [ class "item-set-pieces" ]
                                    (List.indexedMap
                                        (\idx ( pieceEn, pieceKo ) ->
                                            span
                                                [ classList
                                                    [ ( "item-set-piece-chip", True )
                                                    , ( "is-equipped", isPieceEquipped pieceEn )
                                                    ]
                                                ]
                                                [ I18n.renderPair langMode ("set_piece:" ++ item.code ++ ":" ++ String.fromInt idx) pieceEn pieceKo ]
                                        )
                                        pairedPieces
                                    )
                                ]
                    in
                    [ div [ class "tooltip-set-group" ] (headerNodes ++ bonusNodes ++ pieceNodes) ]
    in
    pieceBonusNodes ++ setGroupNodes


viewInlineIntInput : UiState -> String -> String -> Int -> String -> Html Msg
viewInlineIntInput ui className fieldKey currentVal tid =
    let
        serverVal =
            String.fromInt currentVal

        onEnterOrEscape =
            on "keydown"
                (Decode.field "key" Decode.string
                    |> Decode.andThen
                        (\k ->
                            case k of
                                "Enter" ->
                                    Decode.succeed CommitFocusedInput

                                "Escape" ->
                                    Decode.succeed CancelFocusedInput

                                _ ->
                                    Decode.fail "ignore key"
                        )
                )
    in
    input
        [ class className
        , type_ "text"
        , value (UiState.focusedDraftValue ui fieldKey serverVal)
        , attribute "data-testid" tid
        , onFocus (FocusField fieldKey serverVal)
        , onInput EditFocusedInput
        , onBlur CommitFocusedInput
        , onEnterOrEscape
        ]
        []


viewGoldInlineEditor : UiState -> String -> String -> Int -> Int -> String -> Html Msg
viewGoldInlineEditor ui fieldKey labelText currentVal maxVal tid =
    div [ class "gold-inline-editor" ]
        [ span [] [ text (labelText ++ ":") ]
        , viewInlineIntInput ui "gold-inline-input" fieldKey currentVal tid
        , span [ class "gold-inline-max" ] [ text ("/ " ++ String.fromInt maxVal) ]
        ]


viewSocketedItemsSection : DisplayLanguageMode -> ItemCardView -> Html Msg
viewSocketedItemsSection langMode item =
    let
        filledCount =
            List.length item.socketedItems

        totalCount =
            max item.socketCount filledCount

        emptyCount =
            max 0 (totalCount - filledCount)
    in
    if totalCount <= 0 then
        text ""

    else
        div [ class "socketed-viewer", attribute "data-testid" "socketed-items-viewer" ]
            [ div [ class "socketed-viewer-header" ]
                [ span [] [ I18n.uiHtml langMode UiSocketedGemsRunes ]
                , span [] [ text (String.fromInt filledCount ++ " / " ++ String.fromInt totalCount) ]
                ]
            , div [ class "socketed-slot-list" ]
                (List.map (viewSocketedSlotCard langMode) item.socketedItems
                    ++ List.repeat emptyCount
                        (div [ class "socketed-empty-slot" ] [ I18n.uiHtml langMode UiEmptySocket ])
                )
            ]


viewSocketedSlotCard : DisplayLanguageMode -> SocketedItemView -> Html Msg
viewSocketedSlotCard langMode child =
    let
        nameStr =
            I18n.resolvePair langMode ("socketed:" ++ child.code) child.nameEn child.nameKo |> I18n.textOf
    in
    div [ class "socketed-slot-card" ]
        [ case child.imageUrl of
            Just url ->
                img [ class "socketed-slot-thumb", src url, alt nameStr ] []

            Nothing ->
                span [ class "item-editor-stat-id-badge" ] [ text child.code ]
        , div [ class "socketed-slot-body" ]
            [ div [ class ("socketed-slot-name " ++ qualityClass child.quality) ]
                [ I18n.renderPair langMode ("socketed:" ++ child.code) child.nameEn child.nameKo ]
            , if List.isEmpty child.properties then
                text ""

              else
                ul [ class "socketed-slot-props" ]
                    (I18n.renderPairedLines langMode
                        ("socketed_prop:" ++ child.code)
                        child.properties
                        child.propertiesKo
                        |> List.map (\node -> li [] [ node ])
                    )
            ]
        ]


gridBackgroundCells : Int -> Int -> List (Html Msg)
gridBackgroundCells cols rows =
    List.repeat (cols * rows) (div [ class "grid-cell" ] [])

