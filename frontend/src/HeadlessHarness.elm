module HeadlessHarness exposing (main)

import Bridge.Ports as Ports
import Generated.Protocol as Protocol
    exposing
        ( ContainerKind(..)
        , DifficultyMode(..)
        , EditMode(..)
        , ManufactureItemSpec
        , ManufactureKind(..)
        , ManufactureRollPolicy(..)
        , ManufactureStaffmodView
        , RejectionCode(..)
        , ShopSpawnTarget(..)
        , SuggestedRecovery(..)
        , difficultyModeDecoder
        , editModeDecoder
        , uiIntentEncoder
        )
import Json.Decode
import Json.Encode
import State.Progression as ProgressionState exposing (DragKind(..), PaintMode(..))
import State.Spatial as SpatialState
import State.UiState exposing (ViewTab(..))
import Update exposing (Model, Msg(..), OutMsg(..))


type HarnessMsg
    = FromUpdate Msg
    | FromHarnessCommand Json.Decode.Value


main : Program Json.Decode.Value Model HarnessMsg
main =
    Platform.worker
        { init = \_ -> ( Update.init, emitSnapshot Update.init )
        , update = update
        , subscriptions =
            \_ ->
                Sub.batch
                    [ Ports.receiveSessionEnvelope (ReceiveSessionEnvelope >> FromUpdate)
                    , Ports.receiveHarnessCommand FromHarnessCommand
                    ]
        }


update : HarnessMsg -> Model -> ( Model, Cmd HarnessMsg )
update hMsg model =
    case hMsg of
        FromUpdate msg ->
            let
                ( nextModel, outMsg ) =
                    Update.update msg model
            in
            ( nextModel
            , Cmd.batch
                [ outMsgToCmd outMsg
                , emitSnapshot nextModel
                ]
            )

        FromHarnessCommand rawCmd ->
            case Json.Decode.decodeValue commandDecoder rawCmd of
                Ok msg ->
                    let
                        ( nextModel, outMsg ) =
                            Update.update msg model
                    in
                    ( nextModel
                    , Cmd.batch
                        [ outMsgToCmd outMsg
                        , emitSnapshot nextModel
                        ]
                    )

                Err err ->
                    let
                        detail =
                            Json.Decode.errorToString err

                        nextUi =
                            State.UiState.setStatusBanner (Just ("Harness command decode error: " ++ detail)) model.ui

                        nextModel =
                            { model | lastDecodeError = Just detail, ui = nextUi }
                    in
                    ( nextModel, emitSnapshot nextModel )


outMsgToCmd : OutMsg -> Cmd HarnessMsg
outMsgToCmd outMsg =
    case outMsg of
        NoOut ->
            Cmd.none

        EmitIntent intent ->
            Ports.sendIntent (uiIntentEncoder intent)

        EmitIntents intents ->
            Cmd.batch (List.map (uiIntentEncoder >> Ports.sendIntent) intents)

        ReportDecodeError _ ->
            Cmd.none

        RequestSharedStashProbe ->
            Cmd.none

        RequestSharedStashLoadPath _ ->
            Cmd.none

        RequestSharedStashBrowse _ ->
            Cmd.none

        RequestSharedStashSave ->
            Cmd.none

        RequestSharedStashSaveAs _ ->
            Cmd.none


