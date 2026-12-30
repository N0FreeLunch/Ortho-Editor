module Domain.I18n exposing
    ( DisplayLanguageMode(..)
    , LocaleCode(..)
    , ResolvedText(..)
    , UiKey(..)
    , activeLocale
    , difficultyLabel
    , formatAffixUsageTooltip
    , formatExtraCount
    , formatSlotApplyTooltip
    , formatSourceVersion
    , formatTierRank
    , localeFromCode
    , localeToCode
    , qualityLabelLocalized
    , renderPair
    , renderPairWithPrefix
    , renderPairedLines
    , renderText
    , resolve
    , resolvePair
    , setLocale
    , supportedLocales
    , textOf
    , uiHtml
    , uiHtmlWithPrefix
    , uiHtmlWithSuffix
    , uiResolve
    , uiStr
    )

{-| Localization primitives supporting single-language selection and italic Opaque
fallback rendering when a target language lacks a translation.
-}

import Generated.Protocol exposing (AffixCatalogEntryView, DifficultyMode(..), ItemQualityKind(..))
import Html exposing (Html)
import Html.Attributes exposing (attribute, class, title)


type LocaleCode
    = LocaleEn
    | LocaleKo
    | LocaleOther String


type DisplayLanguageMode
    = LangEnOnly
    | LangLocaleOnly LocaleCode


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
    | UiForgeTitle
    | UiForgeCloseEsc
    | UiForgePolicyQuantityOnly
    | UiForgePolicyCompact
    | UiForgePolicyQuest
    | UiForgeColBaseStats
    | UiForgeEthereal
    | UiForgeYesToggle
    | UiForgeNoToggle
    | UiForgeQuality
    | UiForgeIdentified
    | UiForgeYes
    | UiForgeNo
    | UiForgeLossless
    | UiForgeLossy
    | UiForgeLosslessHint
    | UiForgeLossyHint
    | UiForgeIdentifyYes
    | UiForgeDefense
    | UiForgeDurability
    | UiForgeRepair
    | UiForgeQuantity
    | UiForgeMax
    | UiForgeItemCode
    | UiForgeSockets
    | UiForgeSearchRunePlaceholder
    | UiForgeNoMatchingRunes
    | UiForgeSocketRune
    | UiForgeClearSockets
    | UiForgeAffixSection
    | UiForgeApplyStats
    | UiForgeIdOnly
    | UiForgeApplyOptionsHint
    | UiForgeWithoutOptionsHint
    | UiForgeAffixLegitBtn
    | UiForgeAffixFreeBtn
    | UiForgeAttachAffixBtn
    | UiForgeTierUpHint
    | UiForgeTierDownHint
    | UiForgePrefix
    | UiForgeSuffix
    | UiForgeNoneEmpty
    | UiForgeSearchAffixPlaceholder
    | UiForgeNoMatchingAffixes
    | UiForgeClear
    | UiForgeClearBeforeReplaceHint
    | UiForgeAffixMissingOptions
    | UiForgeAffixFillOptions
    | UiForgeRareNameTitle
    | UiForgeSearchRareNamePlaceholder
    | UiForgeNoMatchingRareNames
    | UiForgeExistingProperties
    | UiForgeUnidentifiedNotice
    | UiForgeNoEditableProps
    | UiForgeCustomOrigin
    | UiForgeRemovePropHint
    | UiForgeAffixSuffixTag
    | UiForgeFixBtn
    | UiForgeFreeBtn
    | UiForgeLockAffixHint
    | UiForgeFreeRangeHint
    | UiForgeSearchSkillPlaceholder
    | UiForgeNoMatchingSkills
    | UiForgeSearchMonsterTypePlaceholder
    | UiForgeNoMatchingMonsterTypes
    | UiForgeSkillLv
    | UiForgeNoticeTip
    | UiForgeSearchInject
    | UiForgeStatsUnit
    | UiForgeSearchStatPlaceholder
    | UiForgeSelectStatPrompt
    | UiForgeAddBtn
    | UiForgeDraftDirty
    | UiForgeDraftReady
    | UiForgeSaveBtn
    | UiForgeDiscardBtn
    | UiForgeUnidLossyTitle
    | UiForgeUnidLossyDesc
    | UiForgeUnidLossyClearNote
    | UiForgeUnidSocketWarnPrefix
    | UiForgeUnidSocketWarnSuffix
    | UiForgeUnidBlockedQuality
    | UiForgeUnidConfirmLossy
    | UiForgeUnidSwitchLossless
    | UiForgeUnidLosslessTitle
    | UiForgeUnidLosslessDesc
    | UiForgeUnidConfirmLossless
    | UiForgeUnidSwitchLossy
    | UiForgeCancel
    | UiForgeCloseConfirmTitle
    | UiForgeCloseConfirmDesc
    | UiForgeCloseSaveBtn
    | UiForgeCloseDiscardBtn
    | UiForgeCloseCancelBtn
    | UiForgeUniqueModeLegit
    | UiForgeUniqueModeFree
    | UiForgeQualityModeLegit
    | UiForgeQualityModeFree
    | UiForgeQualityLegitBlockedNotice String
    | UiForgeUniqueModalTitle
    | UiForgeUniqueSearchPlaceholder
    | UiForgeUniqueNoMatchLegit
    | UiForgeUniqueSwitchFreeBtn
    | UiForgeUniqueEffectsTitle
    | UiForgeUniqueGrantedLabel
    | UiForgeUniqueRestoreBtn
    | UiForgeUniqueRestoreAllBtn
    | UiForgeUniqueRemovedBadge
    | UiForgeUniqueClearBtn
    | UiForgeQualityConfirmTitle
    | UiForgeQualityConfirmDesc
    | UiForgeQualityLosslessBtn
    | UiForgeQualityLossyBtn
    | UiForgeAffixGroupConfirmTitle
    | UiForgeAffixGroupConfirmDesc
    | UiForgeAffixGroupWithStatsBtn
    | UiForgeAffixGroupIdOnlyBtn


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


