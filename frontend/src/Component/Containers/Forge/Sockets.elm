module Component.Containers.Forge.Sockets exposing (viewUnidentifyConfirmDialog)

import Component.Containers.Shared exposing (..)
import Domain.FocusedInput as FocusedInput exposing (InputTarget(..))
import Domain.ItemForge as ItemForge exposing (PropertyKind(..))
import Generated.Protocol exposing (AffixCatalogEntryView, CharacterSchemaView, CharacterStatsView, ContainerCountsView, ContainerKind(..), ItemAffixSlotView, ItemCardView, ItemQualityKind(..), MercSummaryView, PackedSkillSpecView, ParamCatalogView, ParamOptionView, RareNameCatalogEntryView, SessionView, SetBonusView, ShopCatalogItemView, SocketedItemView, StatCatalogEntryView, StatParamKind(..))
import Html exposing (Html, button, div, h2, h3, img, input, li, option, section, select, span, text, ul)
import Html.Attributes exposing (alt, attribute, checked, class, classList, disabled, id, placeholder, readonly, selected, src, style, title, type_, value)
import Html.Events exposing (custom, on, onBlur, onClick, onFocus, onInput, onMouseEnter, onMouseLeave)
import Json.Decode as Decode
import State.ItemForge as ForgeState exposing (ModalNotice(..), UnidentifyConfirmMode(..))
import State.UiState as UiState exposing (StashTab(..), UiState)
import Update exposing (Msg(..))


viewUnidentifyConfirmDialog : UiState -> ItemCardView -> Html Msg
viewUnidentifyConfirmDialog ui item =
    case ForgeState.unidentifyConfirm ui.forge of
        Just confirmState ->
            if confirmState.itemIndex /= item.index then
                text ""

            else
                let
                    isDomainBlockedQuality =
                        item.quality
                            == QualityLow
                            || item.quality
                            == QualityNormal
                            || item.quality
                            == QualitySuperior
                            || item.quality
                            == QualityRuneword

                    socketLossItem =
                        if List.isEmpty item.socketedItems then
                            []

                        else
                            [ li []
                                [ text
                                    ("Socketed items ("
                                        ++ String.fromInt (List.length item.socketedItems)
                                        ++ "x) will be removed."
                                    )
                                ]
                            ]

                    qualityBlockItem =
                        if isDomainBlockedQuality then
                            [ li [ class "is-blocked" ]
                                [ text "Blocked: Normal, Low, Superior, and Runeword items cannot be unidentified under game domain rules." ]
                            ]

                        else
                            []
                in
                div [ class "unidentify-confirm-overlay", attribute "data-testid" "modal-unidentify-confirm" ]
                    [ div [ class "unidentify-confirm-dialog" ]
                        (case confirmState.mode of
                            UnidentifyLossy ->
                                [ div [ class "unidentify-confirm-title" ] [ text "Unidentify (Lossy · Game Domain Rules)" ]
                                , div [ class "unidentify-confirm-desc" ]
                                    [ text "Converting to Unidentified under game domain rules will remove incompatible post-identification state:" ]
                                , ul [ class "unidentify-loss-list" ]
                                    (qualityBlockItem
                                        ++ socketLossItem
                                        ++ [ li [] [ text "Personalization (if any) will be cleared; base/rolled properties remain concealed." ] ]
                                    )
                                , div [ class "unidentify-confirm-actions" ]
                                    [ button
                                        [ type_ "button"
                                        , class "mini-btn"
                                        , attribute "data-testid" "modal-unidentify-confirm-apply"
                                        , disabled isDomainBlockedQuality
                                        , onClick (SetItemIdentified item.index False True)
                                        ]
                                        [ text "Confirm Lossy" ]
                                    , button
                                        [ type_ "button"
                                        , class "mini-btn"
                                        , attribute "data-testid" "modal-unidentify-switch-mode"
                                        , onClick (OpenUnidentifyConfirm item.index UnidentifyLossless)
                                        ]
                                        [ text "Switch to Lossless" ]
                                    , button
                                        [ type_ "button"
                                        , class "btn-ghost"
                                        , attribute "data-testid" "modal-unidentify-confirm-cancel"
                                        , onClick CloseUnidentifyConfirm
                                        ]
                                        [ text "Cancel" ]
                                    ]
                                ]

                            UnidentifyLossless ->
                                [ div [ class "unidentify-confirm-title" ] [ text "Unidentify (Lossless · Keep Item Info)" ]
                                , div [ class "unidentify-confirm-desc" ]
                                    [ text "Keeps all existing item properties, sockets, and state intact while marking the item Unidentified. To follow game domain rules, switch to Lossy instead." ]
                                , div [ class "unidentify-confirm-actions" ]
                                    [ button
                                        [ type_ "button"
                                        , class "mini-btn"
                                        , attribute "data-testid" "modal-unidentify-confirm-apply"
                                        , onClick (SetItemIdentified item.index False False)
                                        ]
                                        [ text "Confirm Lossless" ]
                                    , button
                                        [ type_ "button"
                                        , class "mini-btn"
                                        , attribute "data-testid" "modal-unidentify-switch-mode"
                                        , onClick (OpenUnidentifyConfirm item.index UnidentifyLossy)
                                        ]
                                        [ text "Switch to Lossy" ]
                                    , button
                                        [ type_ "button"
                                        , class "btn-ghost"
                                        , attribute "data-testid" "modal-unidentify-confirm-cancel"
                                        , onClick CloseUnidentifyConfirm
                                        ]
                                        [ text "Cancel" ]
                                    ]
                                ]
                        )
                    ]

        Nothing ->
            text ""


