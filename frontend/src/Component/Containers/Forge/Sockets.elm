module Component.Containers.Forge.Sockets exposing (viewAffixGroupConfirmDialog, viewForgeCloseConfirmDialog, viewQualityConfirmDialog, viewUnidentifyConfirmDialog)

import Component.Containers.Shared exposing (..)
import Domain.FocusedInput as FocusedInput exposing (InputTarget(..))
import Domain.I18n as I18n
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
                            let
                                countStr =
                                    String.fromInt (List.length item.socketedItems)
                            in
                            [ li []
                                [ I18n.renderPair ui.languageMode
                                    "ui.forge.unidSocketsWarn"
                                    ("Socketed items (" ++ countStr ++ "x) will be removed.")
                                    ("장착된 아이템 (" ++ countStr ++ "개)이 제거됩니다.")
                                ]
                            ]

                    qualityBlockItem =
                        if isDomainBlockedQuality then
                            [ li [ class "is-blocked" ]
                                [ I18n.uiHtml ui.languageMode I18n.UiForgeUnidBlockedQuality ]
                            ]

                        else
                            []

                    stopPropDialog =
                        custom "click" (Decode.succeed { message = NoOp, stopPropagation = True, preventDefault = False })
                in
                div [ class "unidentify-confirm-overlay", attribute "data-testid" "modal-unidentify-confirm", onClick CloseUnidentifyConfirm ]
                    [ div [ class "unidentify-confirm-dialog", stopPropDialog ]
                        (case confirmState.mode of
                            UnidentifyLossy ->
                                [ div [ class "unidentify-confirm-title" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeUnidLossyTitle ]
                                , div [ class "unidentify-confirm-desc" ]
                                    [ I18n.uiHtml ui.languageMode I18n.UiForgeUnidLossyDesc ]
                                , ul [ class "unidentify-loss-list" ]
                                    (qualityBlockItem
                                        ++ socketLossItem
                                        ++ [ li [] [ I18n.uiHtml ui.languageMode I18n.UiForgeUnidLossyClearNote ] ]
                                    )
                                , div [ class "unidentify-confirm-actions" ]
                                    [ button
                                        [ type_ "button"
                                        , class "mini-btn"
                                        , attribute "data-testid" "modal-unidentify-confirm-apply"
                                        , disabled isDomainBlockedQuality
                                        , onClick (SetItemIdentified item.index False True)
                                        ]
                                        [ I18n.uiHtml ui.languageMode I18n.UiForgeUnidConfirmLossy ]
                                    , button
                                        [ type_ "button"
                                        , class "mini-btn"
                                        , attribute "data-testid" "modal-unidentify-switch-mode"
                                        , onClick (OpenUnidentifyConfirm item.index UnidentifyLossless)
                                        ]
                                        [ I18n.uiHtml ui.languageMode I18n.UiForgeUnidSwitchLossless ]
                                    , button
                                        [ type_ "button"
                                        , class "btn-ghost"
                                        , attribute "data-testid" "modal-unidentify-confirm-cancel"
                                        , onClick CloseUnidentifyConfirm
                                        ]
                                        [ I18n.uiHtml ui.languageMode I18n.UiForgeCancel ]
                                    ]
                                ]

                            UnidentifyLossless ->
                                [ div [ class "unidentify-confirm-title" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeUnidLosslessTitle ]
                                , div [ class "unidentify-confirm-desc" ]
                                    [ I18n.uiHtml ui.languageMode I18n.UiForgeUnidLosslessDesc ]
                                , div [ class "unidentify-confirm-actions" ]
                                    [ button
                                        [ type_ "button"
                                        , class "mini-btn"
                                        , attribute "data-testid" "modal-unidentify-confirm-apply"
                                        , onClick (SetItemIdentified item.index False False)
                                        ]
                                        [ I18n.uiHtml ui.languageMode I18n.UiForgeUnidConfirmLossless ]
                                    , button
                                        [ type_ "button"
                                        , class "mini-btn"
                                        , attribute "data-testid" "modal-unidentify-switch-mode"
                                        , onClick (OpenUnidentifyConfirm item.index UnidentifyLossy)
                                        ]
                                        [ I18n.uiHtml ui.languageMode I18n.UiForgeUnidSwitchLossy ]
                                    , button
                                        [ type_ "button"
                                        , class "btn-ghost"
                                        , attribute "data-testid" "modal-unidentify-confirm-cancel"
                                        , onClick CloseUnidentifyConfirm
                                        ]
                                        [ I18n.uiHtml ui.languageMode I18n.UiForgeCancel ]
                                    ]
                                ]
                        )
                    ]

        Nothing ->
            text ""


viewForgeCloseConfirmDialog : UiState -> Bool -> Html Msg
viewForgeCloseConfirmDialog ui isDraftDirty =
    if not (ForgeState.closeConfirm ui.forge && isDraftDirty) then
        text ""

    else
        let
            stopPropDialog =
                custom "click" (Decode.succeed { message = NoOp, stopPropagation = True, preventDefault = False })
        in
        div [ class "unidentify-confirm-overlay", attribute "data-testid" "modal-forge-close-confirm", onClick DismissForgeCloseConfirm ]
            [ div [ class "unidentify-confirm-dialog", stopPropDialog ]
                [ div [ class "unidentify-confirm-title" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeCloseConfirmTitle ]
                , div [ class "unidentify-confirm-desc" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeCloseConfirmDesc ]
                , div [ class "unidentify-confirm-actions" ]
                    [ button
                        [ type_ "button"
                        , class "mini-btn"
                        , attribute "data-testid" "modal-forge-close-save"
                        , onClick ApplyItemForgeDraft
                        ]
                        [ I18n.uiHtml ui.languageMode I18n.UiForgeCloseSaveBtn ]
                    , button
                        [ type_ "button"
                        , class "mini-btn btn-danger-soft"
                        , attribute "data-testid" "modal-forge-close-discard"
                        , onClick DiscardItemForgeDraft
                        ]
                        [ I18n.uiHtml ui.languageMode I18n.UiForgeCloseDiscardBtn ]
                    , button
                        [ type_ "button"
                        , class "btn-ghost"
                        , attribute "data-testid" "modal-forge-close-cancel"
                        , onClick DismissForgeCloseConfirm
                        ]
                        [ I18n.uiHtml ui.languageMode I18n.UiForgeCloseCancelBtn ]
                    ]
                ]
            ]


