port module Bridge.Ports exposing
    ( KeyShortcutPayload
    , MarqueeMovePayload
    , SharedStashProbePayload
    , SharedStashSaveResultPayload
    , emitHarnessSnapshot
    , receiveHarnessCommand
    , receiveKeyShortcut
    , receiveMarqueeCancel
    , receiveMarqueeMove
    , receiveMarqueeUp
    , receiveSessionEnvelope
    , receiveSharedStashProbe
    , receiveSharedStashSaveResult
    , requestSharedStashBrowse
    , requestSharedStashLoadPath
    , requestSharedStashProbe
    , requestSharedStashSave
    , requestSharedStashSaveAs
    , sendIntent
    )

import Json.Decode
import Json.Encode


type alias KeyShortcutPayload =
    { key : String
    , code : String
    , ctrlKey : Bool
    , altKey : Bool
    , metaKey : Bool
    , isInput : Bool
    }


type alias MarqueeMovePayload =
    { x : Float
    , y : Float
    , candidateIds : List String
    }


type alias SharedStashProbePayload =
    { saveDir : Maybe String
    , isHardcore : Bool
    , expectedFilename : String
    , expectedPath : Maybe String
    , exists : Bool
    }


type alias SharedStashSaveResultPayload =
    { ok : Bool
    , error : Maybe String
    }


{-| Receives a serialized `SessionEnvelope` from the Rust host (WebView or Node harness).
-}
port receiveSessionEnvelope : (Json.Decode.Value -> msg) -> Sub msg


{-| Receives keyboard shortcut events from the browser host `keydown` listener.
-}
port receiveKeyShortcut : (KeyShortcutPayload -> msg) -> Sub msg


{-| Sends a serialized `UiIntent` from Elm to the Rust store.
-}
port sendIntent : Json.Encode.Value -> Cmd msg


{-| Receives scripted headless test commands in `Platform.worker` tests.
-}
port receiveHarnessCommand : (Json.Decode.Value -> msg) -> Sub msg


{-| Emits serialized `Model` state snapshots for headless `Platform.worker` assertions.
-}
port emitHarnessSnapshot : Json.Encode.Value -> Cmd msg


{-| Receives live marquee pointer coordinates and DOM-intersected candidate IDs from the host.
-}
port receiveMarqueeMove : (MarqueeMovePayload -> msg) -> Sub msg


{-| Receives global mouseup notification to commit an active marquee selection.
-}
port receiveMarqueeUp : (() -> msg) -> Sub msg


{-| Receives global cancel notification (Escape / window blur) for an active marquee selection.
-}
port receiveMarqueeCancel : (() -> msg) -> Sub msg


{-| Requests the host to probe the active save folder for the standard `.d2i` file.
-}
port requestSharedStashProbe : () -> Cmd msg


{-| Receives the host probe result for the standard Softcore/Hardcore `.d2i` file.
-}
port receiveSharedStashProbe : (SharedStashProbePayload -> msg) -> Sub msg


{-| Requests the host to load a `.d2i` shared stash from a specific path.
-}
port requestSharedStashLoadPath : String -> Cmd msg


{-| Requests the host to open the `.d2i` file browser modal starting at an optional directory.
-}
port requestSharedStashBrowse : Maybe String -> Cmd msg


{-| Requests the host to save the loaded `.d2i` shared stash back to disk.
-}
port requestSharedStashSave : () -> Cmd msg


{-| Requests the host to open a Save As `.d2i` path browser starting at an optional directory.
-}
port requestSharedStashSaveAs : Maybe String -> Cmd msg


{-| Receives the outcome of a host `.d2i` Save or Save As operation.
-}
port receiveSharedStashSaveResult : (SharedStashSaveResultPayload -> msg) -> Sub msg
