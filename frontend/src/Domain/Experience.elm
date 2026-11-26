module Domain.Experience exposing
    ( formatWithCommas
    , permilleInLevel
    , xpFromPermille
    , xpRangeForLevel
    )

import Array exposing (Array)


xpRangeForLevel : List Float -> Int -> { minXp : Float, maxXp : Float }
xpRangeForLevel thresholds level =
    let
        arr : Array Float
        arr =
            Array.fromList thresholds

        lvl =
            clamp 1 99 level

        minXp =
            if lvl <= 1 then
                0

            else
                Array.get (lvl - 2) arr |> Maybe.withDefault 0

        maxXp =
            (Array.get (lvl - 1) arr |> Maybe.withDefault (minXp + 1)) - 1
    in
    { minXp = minXp, maxXp = maxXp }


permilleInLevel : List Float -> Int -> Float -> Int
permilleInLevel thresholds level xp =
    let
        { minXp, maxXp } =
            xpRangeForLevel thresholds level

        span =
            max 1 (maxXp - minXp)

        clampedXp =
            clamp minXp maxXp xp
    in
    round (((clampedXp - minXp) / span) * 1000)
        |> clamp 0 1000


xpFromPermille : List Float -> Int -> Int -> Float
xpFromPermille thresholds level permille =
    let
        { minXp, maxXp } =
            xpRangeForLevel thresholds level

        p =
            toFloat (clamp 0 1000 permille) / 1000

        raw =
            minXp + (maxXp - minXp) * p
    in
    toFloat (round raw) |> clamp minXp maxXp


formatWithCommas : Float -> String
formatWithCommas val =
    let
        rounded =
            round (max 0 val)

        digits =
            String.fromInt rounded

        groupReversed chars acc =
            case chars of
                a :: b :: c :: rest ->
                    if List.isEmpty rest then
                        acc ++ [ a, b, c ]

                    else
                        groupReversed rest (acc ++ [ a, b, c, ',' ])

                _ ->
                    acc ++ chars
    in
    digits
        |> String.toList
        |> List.reverse
        |> (\rev -> groupReversed rev [])
        |> List.reverse
        |> String.fromList