setLocale : LocaleCode -> DisplayLanguageMode -> DisplayLanguageMode
setLocale loc _ =
    case loc of
        LocaleEn ->
            LangEnOnly

        _ ->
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

        LangLocaleOnly LocaleKo ->
            case trimmedKo of
                Just koStr ->
                    Translated koStr

                Nothing ->
                    OpaqueFallback { key = entry.key, english = entry.en }

        LangLocaleOnly (LocaleOther _) ->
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

        UiForgeTitle ->
            { key = "ui.forge.title", en = "Item Forge Studio", ko = Just "아이템 단조 스튜디오" }

        UiForgeCloseEsc ->
            { key = "ui.forge.closeEsc", en = "Close (Esc)", ko = Just "닫기 (Esc)" }

        UiForgePolicyQuantityOnly ->
            { key = "ui.forge.policyQuantityOnly", en = "🔒 Quantity Only — Consumables & stackables only allow Quantity edits.", ko = Just "🔒 수량 전용 — 소모품과 겹침 아이템은 수량만 편집할 수 있습니다." }

        UiForgePolicyCompact ->
            { key = "ui.forge.policyCompact", en = "🔒 Read-Only (Compact Item) — Potions, scrolls, runes, and gems cannot be edited.", ko = Just "🔒 읽기 전용 (압축 아이템) — 물약·두루마리·룬·보석은 편집할 수 없습니다." }

        UiForgePolicyQuest ->
            { key = "ui.forge.policyQuest", en = "🔒 Read-Only (Quest Item) — Quest items are locked to preserve quest progression integrity.", ko = Just "🔒 읽기 전용 (퀘스트 아이템) — 퀘스트 진행 무결성을 위해 잠겨 있습니다." }

        UiForgeColBaseStats ->
            { key = "ui.forge.colBaseStats", en = "Base Stats & Flags", ko = Just "기본 능력치 & 플래그" }

        UiForgeEthereal ->
            { key = "ui.forge.ethereal", en = "Ethereal", ko = Just "무형 (에테리얼)" }

        UiForgeYesToggle ->
            { key = "ui.forge.yesToggle", en = "Yes (Toggle)", ko = Just "예 (전환)" }

        UiForgeNoToggle ->
            { key = "ui.forge.noToggle", en = "No (Toggle)", ko = Just "아니오 (전환)" }

        UiForgeQuality ->
            { key = "ui.forge.quality", en = "Quality", ko = Just "등급" }

        UiForgeIdentified ->
            { key = "ui.forge.identified", en = "Identified", ko = Just "감정 여부" }

        UiForgeYes ->
            { key = "ui.forge.yes", en = "Yes", ko = Just "예" }

        UiForgeNo ->
            { key = "ui.forge.no", en = "No", ko = Just "아니오" }

        UiForgeLossless ->
            { key = "ui.forge.lossless", en = "Lossless", ko = Just "무손실" }

        UiForgeLossy ->
            { key = "ui.forge.lossy", en = "Lossy", ko = Just "손실 (규칙)" }

        UiForgeLosslessHint ->
            { key = "ui.forge.losslessHint", en = "Convert to Unidentified while keeping item stats (Editor mode)", ko = Just "아이템 옵션을 유지한 채 미확인 상태로 전환 (에디터 모드)" }

        UiForgeLossyHint ->
            { key = "ui.forge.lossyHint", en = "Convert to Unidentified following game domain rules", ko = Just "게임 도메인 규칙에 따라 미확인 상태로 전환" }

        UiForgeIdentifyYes ->
            { key = "ui.forge.identifyYes", en = "Identify (Yes)", ko = Just "감정하기 (예)" }

        UiForgeDefense ->
            { key = "ui.forge.defense", en = "Defense", ko = Just "방어력" }

        UiForgeDurability ->
            { key = "ui.forge.durability", en = "Durability", ko = Just "내구도" }

        UiForgeRepair ->
            { key = "ui.forge.repair", en = "Repair", ko = Just "수리" }

        UiForgeQuantity ->
            { key = "ui.forge.quantity", en = "Quantity", ko = Just "수량" }

        UiForgeMax ->
            { key = "ui.forge.max", en = "Max", ko = Just "최대" }

        UiForgeItemCode ->
            { key = "ui.forge.itemCode", en = "Item Code", ko = Just "아이템 코드" }

        UiForgeSockets ->
            { key = "ui.forge.sockets", en = "Sockets", ko = Just "홈 (소켓)" }

        UiForgeSearchRunePlaceholder ->
            { key = "ui.forge.searchRune", en = "🔍 Search rune (R08 / Ral)...", ko = Just "🔍 룬 검색 (R08 / Ral / 랄)..." }

        UiForgeNoMatchingRunes ->
            { key = "ui.forge.noRunes", en = "No matching runes.", ko = Just "일치하는 룬이 없습니다." }

        UiForgeSocketRune ->
            { key = "ui.forge.socketRune", en = "Socket Rune", ko = Just "룬 장착" }

        UiForgeClearSockets ->
            { key = "ui.forge.clearSockets", en = "Clear Sockets", ko = Just "홈 비우기" }

        UiForgeAffixSection ->
            { key = "ui.forge.affixSection", en = "Prefixes & Suffixes", ko = Just "접두사 & 접미사" }

        UiForgeApplyStats ->
            { key = "ui.forge.applyStats", en = "☑ With Options", ko = Just "☑ 옵션 포함" }

        UiForgeIdOnly ->
            { key = "ui.forge.idOnly", en = "☐ Without Options", ko = Just "☐ 옵션 미적용" }

        UiForgeApplyOptionsHint ->
            { key = "ui.forge.applyOptionsHint", en = "Adds or replaces the affix's item options when selecting a prefix/suffix.", ko = Just "접두/접미사 선택 시 해당 접사의 옵션도 아이템에 함께 추가·교체합니다." }

        UiForgeWithoutOptionsHint ->
            { key = "ui.forge.withoutOptionsHint", en = "Sets only the affix ID without changing existing item options.", ko = Just "기존 옵션은 그대로 두고 접사 ID(슬롯·출처)만 연결합니다." }

        UiForgeAffixLegitBtn ->
            { key = "ui.forge.affixLegitBtn", en = "🔒 Legit (aLvl)", ko = Just "🔒 정품 (aLvl)" }

        UiForgeAffixFreeBtn ->
            { key = "ui.forge.affixFreeBtn", en = "🔓 Free (All aLvl)", ko = Just "🔓 자유 (전체 aLvl)" }

        UiForgeAttachAffixBtn ->
            { key = "ui.forge.attachAffixBtn", en = "Attach Affix", ko = Just "접두/접미 연결" }

        UiForgeTierUpHint ->
            { key = "ui.forge.tierUpHint", en = "Higher tier", ko = Just "상위 티어" }

        UiForgeTierDownHint ->
            { key = "ui.forge.tierDownHint", en = "Lower tier", ko = Just "하위 티어" }

        UiForgePrefix ->
            { key = "ui.forge.prefix", en = "Prefix", ko = Just "접두사" }

        UiForgeSuffix ->
            { key = "ui.forge.suffix", en = "Suffix", ko = Just "접미사" }

        UiForgeNoneEmpty ->
            { key = "ui.forge.noneEmpty", en = "None (Empty)", ko = Just "없음 (비어 있음)" }

        UiForgeSearchAffixPlaceholder ->
            { key = "ui.forge.searchAffix", en = "🔍 Search prefix/suffix (name, #id, stat)...", ko = Just "🔍 접두/접미사 검색 (한/영 이름, #id, 옵션)..." }

        UiForgeNoMatchingAffixes ->
            { key = "ui.forge.noAffixes", en = "No matching affixes.", ko = Just "일치하는 접사가 없습니다." }

        UiForgeClear ->
            { key = "ui.forge.clear", en = "Clear", ko = Just "비우기" }

        UiForgeClearBeforeReplaceHint ->
            { key = "ui.forge.clearBeforeReplace", en = "Clear this slot before choosing a different affix", ko = Just "다른 접사를 넣으려면 먼저 비우기(Clear)를 누르세요" }

        UiForgeAffixMissingOptions ->
            { key = "ui.forge.affixMissingOptions", en = "⚠️ No options", ko = Just "⚠️ 옵션 없음" }

        UiForgeAffixFillOptions ->
            { key = "ui.forge.affixFillOptions", en = "Fill options", ko = Just "옵션 채우기" }

        UiForgeRareNameTitle ->
            { key = "ui.forge.rareNameTitle", en = "Rare Name (Word 1 + Word 2)", ko = Just "레어 이름 (접두 1 + 접미 2)" }

        UiForgeSearchRareNamePlaceholder ->
            { key = "ui.forge.searchRareName", en = "🔍 Search rare name (EN/KO/#id)...", ko = Just "🔍 레어 이름 검색 (영/한/#id)..." }

        UiForgeNoMatchingRareNames ->
            { key = "ui.forge.noRareNames", en = "No matching rare names.", ko = Just "일치하는 레어 이름이 없습니다." }

        UiForgeExistingProperties ->
            { key = "ui.forge.existingProps", en = "Existing Properties", ko = Just "보유 속성" }

        UiForgeUnidentifiedNotice ->
            { key = "ui.forge.unidNotice", en = "Unidentified V3 items cannot modify stats, properties, or sockets until identified.", ko = Just "미확인 V3 아이템은 감정하기 전까지 능력치·속성·홈을 수정할 수 없습니다." }

        UiForgeNoEditableProps ->
            { key = "ui.forge.noProps", en = "No editable properties on this item.", ko = Just "이 아이템에는 편집 가능한 속성이 없습니다." }

        UiForgeCustomOrigin ->
            { key = "ui.forge.customOrigin", en = "✨ Custom", ko = Just "✨ 사용자 지정" }

        UiForgeRemovePropHint ->
            { key = "ui.forge.removeProp", en = "Remove property", ko = Just "속성 제거" }

        UiForgeAffixSuffixTag ->
            { key = "ui.forge.affixTag", en = " · Affix", ko = Just " · 접사" }

        UiForgeFixBtn ->
            { key = "ui.forge.fixBtn", en = "🔒 Fix", ko = Just "🔒 고정" }

        UiForgeFreeBtn ->
            { key = "ui.forge.freeBtn", en = "🔓 Free", ko = Just "🔓 자유" }

        UiForgeLockAffixHint ->
            { key = "ui.forge.lockAffixHint", en = "Affix range locked (click for Free)", ko = Just "접사 범위 고정됨 (클릭해 자유 모드로 전환)" }

        UiForgeFreeRangeHint ->
            { key = "ui.forge.freeRangeHint", en = "Free range (click to lock to Affix min/max)", ko = Just "자유 범위 (클릭해 접사 최소/최대 범위로 고정)" }

        UiForgeSearchSkillPlaceholder ->
            { key = "ui.forge.searchSkill", en = "🔍 Search skill (name / #id)...", ko = Just "🔍 스킬 검색 (한/영 이름 / #id)..." }

        UiForgeNoMatchingSkills ->
            { key = "ui.forge.noSkills", en = "No matching skills.", ko = Just "일치하는 스킬이 없습니다." }

        UiForgeSearchMonsterTypePlaceholder ->
            { key = "ui.forge.searchMonsterType", en = "🔍 Search monster type (name / #id)...", ko = Just "🔍 몬스터 유형 검색 (한/영 이름 / #id)..." }

        UiForgeNoMatchingMonsterTypes ->
            { key = "ui.forge.noMonsterTypes", en = "No matching monster types.", ko = Just "일치하는 몬스터 유형이 없습니다." }

        UiForgeSkillLv ->
            { key = "ui.forge.skillLv", en = "Skill Lv", ko = Just "스킬 레벨" }

        UiForgeNoticeTip ->
            { key = "ui.forge.noticeTip", en = "Tip: Click any number to type directly (Enter to apply, Esc to cancel).", ko = Just "팁: 아무 숫자나 클릭해 직접 입력할 수 있습니다 (Enter 적용, Esc 취소)." }

        UiForgeSearchInject ->
            { key = "ui.forge.searchInject", en = "Search & Inject Option", ko = Just "속성 검색 & 추가" }

        UiForgeStatsUnit ->
            { key = "ui.forge.statsUnit", en = "stats", ko = Just "개" }

        UiForgeSearchStatPlaceholder ->
            { key = "ui.forge.searchStat", en = "Search stat name or #id...", ko = Just "스탯 이름(한/영) 또는 #id 검색..." }

        UiForgeSelectStatPrompt ->
            { key = "ui.forge.selectStat", en = "Select a stat above to inject.", ko = Just "위 목록에서 추가할 스탯을 선택하세요." }

        UiForgeAddBtn ->
            { key = "ui.forge.addBtn", en = "➕ Add", ko = Just "➕ 추가" }

        UiForgeDraftDirty ->
            { key = "ui.forge.draftDirty", en = "🟡 Unsaved Draft Changes · Save to Commit", ko = Just "🟡 미저장 초안 변경 있음 · 저장 버튼으로 반영" }

        UiForgeDraftReady ->
            { key = "ui.forge.draftReady", en = "✅ Rust Draft Ready · Undoable on Save", ko = Just "✅ Rust 초안 준비됨 · 저장 시 실행 취소 가능" }

        UiForgeSaveBtn ->
            { key = "ui.forge.saveBtn", en = "💾 Save", ko = Just "💾 저장" }

        UiForgeDiscardBtn ->
            { key = "ui.forge.discardBtn", en = "↩️ Discard (Esc)", ko = Just "↩️ 버리기 (Esc)" }

        UiForgeUnidLossyTitle ->
            { key = "ui.forge.unidLossyTitle", en = "Unidentify (Lossy · Game Domain Rules)", ko = Just "미확인 전환 (손실 · 게임 도메인 규칙)" }

        UiForgeUnidLossyDesc ->
            { key = "ui.forge.unidLossyDesc", en = "Converting to Unidentified under game domain rules will remove incompatible post-identification state:", ko = Just "게임 도메인 규칙에 따라 미확인으로 전환하면 감정 이후 생성된 호환 불가 상태가 제거됩니다:" }

        UiForgeUnidLossyClearNote ->
            { key = "ui.forge.unidLossyClearNote", en = "Personalization (if any) will be cleared; base/rolled properties remain concealed.", ko = Just "각인 정보(있는 경우)가 지워지며 기본/생성 옵션은 숨김 상태가 됩니다." }

        UiForgeUnidSocketWarnPrefix ->
            { key = "ui.forge.unidSocketPrefix", en = "Socketed items (", ko = Just "장착된 아이템 (" }

        UiForgeUnidSocketWarnSuffix ->
            { key = "ui.forge.unidSocketSuffix", en = "x) will be removed.", ko = Just "개)이 제거됩니다." }

        UiForgeUnidBlockedQuality ->
            { key = "ui.forge.unidBlockedQuality", en = "Blocked: Normal, Low, Superior, and Runeword items cannot be unidentified under game domain rules.", ko = Just "차단됨: 노말·로우·고급·룬워드 아이템은 게임 도메인 규칙상 미확인으로 전환할 수 없습니다." }

        UiForgeUnidConfirmLossy ->
            { key = "ui.forge.unidConfirmLossy", en = "Confirm Lossy", ko = Just "규칙 적용 전환" }

        UiForgeUnidSwitchLossless ->
            { key = "ui.forge.unidSwitchLossless", en = "Switch to Lossless", ko = Just "무손실 모드로 전환" }

        UiForgeUnidLosslessTitle ->
            { key = "ui.forge.unidLosslessTitle", en = "Unidentify (Lossless · Keep Item Info)", ko = Just "미확인 전환 (무손실 · 아이템 정보 보존)" }

        UiForgeUnidLosslessDesc ->
            { key = "ui.forge.unidLosslessDesc", en = "Keeps all existing item properties, sockets, and state intact while marking the item Unidentified. To follow game domain rules, switch to Lossy instead.", ko = Just "기존 옵션·홈·상태를 모두 그대로 보존한 채 미확인 플래그만 설정합니다. 게임 도메인 규칙을 따르려면 손실 모드로 전환하세요." }

        UiForgeUnidConfirmLossless ->
            { key = "ui.forge.unidConfirmLossless", en = "Confirm Lossless", ko = Just "무손실 전환" }

        UiForgeUnidSwitchLossy ->
            { key = "ui.forge.unidSwitchLossy", en = "Switch to Lossy", ko = Just "손실 모드로 전환" }

        UiForgeCancel ->
            { key = "ui.forge.cancel", en = "Cancel", ko = Just "취소" }

        UiForgeCloseConfirmTitle ->
            { key = "ui.forge.closeConfirmTitle", en = "Unsaved Item Changes", ko = Just "수정된 아이템 정보 저장" }

        UiForgeCloseConfirmDesc ->
            { key = "ui.forge.closeConfirmDesc", en = "You have unsaved edits in Item Forge Studio. Save changes before closing?", ko = Just "수정된 아이템 정보가 있습니다. 저장하고 나가시겠습니까?" }

        UiForgeCloseSaveBtn ->
            { key = "ui.forge.closeSaveBtn", en = "💾 Save & Close (S)", ko = Just "💾 저장 후 닫기 (S)" }

        UiForgeCloseDiscardBtn ->
            { key = "ui.forge.closeDiscardBtn", en = "🗑️ Discard Changes (D)", ko = Just "🗑️ 저장하지 않고 닫기 (D)" }

        UiForgeCloseCancelBtn ->
            { key = "ui.forge.closeCancelBtn", en = "Keep Editing (Esc)", ko = Just "계속 편집 (Esc)" }

        UiForgeUniqueModeLegit ->
            { key = "ui.forge.uniqueModeLegit", en = "Legit (Base Match)", ko = Just "제한 (베이스 일치)" }

        UiForgeUniqueModeFree ->
            { key = "ui.forge.uniqueModeFree", en = "Free (All Uniques)", ko = Just "프리 (모든 유니크)" }

        UiForgeQualityModeLegit ->
            { key = "ui.forge.qualityModeLegit", en = "🔒 Legit", ko = Just "🔒 정규" }

        UiForgeQualityModeFree ->
            { key = "ui.forge.qualityModeFree", en = "🔓 Free", ko = Just "🔓 프리" }

        UiForgeQualityLegitBlockedNotice allowedText ->
            { key = "ui.forge.qualityLegitBlockedNotice"
            , en = "Current quality is outside Legit rules. Convert to (" ++ allowedText ++ ") first."
            , ko = Just ("현재 등급은 정규 규칙에 없습니다. 먼저 허용된 등급(" ++ allowedText ++ ")으로 변경해 주세요.")
            }

        UiForgeUniqueModalTitle ->
            { key = "ui.forge.uniqueModalTitle", en = "Select Unique Template", ko = Just "유니크 템플릿 선택" }

        UiForgeUniqueSearchPlaceholder ->
            { key = "ui.forge.uniqueSearchPlaceholder", en = "Search unique name or base code...", ko = Just "유니크 이름 또는 베이스 코드 검색..." }

        UiForgeUniqueNoMatchLegit ->
            { key = "ui.forge.uniqueNoMatchLegit", en = "No matching unique for this base.", ko = Just "이 베이스에 해당하는 유니크가 없습니다." }

        UiForgeUniqueSwitchFreeBtn ->
            { key = "ui.forge.uniqueSwitchFreeBtn", en = "Switch to Free Mode", ko = Just "프리 모드로 전환" }

        UiForgeUniqueEffectsTitle ->
            { key = "ui.forge.uniqueEffectsTitle", en = "Unique Options", ko = Just "유니크 고유 옵션" }

        UiForgeUniqueGrantedLabel ->
            { key = "ui.forge.uniqueGrantedLabel", en = "Granted by Unique", ko = Just "유니크 부여" }

        UiForgeUniqueRestoreBtn ->
            { key = "ui.forge.uniqueRestoreBtn", en = "Restore", ko = Just "부활" }

        UiForgeUniqueRestoreAllBtn ->
            { key = "ui.forge.uniqueRestoreAllBtn", en = "Restore All", ko = Just "전체 부활" }

        UiForgeUniqueRemovedBadge ->
            { key = "ui.forge.uniqueRemovedBadge", en = "Removed", ko = Just "삭제됨" }

        UiForgeUniqueClearBtn ->
            { key = "ui.forge.uniqueClearBtn", en = "Clear", ko = Just "제거" }

        UiForgeQualityConfirmTitle ->
            { key = "ui.forge.qualityConfirmTitle", en = "Convert Item Quality", ko = Just "아이템 품질 변환 확인" }

        UiForgeQualityConfirmDesc ->
            { key = "ui.forge.qualityConfirmDesc", en = "Changing quality drops incompatible quality/affix metadata. Keep existing options as Custom/compatible affixes (Lossless) or clear all options (Lossy)?", ko = Just "품질을 변경하면 호환되지 않는 품질·접사 메타데이터가 제거됩니다. 기존 옵션을 유지(커스텀/호환 접사 전환 · 무손실)할까요, 아니면 옵션을 모두 초기화(손실)할까요?" }

        UiForgeQualityLosslessBtn ->
            { key = "ui.forge.qualityLosslessBtn", en = "🛡️ Keep Options (Lossless)", ko = Just "🛡️ 옵션 유지 (무손실)" }

        UiForgeQualityLossyBtn ->
            { key = "ui.forge.qualityLossyBtn", en = "⚠️ Clear Options (Lossy)", ko = Just "⚠️ 옵션 전체 클리어 (손실)" }

        UiForgeAffixGroupConfirmTitle ->
            { key = "ui.forge.affixGroupConfirmTitle", en = "Register Bundled Group Options", ko = Just "그룹 옵션 함께 등록 확인" }

        UiForgeAffixGroupConfirmDesc ->
            { key = "ui.forge.affixGroupConfirmDesc", en = "This affix must be registered as a bundled group. Register the bundled options together?", ko = Just "이 접사는 여러 옵션이 하나의 그룹으로 반영됩니다. 함께 묶인 옵션도 같이 등록하시겠습니까?" }

        UiForgeAffixGroupWithStatsBtn ->
            { key = "ui.forge.affixGroupWithStatsBtn", en = "🛡️ Register with Group Options", ko = Just "🛡️ 그룹 옵션과 함께 등록" }

        UiForgeAffixGroupIdOnlyBtn ->
            { key = "ui.forge.affixGroupIdOnlyBtn", en = "🏷️ Affix ID Only (Keep Current)", ko = Just "🏷️ 접사 ID만 연결 (기존 수치 유지)" }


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


