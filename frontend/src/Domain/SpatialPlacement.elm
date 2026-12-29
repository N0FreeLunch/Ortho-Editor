module Domain.SpatialPlacement exposing
    ( ContainerGeometry(..)
    , DropTarget
    , QuickMoveOrigin
    , SubCellOffset
    , clampDropAnchor
    , containerGeometry
    , containerGridDims
    , dropTargetFromItem
    , equipAcceptedLabels
    , equipmentBodyLocFromLabel
    , findItemAtDropTarget
    , findSessionItem
    , findStoredItem
    , preserveQuickMoveOriginOnHover
    , preserveQuickMoveOriginOnTarget
    , resolveGridDropAnchor
    , resolveGridDropAnchorWithSub
    )

{-| Spatial placement domain for 2D container grids, 1D equipment/mercenary body slots,
ghost-centered multi-cell drop anchoring, and spatial quick-move undo origin tracking.

All spatial geometry decisions (grid bounds, body-location slot aliases, covering-pocket
anchor math, and active-draft item lookup precedence) have their single owner here.
-}

import Generated.Protocol
    exposing
        ( AllowedMoveTargetView
        , ContainerKind(..)
        , ItemCardView
        , SessionView
        )


{-| Target coordinate in a container.
For 2D grids (`Inventory`, `Stash`, `Cube`, `Belt`, `TempInventory`), `(x, y)` is the cell coordinate.
For 1D body-slot containers (`Equipment`, `MercEquipment`), `x` is the body location index and `y` is `0`.
-}
type alias DropTarget =
    { container : ContainerKind
    , x : Int
    , y : Int
    }


{-| Quadrant sub-cell hint `(qx, qy)` within a hovered grid cell (`0` or `1` per axis),
used to break even-width/even-height centering ties smoothly under the cursor.
-}
type alias SubCellOffset =
    ( Int, Int )


{-| Records the vacated spatial footprint of a quick-moved item so that pressing the
same hotkey again while hovering the vacated region triggers a spatial Undo.
-}
type alias QuickMoveOrigin =
    { itemIndex : Int
    , destContainer : ContainerKind
    , container : ContainerKind
    , x : Int
    , y : Int
    , width : Int
    , height : Int
    , sentRevision : Int
    }


{-| Explicit spatial topology classification for every `ContainerKind`. -}
type ContainerGeometry
    = Grid2D { cols : Int, rows : Int }
    | BodySlot1D
    | NonSpatial


{-| Classify the spatial geometry of a container. -}
containerGeometry : ContainerKind -> ContainerGeometry
containerGeometry kind =
    case kind of
        Inventory ->
            Grid2D { cols = 10, rows = 4 }

        Stash ->
            Grid2D { cols = 10, rows = 10 }

        SharedStash1 ->
            Grid2D { cols = 10, rows = 10 }

        SharedStash2 ->
            Grid2D { cols = 10, rows = 10 }

        SharedStash3 ->
            Grid2D { cols = 10, rows = 10 }

        SharedStash4 ->
            Grid2D { cols = 10, rows = 10 }

        SharedStash5 ->
            Grid2D { cols = 10, rows = 10 }

        Cube ->
            Grid2D { cols = 3, rows = 4 }

        Belt ->
            Grid2D { cols = 4, rows = 4 }

        TempInventory ->
            Grid2D { cols = 9, rows = 4 }

        Equipment ->
            BodySlot1D

        MercEquipment ->
            BodySlot1D

        MercReplaced ->
            BodySlot1D

        _ ->
            NonSpatial


{-| Grid dimensions `(cols, rows)` for 2D containers, or `Nothing` for 1D/non-spatial containers. -}
containerGridDims : ContainerKind -> Maybe ( Int, Int )
containerGridDims kind =
    case containerGeometry kind of
        Grid2D { cols, rows } ->
            Just ( cols, rows )

        BodySlot1D ->
            Nothing

        NonSpatial ->
            Nothing


{-| Single source of truth mapping Diablo II equipment body-location IDs (1..12)
to all accepted display slot label aliases emitted by Rust projections.
-}
equipmentBodyLocTable : List ( Int, List String )
equipmentBodyLocTable =
    [ ( 1, [ "Head", "Helm" ] )
    , ( 2, [ "Amulet", "Neck" ] )
    , ( 3, [ "Armor", "Torso", "Body" ] )
    , ( 4, [ "Weapon1", "Right Hand" ] )
    , ( 5, [ "Weapon2", "Left Hand", "Shield" ] )
    , ( 6, [ "Ring1", "Left Finger" ] )
    , ( 7, [ "Ring2", "Right Finger" ] )
    , ( 8, [ "Belt", "Waist" ] )
    , ( 9, [ "Boots", "Feet" ] )
    , ( 10, [ "Gloves", "Hands" ] )
    , ( 11, [ "Weapon1Swap" ] )
    , ( 12, [ "Weapon2Swap" ] )
    ]