commandDecoder : Json.Decode.Decoder Msg
commandDecoder =
    Json.Decode.field "kind" Json.Decode.string
        |> Json.Decode.andThen
            (\kind ->
                case kind of
                    "SwitchView" ->
                        Json.Decode.field "view" viewTabDecoder
                            |> Json.Decode.map SwitchView

                    "SelectResDifficulty" ->
                        Json.Decode.field "difficulty" difficultyModeDecoder
                            |> Json.Decode.map SelectResDifficulty

                    "SelectSkillMode" ->
                        Json.Decode.field "mode" editModeDecoder
                            |> Json.Decode.map SelectSkillMode

                    "AdjustMercLevel" ->
                        Json.Decode.field "delta" Json.Decode.int
                            |> Json.Decode.map AdjustMercLevel

                    "SetMercLevelExact" ->
                        Json.Decode.field "level" Json.Decode.int
                            |> Json.Decode.map SetMercLevelExact

                    "SelectMercAct" ->
                        Json.Decode.field "actIndex" Json.Decode.int
                            |> Json.Decode.map SelectMercAct

                    "SelectProgressionDifficulty" ->
                        Json.Decode.field "difficulty" difficultyModeDecoder
                            |> Json.Decode.map SelectProgressionDifficulty

                    "TogglePaintMode" ->
                        Json.Decode.field "mode" paintModeDecoder
                            |> Json.Decode.map TogglePaintMode

                    "ClickQuestTile" ->
                        Json.Decode.map2 ClickQuestTile
                            (Json.Decode.field "difficulty" difficultyModeDecoder)
                            (Json.Decode.field "key" Json.Decode.string)

                    "ClickWaypointTile" ->
                        Json.Decode.map2 ClickWaypointTile
                            (Json.Decode.field "difficulty" difficultyModeDecoder)
                            (Json.Decode.field "bit" Json.Decode.int)

                    "BeginMarquee" ->
                        Json.Decode.map4 BeginMarquee
                            (Json.Decode.field "dragKind" dragKindDecoder)
                            (Json.Decode.field "x" Json.Decode.float)
                            (Json.Decode.field "y" Json.Decode.float)
                            (Json.Decode.field "ids" (Json.Decode.list Json.Decode.string))

                    "MoveMarquee" ->
                        Json.Decode.map3 MoveMarquee
                            (Json.Decode.field "x" Json.Decode.float)
                            (Json.Decode.field "y" Json.Decode.float)
                            (Json.Decode.field "ids" (Json.Decode.list Json.Decode.string))

                    "ExtendMarquee" ->
                        Json.Decode.map2 ExtendMarquee
                            (Json.Decode.field "dragKind" dragKindDecoder)
                            (Json.Decode.field "id" Json.Decode.string)

                    "CommitMarquee" ->
                        Json.Decode.field "difficulty" difficultyModeDecoder
                            |> Json.Decode.map CommitMarquee

                    "CancelMarquee" ->
                        Json.Decode.succeed CancelMarquee

                    "SetQuestsBatch" ->
                        Json.Decode.map3 SetQuestsBatch
                            (Json.Decode.field "difficulty" difficultyModeDecoder)
                            (Json.Decode.field "keys" (Json.Decode.list Json.Decode.string))
                            (Json.Decode.field "completed" Json.Decode.bool)

                    "SetWaypointsBatch" ->
                        Json.Decode.map3 SetWaypointsBatch
                            (Json.Decode.field "difficulty" difficultyModeDecoder)
                            (Json.Decode.field "bits" (Json.Decode.list Json.Decode.int))
                            (Json.Decode.field "active" Json.Decode.bool)

                    "ToggleAllDiffQuests" ->
                        Json.Decode.succeed ToggleAllDiffQuests

                    "ToggleAllDiffWaypoints" ->
                        Json.Decode.succeed ToggleAllDiffWaypoints

                    "SelectContainerFilter" ->
                        Json.Decode.field "filter" (Json.Decode.nullable Json.Decode.string)
                            |> Json.Decode.map
                                (\maybeStr ->
                                    case maybeStr of
                                        Just "stash" ->
                                            SelectContainerFilter (Just Stash)

                                        Just "inventory" ->
                                            SelectContainerFilter (Just Inventory)

                                        Just "belt" ->
                                            SelectContainerFilter (Just Belt)

                                        Just "cube" ->
                                            SelectContainerFilter (Just Cube)

                                        Just "equipment" ->
                                            SelectContainerFilter (Just Equipment)

                                        Just "temp_inventory" ->
                                            SelectContainerFilter (Just TempInventory)

                                        _ ->
                                            SelectContainerFilter Nothing
                                )

                    "ClearTempInventory" ->
                        Json.Decode.succeed ClearTempInventory

                    "RestoreReplacedMerc" ->
                        Json.Decode.succeed RestoreReplacedMerc

                    "ClearReplacedMerc" ->
                        Json.Decode.field "reclaimToStorage" Json.Decode.bool
                            |> Json.Decode.map ClearReplacedMerc

                    "SelectItem" ->
                        Json.Decode.field "index" (Json.Decode.nullable Json.Decode.int)
                            |> Json.Decode.map SelectItem

                    "FocusField" ->
                        Json.Decode.map2 FocusField
                            (Json.Decode.field "key" Json.Decode.string)
                            (Json.Decode.field "initial" Json.Decode.string)

                    "EditFocusedInput" ->
                        Json.Decode.field "raw" Json.Decode.string
                            |> Json.Decode.map EditFocusedInput

                    "CommitFocusedInput" ->
                        Json.Decode.succeed CommitFocusedInput

                    "CancelFocusedInput" ->
                        Json.Decode.succeed CancelFocusedInput

                    "ClearBanner" ->
                        Json.Decode.succeed ClearBanner

                    "DismissToast" ->
                        Json.Decode.succeed DismissToast

                    "TriggerToastUndo" ->
                        Json.Decode.succeed TriggerToastUndo

                    "Undo" ->
                        Json.Decode.succeed ClickUndo

                    "Redo" ->
                        Json.Decode.succeed ClickRedo

                    "MutateItemBase" ->
                        Json.Decode.map6 MutateItemBase
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.maybe (Json.Decode.field "defense" Json.Decode.int))
                            (Json.Decode.maybe (Json.Decode.field "currentDurability" Json.Decode.int))
                            (Json.Decode.maybe (Json.Decode.field "maxDurability" Json.Decode.int))
                            (Json.Decode.maybe (Json.Decode.field "quantity" Json.Decode.int))
                            (Json.Decode.maybe (Json.Decode.field "isEthereal" Json.Decode.bool))

                    "MutateItemProperty" ->
                        Json.Decode.map3 MutateItemProperty
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.field "statId" Json.Decode.int)
                            (Json.Decode.field "delta" Json.Decode.int)

                    "HoverItem" ->
                        Json.Decode.field "index" (Json.Decode.nullable Json.Decode.int)
                            |> Json.Decode.map HoverItem

                    "KeyShortcut" ->
                        Json.Decode.map6
                            (\k c ctrl alt meta isIn ->
                                HandleKeyShortcut
                                    { key = k
                                    , code = c
                                    , ctrlKey = ctrl
                                    , altKey = alt
                                    , metaKey = meta
                                    , isInput = isIn
                                    }
                            )
                            (Json.Decode.field "key" Json.Decode.string)
                            (Json.Decode.field "code" Json.Decode.string)
                            (Json.Decode.field "ctrlKey" Json.Decode.bool)
                            (Json.Decode.field "altKey" Json.Decode.bool)
                            (Json.Decode.field "metaKey" Json.Decode.bool)
                            (Json.Decode.field "isInput" Json.Decode.bool)

                    "ContextDuplicateItem" ->
                        Json.Decode.field "itemIndex" Json.Decode.int
                            |> Json.Decode.map ContextDuplicateItem

                    "ContextDeleteItem" ->
                        Json.Decode.field "itemIndex" Json.Decode.int
                            |> Json.Decode.map ContextDeleteItem

                    "OpenItemEditorModal" ->
                        Json.Decode.field "itemIndex" Json.Decode.int
                            |> Json.Decode.map OpenItemEditorModal

                    "CloseItemEditorModal" ->
                        Json.Decode.succeed CloseItemEditorModal

                    "AddItemProperty" ->
                        Json.Decode.map4 AddItemProperty
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.field "statId" Json.Decode.int)
                            (Json.Decode.field "value" Json.Decode.int)
                            (Json.Decode.oneOf
                                [ Json.Decode.field "param" Json.Decode.int
                                , Json.Decode.succeed 0
                                ]
                            )

                    "RemoveItemProperty" ->
                        Json.Decode.map2 RemoveItemProperty
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.field "statId" Json.Decode.int)

                    "RemoveForgeProperty" ->
                        Json.Decode.map3 (\itemIndex statId param -> EditForgeProperty itemIndex statId param Protocol.RemoveProperty)
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.field "statId" Json.Decode.int)
                            (Json.Decode.field "param" Json.Decode.int)

                    "SetItemPropertyParam" ->
                        Json.Decode.map3 SetItemPropertyParam
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.field "statId" Json.Decode.int)
                            (Json.Decode.field "param" Json.Decode.int)

                    "OpenItemForgeDraft" ->
                        Json.Decode.field "itemIndex" Json.Decode.int
                            |> Json.Decode.map OpenItemEditorModal

                    "ApplyItemForgeDraft" ->
                        Json.Decode.succeed ApplyItemForgeDraft

                    "DiscardItemForgeDraft" ->
                        Json.Decode.succeed DiscardItemForgeDraft

                    "SelectStatMode" ->
                        Json.Decode.field "mode"
                            (Json.Decode.string
                                |> Json.Decode.map
                                    (\s ->
                                        if String.toLower s == "free" then
                                            Protocol.Free

                                        else
                                            Protocol.Legit
                                    )
                            )
                            |> Json.Decode.map SelectStatMode

                    "SelectWaypointMode" ->
                        Json.Decode.field "mode"
                            (Json.Decode.string
                                |> Json.Decode.map
                                    (\s ->
                                        if String.toLower s == "free" then
                                            Protocol.Free

                                        else
                                            Protocol.Legit
                                    )
                            )
                            |> Json.Decode.map SelectWaypointMode

                    "ResetStats" ->
                        Json.Decode.succeed ClickResetStats

                    "SyncStatPointsToRules" ->
                        Json.Decode.succeed ClickSyncStatPointsToRules

                    "SpawnShopItem" ->
                        Json.Decode.field "catalogId" Json.Decode.string
                            |> Json.Decode.map ClickSpawnShopItem

                    "ManufactureItem" ->
                        Json.Decode.map2 ManufactureItem
                            (Json.Decode.field "spec" manufactureSpecDecoder)
                            (manufactureField "targetContainer" shopSpawnTargetDecoder SpawnAuto)

                    "SetItemIdentified" ->
                        Json.Decode.map3 SetItemIdentified
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.field "isIdentified" Json.Decode.bool)
                            (Json.Decode.oneOf
                                [ Json.Decode.field "lossy" Json.Decode.bool
                                , Json.Decode.succeed False
                                ]
                            )

                    "SetItemSockets" ->
                        Json.Decode.map2 SetItemSockets
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.field "sockets" Json.Decode.int)

                    "InsertSocketedRune" ->
                        Json.Decode.map2 InsertSocketedRune
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.field "runeCode" Json.Decode.string)

                    "ClearSocketedItems" ->
                        Json.Decode.field "itemIndex" Json.Decode.int
                            |> Json.Decode.map ClearSocketedItems

                    "SetItemSingleSkillBonus" ->
                        Json.Decode.map3 SetItemSingleSkillBonus
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.field "skillId" Json.Decode.int)
                            (Json.Decode.field "bonus" Json.Decode.int)

                    "SetItemSkillCharges" ->
                        Json.Decode.map4 SetItemSkillCharges
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.field "skillId" Json.Decode.int)
                            (Json.Decode.field "level" Json.Decode.int)
                            (Json.Decode.field "current" Json.Decode.int)

                    "SetItemAffixSlot" ->
                        Json.Decode.map4 SetItemAffixSlot
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.field "slotIndex" Json.Decode.int)
                            (Json.Decode.field "affixId" (Json.Decode.nullable Json.Decode.int))
                            (Json.Decode.oneOf
                                [ Json.Decode.field "applyEffects" Json.Decode.bool
                                , Json.Decode.succeed True
                                ]
                            )

                    "SetAffixRangeStrict" ->
                        Json.Decode.map4 SetAffixRangeStrict
                            (Json.Decode.field "itemIndex" Json.Decode.int)
                            (Json.Decode.field "statId" Json.Decode.int)
                            (Json.Decode.oneOf
                                [ Json.Decode.field "param" Json.Decode.int
                                , Json.Decode.succeed 0
                                ]
                            )
                            (Json.Decode.field "strict" Json.Decode.bool)

                    other ->
                        Json.Decode.fail ("Unknown harness command: " ++ other)
            )


