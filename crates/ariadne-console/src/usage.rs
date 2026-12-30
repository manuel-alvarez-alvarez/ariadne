//! A spend of tokens and its cost as a person reads them, the one way every
//! terminal of Ariadne writes them: the CLI's tables and blocks and the console's status rows.
//! The same rule as the desktop app's `formatTokens` and `cachedShare` in
//! `ui/src/lib/format.ts`, so a figure reads the same on every screen.

use ariadne_api::usage::TokenUsageDto;

/// A token count as a person reads it: the digits under a thousand, then
/// three figures at most in the largest unit that fits — `950`, `1.2k`,
/// `45k`, `1.2M`, `12M`, `1.2G`, `45G`, `1.5T`. `T` is where the units run
/// out, so a count past it is as long as it needs to be: `1234T`, and
/// `18446744T` for the largest a `u64` holds.
///
/// This is how a count is written everywhere the CLI prints one, block as
/// well as table: the digits past the first few are noise, and what a reader
/// wants from a spend is its order of magnitude, side by side with the row
/// above. The same rule as the web's `formatTokens`, character for character,
/// so a count reads the same in a terminal and on a screen.
///
/// The bands are cut where the rounding lands rather than where the unit
/// does, so a count that rounds up out of its band is spelled by the band
/// above it: 9_950 is `10k`, the way ten thousand itself is written, never
/// `10.0k`, and 999_500 is `1M` rather than `1000k`. The one place the three
/// figures give way is above `T`, which has no band above it to carry into:
/// there is no larger unit a reader would place, so the count keeps counting
/// in whole `T` however many digits that takes.
pub fn tokens(count: u64) -> String {
    if count < 1_000 {
        count.to_string()
    } else if count < 9_950 {
        tenths(count, 1_000, 'k')
    } else if count < 999_500 {
        whole(count, 1_000, 'k')
    } else if count < 9_950_000 {
        tenths(count, 1_000_000, 'M')
    } else if count < 999_500_000 {
        whole(count, 1_000_000, 'M')
    } else if count < 9_950_000_000 {
        tenths(count, 1_000_000_000, 'G')
    } else if count < 999_500_000_000 {
        whole(count, 1_000_000_000, 'G')
    } else if count < 9_950_000_000_000 {
        tenths(count, 1_000_000_000_000, 'T')
    } else {
        whole(count, 1_000_000_000_000, 'T')
    }
}

/// How much of what went in the prompt cache served, to one decimal place:
/// `89.1%`.
///
/// Cached input counts cache reads only; a cache write stays in the input and
/// is not a hit.
///
/// `0.0%` where nothing went in at all — a spend of nothing served nothing, and
/// a dash there would read as a figure the daemon does not have — and never
/// past `100.0%`, whatever an agent's own transcript says about a cache that
/// served more than the prompt it was serving. The same rule
/// `ui/src/lib/format.ts` renders, so the share reads the same in a terminal
/// and on a screen.
pub fn cached_share(usage: &TokenUsageDto) -> String {
    let tenths = match usage.input_tokens {
        0 => 0,
        input => {
            let (cached, input) = (u128::from(usage.cached_input_tokens), u128::from(input));
            ((cached * 1000 + input / 2) / input).min(1000)
        }
    };
    format!("{}.{}%", tenths / 10, tenths % 10)
}

/// A spend as a table cell: what went in under an up arrow, how much of it
/// the cache served, and what came out under a down one.
///
/// The share rides on the input it is a share of rather than sitting at the
/// end, because that is the half it qualifies: a column is read downwards,
/// and `↑1.2M 89.1%` is one figure to hold against the row above. The exact
/// counts are left to the inspect block of the CLI — a cell is for comparing rows, not
/// for reading one.
pub fn usage_cell(usage: &TokenUsageDto) -> String {
    format!(
        "↑{} {} ↓{}",
        tokens(usage.input_tokens),
        cached_share(usage),
        tokens(usage.output_tokens)
    )
}