{-| Resolve a paperdoll slot label alias to its canonical 1-based body location ID. -}
equipmentBodyLocFromLabel : String -> Maybe Int
equipmentBodyLocFromLabel lbl =
    equipmentBodyLocTable
        |> List.filter (\( _, aliases ) -> List.member lbl aliases)
        |> List.head
        |> Maybe.map Tuple.first


{-| Return all accepted slot label aliases for a given 1-based body location ID. -}
equipAcceptedLabels : Int -> List String
equipAcceptedLabels bodyLoc =
    equipmentBodyLocTable
        |> List.filter (\( loc, _ ) -> loc == bodyLoc)
        |> List.head
        |> Maybe.map Tuple.second
        |> Maybe.withDefault []


{-| Clamp a top-left anchor `(targetX, targetY)` so an item of size `(itemW, itemH)`
stays strictly within the container's 2D grid bounds.
-}
clampDropAnchor : ContainerKind -> Int -> Int -> Int -> Int -> ( Int, Int )
clampDropAnchor kind itemW itemH targetX targetY =
    case containerGridDims kind of
        Just ( cols, rows ) ->
            let
                w =
                    max 1 itemW

                h =
                    max 1 itemH
            in
            ( clamp 0 (max 0 (cols - w)) targetX
            , clamp 0 (max 0 (rows - h)) targetY
            )

        Nothing ->
            ( targetX, targetY )


{-| Resolve a centered top-left anchor for a multi-cell item using the default sub-cell `(1, 1)`. -}
resolveGridDropAnchor : List AllowedMoveTargetView -> ContainerKind -> Int -> Int -> Int -> Int -> ( Int, Int )
resolveGridDropAnchor allowedTargets kind itemW itemH targetX targetY =
    resolveGridDropAnchorWithSub allowedTargets kind itemW itemH targetX targetY ( 1, 1 )


