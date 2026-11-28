module Domain.I18n exposing
    ( DisplayLanguageMode(..)
    , LocaleCode(..)
    , ResolvedText(..)
    , UiKey(..)
    , activeLocale
    , isBilingual
    , localeFromCode
    , localeToCode
    , qualityLabelLocalized
    , renderPair
    , renderPairedLines
    , renderText
    , resolve
    , resolvePair
    , setBilingual
    , setLocale
    , supportedLocales
    , textOf
    , uiHtml
    , uiHtmlWithPrefix
    , uiHtmlWithSuffix
    , uiResolve
    , uiStr
    )

{-| Localization primitives supporting single-language, bilingual, and italic Opaque
fallback rendering when a target language lacks a translation.
-}

import Generated.Protocol exposing (ItemQualityKind(..))
import Html exposing (Html)
import Html.Attributes exposing (attribute, class, title)


type LocaleCode
    = LocaleEn
    | LocaleKo
    | LocaleOther String


type DisplayLanguageMode
    = LangEnOnly
    | LangLocaleOnly LocaleCode
    | LangBilingual LocaleCode


type ResolvedText
    = Translated String
    | OpaqueFallback
        { key : String
        , english : String
        }


type UiKey
    = UiTabViewA
    | UiTabViewB
    | UiUndo
    | UiRedo
    | UiThemeDark
    | UiThemeLight
    | UiDismiss
    | UiNoSaveLoaded
    | UiWaitingSession
    | UiDamageHeader
    | UiLv1Preview
    | UiDmgPure
    | UiDmgSynergy
    | UiDmgGearSkills
    | UiDmgMastery
    | UiDmgItemElem
    | UiDmgTotal
    | UiUnidentified
    | UiSocketedPrefix
    | UiSocketedGemsRunes
    | UiEmptySocket
    | UiClickToBuy
    | UiSetActive
    | UiSetInactive
    | UiSetItemsUnit
    | UiSetBonusUnit
    | UiQuickActions
    | UiPickUpItem
    | UiForgeItem
    | UiDuplicateItem
    | UiDeleteItem
    | UiReroll
    | UiAllSets
    | UiBilingualToggle


supportedLocales : List ( LocaleCode, String )
supportedLocales =
    [ ( LocaleEn, "English" )
    , ( LocaleKo, "한국어 (Korean)" )
    ]


localeToCode : LocaleCode -> String
localeToCode locale =
    case locale of
        LocaleEn ->
            "en"

        LocaleKo ->
            "ko"

        LocaleOther code ->
            code


localeFromCode : String -> LocaleCode
localeFromCode raw =
    case String.toLower (String.trim raw) of
        "en" ->
            LocaleEn

        "ko" ->
            LocaleKo

        other ->
            LocaleOther other


activeLocale : DisplayLanguageMode -> LocaleCode
activeLocale mode =
    case mode of
        LangEnOnly ->
            LocaleEn

        LangLocaleOnly loc ->
            loc

        LangBilingual loc ->
            loc


isBilingual : DisplayLanguageMode -> Bool
isBilingual mode =
    case mode of
        LangBilingual LocaleEn ->
            False

        LangBilingual _ ->
            True

        _ ->
            False


setLocale : LocaleCode -> DisplayLanguageMode -> DisplayLanguageMode
setLocale loc currentMode =
    case loc of
        LocaleEn ->
            LangEnOnly

        _ ->
            if isBilingual currentMode then
                LangBilingual loc

            else
                LangLocaleOnly loc


setBilingual : Bool -> DisplayLanguageMode -> DisplayLanguageMode
setBilingual enabled currentMode =
    case activeLocale currentMode of
        LocaleEn ->
            LangEnOnly

        loc ->
            if enabled then
                LangBilingual loc

            else
                LangLocaleOnly loc


{-| Resolves a localized record according to the active display language mode.
Unpopulated or unsupported locale entries degrade to `OpaqueFallback` with English text.
-}
resolve : DisplayLanguageMode -> { key : String, en : String, ko : Maybe String } -> ResolvedText
resolve mode entry =
    let
        trimmedEn =
            String.trim entry.en

        trimmedKo =
            entry.ko
                |> Maybe.map String.trim
                |> Maybe.andThen
                    (\s ->
                        if String.isEmpty s then
                            Nothing

                        else
                            Just s
                    )
    in
    case mode of
        LangEnOnly ->
            Translated entry.en

        LangLocaleOnly LocaleEn ->
            Translated entry.en

        LangBilingual LocaleEn ->
            Translated entry.en

        LangLocaleOnly LocaleKo ->
            case trimmedKo of
                Just koStr ->
                    Translated koStr

                Nothing ->
                    OpaqueFallback { key = entry.key, english = entry.en }

        LangBilingual LocaleKo ->
            case trimmedKo of
                Just koStr ->
                    if koStr == trimmedEn then
                        Translated koStr

                    else
                        Translated (koStr ++ " (" ++ trimmedEn ++ ")")

                Nothing ->
                    OpaqueFallback { key = entry.key, english = entry.en }

        LangLocaleOnly (LocaleOther _) ->
            OpaqueFallback { key = entry.key, english = entry.en }

        LangBilingual (LocaleOther _) ->
            OpaqueFallback { key = entry.key, english = entry.en }


