//! CSV import, CSV and Markdown export.

use crate::items::ProposalInput;
use crate::paste::{PastedPrice, parse_number_with, parse_price};
use crate::totals::Totals;

/// Values for the fields that a CSV file does not have.
#[derive(Clone, Debug, PartialEq)]
pub struct CsvDefaults {
    /// The currency of prices without a currency.
    pub currency: String,
    /// The shop of rows without a shop.
    pub shop: String,
    /// The date of rows without a date, `YYYY-MM-DD`.
    pub date: String,
    /// The unit of rows without a unit. Empty: the unit of the item.
    pub unit: String,
}

/// The result of an import.
#[derive(Clone, Debug, PartialEq)]
pub struct CsvImport {
    /// The offers. Give them to `propose` with `By::Import`.
    pub offers: Vec<ProposalInput>,
    /// Rows that were left out, with the reason.
    pub warnings: Vec<String>,
    /// The field separator that was found.
    pub separator: char,
    /// True when the first row was a header.
    pub header: bool,
}

/// Splits the text into rows of fields. Fields in double quotes can hold
/// the separator, line breaks and `""` for one quote.
fn split(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.trim().is_empty() {
            field.clear();
            quoted = true;
        } else if c == sep {
            row.push(std::mem::take(&mut field).trim().to_string());
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field).trim().to_string());
            if row.iter().any(|f| !f.is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else {
            field.push(c);
        }
    }
    row.push(field.trim().to_string());
    if row.iter().any(|f| !f.is_empty()) {
        rows.push(row);
    }
    rows
}

/// The separator of the first line: `;`, `,` or a tab, the one that is
/// found most often outside quotes. `;` wins a tie.
fn separator(text: &str) -> char {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let mut counts = [(';', 0), ('\t', 0), (',', 0)];
    let mut quoted = false;
    for c in line.chars() {
        if c == '"' {
            quoted = !quoted;
        } else if !quoted {
            for k in counts.iter_mut() {
                if k.0 == c {
                    k.1 += 1;
                }
            }
        }
    }
    let mut best = (';', 0);
    for k in counts {
        if k.1 > best.1 {
            best = k;
        }
    }
    best.0
}

#[derive(Clone, Copy, PartialEq)]
enum Col {
    Item,
    Product,
    Price,
    Currency,
    Unit,
    Pack,
    PackText,
    Shop,
    Link,
    Date,
}

fn column(name: &str) -> Option<Col> {
    let n = name.trim().to_lowercase();
    Some(match n.as_str() {
        "key" | "item" | "code" | "sku" | "id" | "article" => Col::Item,
        "product" | "name" | "description" | "title" => Col::Product,
        "price" | "cost" | "price per pack" => Col::Price,
        "currency" => Col::Currency,
        "unit" => Col::Unit,
        "pack" | "pack amount" | "pack_amount" | "amount" | "quantity" => Col::Pack,
        "pack text" | "pack_text" | "size" => Col::PackText,
        "shop" | "store" | "seller" => Col::Shop,
        "link" | "url" => Col::Link,
        "date" => Col::Date,
        _ => return None,
    })
}

/// Reads a price list in CSV. The separator is `;`, `,` or a tab. A first
/// row with known column names (key or item, product or name, price,
/// currency, unit, pack, pack text, shop, link, date) is a header. Without
/// a header the columns are: item, product, price, unit, pack, shop, link.
/// In a file with `;`, "3,125" is 3.125. Prices can have a currency ("29,49 €").
pub fn import_csv(text: &str, d: &CsvDefaults) -> Result<CsvImport, String> {
    let text = text.trim_start_matches('\u{feff}');
    let sep = separator(text);
    let rows = split(text, sep);
    let first = rows.first().ok_or("The CSV file is empty.")?;
    let header = first.iter().filter(|f| column(f).is_some()).count() >= 2;
    let cols: Vec<Option<Col>> = if header {
        first.iter().map(|f| column(f)).collect()
    } else {
        [
            Col::Item,
            Col::Product,
            Col::Price,
            Col::Unit,
            Col::Pack,
            Col::Shop,
            Col::Link,
        ]
        .map(Some)
        .to_vec()
    };
    if !cols.contains(&Some(Col::Item)) || !cols.contains(&Some(Col::Price)) {
        return Err(
            "The CSV file needs a column for the item key and a column for the price.".into(),
        );
    }
    // A file with `;` has a decimal comma.
    let dec = match sep {
        ';' => Some(','),
        _ => None,
    };
    let mut out = CsvImport {
        offers: Vec::new(),
        warnings: Vec::new(),
        separator: sep,
        header,
    };
    for (n, row) in rows.iter().enumerate().skip(usize::from(header)) {
        let get = |c: Col| -> Option<&str> {
            cols.iter()
                .position(|x| *x == Some(c))
                .and_then(|i| row.get(i))
                .map(|s| s.as_str())
                .filter(|s| !s.is_empty())
        };
        let line = n + 1;
        let Some(item) = get(Col::Item) else {
            out.warnings
                .push(format!("Row {line}: no item key. The row is left out."));
            continue;
        };
        let price = get(Col::Price).and_then(|p| {
            let cur = parse_price(p)?.currency;
            Some(PastedPrice {
                amount: parse_number_with(p, dec)?,
                currency: cur,
            })
        });
        let Some(price) = price else {
            out.warnings
                .push(format!("Row {line}: no price. The row is left out."));
            continue;
        };
        let pack = match get(Col::Pack) {
            Some(p) => {
                match parse_number_with(p, dec) {
                    Some(x) if x > 0.0 => x,
                    _ => {
                        out.warnings.push(format!("Row {line}: the pack amount \"{p}\" is not a number. The row is left out."));
                        continue;
                    }
                }
            }
            None => 1.0,
        };
        let currency = get(Col::Currency)
            .map(str::to_string)
            .or(price.currency)
            .unwrap_or_else(|| d.currency.clone());
        out.offers.push(ProposalInput {
            item: item.to_string(),
            price: price.amount,
            currency,
            pack_amount: pack,
            unit: get(Col::Unit)
                .map(str::to_string)
                .unwrap_or_else(|| d.unit.clone()),
            pack_text: get(Col::PackText).map(str::to_string),
            shop: get(Col::Shop)
                .map(str::to_string)
                .unwrap_or_else(|| d.shop.clone()),
            date: get(Col::Date)
                .map(str::to_string)
                .unwrap_or_else(|| d.date.clone()),
            product: get(Col::Product).unwrap_or(item).to_string(),
            link: get(Col::Link).map(str::to_string),
        });
    }
    Ok(out)
}