{-| Resolve a ghost-centered top-left anchor for a multi-cell item given the hovered cell
`(targetX, targetY)` and cursor sub-cell quadrant `(qx, qy)`.
-}
resolveGridDropAnchorWithSub : List AllowedMoveTargetView -> ContainerKind -> Int -> Int -> Int -> Int -> SubCellOffset -> ( Int, Int )
resolveGridDropAnchorWithSub _ kind itemW itemH targetX targetY ( qx, qy ) =
    case containerGridDims kind of
        Nothing ->
            ( targetX, targetY )

        Just _ ->
            let
                w =
                    max 1 itemW

                h =
                    max 1 itemH

                preferredX =
                    if modBy 2 w == 0 then
                        targetX - (w // 2) + clamp 0 1 qx

                    else
                        targetX - ((w - 1) // 2)

                preferredY =
                    if modBy 2 h == 0 then
                        targetY - (h // 2) + clamp 0 1 qy

                    else
                        targetY - ((h - 1) // 2)
            in
            clampDropAnchor kind w h preferredX preferredY


{-| Look up an item by index across all stored containers (`items`, `tempItems`, `mercItems`,
`mercReplacedItems`, and `sharedStash.normalTabs`), ignoring any active forge draft overlay.
-}
findStoredItem : SessionView -> Int -> Maybe ItemCardView
findStoredItem session idx =
    let
        sharedNormalItems =
            session.sharedStash
                |> Maybe.map (.normalTabs >> List.concatMap .items)
                |> Maybe.withDefault []
    in
    (session.items ++ session.tempItems ++ session.mercItems ++ session.mercReplacedItems ++ sharedNormalItems)
        |> List.filter (\it -> it.index == idx)
        |> List.head


{-| Look up an item by index with Active Forge Draft precedence:
when `session.activeItemDraft` targets `idx`, its staged `card` takes precedence over stored items.
-}
findSessionItem : Maybe SessionView -> Int -> Maybe ItemCardView
findSessionItem maybeSession idx =
    maybeSession
        |> Maybe.andThen
            (\s ->
                case s.activeItemDraft of
                    Just draft ->
                        if draft.itemIndex == idx then
                            Just draft.card

                        else
                            findStoredItem s idx

                    Nothing ->
                        findStoredItem s idx
            )


{-| Derive an initial `DropTarget` centered on an item's current location when picking it up. -}
dropTargetFromItem : ItemCardView -> Maybe DropTarget
dropTargetFromItem item =
    case item.container of
        Equipment ->
            item.slotLabel
                |> Maybe.andThen equipmentBodyLocFromLabel
                |> Maybe.map (\loc -> { container = Equipment, x = loc, y = 0 })

        MercEquipment ->
            Just { container = MercEquipment, x = item.x, y = 0 }

        Belt ->
            Just { container = Belt, x = item.x, y = item.y }

        Inventory ->
            Just
                { container = Inventory
                , x = item.x + ((max 1 item.width - 1) // 2)
                , y = item.y + ((max 1 item.height - 1) // 2)
                }

        Stash ->
            Just
                { container = Stash
                , x = item.x + ((max 1 item.width - 1) // 2)
                , y = item.y + ((max 1 item.height - 1) // 2)
                }

        Cube ->
            Just
                { container = Cube
                , x = item.x + ((max 1 item.width - 1) // 2)
                , y = item.y + ((max 1 item.height - 1) // 2)
                }

        TempInventory ->
            Just
                { container = TempInventory
                , x = item.x + ((max 1 item.width - 1) // 2)
                , y = item.y + ((max 1 item.height - 1) // 2)
                }

        SharedStash1 ->
            Just
                { container = SharedStash1
                , x = item.x + ((max 1 item.width - 1) // 2)
                , y = item.y + ((max 1 item.height - 1) // 2)
                }

        SharedStash2 ->
            Just
                { container = SharedStash2
                , x = item.x + ((max 1 item.width - 1) // 2)
                , y = item.y + ((max 1 item.height - 1) // 2)
                }

        SharedStash3 ->
            Just
                { container = SharedStash3
                , x = item.x + ((max 1 item.width - 1) // 2)
                , y = item.y + ((max 1 item.height - 1) // 2)
                }

        SharedStash4 ->
            Just
                { container = SharedStash4
                , x = item.x + ((max 1 item.width - 1) // 2)
                , y = item.y + ((max 1 item.height - 1) // 2)
                }

        SharedStash5 ->
            Just
                { container = SharedStash5
                , x = item.x + ((max 1 item.width - 1) // 2)
                , y = item.y + ((max 1 item.height - 1) // 2)
                }

        _ ->
            Nothing


{-| Find the index of the item currently occupying `tgt` in the given `SessionView`.
Used after a move completes to re-anchor hover state onto the newly placed item.
-}
findItemAtDropTarget : SessionView -> DropTarget -> Maybe Int
findItemAtDropTarget session tgt =
    let
        pool =
            case tgt.container of
                MercEquipment ->
                    session.mercItems

                MercReplaced ->
                    session.mercReplacedItems

                TempInventory ->
                    session.tempItems ++ session.items

                SharedStash1 ->
                    session.sharedStash
                        |> Maybe.map (.normalTabs >> List.concatMap .items)
                        |> Maybe.withDefault []

                SharedStash2 ->
                    session.sharedStash
                        |> Maybe.map (.normalTabs >> List.concatMap .items)
                        |> Maybe.withDefault []

                SharedStash3 ->
                    session.sharedStash
                        |> Maybe.map (.normalTabs >> List.concatMap .items)
                        |> Maybe.withDefault []

                SharedStash4 ->
                    session.sharedStash
                        |> Maybe.map (.normalTabs >> List.concatMap .items)
                        |> Maybe.withDefault []

                SharedStash5 ->
                    session.sharedStash
                        |> Maybe.map (.normalTabs >> List.concatMap .items)
                        |> Maybe.withDefault []

                _ ->
                    session.items

        matchesTarget it =
            if it.container /= tgt.container then
                False

            else
                case tgt.container of
                    Equipment ->
                        case it.slotLabel of
                            Just lbl ->
                                List.member lbl (equipAcceptedLabels tgt.x)

                            Nothing ->
                                False

                    MercEquipment ->
                        it.x == tgt.x

                    MercReplaced ->
                        it.x == tgt.x

                    _ ->
                        let
                            w =
                                max 1 it.width

                            h =
                                max 1 it.height
                        in
                        tgt.x >= it.x && tgt.x < it.x + w && tgt.y >= it.y && tgt.y < it.y + h
    in
    pool
        |> List.filter matchesTarget
        |> List.head
        |> Maybe.map .index


{-| Spatial undo retention rule when hovered item changes:
preserve `QuickMoveOrigin` if hover stays on the same item or clears (vacated slot),
and discard it as soon as the user hovers a different item.
-}
preserveQuickMoveOriginOnHover : Maybe Int -> Maybe QuickMoveOrigin -> Maybe QuickMoveOrigin
preserveQuickMoveOriginOnHover maybeHoveredIdx currentOrigin =
    case ( maybeHoveredIdx, currentOrigin ) of
        ( Just idx, Just origin ) ->
            if origin.itemIndex == idx then
                Just origin

            else
                Nothing

        ( Nothing, existing ) ->
            existing

        _ ->
            Nothing


{-| Spatial undo retention rule when hovered drop target changes:
preserve `QuickMoveOrigin` only while the cursor remains inside the vacated footprint
(or on the same 1D body-slot container).
-}
preserveQuickMoveOriginOnTarget : Maybe DropTarget -> Maybe QuickMoveOrigin -> Maybe QuickMoveOrigin
preserveQuickMoveOriginOnTarget maybeTarget currentOrigin =
    case ( maybeTarget, currentOrigin ) of
        ( Just t, Just origin ) ->
            if t.container /= origin.container then
                Nothing

            else
                case containerGeometry origin.container of
                    BodySlot1D ->
                        Just origin

                    _ ->
                        if
                            t.x >= origin.x
                                && t.x < origin.x + max 1 origin.width
                                && t.y >= origin.y
                                && t.y < origin.y + max 1 origin.height
                        then
                            Just origin

                        else
                            Nothing

        _ ->
            Nothing