viewQualityConfirmDialog : UiState -> ItemCardView -> Html Msg
viewQualityConfirmDialog ui item =
    case ForgeState.qualityConfirmTarget ui.forge of
        Nothing ->
            text ""

        Just targetQ ->
            let
                stopPropDialog =
                    custom "click" (Decode.succeed { message = NoOp, stopPropagation = True, preventDefault = False })

                targetLabel =
                    I18n.textOf (I18n.qualityLabelLocalized ui.languageMode targetQ)
            in
            div [ class "unidentify-confirm-overlay", attribute "data-testid" "modal-quality-confirm", onClick CloseQualityConfirm ]
                [ div [ class "unidentify-confirm-dialog", stopPropDialog ]
                    [ div [ class "unidentify-confirm-title" ]
                        [ text (I18n.uiStr ui.languageMode I18n.UiForgeQualityConfirmTitle ++ " → " ++ targetLabel) ]
                    , div [ class "unidentify-confirm-desc" ] [ I18n.uiHtml ui.languageMode I18n.UiForgeQualityConfirmDesc ]
                    , div [ class "unidentify-confirm-actions" ]
                        [ button
                            [ type_ "button"
                            , class "mini-btn"
                            , attribute "data-testid" "modal-quality-confirm-lossless"
                            , onClick (ConfirmConvertQuality item.index targetQ True)
                            ]
                            [ I18n.uiHtml ui.languageMode I18n.UiForgeQualityLosslessBtn ]
                        , button
                            [ type_ "button"
                            , class "mini-btn btn-danger-soft"
                            , attribute "data-testid" "modal-quality-confirm-lossy"
                            , onClick (ConfirmConvertQuality item.index targetQ False)
                            ]
                            [ I18n.uiHtml ui.languageMode I18n.UiForgeQualityLossyBtn ]
                        , button
                            [ type_ "button"
                            , class "btn-ghost"
                            , attribute "data-testid" "modal-quality-confirm-cancel"
                            , onClick CloseQualityConfirm
                            ]
                            [ I18n.uiHtml ui.languageMode I18n.UiForgeCancel ]
                        ]
                    ]
                ]


viewAffixGroupConfirmDialog : UiState -> Html Msg
viewAffixGroupConfirmDialog ui =
    case ForgeState.affixGroupConfirm ui.forge of
        Nothing ->
            text ""

        Just cfg ->
            let
                stopPropDialog =
                    custom "click" (Decode.succeed { message = NoOp, stopPropagation = True, preventDefault = False })

                affixTitleNode =
                    I18n.renderPairWithPrefix ui.languageMode
                        ("#" ++ String.fromInt cfg.affixId ++ " ")
                        ("affix:" ++ String.fromInt cfg.affixId)
                        cfg.affixName
                        cfg.affixNameKo
            in
            div [ class "unidentify-confirm-overlay", attribute "data-testid" "modal-affix-group-confirm", onClick CloseAffixGroupConfirm ]
                [ div [ class "unidentify-confirm-dialog", stopPropDialog ]
                    [ div [ class "unidentify-confirm-title" ]
                        [ I18n.uiHtml ui.languageMode I18n.UiForgeAffixGroupConfirmTitle ]
                    , div [ class "unidentify-confirm-desc" ]
                        ([ div [] [ affixTitleNode ]
                         , div [] [ I18n.uiHtml ui.languageMode I18n.UiForgeAffixGroupConfirmDesc ]
                         ]
                            ++ (if String.isEmpty cfg.groupSummary then
                                    []

                                else
                                    [ div [ class "item-editor-stat-id-badge" ] [ text cfg.groupSummary ] ]
                               )
                        )
                    , div [ class "unidentify-confirm-actions" ]
                        [ button
                            [ type_ "button"
                            , class "mini-btn"
                            , attribute "data-testid" "modal-affix-group-confirm-with-stats"
                            , onClick (ConfirmAffixGroupSlot cfg.itemIndex cfg.slotIndex cfg.affixId True)
                            ]
                            [ I18n.uiHtml ui.languageMode I18n.UiForgeAffixGroupWithStatsBtn ]
                        , button
                            [ type_ "button"
                            , class "mini-btn"
                            , attribute "data-testid" "modal-affix-group-confirm-id-only"
                            , onClick (ConfirmAffixGroupSlot cfg.itemIndex cfg.slotIndex cfg.affixId False)
                            ]
                            [ I18n.uiHtml ui.languageMode I18n.UiForgeAffixGroupIdOnlyBtn ]
                        , button
                            [ type_ "button"
                            , class "btn-ghost"
                            , attribute "data-testid" "modal-affix-group-confirm-cancel"
                            , onClick CloseAffixGroupConfirm
                            ]
                            [ I18n.uiHtml ui.languageMode I18n.UiForgeCancel ]
                        ]
                    ]
                ]


