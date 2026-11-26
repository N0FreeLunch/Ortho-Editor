module Component.Containers.Shared exposing (..)

import Generated.Protocol exposing (CharacterStatsView, ContainerCountsView, ContainerKind(..), ItemCardView, ItemQualityKind(..), MercSummaryView, PackedSkillSpecView, ParamCatalogView, ParamOptionView, SessionView, SetBonusView, ShopCatalogItemView, ShopRolledOfferView, SocketedItemView, StatCatalogEntryView, StatParamKind(..))
import Html exposing (Html, button, div, h2, h3, img, input, li, option, section, select, span, text, ul)
import Html.Attributes exposing (alt, attribute, checked, class, classList, disabled, id, placeholder, readonly, selected, src, style, title, type_, value)
import Html.Events exposing (custom, on, onBlur, onClick, onFocus, onInput, onMouseEnter, onMouseLeave)
import Json.Decode as Decode
import State.Spatial as SpatialState exposing (ItemMenuState(..), ItemViewMode(..))
import State.UiState as UiState exposing (StashTab(..), UiState)
import Update exposing (Msg(..))


findHeldItem : SessionView -> Maybe ItemCardView
findHeldItem session =
    session.selectedMoveItemIndex
        |> Maybe.andThen
            (\idx ->
                (session.items ++ session.mercItems ++ session.mercReplacedItems)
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


viewSizedEquipGraphic : ItemViewMode -> EquipSlotSize -> Int -> Int -> ItemCardView -> Html Msg
viewSizedEquipGraphic viewMode slotSize cellW cellH item =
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
                                , alt item.nameEn
                                , title (item.nameEn ++ " (" ++ UiState.qualityLabel item.quality ++ ")")
                                ]
                                []
                            ]

                        Nothing ->
                            [ div [ class "doll-item-name" ] [ text item.nameEn ] ]
            in
            div
                [ class "equip-item-box"
                , style "width" (String.fromInt wPx ++ "px")
                , style "height" (String.fromInt hPx ++ "px")
                ]
                graphicBody

        ItemViewText ->
            let
                baseStatText =
                    List.head item.baseAttributes
                        |> Maybe.withDefault (UiState.qualityLabel item.quality)

                summaryNodes =
                    if List.isEmpty item.properties then
                        []

                    else
                        [ div [ class "doll-item-summary" ]
                            (item.properties
                                |> List.take 2
                                |> List.map (\line -> div [] [ text line ])
                            )
                        ]

                innerNodes =
                    case slotSize of
                        Slot1x1 ->
                            [ div [ class "doll-item-name" ] [ text item.nameEn ] ]

                        Slot2x1 ->
                            [ div [ class "doll-item-text-col" ]
                                [ div [ class "doll-item-name" ] [ text item.nameEn ]
                                , div [ class "doll-item-basestat" ] [ text baseStatText ]
                                ]
                            ]

                        Slot2x2 ->
                            [ div [ class "doll-item-name" ] [ text item.nameEn ]
                            , div [ class "doll-item-basestat" ] [ text baseStatText ]
                            ]

                        Slot2x4 ->
                            [ div [ class "doll-item-name" ] [ text item.nameEn ]
                            , div [ class "doll-item-basestat" ] [ text baseStatText ]
                            ]
                                ++ summaryNodes
            in
            div [ class "item-slot-inner" ] innerNodes


viewItemTileText : ItemCardView -> List (Html Msg)
viewItemTileText item =
    if item.width <= 1 && item.height <= 1 then
        [ div [ class "item-tile-name is-compact-1x1" ] [ text item.nameEn ] ]

    else
        [ div [ class "item-tile-name" ] [ text item.nameEn ]
        , div [ class "item-tile-type" ] [ text (UiState.qualityLabel item.quality) ]
        ]


viewItemTileGraphic : ItemViewMode -> ItemCardView -> List (Html Msg)
viewItemTileGraphic viewMode item =
    case viewMode of
        ItemViewText ->
            viewItemTileText item

        ItemViewVectors ->
            case item.imageUrl of
                Just url ->
                    [ img
                        [ class "item-tile-img"
                        , src url
                        , alt item.nameEn
                        , title (item.nameEn ++ " (" ++ UiState.qualityLabel item.quality ++ ")")
                        ]
                        []
                    ]

                Nothing ->
                    viewItemTileText item


viewHeldItemGhost : ItemViewMode -> Maybe ItemCardView -> Maybe { x : Int, y : Int, vw : Int, vh : Int } -> Html Msg
viewHeldItemGhost viewMode maybeItem maybePos =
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
                    ]
                , attribute "data-testid" "held-item-ghost"
                , style "left" (String.fromInt pos.x ++ "px")
                , style "top" (String.fromInt pos.y ++ "px")
                , style "width" (String.fromInt wPx ++ "px")
                , style "height" (String.fromInt hPx ++ "px")
                ]
                (viewItemTileGraphic viewMode item)

        _ ->
            text ""