resolvePair : DisplayLanguageMode -> String -> String -> String -> ResolvedText
resolvePair mode key en ko =
    resolve mode
        { key = key
        , en = en
        , ko =
            if String.isEmpty (String.trim ko) then
                Nothing

            else
                Just ko
        }


textOf : ResolvedText -> String
textOf resolved =
    case resolved of
        Translated s ->
            s

        OpaqueFallback { english } ->
            english


renderText : ResolvedText -> Html msg
renderText resolved =
    case resolved of
        Translated s ->
            Html.text s

        OpaqueFallback { key, english } ->
            Html.span
                [ class "i18n-opaque-fallback"
                , attribute "data-i18n-opaque" key
                , title ("Untranslated fallback: " ++ key)
                ]
                [ Html.text english ]


renderPair : DisplayLanguageMode -> String -> String -> String -> Html msg
renderPair mode key en ko =
    resolvePair mode key en ko |> renderText


renderPairedLines : DisplayLanguageMode -> String -> List String -> List String -> List (Html msg)
renderPairedLines mode keyPrefix enLines koLines =
    let
        step idx enRest koRest acc =
            case enRest of
                [] ->
                    List.reverse acc

                enLine :: enTail ->
                    let
                        ( koLine, koTail ) =
                            case koRest of
                                k :: kt ->
                                    ( k, kt )

                                [] ->
                                    ( "", [] )
                    in
                    step (idx + 1)
                        enTail
                        koTail
                        (renderPair mode (keyPrefix ++ ":" ++ String.fromInt idx) enLine koLine :: acc)
    in
    step 0 enLines koLines []


qualityLabelLocalized : DisplayLanguageMode -> ItemQualityKind -> ResolvedText
qualityLabelLocalized mode quality =
    let
        ( slug, en, ko ) =
            case quality of
                QualityLow ->
                    ( "low", "Low", "로우" )

                QualityNormal ->
                    ( "normal", "Normal", "노말" )

                QualitySuperior ->
                    ( "superior", "Superior", "고급" )

                QualityMagic ->
                    ( "magic", "Magic", "매직" )

                QualitySet ->
                    ( "set", "Set", "세트" )

                QualityRare ->
                    ( "rare", "Rare", "레어" )

                QualityUnique ->
                    ( "unique", "Unique", "유니크" )

                QualityCrafted ->
                    ( "crafted", "Crafted", "크래프트" )

                QualityRuneword ->
                    ( "runeword", "Runeword", "룬워드" )

                QualityUnknown ->
                    ( "unknown", "Unknown", "알 수 없음" )
    in
    resolve mode { key = "item.quality." ++ slug, en = en, ko = Just ko }