shopSpawnTargetDecoder : Json.Decode.Decoder ShopSpawnTarget
shopSpawnTargetDecoder =
    Json.Decode.string
        |> Json.Decode.andThen
            (\s ->
                case s of
                    "SpawnInventory" ->
                        Json.Decode.succeed SpawnInventory

                    "SpawnTempInventory" ->
                        Json.Decode.succeed SpawnTempInventory

                    "SpawnAuto" ->
                        Json.Decode.succeed SpawnAuto

                    _ ->
                        Json.Decode.fail ("Unknown ShopSpawnTarget: " ++ s)
            )


manufactureSourceRollDecoder : Json.Decode.Decoder ( Int, Int )
manufactureSourceRollDecoder =
    Json.Decode.list Json.Decode.int
        |> Json.Decode.andThen
            (\values ->
                case values of
                    [ slot, value ] ->
                        Json.Decode.succeed ( slot, value )

                    _ ->
                        Json.Decode.fail "A source roll requires exactly two integer operands."
            )


manufactureRollPolicyDecoder : Json.Decode.Decoder ManufactureRollPolicy
manufactureRollPolicyDecoder =
    Json.Decode.oneOf
        [ legacyManufactureRollPolicyDecoder
        , Json.Decode.field "RollUnique"
            (Json.Decode.map
                (\values -> RollUnique { values = values })
                (Json.Decode.field "values"
                    (Json.Decode.list manufactureSourceRollDecoder)
                )
            )
        , Json.Decode.field "RollSet"
            (Json.Decode.map2
                (\primary bonuses -> RollSet { primary = primary, bonuses = bonuses })
                (Json.Decode.field "primary" (Json.Decode.list manufactureSourceRollDecoder))
                (Json.Decode.field "bonuses"
                    (Json.Decode.list (Json.Decode.list manufactureSourceRollDecoder))
                )
            )
        , Json.Decode.field "RollRuneword"
            (Json.Decode.map
                (\values -> RollRuneword { values = values })
                (Json.Decode.field "values"
                    (Json.Decode.list manufactureSourceRollDecoder)
                )
            )
        , Json.Decode.field "RollSuperior"
            (Json.Decode.map
                (\values -> RollSuperior { values = values })
                (Json.Decode.field "values"
                    (Json.Decode.list manufactureSourceRollDecoder)
                )
            )
        , Json.Decode.field "RollCrafted"
            (Json.Decode.map3
                (\fixed maximum slots -> RollCrafted { fixed = fixed, maximum = maximum, slots = slots })
                (Json.Decode.field "fixed"
                    (Json.Decode.list manufactureSourceRollDecoder)
                )
                (Json.Decode.field "maximum" Json.Decode.bool)
                (Json.Decode.field "slots"
                    (Json.Decode.list manufactureAffixRollDecoder)
                )
            )
        , Json.Decode.field "RollAffixes"
            (Json.Decode.map2
                (\maximum slots -> RollAffixes { maximum = maximum, slots = slots })
                (Json.Decode.field "maximum" Json.Decode.bool)
                (Json.Decode.field "slots"
                    (Json.Decode.list manufactureAffixRollDecoder)
                )
            )
        ]


