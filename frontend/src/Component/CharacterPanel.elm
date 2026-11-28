module Component.CharacterPanel exposing (view, viewCombatLabAccordion, viewSkillDamageBox, viewSkillTreePreview)

import Domain.Experience as Experience
import Domain.I18n as I18n exposing (DisplayLanguageMode(..), LocaleCode(..), UiKey(..))
import Generated.Protocol
    exposing
        ( CharacterSchemaView
        , CharacterStatsView
        , DifficultyMode(..)
        , EditMode(..)
        , ResistanceCardView
        , SessionView
        , SkillDamageView
        , SkillNodeView
        )
import Html exposing (Html, button, div, h2, input, p, section, span, text)
import Html.Attributes exposing (attribute, class, classList, disabled, style, title, type_, value)
import Html.Events exposing (on, onBlur, onClick, onFocus, onInput, onMouseEnter, onMouseLeave)
import Json.Decode
import State.UiState exposing (UiState)
import Update exposing (Msg(..))


view : UiState -> SessionView -> Html Msg
view ui session =
    let
        schema =
            session.schema
    in
    section [ class "glass-panel col1-card", attribute "data-testid" "character-summary" ]
        [ div [ class "panel-header" ]
            [ div [ class "panel-title" ] [ I18n.uiHtml ui.languageMode UiCharProfileStats ]
            , span [ class "fixture-chip" ] [ text session.fixtureLabel ]
            ]
        , div [ class "identity-row" ]
            [ div []
                [ h2 [ attribute "data-testid" "char-name" ] [ text session.charName ]
                , div [ class "meta-line" ]
                    [ text (session.charClass ++ " · Lv " ++ String.fromInt session.charLevel)
                    , text (" · v" ++ String.fromInt session.saveVersion ++ " (" ++ session.itemDialect ++ ")")
                    ]
                ]
            ]
        , div [ class "col1-split-grid" ]
            [ div [ class "col1-left-stats" ]
                [ div [ class "stat-strip char-identity-grid" ]
                    [ editableFieldChip ui
                        "char_name"
                        "Name"
                        session.charName
                        (String.fromInt schema.nameMinLen ++ ".." ++ String.fromInt schema.nameMaxLen ++ " ASCII")
                        "input-char-name"
                    , editableStepperFieldChip ui
                        "level"
                        "Level"
                        (String.fromInt session.charLevel)
                        (String.fromInt schema.levelMin ++ ".." ++ String.fromInt schema.levelMax)
                        "input-char-level"
                    ]
                , viewExperienceTuner ui session
                , viewStatModeStrip ui schema session.statMode session.stats
                , div [ class "stat-breakdown-grid" ]
                    [ editableStatChip ui session.statMode "strength" "STR" session.stats.strengthBase session.stats.strengthBonus schema.classBaseStr schema "input-stat-strength"
                    , editableStatChip ui session.statMode "dexterity" "DEX" session.stats.dexterityBase session.stats.dexterityBonus schema.classBaseDex schema "input-stat-dexterity"
                    , editableStatChip ui session.statMode "vitality" "VIT" session.stats.vitalityBase session.stats.vitalityBonus schema.classBaseVit schema "input-stat-vitality"
                    , editableStatChip ui session.statMode "energy" "ENE" session.stats.energyBase session.stats.energyBonus schema.classBaseEne schema "input-stat-energy"
                    ]
                ]
            , div [ class "col1-right-vitals" ]
                [ viewVitalsGauges session.stats
                , viewResistancesSection ui.languageMode session.resistances
                ]
            ]
        ]


viewVitalsGauges : CharacterStatsView -> Html Msg
viewVitalsGauges stats =
    div [ class "vitals-group", attribute "data-testid" "vitals-gauges" ]
        [ vitalBar "Life" "life" stats.life stats.maxLife stats.lifePure stats.lifeBonus
        , vitalBar "Mana" "mana" stats.mana stats.maxMana stats.manaPure stats.manaBonus
        , vitalBar "Stamina" "stamina" stats.stamina stats.maxStamina stats.staminaPure stats.staminaBonus
        ]