/// The cost of a spend as a person reads it: `$1.42`, or `~$1.42 est.` where
/// a part of it is an estimate. `None` where the daemon has no cost, so that
/// an empty cost shows no figure and no zero.
///
/// The amount is spelled as the web's `formatCost` in `ui/src/lib/format.ts`
/// spells it, character for character. The word after an estimate says what
/// the web says in a hover, which a terminal does not have.
pub fn cost(usage: &TokenUsageDto) -> Option<String> {
    let figure = amount(usage.cost_usd?);
    Some(match usage.cost_estimated {
        true => format!("~{figure} est."),
        false => figure,
    })
}

/// An amount of USD: `<$0.01` below one cent, cents under a thousand
/// dollars, then the units of [`tokens`], `$1.2k`. Each finite amount has a
/// spelling: from a thousand trillion it counts whole `T`, every digit.
fn amount(usd: f64) -> String {
    if usd > 0.0 && usd < 0.01 {
        return "<$0.01".to_string();
    }
    // Cents stay a float here: a large amount overflows an integer of them.
    let cents = (usd * 100.0).round().max(0.0);
    if cents < 100_000.0 {
        let cents = cents as u32;
        format!("${}.{:02}", cents / 100, cents % 100)
    } else if usd < 1e15 {
        format!("${}", tokens(usd.round() as u64))
    } else {
        format!("${:.0}T", (usd / 1e12).round())
    }
}

/// `count` over `unit` to a tenth, with a trailing `.0` dropped: `1.2k`, `2k`.
fn tenths(count: u64, unit: u64, suffix: char) -> String {
    let tenths = rounded(count, unit / 10);
    match tenths % 10 {
        0 => format!("{}{suffix}", tenths / 10),
        frac => format!("{}.{frac}{suffix}", tenths / 10),
    }
}

/// `count` over `unit` as a whole number: `45k`, `12M`.
fn whole(count: u64, unit: u64, suffix: char) -> String {
    format!("{}{suffix}", rounded(count, unit))
}