formatTierRank : DisplayLanguageMode -> Int -> Int -> String
formatTierRank mode rank total =
    if mode == LangLocaleOnly LocaleKo then
        String.fromInt rank ++ "/" ++ String.fromInt total ++ "등급"

    else
        "T" ++ String.fromInt rank ++ "/" ++ String.fromInt total


formatExtraCount : DisplayLanguageMode -> Int -> String
formatExtraCount mode extra =
    if extra <= 0 then
        ""

    else if mode == LangLocaleOnly LocaleKo then
        " · 외 " ++ String.fromInt extra ++ "개"

    else
        " · +" ++ String.fromInt extra


formatSourceVersion : DisplayLanguageMode -> Maybe Int -> String
formatSourceVersion mode maybeVer =
    case maybeVer of
        Just 0 ->
            if mode == LangLocaleOnly LocaleKo then
                "오리지널 / 클래식 (v0)"

            else
                "Original / Classic (v0)"

        Just v ->
            if mode == LangLocaleOnly LocaleKo then
                "확장팩 / 파괴의 군주 (v" ++ String.fromInt v ++ ")"

            else
                "Expansion / LoD (v" ++ String.fromInt v ++ ")"

        Nothing ->
            ""


formatSlotApplyTooltip : DisplayLanguageMode -> Bool -> Bool -> Int -> String
formatSlotApplyTooltip mode isRareOrCrafted isPrefix slotIndex =
    let
        roleLabel =
            uiStr mode
                (if isPrefix then
                    UiForgePrefix

                 else
                    UiForgeSuffix
                )

        slotTitle =
            if isRareOrCrafted then
                roleLabel ++ " " ++ String.fromInt ((slotIndex // 2) + 1)

            else
                roleLabel
    in
    if mode == LangLocaleOnly LocaleKo then
        slotTitle ++ " (빈 슬롯)에 반영"

    else
        "Apply to " ++ slotTitle ++ " (Empty)"


formatAffixUsageTooltip : DisplayLanguageMode -> AffixCatalogEntryView -> Maybe String -> String
formatAffixUsageTooltip mode entry maybeExtraLine =
    let
        isKo =
            mode == LangLocaleOnly LocaleKo

        verLine =
            case entry.sourceVersion of
                Just 0 ->
                    if isKo then
                        "오리지널 / 클래식 (v0) · 오리지널(클래식) 호환 테이블"

                    else
                        "Original / Classic (v0) · Classic ruleset table (legacy compatibility)"

                Just v ->
                    if isKo then
                        "확장팩 / 파괴의 군주 (v" ++ String.fromInt v ++ ") · 확장팩(LoD/D2R) 정식 드롭 테이블"

                    else
                        "Expansion / LoD (v" ++ String.fromInt v ++ ") · Expansion (LoD/D2R) drop table"

                Nothing ->
                    ""

        qualityLine =
            if isKo then
                "등급 용도: "
                    ++ (if entry.rare then
                            "매직 · 레어 · 크래프트 공용"

                        else
                            "매직 전용 (레어/크래프트 불가)"
                       )

            else
                "Quality: "
                    ++ (if entry.rare then
                            "Magic · Rare · Crafted"

                        else
                            "Magic only (not Rare/Crafted)"
                       )

        formatTypeCode code =
            let
                label =
                    case code of
                        "armo" ->
                            if isKo then "방어구" else "Armor"

                        "weap" ->
                            if isKo then "무기" else "Weapon"

                        "shld" ->
                            if isKo then "방패" else "Shield"

                        "helm" ->
                            if isKo then "투구" else "Helm"

                        "circ" ->
                            if isKo then "써클릿" else "Circlet"

                        "ring" ->
                            if isKo then "반지" else "Ring"

                        "amul" ->
                            if isKo then "목걸이" else "Amulet"

                        "belt" ->
                            if isKo then "벨트" else "Belt"

                        "boot" ->
                            if isKo then "장화" else "Boots"

                        "glov" ->
                            if isKo then "장갑" else "Gloves"

                        "orb" ->
                            if isKo then "오브" else "Orb"

                        "scha" ->
                            if isKo then "작은 부적" else "Small Charm"

                        "mcha" ->
                            if isKo then "큰 부적" else "Large Charm"

                        "lcha" ->
                            if isKo then "거대 부적" else "Grand Charm"

                        "jewl" ->
                            if isKo then "주얼" else "Jewel"

                        "rod" ->
                            if isKo then "지팡이/셉터/완드" else "Staff/Scepter/Wand"

                        "miss" ->
                            if isKo then "원거리 무기" else "Missile"

                        _ ->
                            ""
            in
            if String.isEmpty label then
                code

            else
                code ++ "(" ++ label ++ ")"

        includeLine =
            if List.isEmpty entry.includeTypes then
                if isKo then
                    "대상 타입: 전체 공용"

                else
                    "Target types: All"

            else
                (if isKo then
                    "대상 타입: "

                 else
                    "Target types: "
                )
                    ++ String.join ", " (List.map formatTypeCode entry.includeTypes)

        excludeLine =
            if List.isEmpty entry.excludeTypes then
                []

            else
                [ (if isKo then
                    "제외 타입: "

                   else
                    "Excluded types: "
                  )
                    ++ String.join ", " (List.map formatTypeCode entry.excludeTypes)
                ]

        reqLine =
            if isKo then
                "요구 조건: aLvl " ++ String.fromInt entry.level ++ " · 착용 Lv " ++ String.fromInt entry.levelReq

            else
                "Requirements: aLvl " ++ String.fromInt entry.level ++ " · Req Lv " ++ String.fromInt entry.levelReq

        groupLines =
            if List.length entry.statIds > 1 then
                let
                    groupSummary =
                        if String.isEmpty entry.summary then
                            String.fromInt (List.length entry.statIds)
                                ++ (if isKo then
                                        "개 스탯 묶음"

                                    else
                                        " bundled stats"
                                   )

                        else
                            entry.summary
                in
                [ if isKo then
                    "세트/그룹 옵션 필요: " ++ groupSummary ++ " (여러 옵션을 함께 부여)"

                  else
                    "Group (bundled) option: " ++ groupSummary ++ " (grants multiple stats together)"
                ]

            else
                []

        affixGroupLine =
            if entry.group > 0 then
                if isKo then
                    "접두/접미 그룹: #" ++ String.fromInt entry.group ++ " (레어에서 동일 그룹 중복 불가)"

                else
                    "Affix Group: #" ++ String.fromInt entry.group ++ " (mutually exclusive on Rare items)"

            else
                ""

        extraLines =
            case maybeExtraLine of
                Just s ->
                    if String.isEmpty s then
                        []

                    else
                        [ s ]

                Nothing ->
                    []
    in
    ([ verLine, qualityLine, affixGroupLine ] ++ groupLines ++ [ includeLine ] ++ excludeLine ++ [ reqLine ] ++ extraLines)
        |> List.filter (not << String.isEmpty)
        |> String.join "\n"