manufactureAffixRollDecoder : Json.Decode.Decoder Protocol.ManufactureAffixRoll
manufactureAffixRollDecoder =
    Json.Decode.map2 (\slot values -> { slot = slot, values = values })
        (Json.Decode.field "slot" Json.Decode.int)
        (Json.Decode.field "values"
            (Json.Decode.list manufactureSourceRollDecoder)
        )


legacyManufactureRollPolicyDecoder : Json.Decode.Decoder ManufactureRollPolicy
legacyManufactureRollPolicyDecoder =
    Json.Decode.string
        |> Json.Decode.andThen
            (\s ->
                case s of
                    "RollMinimum" ->
                        Json.Decode.succeed RollMinimum

                    "RollMaximum" ->
                        Json.Decode.succeed RollMaximum

                    _ ->
                        Json.Decode.fail ("Unknown ManufactureRollPolicy: " ++ s)
            )


manufactureStaffmodDecoder : Json.Decode.Decoder ManufactureStaffmodView
manufactureStaffmodDecoder =
    Json.Decode.map2 ManufactureStaffmodView
        (Json.Decode.field "skillId" Json.Decode.int)
        (Json.Decode.field "bonus" Json.Decode.int)


manufactureKindDecoder : Json.Decode.Decoder ManufactureKind
manufactureKindDecoder =
    Json.Decode.oneOf
        [ Json.Decode.string
            |> Json.Decode.andThen
                (\s ->
                    case s of
                        "ManufactureNormal" ->
                            Json.Decode.succeed ManufactureNormal

                        "ManufactureEthereal" ->
                            Json.Decode.succeed ManufactureEthereal

                        _ ->
                            Json.Decode.fail ("Unknown ManufactureKind string: " ++ s)
                )
        , Json.Decode.field "ManufactureSuperior"
            (Json.Decode.field "subtype" Json.Decode.int
                |> Json.Decode.map (\sub -> ManufactureSuperior { subtype = sub })
            )
        , Json.Decode.field "ManufactureLowQuality"
            (Json.Decode.field "subtype" Json.Decode.int
                |> Json.Decode.map (\sub -> ManufactureLowQuality { subtype = sub })
            )
        , Json.Decode.field "ManufactureMagic"
            (Json.Decode.map2 (\p s -> ManufactureMagic { prefixId = p, suffixId = s })
                (manufactureField "prefixId" (Json.Decode.nullable Json.Decode.int) Nothing)
                (manufactureField "suffixId" (Json.Decode.nullable Json.Decode.int) Nothing)
            )
        , Json.Decode.field "ManufactureRare"
            (Json.Decode.map2 (\ps ss -> ManufactureRare { prefixIds = ps, suffixIds = ss })
                (manufactureField "prefixIds" (Json.Decode.list Json.Decode.int) [])
                (manufactureField "suffixIds" (Json.Decode.list Json.Decode.int) [])
            )
        , Json.Decode.field "ManufactureCrafted"
            (Json.Decode.map3 (\rid ps ss -> ManufactureCrafted { recipeId = rid, prefixIds = ps, suffixIds = ss })
                (Json.Decode.field "recipeId" Json.Decode.int)
                (manufactureField "prefixIds" (Json.Decode.list Json.Decode.int) [])
                (manufactureField "suffixIds" (Json.Decode.list Json.Decode.int) [])
            )
        , Json.Decode.field "ManufactureSet"
            (Json.Decode.field "setItemId" Json.Decode.int
                |> Json.Decode.map (\sid -> ManufactureSet { setItemId = sid })
            )
        , Json.Decode.field "ManufactureUnique"
            (Json.Decode.field "uniqueId" Json.Decode.int
                |> Json.Decode.map (\uid -> ManufactureUnique { uniqueId = uid })
            )
        , Json.Decode.field "ManufactureRuneword"
            (Json.Decode.field "runewordId" Json.Decode.int
                |> Json.Decode.map (\rid -> ManufactureRuneword { runewordId = rid })
            )
        ]