/// `count` over `step`, rounded half away from zero — so the last digit shown
/// is the nearest one, and not the one that fell out of a float.
fn rounded(count: u64, step: u64) -> u128 {
    (u128::from(count) + u128::from(step) / 2) / u128::from(step)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three figures at most while a unit is left to carry into, and the
    /// digits themselves while they still mean something: a table is read
    /// down a column, and 12_345 next to 1_234_567 says nothing that `12k`
    /// next to `1.2M` does not.
    ///
    /// The same table the web's `formatTokens` is held to, count for count:
    /// a figure that reads one way in a terminal and another on a screen is
    /// two figures to whoever is comparing them.
    #[test]
    fn a_token_count_is_spelled_the_way_the_web_spells_it() {
        assert_eq!(tokens(0), "0");
        assert_eq!(tokens(950), "950");
        assert_eq!(tokens(999), "999");
        assert_eq!(tokens(1_000), "1k");
        assert_eq!(tokens(1_234), "1.2k");
        assert_eq!(tokens(1_950), "2k");
        assert_eq!(tokens(9_949), "9.9k");
        assert_eq!(tokens(9_950), "10k");
        assert_eq!(tokens(45_300), "45k");
        assert_eq!(tokens(516_000), "516k");
        assert_eq!(tokens(999_499), "999k");
        assert_eq!(tokens(999_500), "1M");
        assert_eq!(tokens(1_234_567), "1.2M");
        assert_eq!(tokens(1_950_000), "2M");
        assert_eq!(tokens(9_949_999), "9.9M");
        assert_eq!(tokens(9_950_000), "10M");
        assert_eq!(tokens(12_345_678), "12M");
        assert_eq!(tokens(999_499_999), "999M");
        assert_eq!(tokens(999_500_000), "1G");
        assert_eq!(tokens(1_234_000_000), "1.2G");
        assert_eq!(tokens(9_949_999_999), "9.9G");
        assert_eq!(tokens(9_950_000_000), "10G");
        assert_eq!(tokens(45_000_000_000), "45G");
        assert_eq!(tokens(999_499_999_999), "999G");
        assert_eq!(tokens(999_500_000_000), "1T");
        assert_eq!(tokens(1_500_000_000_000), "1.5T");
        assert_eq!(tokens(9_950_000_000_000), "10T");
        assert_eq!(tokens(1_234_000_000_000_000), "1234T");
    }

    /// `T` is the last band, so the largest count there is stays a figure
    /// rather than an overflow: the rounding is done wide enough to hold it.
    #[test]
    fn the_largest_count_a_u64_holds_is_still_whole_teras() {
        assert_eq!(tokens(u64::MAX), "18446744T");
    }

    fn usage(input: u64, cached: u64, output: u64) -> TokenUsageDto {
        TokenUsageDto {
            input_tokens: input,
            cached_input_tokens: cached,
            output_tokens: output,
            ..TokenUsageDto::default()
        }
    }

    /// A percent to one decimal place, rounded half away from zero the way
    /// every other figure here is, and never past `100.0%`: an agent that
    /// reports a cache serving more than the prompt it served is reporting
    /// `100.0%`, not a share no reader could place.
    ///
    /// The same cases the web's `cachedShare` is held to, share for share.
    #[test]
    fn the_cached_share_is_a_percent_to_one_decimal_between_zero_and_a_hundred() {
        assert_eq!(cached_share(&usage(8, 3, 0)), "37.5%");
        assert_eq!(cached_share(&usage(3, 1, 0)), "33.3%");
        assert_eq!(cached_share(&usage(1_234_567, 1_100_000, 0)), "89.1%");
        assert_eq!(cached_share(&usage(1_000, 894, 0)), "89.4%");
        assert_eq!(cached_share(&usage(2_000, 1_789, 0)), "89.5%");
        assert_eq!(cached_share(&usage(100_431, 90_232, 291)), "89.8%");
        assert_eq!(cached_share(&usage(100, 0, 0)), "0.0%");
        assert_eq!(cached_share(&usage(100, 100, 0)), "100.0%");
        assert_eq!(cached_share(&usage(100, 1_000, 0)), "100.0%");
    }

    fn costing(cost_usd: Option<f64>, cost_estimated: bool) -> TokenUsageDto {
        TokenUsageDto {
            cost_usd,
            cost_estimated,
            ..TokenUsageDto::default()
        }
    }

    /// Cents under a thousand dollars, then the unit of a token count. A
    /// cost under half a cent is not a zero, and an empty cost is nothing.
    ///
    /// The same cases the web's `formatCost` is held to, cost for cost.
    #[test]
    fn a_cost_is_spelled_the_way_the_web_spells_it() {
        let spelled = |usd| cost(&costing(Some(usd), false)).unwrap();
        assert_eq!(spelled(0.0), "$0.00");
        assert_eq!(spelled(0.004), "<$0.01");
        assert_eq!(spelled(0.005), "<$0.01");
        assert_eq!(spelled(0.006), "<$0.01");
        assert_eq!(spelled(0.009_999), "<$0.01");
        assert_eq!(spelled(0.01), "$0.01");
        assert_eq!(spelled(0.42), "$0.42");
        assert_eq!(spelled(1.425_1), "$1.43");
        assert_eq!(spelled(12.5), "$12.50");
        assert_eq!(spelled(999.99), "$999.99");
        assert_eq!(spelled(999.996), "$1k");
        assert_eq!(spelled(1_234.56), "$1.2k");
        assert_eq!(spelled(45_300.0), "$45k");
        assert_eq!(spelled(999_999_999_999_999.0), "$1000T");
        assert_eq!(spelled(1e15), "$1000T");
        assert_eq!(spelled(1e18), "$1000000T");
        assert_eq!(spelled(1e22), "$10000000000T");
        let largest = spelled(f64::MAX);
        assert!(largest.starts_with('$') && largest.ends_with('T'));
        assert_eq!(cost(&costing(None, false)), None);
    }

    #[test]
    fn an_estimated_cost_carries_a_mark() {
        assert_eq!(cost(&costing(Some(1.42), true)).unwrap(), "~$1.42 est.");
        assert_eq!(cost(&costing(Some(0.001), true)).unwrap(), "~<$0.01 est.");
        assert_eq!(cost(&costing(None, true)), None);
    }

    /// The cell is the input with its cached share, then the output, and a
    /// spend of nothing is zeros with a share of `0.0%`.
    #[test]
    fn a_spend_reads_as_its_input_with_the_cached_share_and_its_output() {
        assert_eq!(
            usage_cell(&usage(1_234_567, 1_100_000, 45_300)),
            "↑1.2M 89.1% ↓45k"
        );
        assert_eq!(usage_cell(&TokenUsageDto::default()), "↑0 0.0% ↓0");
    }
}