fn cell(s: &str, sep: char) -> String {
    if s.contains([sep, '"', '\n', '\r']) || s.starts_with(' ') || s.ends_with(' ') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// A number with two decimals, with a decimal comma when `comma` is true.
fn money(x: f64, comma: bool) -> String {
    let t = format!("{x:.2}");
    if comma { t.replace('.', ",") } else { t }
}

fn amount(x: f64, comma: bool) -> String {
    let t = crate::book::num((x * 1e6).round() / 1e6);
    if comma { t.replace('.', ",") } else { t }
}

/// The totals as CSV. With `sep` = `;` the numbers have a decimal comma.
/// A row with no price has empty price fields.
pub fn export_csv(t: &Totals, sep: char) -> String {
    let comma = sep == ';';
    let head = [
        "key",
        "name",
        "size",
        "needed",
        "unit",
        "shop",
        "product",
        "price",
        "pack",
        "unit price",
        "packs",
        "net",
        "buy",
        "link",
    ];
    let mut out = head.join(&sep.to_string()) + "\n";
    for r in &t.rows {
        let f = [
            r.key.clone(),
            r.label.clone(),
            r.size.clone(),
            amount(r.needed, comma),
            r.unit.clone(),
            r.shop.clone().unwrap_or_default(),
            r.product.clone().unwrap_or_default(),
            r.price.map(|x| money(x, comma)).unwrap_or_default(),
            r.pack_amount.map(|x| amount(x, comma)).unwrap_or_default(),
            r.unit_price.map(|x| amount(x, comma)).unwrap_or_default(),
            r.packs.map(|x| x.to_string()).unwrap_or_default(),
            r.net.map(|x| money(x, comma)).unwrap_or_default(),
            r.buy.map(|x| money(x, comma)).unwrap_or_default(),
            r.link.clone().unwrap_or_default(),
        ];
        out += &f
            .iter()
            .map(|s| cell(s, sep))
            .collect::<Vec<_>>()
            .join(&sep.to_string());
        out += "\n";
    }
    out
}

/// Text of other people as plain Markdown text: marks are escaped.
pub fn md_text(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '(' | ')' | '#' | '|' | '<' | '>' | '!' | '~' => {
                out.push('\\');
                out.push(c);
            }
            '\n' | '\r' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

/// A link for Markdown: only `http` and `https` links, with the marks that
/// can end a link encoded. Other links give `None`.
pub fn md_link(url: &str) -> Option<String> {
    let u = url.trim();
    let lower = u.to_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return None;
    }
    Some(
        u.replace(' ', "%20")
            .replace('(', "%28")
            .replace(')', "%29")
            .replace('<', "%3C")
            .replace('>', "%3E"),
    )
}

/// The totals as a Markdown table, with the net and buy totals and the
/// number of rows with no price.
pub fn export_markdown(t: &Totals) -> String {
    let mut out = String::from(
        "| Item | Size | Needed | Shop | Price | Net | Buy |\n|---|---|--:|---|--:|--:|--:|\n",
    );
    for r in &t.rows {
        out += &format!(
            "| {} | {} | {} {} | {} | {} | {} | {} |\n",
            md_text(&r.label),
            md_text(&r.size),
            amount(r.needed, false),
            md_text(&r.unit),
            r.shop.as_deref().map(md_text).unwrap_or_default(),
            r.price
                .map(|x| money(x, false))
                .unwrap_or_else(|| "no price".into()),
            r.net.map(|x| money(x, false)).unwrap_or_default(),
            r.buy.map(|x| money(x, false)).unwrap_or_default(),
        );
    }
    out += &format!(
        "\nNet: {} {}. Buy: {} {}.",
        money(t.net, false),
        md_text(&t.currency),
        money(t.buy, false),
        md_text(&t.currency)
    );
    if t.missing > 0 {
        out += &format!(
            " {} {} no price. The totals are not complete.",
            t.missing,
            if t.missing == 1 {
                "row has"
            } else {
                "rows have"
            }
        );
    }
    out + "\n"
}
