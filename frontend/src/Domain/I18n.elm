module Domain.I18n exposing
    ( DisplayLanguageMode(..)
    , LocaleCode(..)
    , ResolvedText(..)
    , UiKey(..)
    , activeLocale
    , difficultyLabel
    , isBilingual
    , localeFromCode
    , localeToCode
    , qualityLabelLocalized
    , renderPair
    , renderPairWithPrefix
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

import Generated.Protocol exposing (DifficultyMode(..), ItemQualityKind(..))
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
    | UiActivateBox
    | UiDeactivateBox
    | UiQuestsTitle5
    | UiQuestsTitle4
    | UiWaypointsTitle5
    | UiWaypointsTitle4
    | UiDiffQuests
    | UiDiffWaypoints
    | UiQuestUnstarted
    | UiQuestInProgress
    | UiQuestRewardPending
    | UiQuestCompleted
    | UiQuestDetailEmpty
    | UiMercSummary
    | UiMercSavedBadge
    | UiMercPreviewBadge
    | UiMercAct1
    | UiMercAct2
    | UiMercAct3
    | UiMercAct5
    | UiMercSelectName
    | UiMercResistances
    | UiMercInnate
    | UiMercGear
    | UiMercNone
    | UiMercUnhiredHire
    | UiMercUnhiredPreview
    | UiCharProfileStats
    | UiSkillTree
    | UiResetSkills
    | UiResetStats
    | UiStatMode
    | UiSkillMode
    | UiResistances
    | UiCombatLab
    | UiResFire
    | UiResCold
    | UiResLight
    | UiResPoison
    | UiLegendPrereq
    | UiLegendSynergy
    | UiLegendUnlock
    | UiSkillDepsEmpty
    | UiSkillDetailEmpty
    | UiSkillDepsNone
    | UiPrereqsLabel
    | UiSynergiesLabel
    | UiUnlocksLabel
    | UiStashZone1
    | UiPersonalStash
    | UiItemShop
    | UiMoveToStash
    | UiMoveToInventory
    | UiMoveToTempInv
    | UiEquipToChar
    | UiEquipToMerc
    | UiMoveToCube
    | UiUnequipToInv
    | UiGiveToMerc
    | UiReclaimToInv
    | UiTakeToInv
    | UiDeleteItemTitle
    | UiDeleteConfirmBtn
    | UiCancelEscBtn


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


renderPairWithPrefix : DisplayLanguageMode -> String -> String -> String -> String -> Html msg
renderPairWithPrefix mode prefix key en ko =
    case resolvePair mode key en ko of
        Translated s ->
            Html.text (prefix ++ s)

        OpaqueFallback _ as fallback ->
            Html.span []
                [ Html.text prefix
                , renderText fallback
                ]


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


difficultyLabel : DisplayLanguageMode -> DifficultyMode -> ResolvedText
difficultyLabel mode diff =
    let
        ( slug, en, ko ) =
            case diff of
                Normal ->
                    ( "normal", "Normal", "보통" )

                Nightmare ->
                    ( "nightmare", "Nightmare", "악몽" )

                Hell ->
                    ( "hell", "Hell", "지옥" )
    in
    resolve mode { key = "diff." ++ slug, en = en, ko = Just ko }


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

        UiActivateBox ->
            { key = "ui.prog.activateBox", en = "Activate Box (Green)", ko = Just "활성화 박스 (초록)" }

        UiDeactivateBox ->
            { key = "ui.prog.deactivateBox", en = "Deactivate Box (Red)", ko = Just "비활성화 박스 (빨강)" }

        UiQuestsTitle5 ->
            { key = "ui.prog.questsTitle5", en = "Quests (5 Acts x 3 Diff)", ko = Just "퀘스트 (5막 × 3난이도)" }

        UiQuestsTitle4 ->
            { key = "ui.prog.questsTitle4", en = "Quests (4 Acts x 3 Diff)", ko = Just "퀘스트 (4막 × 3난이도)" }

        UiWaypointsTitle5 ->
            { key = "ui.prog.wpsTitle5", en = "Waypoints (5 Acts)", ko = Just "웨이포인트 (5막)" }

        UiWaypointsTitle4 ->
            { key = "ui.prog.wpsTitle4", en = "Waypoints (4 Acts)", ko = Just "웨이포인트 (4막)" }

        UiDiffQuests ->
            { key = "ui.prog.diffQuests", en = "Diff Quests", ko = Just "난이도 퀘스트 전체" }

        UiDiffWaypoints ->
            { key = "ui.prog.diffWps", en = "Diff WPs", ko = Just "난이도 WP 전체" }

        UiQuestUnstarted ->
            { key = "ui.prog.unstarted", en = "Unstarted", ko = Just "미시작" }

        UiQuestInProgress ->
            { key = "ui.prog.inProgress", en = "In Progress", ko = Just "진행 중" }

        UiQuestRewardPending ->
            { key = "ui.prog.rewardPending", en = "Reward Pending", ko = Just "보상 대기" }

        UiQuestCompleted ->
            { key = "ui.prog.completed", en = "Completed", ko = Just "완료" }

        UiQuestDetailEmpty ->
            { key = "ui.prog.questDetailEmpty", en = "Click a quest dot to inspect its description and 4-stage status actions.", ko = Just "퀘스트를 클릭하면 상세 설명과 4단계 상태 편집 버튼이 표시됩니다." }

        UiMercSummary ->
            { key = "ui.merc.summary", en = "Mercenary Summary", ko = Just "용병 요약" }

        UiMercSavedBadge ->
            { key = "ui.merc.savedBadge", en = "Saved to .d2s", ko = Just ".d2s 저장 지원" }

        UiMercPreviewBadge ->
            { key = "ui.merc.previewBadge", en = "Read-only · Not saved to .d2s", ko = Just "읽기 전용 · .d2s 미저장" }

        UiMercAct1 ->
            { key = "ui.merc.act1", en = "Act 1 Rogue", ko = Just "1막 로그" }

        UiMercAct2 ->
            { key = "ui.merc.act2", en = "Act 2 Desert", ko = Just "2막 사막 용병" }

        UiMercAct3 ->
            { key = "ui.merc.act3", en = "Act 3 Iron Wolf", ko = Just "3막 강철 늑대단" }

        UiMercAct5 ->
            { key = "ui.merc.act5", en = "Act 5 Barbarian", ko = Just "5막 야만용사" }

        UiMercSelectName ->
            { key = "ui.merc.selectName", en = "Select mercenary name...", ko = Just "용병 이름 선택..." }

        UiMercResistances ->
            { key = "ui.merc.resistances", en = "Mercenary Resistances", ko = Just "용병 저항력" }

        UiMercInnate ->
            { key = "ui.merc.innate", en = "[Innate]", ko = Just "[고유]" }

        UiMercGear ->
            { key = "ui.merc.gear", en = "[Gear]", ko = Just "[장비]" }

        UiMercNone ->
            { key = "ui.merc.none", en = "None", ko = Just "없음" }

        UiMercUnhiredHire ->
            { key = "ui.merc.unhiredHire", en = "Unhired (Select Act to Hire)", ko = Just "미고용 (막을 선택해 고용)" }

        UiMercUnhiredPreview ->
            { key = "ui.merc.unhiredPreview", en = "Unhired (Preview by Act)", ko = Just "미고용 (막별 미리보기)" }

        UiCharProfileStats ->
            { key = "ui.char.profileStats", en = "Character Profile & Stats", ko = Just "캐릭터 프로필 & 능력치" }

        UiSkillTree ->
            { key = "ui.skill.tree", en = "Skill Tree", ko = Just "스킬 트리" }

        UiResetSkills ->
            { key = "ui.skill.reset", en = "Reset Skills", ko = Just "스킬 초기화" }

        UiResetStats ->
            { key = "ui.char.resetStats", en = "Reset Stats", ko = Just "스탯 초기화" }

        UiStatMode ->
            { key = "ui.char.statMode", en = "Stat Mode", ko = Just "스탯 모드" }

        UiSkillMode ->
            { key = "ui.skill.skillMode", en = "Skill Mode", ko = Just "스킬 모드" }

        UiResistances ->
            { key = "ui.char.resistances", en = "Resistances", ko = Just "저항력" }

        UiCombatLab ->
            { key = "ui.char.combatLab", en = "Combat Lab", ko = Just "전투 연구실" }

        UiResFire ->
            { key = "ui.res.fire", en = "Fire", ko = Just "화염" }

        UiResCold ->
            { key = "ui.res.cold", en = "Cold", ko = Just "냉기" }

        UiResLight ->
            { key = "ui.res.light", en = "Light", ko = Just "번개" }

        UiResPoison ->
            { key = "ui.res.poison", en = "Poison", ko = Just "독" }

        UiLegendPrereq ->
            { key = "ui.skill.legendPrereq", en = "REQ Prereq", ko = Just "REQ 선행" }

        UiLegendSynergy ->
            { key = "ui.skill.legendSynergy", en = "SYN Synergy", ko = Just "SYN 시너지" }

        UiLegendUnlock ->
            { key = "ui.skill.legendUnlock", en = "NEXT Unlock", ko = Just "NEXT 해금" }

        UiSkillDepsEmpty ->
            { key = "ui.skill.depsEmpty", en = "Prerequisites, synergies, and unlocks appear here.", ko = Just "선행 · 시너지 · 해금 스킬이 여기에 표시됩니다." }

        UiSkillDetailEmpty ->
            { key = "ui.skill.detailEmpty", en = "Hover a skill node to inspect details and damage.", ko = Just "스킬 노드에 커서를 올리면 상세 설명과 데미지가 표시됩니다." }

        UiSkillDepsNone ->
            { key = "ui.skill.depsNone", en = " — No prerequisites / synergies / unlocks", ko = Just " — 선행 / 시너지 / 해금 없음" }

        UiPrereqsLabel ->
            { key = "ui.skill.prereqs", en = "Prerequisites", ko = Just "선행 스킬" }

        UiSynergiesLabel ->
            { key = "ui.skill.synergies", en = "Synergies", ko = Just "시너지 스킬" }

        UiUnlocksLabel ->
            { key = "ui.skill.unlocks", en = "Unlocks", ko = Just "해금 스킬" }

        UiStashZone1 ->
            { key = "ui.cont.stashZone1", en = "Stash (Zone 1)", ko = Just "창고 (Zone 1)" }

        UiPersonalStash ->
            { key = "ui.cont.personalStash", en = "Personal Stash (10 x 10)", ko = Just "개인 창고 (10 x 10)" }

        UiItemShop ->
            { key = "ui.cont.itemShop", en = "Item Shop", ko = Just "아이템 상점" }

        UiMoveToStash ->
            { key = "ui.move.stash", en = "Move to Stash", ko = Just "창고로 이동" }

        UiMoveToInventory ->
            { key = "ui.move.inventory", en = "Move to Inventory", ko = Just "인벤토리로 이동" }

        UiMoveToTempInv ->
            { key = "ui.move.temp", en = "Move to Temp Inv", ko = Just "임시 보관함으로 이동" }

        UiEquipToChar ->
            { key = "ui.move.equip", en = "Equip to Character", ko = Just "캐릭터에 장착" }

        UiEquipToMerc ->
            { key = "ui.move.merc", en = "Equip to Mercenary", ko = Just "용병에게 장착" }

        UiMoveToCube ->
            { key = "ui.move.cube", en = "Move to Cube", ko = Just "큐브로 이동" }

        UiUnequipToInv ->
            { key = "ui.move.unequip", en = "Unequip to Inventory", ko = Just "인벤토리로 장착 해제" }

        UiGiveToMerc ->
            { key = "ui.move.giveMerc", en = "Give to Mercenary", ko = Just "용병에게 전달" }

        UiReclaimToInv ->
            { key = "ui.move.reclaim", en = "Reclaim to Inventory", ko = Just "인벤토리로 회수" }

        UiTakeToInv ->
            { key = "ui.move.take", en = "Take to Inventory", ko = Just "인벤토리로 꺼내기" }

        UiDeleteItemTitle ->
            { key = "ui.delete.title", en = "Delete Item?", ko = Just "아이템을 삭제할까요?" }

        UiDeleteConfirmBtn ->
            { key = "ui.delete.confirm", en = "Delete (D)", ko = Just "삭제 (D)" }

        UiCancelEscBtn ->
            { key = "ui.delete.cancel", en = "Cancel (Esc)", ko = Just "취소 (Esc)" }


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