vitalBar : String -> String -> Int -> Int -> Int -> Int -> Html Msg
vitalBar label barClass current maxVal pureVal gearBonus =
    let
        pct =
            clamp 0 100 ((max 0 current * 100) // max 1 maxVal)

        bonusSign =
            if gearBonus >= 0 then
                "+"

            else
                ""
    in
    div [ class "vital-gauge-wrapper" ]
        [ div [ class "vital-gauge-label" ]
            [ span [] [ text label ]
            , span [] [ text (String.fromInt current ++ " / " ++ String.fromInt maxVal) ]
            ]
        , div [ class "gauge-bar-outer" ]
            [ div
                [ class ("gauge-bar-inner " ++ barClass)
                , style "width" (String.fromInt pct ++ "%")
                ]
                []
            ]
        , div [ class "vital-breakdown", attribute "data-testid" ("vital-breakdown-" ++ barClass) ]
            [ text ("Pure " ++ String.fromInt pureVal ++ " + Gear " ++ bonusSign ++ String.fromInt gearBonus) ]
        ]


viewStatModeStrip : UiState -> CharacterSchemaView -> EditMode -> CharacterStatsView -> Html Msg
viewStatModeStrip ui schema activeMode stats =
    let
        statModeBtn targetMode label =
            button
                [ classList [ ( "seg-btn", True ), ( "active", activeMode == targetMode ), ( "is-active", activeMode == targetMode ) ]
                , attribute "data-testid" ("stat-mode-" ++ String.toLower label)
                , onClick (SelectStatMode targetMode)
                ]
                [ text label ]

        ruleExpectedUnspent =
            max 0 (stats.statPointsRuleCap - stats.statPointsInvested)

        isOutOfSync =
            stats.unspentStatPoints /= ruleExpectedUnspent
    in
    div [ class "res-section", attribute "data-testid" "stat-mode-panel" ]
        [ div [ class "res-header" ]
            [ span [] [ I18n.uiHtml ui.languageMode UiStatMode ]
            , div [ class "segmented" ]
                [ statModeBtn Legit "Legit"
                , statModeBtn Free "Free"
                ]
            ]
        , div [ class "stat-strip" ]
            [ if activeMode == Free then
                editableFieldChip ui
                    "stat_points"
                    "Unspent Stats"
                    (String.fromInt stats.unspentStatPoints)
                    ("/ " ++ String.fromInt stats.statPointsRuleCap ++ " (Free)")
                    "input-stat-points"

              else
                plainChip "Unspent Stats" (String.fromInt stats.unspentStatPoints ++ " / " ++ String.fromInt stats.statPointsRuleCap)
            , plainChip "Invested" (String.fromInt stats.statPointsInvested ++ " / " ++ String.fromInt stats.statPointsRuleCap)
            ]
        , div [ class "stat-mode-actions" ]
            [ button
                [ class "mini-btn"
                , attribute "data-testid" "reset-stats-btn"
                , onClick ClickResetStats
                ]
                [ I18n.uiHtml ui.languageMode UiResetStats ]
            , button
                [ classList [ ( "mini-btn", True ), ( "is-attention", isOutOfSync ) ]
                , attribute "data-testid" "sync-stat-points-btn"
                , title ("Set unspent stat points to rule expected (" ++ String.fromInt ruleExpectedUnspent ++ ")")
                , onClick ClickSyncStatPointsToRules
                ]
                [ text ("Sync (" ++ String.fromInt ruleExpectedUnspent ++ ")") ]
            ]
        ]


viewSkillModeStrip : UiState -> CharacterSchemaView -> EditMode -> CharacterStatsView -> Html Msg
viewSkillModeStrip ui _ activeMode _ =
    div [ class "res-section", attribute "data-testid" "skill-mode-panel" ]
        [ div [ class "res-header" ]
            [ span [] [ I18n.uiHtml ui.languageMode UiSkillMode ]
            , div [ class "segmented" ]
                [ modeButton activeMode Legit "Legit"
                , modeButton activeMode Free "Free"
                ]
            ]
        ]


viewResistancesSection : DisplayLanguageMode -> ResistanceCardView -> Html Msg
viewResistancesSection langMode res =
    div [ class "res-section", attribute "data-testid" "resistances-panel" ]
        [ div [ class "res-header" ]
            [ span [] [ I18n.uiHtml langMode UiResistances ]
            , div [ class "segmented" ]
                [ diffButton langMode res.difficulty Normal "Normal"
                , diffButton langMode res.difficulty Nightmare "Nightmare"
                , diffButton langMode res.difficulty Hell "Hell"
                ]
            ]
        , div [ class "resistance-grid res-grid-2x2" ]
            [ resCard langMode "Fire" UiResFire res.fire res.fireCap
            , resCard langMode "Cold" UiResCold res.cold res.coldCap
            , resCard langMode "Lightning" UiResLight res.light res.lightCap
            , resCard langMode "Poison" UiResPoison res.poison res.poisonCap
            ]
        , div [ class "meta-line" ]
            [ text
                ("Anya +"
                    ++ String.fromInt res.anyaBonus
                    ++ "% · Diff Penalty -"
                    ++ String.fromInt res.difficultyPenalty
                    ++ "%"
                )
            ]
        ]


viewSkillTreePreview : UiState -> SessionView -> Html Msg
viewSkillTreePreview ui session =
    let
        activeTreeIndex =
            case ui.skillTreeTab of
                "tree1" ->
                    1

                "tree2" ->
                    2

                _ ->
                    0

        treeSkills =
            List.filter (\s -> s.treeIndex == activeTreeIndex) session.skills

        treeTab key label =
            button
                [ classList [ ( "skill-tab-btn", True ), ( "active", ui.skillTreeTab == key ) ]
                , attribute "data-testid" ("skill-tree-tab-" ++ key)
                , onClick (SelectSkillTreeTab key)
                ]
                [ text label ]

        hoveredSkill =
            ui.hoveredSkillId
                |> Maybe.andThen (\hid -> List.filter (\s -> s.skillId == hid) session.skills |> List.head)
    in
    section [ class "glass-panel col2-skill-panel", attribute "data-testid" "skill-tree-preview" ]
        [ div [ class "skill-panel-quad-grid" ]
            [ div [ class "skill-q1-controls" ]
                [ div [ class "panel-header" ]
                    [ div [ class "panel-title" ] [ I18n.uiHtmlWithSuffix ui.languageMode UiSkillTree (" (" ++ session.charClass ++ ")") ]
                    , button
                        [ class "btn-danger-ghost"
                        , attribute "data-testid" "reset-skills-btn"
                        , onClick ClickResetSkills
                        ]
                        [ I18n.uiHtml ui.languageMode UiResetSkills ]
                    ]
                , viewSkillModeStrip ui session.schema session.skillMode session.stats
                , div [ class "meta-line" ]
                    [ text
                        ("Unspent Skills: "
                            ++ String.fromInt session.stats.unspentSkillPoints
                            ++ " · Active Skills: "
                            ++ String.fromInt session.stats.activeSkillCount
                            ++ " · All Skills Bonus: +"
                            ++ String.fromInt session.stats.allSkillsBonus
                        )
                    ]
                ]
            , viewSkillDepsPanel ui.languageMode session hoveredSkill
            , div [ class "skill-q3-tree" ]
                [ div [ class "skill-subtabs" ]
                    [ treeTab "tree0" "Tree I"
                    , treeTab "tree1" "Tree II"
                    , treeTab "tree2" "Tree III"
                    ]
                , div [ class "skill-dep-legend", attribute "data-testid" "skill-dep-legend" ]
                    [ span [ class "legend-item legend-prereq" ] [ span [ class "legend-dot" ] [], I18n.uiHtml ui.languageMode UiLegendPrereq ]
                    , span [ class "legend-item legend-synergy" ] [ span [ class "legend-dot" ] [], I18n.uiHtml ui.languageMode UiLegendSynergy ]
                    , span [ class "legend-item legend-unlock" ] [ span [ class "legend-dot" ] [], I18n.uiHtml ui.languageMode UiLegendUnlock ]
                    ]
                , div [ class "skill-tree-preview-grid", attribute "data-testid" "skill-tree-grid" ]
                    (List.map (viewSkillNode ui.languageMode session hoveredSkill) treeSkills)
                ]
            , viewSkillDetailPanel ui.languageMode hoveredSkill
            ]
        ]


viewSkillNode : DisplayLanguageMode -> SessionView -> Maybe SkillNodeView -> SkillNodeView -> Html Msg
viewSkillNode langMode session hoveredSkill s =
    let
        maxRank =
            case session.skillMode of
                Free ->
                    session.schema.skillFreeMax

                Legit ->
                    session.schema.skillLegitMax

        prereqsMet =
            List.all
                (\pid -> List.any (\other -> other.skillId == pid && other.level >= 1) session.skills)
                s.prereqIds

        canDecrease =
            s.level > 0

        canIncrease =
            case session.skillMode of
                Free ->
                    s.level < maxRank

                Legit ->
                    s.level < maxRank
                        && session.stats.unspentSkillPoints > 0
                        && session.charLevel >= s.reqLevel
                        && prereqsMet

        isActiveHover =
            Maybe.map .skillId hoveredSkill == Just s.skillId

        isPrereq =
            Maybe.map (\h -> List.member s.skillId h.prereqIds) hoveredSkill |> Maybe.withDefault False

        isSynergy =
            Maybe.map (\h -> List.member s.skillId h.synergyIds) hoveredSkill |> Maybe.withDefault False

        isUnlock =
            Maybe.map (\h -> List.member s.skillId h.unlockIds) hoveredSkill |> Maybe.withDefault False

        depTags =
            [ if isPrereq then
                Just (span [ class "skill-dep-tag dep-prereq-tag" ] [ text "REQ" ])

              else
                Nothing
            , if isSynergy then
                Just (span [ class "skill-dep-tag dep-synergy-tag" ] [ text "SYN" ])

              else
                Nothing
            , if isUnlock then
                Just (span [ class "skill-dep-tag dep-unlock-tag" ] [ text "NEXT" ])

              else
                Nothing
            ]
                |> List.filterMap identity

        depTag =
            if List.isEmpty depTags then
                []

            else
                [ div [ class "skill-dep-tags" ] depTags ]
    in
    div
        [ classList
            [ ( "skill-node-card", True )
            , ( "is-allocated", s.level > 0 )
            , ( "active-hover", isActiveHover )
            , ( "dep-prereq", isPrereq )
            , ( "dep-unlock", isUnlock )
            , ( "dep-synergy", isSynergy )
            ]
        , style "grid-row" (String.fromInt s.row)
        , style "grid-column" (String.fromInt s.col)
        , attribute "data-testid" ("skill-node-" ++ String.fromInt s.skillId)
        , onMouseEnter (HoverSkill (Just s.skillId))
        , onMouseLeave (HoverSkill Nothing)
        ]
        (depTag
            ++ [ div [ class "skill-node-header" ]
                    [ span [ class "skill-node-name" ]
                        [ I18n.renderPair langMode ("skill:" ++ String.fromInt s.skillId) s.nameEn s.nameKo ]
                    , span [ class "skill-node-req" ] [ text ("Lv " ++ String.fromInt s.reqLevel) ]
                    ]
               , div [ class "node-split-overlay" ]
                    [ button
                        [ class "node-half-zone node-half-left"
                        , attribute "data-testid" ("skill-minus-" ++ String.fromInt s.skillId)
                        , title "-1 Skill"
                        , disabled (not canDecrease)
                        , onClick (ClickAdjustSkillRank s.skillId -1)
                        ]
                        [ span [ class "zone-glyph" ] [ text "−" ] ]
                    , button
                        [ class "node-half-zone node-half-right"
                        , attribute "data-testid" ("skill-plus-" ++ String.fromInt s.skillId)
                        , title "+1 Skill"
                        , disabled (not canIncrease)
                        , onClick (ClickAdjustSkillRank s.skillId 1)
                        ]
                        [ span [ class "zone-glyph" ] [ text "+" ] ]
                    ]
               , div
                    [ class "node-pts-track"
                    , attribute "data-testid" ("skill-rank-" ++ String.fromInt s.skillId)
                    ]
                    [ text
                        (String.fromInt s.level
                            ++ "/"
                            ++ String.fromInt maxRank
                            ++ (if s.bonusLevel > 0 && s.level > 0 then
                                    " (+" ++ String.fromInt s.bonusLevel ++ ")"

                                else
                                    ""
                               )
                        )
                    ]
               ]
        )


viewSkillDepsPanel : DisplayLanguageMode -> SessionView -> Maybe SkillNodeView -> Html Msg
viewSkillDepsPanel langMode session hoveredSkill =
    let
        skillNodeById sid =
            session.skills
                |> List.filter (\sk -> sk.skillId == sid)
                |> List.head

        renderSkillChip cls sid =
            let
                labelHtml =
                    case skillNodeById sid of
                        Just sk ->
                            I18n.renderPair langMode ("skill:" ++ String.fromInt sid) sk.nameEn sk.nameKo

                        Nothing ->
                            text ("Skill #" ++ String.fromInt sid)
            in
            span [ class ("dep-chip " ++ cls) ] [ labelHtml ]

        renderDepRow labelKey cls ids =
            if List.isEmpty ids then
                text ""

            else
                div [ class "skill-detail-dep-group" ]
                    [ div [ class "skill-detail-dep-label" ] [ I18n.uiHtml langMode labelKey ]
                    , div [ class "skill-detail-dep-chips" ]
                        (List.map (renderSkillChip cls) ids)
                    ]
    in
    div [ class "skill-deps-panel", attribute "data-testid" "skill-deps-panel" ]
        (case hoveredSkill of
            Nothing ->
                [ div [ class "skill-detail-empty" ]
                    [ I18n.uiHtml langMode UiSkillDepsEmpty ]
                ]

            Just h ->
                if List.isEmpty h.prereqIds && List.isEmpty h.synergyIds && List.isEmpty h.unlockIds then
                    [ div [ class "skill-detail-empty" ]
                        [ I18n.renderPair langMode ("skill:" ++ String.fromInt h.skillId) h.nameEn h.nameKo
                        , I18n.uiHtml langMode UiSkillDepsNone
                        ]
                    ]

                else
                    [ renderDepRow UiPrereqsLabel "dep-prereq" h.prereqIds
                    , renderDepRow UiSynergiesLabel "dep-synergy" h.synergyIds
                    , renderDepRow UiUnlocksLabel "dep-unlock" h.unlockIds
                    ]
        )


viewSkillDetailPanel : DisplayLanguageMode -> Maybe SkillNodeView -> Html Msg
viewSkillDetailPanel langMode hoveredSkill =
    div [ class "skill-detail-panel", attribute "data-testid" "skill-detail-panel" ]
        (case hoveredSkill of
            Nothing ->
                [ div [ class "skill-detail-empty" ]
                    [ I18n.uiHtml langMode UiSkillDetailEmpty ]
                ]

            Just h ->
                let
                    effectiveRank =
                        if h.level > 0 then
                            h.level + h.bonusLevel

                        else
                            0
                in
                [ div [ class "skill-detail-title" ]
                    [ I18n.renderPair langMode ("skill:" ++ String.fromInt h.skillId) h.nameEn h.nameKo ]
                , div [ class "skill-detail-meta" ]
                    [ text
                        ("Req Lv "
                            ++ String.fromInt h.reqLevel
                            ++ " · Rank "
                            ++ String.fromInt h.level
                            ++ (if h.bonusLevel > 0 && h.level > 0 then
                                    " (+" ++ String.fromInt h.bonusLevel ++ " = " ++ String.fromInt effectiveRank ++ ")"

                                else
                                    ""
                               )
                        )
                    ]
                , if String.isEmpty (String.trim h.descEn) && String.isEmpty (String.trim h.descKo) then
                    text ""

                  else
                    p [ class "skill-detail-desc" ]
                        [ I18n.renderPair langMode ("skill_desc:" ++ String.fromInt h.skillId) h.descEn h.descKo ]
                , viewSkillDamageBox langMode h.bonusLevel h.damage
                ]
        )


viewSkillDamageBox : DisplayLanguageMode -> Int -> Maybe SkillDamageView -> Html Msg
viewSkillDamageBox langMode bonusLevel maybeDmg =
    case maybeDmg of
        Nothing ->
            text ""

        Just d ->
            let
                rangeText lo hi =
                    if lo == hi then
                        String.fromInt lo

                    else
                        String.fromInt lo ++ " – " ++ String.fromInt hi

                plusRangeText lo hi =
                    if lo == hi then
                        "+" ++ String.fromInt lo

                    else
                        "+" ++ String.fromInt lo ++ " – +" ++ String.fromInt hi

                gearSuffix =
                    if d.itemElemSkillBonus > 0 then
                        " (+" ++ String.fromInt bonusLevel ++ " Skills · +" ++ String.fromInt d.itemElemSkillBonus ++ " Elem)"

                    else
                        " (+" ++ String.fromInt bonusLevel ++ " Skills)"
            in
            div [ class "skill-damage-box", attribute "data-testid" "skill-damage-breakdown" ]
                [ div [ class "skill-damage-header" ]
                    [ span [] [ I18n.uiHtmlWithSuffix langMode UiDamageHeader (" · " ++ d.elemType) ]
                    , if d.previewOnly then
                        span [ class "skill-damage-preview-tag" ] [ I18n.uiHtml langMode UiLv1Preview ]

                      else
                        text ""
                    ]
                , div [ class "skill-damage-row" ]
                    [ span [ class "dmg-label" ] [ I18n.uiHtml langMode UiDmgPure ]
                    , span [ class "dmg-val" ] [ text (rangeText d.pureMin d.pureMax) ]
                    ]
                , div [ class "skill-damage-row dmg-synergy" ]
                    [ span [ class "dmg-label" ] [ I18n.uiHtmlWithSuffix langMode UiDmgSynergy (" (+" ++ String.fromInt d.synergyPct ++ "%)") ]
                    , span [ class "dmg-val" ] [ text (plusRangeText d.synergyBonusMin d.synergyBonusMax) ]
                    ]
                , div [ class "skill-damage-row dmg-gear" ]
                    [ span [ class "dmg-label" ] [ I18n.uiHtmlWithSuffix langMode UiDmgGearSkills gearSuffix ]
                    , span [ class "dmg-val" ] [ text (plusRangeText d.gearBonusMin d.gearBonusMax) ]
                    ]
                , if d.masteryPct > 0 then
                    div [ class "skill-damage-row dmg-mastery" ]
                        [ span [ class "dmg-label" ] [ I18n.uiHtmlWithSuffix langMode UiDmgMastery (" (+" ++ String.fromInt d.masteryPct ++ "%)") ]
                        , span [ class "dmg-val" ] [ text (plusRangeText d.masteryBonusMin d.masteryBonusMax) ]
                        ]

                  else
                    text ""
                , if d.itemElemDmgPct > 0 || d.elemType /= "Physical" then
                    div [ class "skill-damage-row dmg-elem-pct" ]
                        [ span [ class "dmg-label" ] [ I18n.uiHtmlWithSuffix langMode UiDmgItemElem (" (+" ++ String.fromInt d.itemElemDmgPct ++ "%)") ]
                        , span [ class "dmg-val" ] [ text (plusRangeText d.itemElemDmgBonusMin d.itemElemDmgBonusMax) ]
                        ]

                  else
                    text ""
                , div [ class "skill-damage-row skill-damage-total" ]
                    [ span [ class "dmg-label" ] [ I18n.uiHtml langMode UiDmgTotal ]
                    , span [ class "dmg-val" ] [ text (rangeText d.totalMin d.totalMax) ]
                    ]
                ]


viewCombatLabAccordion : UiState -> SessionView -> Html Msg
viewCombatLabAccordion ui session =
    div [ class "combat-lab-accordion", attribute "data-testid" "combat-lab-accordion" ]
        [ button
            [ class "combat-lab-header"
            , attribute "data-testid" "combat-lab-toggle"
            , onClick ToggleCombatLab
            ]
            [ span [] [ I18n.uiHtmlWithSuffix ui.languageMode UiCombatLab " (Preview)" ]
            , span []
                [ text
                    (if ui.combatLabOpen then
                        "Hide ▲"

                     else
                        "Expand ▼"
                    )
                ]
            ]
        , if ui.combatLabOpen then
            div [ class "combat-lab-content", attribute "data-testid" "combat-lab-content" ]
                [ div [ class "stat-strip", attribute "data-testid" "combat-lab-breakpoints" ]
                    [ plainChip "FCR" (String.fromInt session.stats.fcr ++ "%")
                    , plainChip "FHR" (String.fromInt session.stats.fhr ++ "%")
                    , plainChip "FRW" (String.fromInt session.stats.frw ++ "%")
                    , plainChip "IAS" (String.fromInt session.stats.ias ++ "%")
                    , plainChip "MF" (String.fromInt session.stats.magicFind ++ "%")
                    , plainChip "+Skills" ("+" ++ String.fromInt session.stats.allSkillsBonus)
                    ]
                , p []
                    [ text
                        ("Combat Sheet Projection ("
                            ++ session.charClass
                            ++ " Lv "
                            ++ String.fromInt session.charLevel
                            ++ ", "
                            ++ String.fromInt session.containerCounts.equipment
                            ++ " equipped items, EXP "
                            ++ Experience.formatWithCommas session.experience
                            ++ ")."
                        )
                    ]
                ]

          else
            text ""
        ]


diffButton : DisplayLanguageMode -> DifficultyMode -> DifficultyMode -> String -> Html Msg
diffButton langMode active target label =
    button
        [ classList [ ( "seg-btn", True ), ( "is-active", active == target ) ]
        , attribute "data-testid" ("res-diff-" ++ String.toLower label)
        , onClick (SelectResDifficulty target)
        ]
        [ I18n.renderText (I18n.difficultyLabel langMode target) ]


modeButton : EditMode -> EditMode -> String -> Html Msg
modeButton active target label =
    button
        [ classList [ ( "seg-btn", True ), ( "is-active", active == target ) ]
        , attribute "data-testid" ("skill-mode-" ++ String.toLower label)
        , onClick (SelectSkillMode target)
        ]
        [ text label ]


resCard : DisplayLanguageMode -> String -> UiKey -> Int -> Int -> Html Msg
resCard langMode slug labelKey effective maxCap =
    div
        [ classList [ ( "res-card", True ), ( "is-gold-res", effective >= 75 ) ]
        , attribute "data-testid" ("res-card-" ++ String.toLower slug)
        ]
        [ span [ class "res-label" ] [ I18n.uiHtml langMode labelKey ]
        , span [ class "res-value" ] [ text (String.fromInt effective ++ "%") ]
        , span [ class "res-cap" ] [ text ("Max " ++ String.fromInt maxCap ++ "%") ]
        ]


onEnterOrEscape : Html.Attribute Msg
onEnterOrEscape =
    on "keydown"
        (Json.Decode.field "key" Json.Decode.string
            |> Json.Decode.andThen
                (\k ->
                    case k of
                        "Enter" ->
                            Json.Decode.succeed CommitFocusedInput

                        "Escape" ->
                            Json.Decode.succeed CancelFocusedInput

                        _ ->
                            Json.Decode.fail "ignore key"
                )
        )


draftInputEl : UiState -> String -> String -> String -> Html Msg
draftInputEl ui key serverVal tid =
    input
        [ class "stat-input"
        , type_ "text"
        , value (State.UiState.focusedDraftValue ui key serverVal)
        , attribute "data-testid" tid
        , onFocus (FocusField key serverVal)
        , onInput EditFocusedInput
        , onBlur CommitFocusedInput
        , onEnterOrEscape
        ]
        []


editableFieldChip : UiState -> String -> String -> String -> String -> String -> Html Msg
editableFieldChip ui key label serverVal hint tid =
    div [ class "stat-chip" ]
        [ span [ class "stat-label" ] [ text label ]
        , draftInputEl ui key serverVal tid
        , span [ class "stat-sub" ] [ text hint ]
        ]


editableStepperFieldChip : UiState -> String -> String -> String -> String -> String -> Html Msg
editableStepperFieldChip ui key label serverVal hint tid =
    div [ class "stat-chip stat-chip-stepper" ]
        [ div [ class "stepper-input-row" ]
            [ span [ class "stat-label" ] [ text label ]
            , draftInputEl ui key serverVal tid
            , span [ class "stat-sub" ] [ text hint ]
            ]
        , stepButtonRow key
        ]


editableStatChip : UiState -> EditMode -> String -> String -> Int -> Int -> Int -> CharacterSchemaView -> String -> Html Msg
editableStatChip ui statMode key label baseVal bonusVal classBase schema tid =
    let
        minHint =
            if statMode == Legit then
                min classBase baseVal

            else
                schema.statMin
    in
    div [ class "stat-chip stat-chip-stepper" ]
        [ div [ class "stepper-input-row" ]
            [ span [ class "stat-label" ] [ text label ]
            , draftInputEl ui key (String.fromInt baseVal) tid
            , span [ class "stat-sub" ]
                [ text
                    ("+"
                        ++ String.fromInt bonusVal
                        ++ " ("
                        ++ String.fromInt minHint
                        ++ ".."
                        ++ String.fromInt schema.statMax
                        ++ ")"
                    )
                ]
            ]
        , stepButtonRow key
        ]


stepButtonRow : String -> Html Msg
stepButtonRow key =
    div [ class "stepper-btn-row" ]
        (List.map
            (\( delta, lbl ) ->
                button
                    [ class "mini-btn"
                    , attribute "data-testid" ("step-" ++ key ++ "-" ++ String.fromInt delta)
                    , onClick (StepCharacterField key delta)
                    ]
                    [ text lbl ]
            )
            [ ( -1, "-1" ), ( 1, "+1" ), ( -10, "-10" ), ( 10, "+10" ) ]
        )


plainChip : String -> String -> Html Msg
plainChip label val =
    div [ class "stat-chip" ]
        [ span [ class "stat-label" ] [ text label ]
        , span [ class "stat-val" ] [ text val ]
        ]


viewExperienceTuner : UiState -> SessionView -> Html Msg
viewExperienceTuner ui session =
    let
        range =
            Experience.xpRangeForLevel session.schema.xpThresholds session.charLevel

        permille =
            Experience.permilleInLevel session.schema.xpThresholds session.charLevel session.experience

        pctStr =
            String.fromFloat (toFloat permille / 10) ++ "%"

        isModified =
            round session.experience /= round session.originalExperience

        origTooltip =
            "Original: "
                ++ Experience.formatWithCommas session.originalExperience
                ++ " (Lv "
                ++ String.fromInt session.originalLevel
                ++ ")"
    in
    div
        [ classList [ ( "exp-tuner-card", True ), ( "is-modified", isModified ) ]
        , attribute "data-testid" "exp-tuner-card"
        ]
        [ div [ class "exp-tuner-header" ]
            [ span [ class "stat-label" ] [ text "EXP" ]
            , draftInputEl ui "experience" (String.fromInt (round session.experience)) "input-char-exp"
            , div [ class "exp-tuner-status" ]
                (if isModified then
                    [ span
                        [ class "exp-diff-badge is-modified"
                        , attribute "data-testid" "exp-modified-badge"
                        , title origTooltip
                        ]
                        [ text "Modified" ]
                    , button
                        [ type_ "button"
                        , class "mini-btn exp-restore-btn"
                        , attribute "data-testid" "restore-original-exp-btn"
                        , title ("Restore " ++ origTooltip)
                        , onClick RestoreOriginalExperience
                        ]
                        [ text "↺ Orig" ]
                    ]

                 else
                    [ span
                        [ class "exp-diff-badge is-original"
                        , attribute "data-testid" "exp-original-badge"
                        , title origTooltip
                        ]
                        [ text "Original" ]
                    ]
                )
            ]
        , div [ class "exp-range-meta" ]
            [ span [ attribute "data-testid" "exp-level-range" ]
                [ text
                    ("Lv "
                        ++ String.fromInt session.charLevel
                        ++ ": "
                        ++ Experience.formatWithCommas range.minXp
                        ++ " ~ "
                        ++ Experience.formatWithCommas range.maxXp
                    )
                ]
            , span [ class "exp-pct-val", attribute "data-testid" "exp-level-pct" ] [ text pctStr ]
            ]
        , div [ class "exp-tuner-track-wrap" ]
            [ div [ class "exp-tuner-ruler" ] []
            , input
                [ type_ "range"
                , class "exp-tuner-slider"
                , attribute "min" "0"
                , attribute "max" "1000"
                , value (String.fromInt permille)
                , attribute "data-testid" "exp-tuner-slider"
                , title ("Adjust Lv " ++ String.fromInt session.charLevel ++ " sub-level EXP (" ++ pctStr ++ ")")
                , onInput
                    (\raw ->
                        raw
                            |> String.toInt
                            |> Maybe.withDefault permille
                            |> Experience.xpFromPermille session.schema.xpThresholds session.charLevel
                            |> SetCharacterExperience
                    )
                ]
                []
            ]
        ]
