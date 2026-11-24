//! Reads a price from pasted text, for example "29,49 €" or "$12.99".

use serde::Serialize;

/// A price read from text.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PastedPrice {
    /// The amount.
    pub amount: f64,
    /// The currency code, if the text has a symbol or a code.
    pub currency: Option<String>,
}

const SYMBOLS: [(&str, &str); 9] = [
    ("€", "EUR"),
    ("US$", "USD"),
    ("$", "USD"),
    ("£", "GBP"),
    ("¥", "JPY"),
    ("₹", "INR"),
    ("₺", "TRY"),
    ("zł", "PLN"),
    ("₽", "RUB"),
];

fn is_group_space(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}' | '\'' | '’')
}

/// The currency of the text: a symbol, or a code of three capital letters
/// as a word.
fn currency(text: &str) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    for (sym, code) in SYMBOLS {
        if let Some(i) = text.find(sym)
            && best.as_ref().is_none_or(|b| i < b.0)
        {
            best = Some((i, code.to_string()));
        }
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for w in 0..chars.len() {
        if w + 3 > chars.len() {
            break;
        }
        let word = &chars[w..w + 3];
        let before = w.checked_sub(1).map(|i| chars[i].1);
        let after = chars.get(w + 3).map(|c| c.1);
        if word.iter().all(|c| c.1.is_ascii_uppercase())
            && before.is_none_or(|c| !c.is_alphabetic())
            && after.is_none_or(|c| !c.is_alphabetic())
        {
            let i = word[0].0;
            if best.as_ref().is_none_or(|b| i < b.0) {
                best = Some((i, word.iter().map(|c| c.1).collect()));
            }
            break;
        }
    }
    best.map(|b| b.1)
}

/// Reads a number with a decimal point or a decimal comma, and with
/// groups of three digits apart by a point, a comma, a space or an
/// apostrophe. When both a point and a comma are in the text, the last of
/// them is the decimal mark. One mark that has exactly three digits after
/// it and one to three digits before it separates groups ("1.234" is
/// 1234). Gives `None` when the text has no number.
pub fn parse_number(text: &str) -> Option<f64> {
    parse_number_with(text, None)
}

/// Reads a number like [`parse_number`]. With `Some(mark)`, one `mark`
/// with three digits after it is a decimal mark and not a group mark
/// ("3,125" is 3.125 with `Some(',')`). This is for a source with a known
/// style, for example a CSV file with `;`.
pub fn parse_number_with(text: &str, decimal: Option<char>) -> Option<f64> {
    let chars: Vec<char> = text.chars().collect();
    let start = chars.iter().position(|c| c.is_ascii_digit())?;
    let mut end = start;
    while end < chars.len()
        && (chars[end].is_ascii_digit()
            || matches!(chars[end], '.' | ',')
            || is_group_space(chars[end]))
    {
        // A space only counts between digit groups.
        if is_group_space(chars[end]) && !chars.get(end + 1).is_some_and(|c| c.is_ascii_digit()) {
            break;
        }
        end += 1;
    }
    let mut tok: String = chars[start..end]
        .iter()
        .filter(|c| !is_group_space(**c))
        .collect();
    while tok.ends_with(['.', ',']) {
        tok.pop();
    }
    let dots = tok.matches('.').count();
    let commas = tok.matches(',').count();
    let clean: String = if dots > 0 && commas > 0 {
        let last_dot = tok.rfind('.')?;
        let last_comma = tok.rfind(',')?;
        let (dec, group) = if last_dot > last_comma {
            ('.', ',')
        } else {
            (',', '.')
        };
        tok.chars()
            .filter(|c| *c != group)
            .map(|c| if c == dec { '.' } else { c })
            .collect()
    } else if dots + commas == 0 {
        tok
    } else {
        let mark = if dots > 0 { '.' } else { ',' };
        let n = dots + commas;
        let i = tok.find(mark)?;
        let after = tok.len() - i - 1;
        let groups = n > 1 || (after == 3 && (1..=3).contains(&i) && decimal != Some(mark));
        if groups {
            tok.chars().filter(|c| *c != mark).collect()
        } else {
            tok.replace(mark, ".")
        }
    };
    clean.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Reads a price from pasted text: "29,49 €", "€ 1.234,50", "$12.99",
/// "12.99 EUR", "1 234,50". The first number is the amount. The first
/// currency symbol or code is the currency. Gives `None` when the text
/// has no number.
pub fn parse_price(text: &str) -> Option<PastedPrice> {
    let amount = parse_number(text)?;
    Some(PastedPrice {
        amount,
        currency: currency(text),
    })
}