manufactureField : String -> Json.Decode.Decoder a -> a -> Json.Decode.Decoder a
manufactureField name decoder fallback =
    Json.Decode.keyValuePairs Json.Decode.value
        |> Json.Decode.andThen
            (\fields ->
                if List.any (\( key, _ ) -> key == name) fields then
                    Json.Decode.field name decoder

                else
                    Json.Decode.succeed fallback
            )


manufactureSpecDecoder : Json.Decode.Decoder ManufactureItemSpec
manufactureSpecDecoder =
    Json.Decode.map8
        (\code kind roll itemLevel quantity ethereal sockets ( staffmods, automagicRowId, graphics ) ->
            { code = code
            , kind = kind
            , roll = roll
            , itemLevel = itemLevel
            , quantity = quantity
            , ethereal = ethereal
            , sockets = sockets
            , staffmods = staffmods
            , automagicRowId = automagicRowId
            , graphics = graphics
            }
        )
        (manufactureField "code" Json.Decode.string "")
        (Json.Decode.field "kind" manufactureKindDecoder)
        (manufactureField "roll" manufactureRollPolicyDecoder RollMaximum)
        (manufactureField "itemLevel" (Json.Decode.nullable Json.Decode.int) Nothing)
        (manufactureField "quantity" (Json.Decode.nullable Json.Decode.int) Nothing)
        (manufactureField "ethereal" Json.Decode.bool False)
        (manufactureField "sockets" (Json.Decode.nullable Json.Decode.int) Nothing)
        (Json.Decode.map3 (\staffmods automagicRowId graphics -> ( staffmods, automagicRowId, graphics ))
            (manufactureField "staffmods" (Json.Decode.list manufactureStaffmodDecoder) [])
            (manufactureField "automagicRowId" (Json.Decode.nullable Json.Decode.int) Nothing)
            (manufactureField "graphics" (Json.Decode.nullable Json.Decode.int) Nothing)
        )