uiEntry : UiKey -> { key : String, en : String, ko : Maybe String }
uiEntry uiKey =
    case uiKey of
        UiTabViewA ->
            { key = "ui.tab.viewA", en = "View A · Items", ko = Just "View A · 아이템" }

        UiTabViewB ->
            { key = "ui.tab.viewB", en = "View B · Character & Progression", ko = Just "View B · 캐릭터 & 진행도" }

        UiUndo ->
            { key = "ui.history.undo", en = "Undo", ko = Just "실행 취소" }

        UiRedo ->
            { key = "ui.history.redo", en = "Redo", ko = Just "다시 실행" }

        UiThemeDark ->
            { key = "ui.theme.dark", en = "Theme: Dark", ko = Just "테마: 다크" }

        UiThemeLight ->
            { key = "ui.theme.light", en = "Theme: Light", ko = Just "테마: 라이트" }

        UiDismiss ->
            { key = "ui.common.dismiss", en = "Dismiss", ko = Just "닫기" }

        UiNoSaveLoaded ->
            { key = "ui.empty.noSave", en = "No save loaded", ko = Just "불러온 세이브 없음" }

        UiWaitingSession ->
            { key = "ui.empty.waiting", en = "Waiting for Rust host to emit a SessionView snapshot over ports.", ko = Just "Rust 호스트에서 SessionView 스냅샷을 수신할 때까지 대기 중입니다." }

        UiDamageHeader ->
            { key = "ui.skill.damageHeader", en = "Damage", ko = Just "데미지" }

        UiLv1Preview ->
            { key = "ui.skill.lv1Preview", en = "Lv 1 Preview", ko = Just "Lv 1 미리보기" }

        UiDmgPure ->
            { key = "ui.skill.dmgPure", en = "Pure Skill", ko = Just "순수 스킬" }

        UiDmgSynergy ->
            { key = "ui.skill.dmgSynergy", en = "Synergy", ko = Just "시너지 보정" }

        UiDmgGearSkills ->
            { key = "ui.skill.dmgGearSkills", en = "Gear Skills", ko = Just "장비 스킬 보정" }

        UiDmgMastery ->
            { key = "ui.skill.dmgMastery", en = "Sorceress Mastery", ko = Just "소서리스 마스터리" }

        UiDmgItemElem ->
            { key = "ui.skill.dmgItemElem", en = "Item Elem Damage", ko = Just "아이템 계열 데미지" }

        UiDmgTotal ->
            { key = "ui.skill.dmgTotal", en = "Total Damage", ko = Just "최종 데미지" }

        UiUnidentified ->
            { key = "ui.item.unidentified", en = "Unidentified", ko = Just "미확인" }

        UiSocketedPrefix ->
            { key = "ui.item.socketedPrefix", en = "Socketed: ", ko = Just "홈 장착: " }

        UiSocketedGemsRunes ->
            { key = "ui.item.socketedGemsRunes", en = "Socketed Gems / Runes", ko = Just "장착된 보석 / 룬" }

        UiEmptySocket ->
            { key = "ui.item.emptySocket", en = "Empty Socket", ko = Just "빈 홈" }

        UiClickToBuy ->
            { key = "ui.shop.clickToBuy", en = "Click to buy into Inventory", ko = Just "클릭하여 인벤토리로 구매" }

        UiSetActive ->
            { key = "ui.set.active", en = "Active", ko = Just "활성화" }

        UiSetInactive ->
            { key = "ui.set.inactive", en = "Inactive", ko = Just "비활성" }

        UiSetItemsUnit ->
            { key = "ui.set.itemsUnit", en = "ITEMS", ko = Just "개 착용" }

        UiSetBonusUnit ->
            { key = "ui.set.bonusUnit", en = "SET", ko = Just "세트 효과" }

        UiQuickActions ->
            { key = "ui.menu.quickActions", en = "🎯 Quick Actions", ko = Just "🎯 빠른 작업" }

        UiPickUpItem ->
            { key = "ui.menu.pickUp", en = "Pick Up Item", ko = Just "아이템 집기" }

        UiForgeItem ->
            { key = "ui.menu.forgeItem", en = "Forge Item", ko = Just "아이템 편집" }

        UiDuplicateItem ->
            { key = "ui.menu.duplicateItem", en = "Duplicate Item", ko = Just "아이템 복제" }

        UiDeleteItem ->
            { key = "ui.menu.deleteItem", en = "Delete Item", ko = Just "아이템 삭제" }

        UiReroll ->
            { key = "ui.shop.reroll", en = "🎲 Reroll", ko = Just "🎲 리롤" }

        UiAllSets ->
            { key = "ui.shop.allSets", en = "All Sets", ko = Just "전체 세트" }

        UiBilingualToggle ->
            { key = "ui.lang.bilingual", en = "+EN", ko = Just "+영문" }


uiResolve : DisplayLanguageMode -> UiKey -> ResolvedText
uiResolve mode uiKey =
    resolve mode (uiEntry uiKey)


uiHtml : DisplayLanguageMode -> UiKey -> Html msg
uiHtml mode uiKey =
    uiResolve mode uiKey |> renderText


uiHtmlWithPrefix : DisplayLanguageMode -> String -> UiKey -> Html msg
uiHtmlWithPrefix mode prefix uiKey =
    case uiResolve mode uiKey of
        Translated s ->
            Html.text (prefix ++ s)

        OpaqueFallback _ as fallback ->
            Html.span []
                [ Html.text prefix
                , renderText fallback
                ]


uiHtmlWithSuffix : DisplayLanguageMode -> UiKey -> String -> Html msg
uiHtmlWithSuffix mode uiKey suffix =
    case uiResolve mode uiKey of
        Translated s ->
            Html.text (s ++ suffix)

        OpaqueFallback _ as fallback ->
            Html.span []
                [ renderText fallback
                , Html.text suffix
                ]


uiStr : DisplayLanguageMode -> UiKey -> String
uiStr mode uiKey =
    uiResolve mode uiKey |> textOf