viewHoverTooltip : Maybe Int -> Maybe { x : Int, y : Int, vw : Int, vh : Int } -> List ItemCardView -> Html Msg
viewHoverTooltip maybeIdx maybePos items =
    case maybeIdx |> Maybe.andThen (\idx -> List.filter (\it -> it.index == idx) items |> List.head) of
        Nothing ->
            text ""

        Just item ->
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
                            (List.map (\line -> div [] [ text line ]) item.baseAttributes)
                        ]

                socketedNodes =
                    if List.isEmpty item.socketedNames then
                        []

                    else
                        [ div [ class "tooltip-runes" ]
                            [ text ("Socketed: " ++ String.join ", " item.socketedNames) ]
                        ]

                unidentifiedNodes =
                    if item.isIdentified then
                        []

                    else
                        [ div [ class "tooltip-unidentified", attribute "data-testid" "tooltip-unidentified" ] [ text "Unidentified" ] ]

                setDetailNodes =
                    viewSetDetails items item
            in
            div ([ class "item-tooltip", attribute "data-testid" "item-hover-tooltip" ] ++ posAttrs)
                ([ div [ class ("tooltip-title " ++ qualityClass item.quality) ] [ text item.nameEn ]
                 ]
                    ++ unidentifiedNodes
                    ++ [ div [ class "tooltip-base" ]
                            [ text
                                (UiState.qualityLabel item.quality
                                    ++ " · ilvl "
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
                    ++ List.map (\prop -> div [ class "tooltip-prop" ] [ text prop ]) item.properties
                    ++ setDetailNodes
                )


viewShopHoverTooltip : Maybe String -> Maybe { x : Int, y : Int, vw : Int, vh : Int } -> List ShopRolledOfferView -> List ShopCatalogItemView -> Html Msg
viewShopHoverTooltip maybeHoverKey maybePos offers catalog =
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
                                    , code = c.code
                                    , quality = c.quality
                                    , summary = c.summary
                                    , properties = c.properties
                                    }
                                )

                    else
                        offers
                            |> List.filter (\o -> o.offerId == key)
                            |> List.head
                            |> Maybe.map
                                (\o ->
                                    { nameEn = o.nameEn
                                    , code = o.code
                                    , quality = o.quality
                                    , summary = o.summary
                                    , properties = o.properties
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
            in
            div ([ class "item-tooltip", attribute "data-testid" "shop-hover-tooltip" ] ++ posAttrs)
                ([ div [ class ("tooltip-title " ++ qualityClass offer.quality) ] [ text offer.nameEn ]
                 , div [ class "tooltip-base" ]
                    [ text
                        (UiState.qualityLabel offer.quality
                            ++ " · "
                            ++ offer.summary
                            ++ " · "
                            ++ offer.code
                        )
                    ]
                 ]
                    ++ List.map (\prop -> div [ class "tooltip-prop" ] [ text prop ]) offer.properties
                    ++ [ div [ class "tooltip-base", style "margin-top" "4px" ] [ text "Click to buy into Inventory" ] ]
                )


viewSetDetails : List ItemCardView -> ItemCardView -> List (Html msg)
viewSetDetails allItems item =
    let
        equippedNames =
            allItems
                |> List.filter (\entry -> entry.container == Equipment || entry.container == MercEquipment)
                |> List.map .nameEn

        isPieceEquipped pieceName =
            List.any (\eqName -> eqName == pieceName || String.contains pieceName eqName) equippedNames

        renderBonusGroup unitLabel bonus =
            let
                groupClass =
                    if bonus.active then
                        "item-set-bonus is-active"

                    else
                        "item-set-bonus"

                stateLabel =
                    if bonus.active then
                        "Active"

                    else
                        "Inactive"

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
                        [ text (String.fromInt bonus.requiredCount ++ " " ++ unitLabel) ]
                    , div [ class "item-detail-set-state" ] [ text stateLabel ]
                    ]
                , div [ class "item-set-options" ]
                    (List.map (\line -> div [ class optionClass ] [ text line ]) bonus.lines)
                ]

        pieceBonusNodes =
            List.map (renderBonusGroup "ITEMS") item.pieceSetBonuses

        setGroupNodes =
            case ( item.setName, List.isEmpty item.setBonuses, List.isEmpty item.setPieces ) of
                ( Nothing, True, True ) ->
                    []

                _ ->
                    let
                        headerNodes =
                            case item.setName of
                                Just name ->
                                    [ div [ class "tooltip-set-name" ] [ text name ] ]

                                Nothing ->
                                    []

                        bonusNodes =
                            List.map (renderBonusGroup "SET") item.setBonuses

                        pieceNodes =
                            if List.isEmpty item.setPieces then
                                []

                            else
                                [ div [ class "item-set-pieces" ]
                                    (List.map
                                        (\piece ->
                                            span
                                                [ classList
                                                    [ ( "item-set-piece-chip", True )
                                                    , ( "is-equipped", isPieceEquipped piece )
                                                    ]
                                                ]
                                                [ text piece ]
                                        )
                                        item.setPieces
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


viewSocketedItemsSection : ItemCardView -> Html Msg
viewSocketedItemsSection item =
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
                [ span [] [ text "Socketed Gems / Runes" ]
                , span [] [ text (String.fromInt filledCount ++ " / " ++ String.fromInt totalCount) ]
                ]
            , div [ class "socketed-slot-list" ]
                (List.map viewSocketedSlotCard item.socketedItems
                    ++ List.repeat emptyCount
                        (div [ class "socketed-empty-slot" ] [ text "Empty Socket" ])
                )
            ]


viewSocketedSlotCard : SocketedItemView -> Html Msg
viewSocketedSlotCard child =
    div [ class "socketed-slot-card" ]
        [ case child.imageUrl of
            Just url ->
                img [ class "socketed-slot-thumb", src url, alt child.nameEn ] []

            Nothing ->
                span [ class "item-editor-stat-id-badge" ] [ text child.code ]
        , div [ class "socketed-slot-body" ]
            [ div [ class ("socketed-slot-name " ++ qualityClass child.quality) ] [ text child.nameEn ]
            , if List.isEmpty child.properties then
                text ""

              else
                ul [ class "socketed-slot-props" ]
                    (List.map (\line -> li [] [ text line ]) child.properties)
            ]
        ]


gridBackgroundCells : Int -> Int -> List (Html Msg)
gridBackgroundCells cols rows =
    List.repeat (cols * rows) (div [ class "grid-cell" ] [])