viewTabDecoder : Json.Decode.Decoder ViewTab
viewTabDecoder =
    Json.Decode.string
        |> Json.Decode.andThen
            (\v ->
                case v of
                    "ViewA" ->
                        Json.Decode.succeed ViewA

                    "ViewB" ->
                        Json.Decode.succeed ViewB

                    _ ->
                        Json.Decode.fail ("Unknown ViewTab: " ++ v)
            )


paintModeDecoder : Json.Decode.Decoder PaintMode
paintModeDecoder =
    Json.Decode.string
        |> Json.Decode.andThen
            (\v ->
                case v of
                    "Activate" ->
                        Json.Decode.succeed Activate

                    "Deactivate" ->
                        Json.Decode.succeed Deactivate

                    _ ->
                        Json.Decode.fail ("Unknown PaintMode: " ++ v)
            )


dragKindDecoder : Json.Decode.Decoder DragKind
dragKindDecoder =
    Json.Decode.string
        |> Json.Decode.andThen
            (\v ->
                case v of
                    "DragQuests" ->
                        Json.Decode.succeed DragQuests

                    "DragWaypoints" ->
                        Json.Decode.succeed DragWaypoints

                    _ ->
                        Json.Decode.fail ("Unknown DragKind: " ++ v)
            )


emitSnapshot : Model -> Cmd HarnessMsg
emitSnapshot model =
    let
        activeViewName =
            case model.ui.activeView of
                ViewA ->
                    "ViewA"

                ViewB ->
                    "ViewB"

        paintModeValue =
            case ProgressionState.paintMode model.ui.progression of
                Nothing ->
                    Json.Encode.null

                Just Activate ->
                    Json.Encode.string "Activate"

                Just Deactivate ->
                    Json.Encode.string "Deactivate"

        marqueeTargetsValue =
            case ProgressionState.marquee model.ui.progression of
                Nothing ->
                    Json.Encode.null

                Just box ->
                    Json.Encode.list Json.Encode.string box.candidateIds

        charNameValue =
            model.session
                |> Maybe.map (\s -> Json.Encode.string s.charName)
                |> Maybe.withDefault Json.Encode.null

        mercLevelValue =
            model.session
                |> Maybe.map (\s -> Json.Encode.int s.merc.stats.level)
                |> Maybe.withDefault Json.Encode.null

        mercActValue =
            model.session
                |> Maybe.map (\s -> Json.Encode.int s.merc.actIndex)
                |> Maybe.withDefault Json.Encode.null

        mercPersistenceSupportedValue =
            model.session
                |> Maybe.map (\s -> Json.Encode.bool s.merc.persistenceSupported)
                |> Maybe.withDefault Json.Encode.null

        exportSupportedValue =
            model.session
                |> Maybe.map (\s -> Json.Encode.bool s.exportSupported)
                |> Maybe.withDefault Json.Encode.null

        decodeErrorValue =
            model.lastDecodeError
                |> Maybe.map Json.Encode.string
                |> Maybe.withDefault Json.Encode.null

        rejectionCodeValue =
            model.lastRejection
                |> Maybe.map (\r -> Json.Encode.string r.rawCode)
                |> Maybe.withDefault Json.Encode.null

        dirtyValue =
            model.session
                |> Maybe.map .dirty
                |> Maybe.withDefault False
                |> Json.Encode.bool

        selectedItemValue =
            SpatialState.selectedItemIndex model.ui.spatial
                |> Maybe.map Json.Encode.int
                |> Maybe.withDefault Json.Encode.null

        statusBannerValue =
            model.ui.statusBanner
                |> Maybe.map Json.Encode.string
                |> Maybe.withDefault Json.Encode.null

        resDifficultyValue =
            model.session
                |> Maybe.map
                    (\s ->
                        case s.resDifficulty of
                            Normal ->
                                "Normal"

                            Nightmare ->
                                "Nightmare"

                            Hell ->
                                "Hell"
                    )
                |> Maybe.map Json.Encode.string
                |> Maybe.withDefault Json.Encode.null

        fireResValue =
            model.session
                |> Maybe.map (.resistances >> .fire >> Json.Encode.int)
                |> Maybe.withDefault Json.Encode.null

        tempCountValue =
            model.session
                |> Maybe.map (.containerCounts >> .tempInventory >> Json.Encode.int)
                |> Maybe.withDefault Json.Encode.null

        hellCompletedValue =
            model.session
                |> Maybe.map (.progression >> .hellQuestsCompleted >> List.length >> Json.Encode.int)
                |> Maybe.withDefault Json.Encode.null

        hellWpCountValue =
            model.session
                |> Maybe.map (.progression >> .hellWaypointsActive >> List.length >> Json.Encode.int)
                |> Maybe.withDefault Json.Encode.null

        charLevelValue =
            model.session
                |> Maybe.map (.charLevel >> Json.Encode.int)
                |> Maybe.withDefault Json.Encode.null

        strengthBaseValue =
            model.session
                |> Maybe.map (.stats >> .strengthBase >> Json.Encode.int)
                |> Maybe.withDefault Json.Encode.null

        goldInventoryValue =
            model.session
                |> Maybe.map (.stats >> .goldInventory >> Json.Encode.int)
                |> Maybe.withDefault Json.Encode.null

        goldStashValue =
            model.session
                |> Maybe.map (.stats >> .goldStash >> Json.Encode.int)
                |> Maybe.withDefault Json.Encode.null

        itemCountValue =
            model.session
                |> Maybe.map (.items >> List.length >> Json.Encode.int)
                |> Maybe.withDefault Json.Encode.null

        canUndoValue =
            model.session
                |> Maybe.map (.canUndo >> Json.Encode.bool)
                |> Maybe.withDefault (Json.Encode.bool False)

        canRedoValue =
            model.session
                |> Maybe.map (.canRedo >> Json.Encode.bool)
                |> Maybe.withDefault (Json.Encode.bool False)

        focusedKeyValue =
            model.ui.focusedInput
                |> Maybe.map (.key >> Json.Encode.string)
                |> Maybe.withDefault Json.Encode.null

        focusedRawValue =
            model.ui.focusedInput
                |> Maybe.map (.raw >> Json.Encode.string)
                |> Maybe.withDefault Json.Encode.null
    in
    Ports.emitHarnessSnapshot
        (Json.Encode.object
            [ ( "hasSession", Json.Encode.bool (model.session /= Nothing) )
            , ( "charName", charNameValue )
            , ( "charLevel", charLevelValue )
            , ( "dirty", dirtyValue )
            , ( "canUndo", canUndoValue )
            , ( "canRedo", canRedoValue )
            , ( "activeView", Json.Encode.string activeViewName )
            , ( "paintMode", paintModeValue )
            , ( "marqueeTargets", marqueeTargetsValue )
            , ( "containerFilter"
              , SpatialState.containerFilter model.ui.spatial
                    |> Maybe.map State.UiState.containerLabel
                    |> Maybe.withDefault "all"
                    |> Json.Encode.string
              )
            , ( "selectedItemIndex", selectedItemValue )
            , ( "statusBanner", statusBannerValue )
            , ( "resDifficulty", resDifficultyValue )
            , ( "fireRes", fireResValue )
            , ( "strengthBase", strengthBaseValue )
            , ( "goldInventory", goldInventoryValue )
            , ( "goldStash", goldStashValue )
            , ( "itemCount", itemCountValue )
            , ( "focusedInputKey", focusedKeyValue )
            , ( "focusedInputRaw", focusedRawValue )
            , ( "tempCount", tempCountValue )
            , ( "hellQuestCount", hellCompletedValue )
            , ( "hellWaypointCount", hellWpCountValue )
            , ( "mercLevel", mercLevelValue )
            , ( "mercAct", mercActValue )
            , ( "mercPersistenceSupported", mercPersistenceSupportedValue )
            , ( "exportSupported", exportSupportedValue )
            , ( "rejectionCode", rejectionCodeValue )
            , ( "hasToast", Json.Encode.bool (model.ui.toast /= Nothing) )
            , ( "toastRawCode"
              , model.ui.toast
                    |> Maybe.map (.rawCode >> Json.Encode.string)
                    |> Maybe.withDefault Json.Encode.null
              )
            , ( "toastHasUndo"
              , model.ui.toast
                    |> Maybe.map
                        (\t ->
                            case t.suggestedAction of
                                Just Protocol.SuggestUndo ->
                                    True

                                _ ->
                                    case t.code of
                                        Protocol.RejectionInvalidPlacement ->
                                            True

                                        Protocol.RejectionSlotOccupied ->
                                            True

                                        _ ->
                                            False
                        )
                    |> Maybe.map Json.Encode.bool
                    |> Maybe.withDefault Json.Encode.null
              )
            , ( "decodeError", decodeErrorValue )
            ]
        )
