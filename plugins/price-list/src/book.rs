//! The price book file (`prices.yml`, `cgeocad_prices: 1`): types, reader
//! and full writer.

use serde::Serialize;
use serde_json::{Map, Value};

/// The newest version of the price book that this code reads and writes.
pub const VERSION: u64 = 1;

/// Who wrote an offer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// The user typed or pasted it.
    #[default]
    User,
    /// An AI agent proposed it.
    Agent,
    /// It came from a CSV import.
    Import,
}

impl By {
    /// The text in the file.
    pub fn as_str(&self) -> &'static str {
        match self {
            By::User => "user",
            By::Agent => "agent",
            By::Import => "import",
        }
    }
}

/// The amount of the item unit in one pack, for example 3.125 m2 in one
/// sheet.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pack {
    /// The amount in the unit of the item.
    pub amount: f64,
    /// A text for people, for example "250 x 125 cm".
    pub text: Option<String>,
}

/// One price of one shop.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Offer {
    /// The shop name, any Unicode text.
    pub shop: String,
    /// The price of one pack, in the currency of the book.
    pub price: f64,
    /// The pack. No pack means one unit.
    pub pack: Option<Pack>,
    /// The date of the price, `YYYY-MM-DD`.
    pub date: Option<String>,
    /// A link to the product page.
    pub link: Option<String>,
    /// The product name of the shop.
    pub product: Option<String>,
    /// Who wrote the offer.
    pub by: By,
    /// Auto fill does not change a locked offer.
    pub locked: bool,
}

impl Offer {
    /// The amount in one pack (1 when there is no pack).
    pub fn pack_amount(&self) -> f64 {
        self.pack
            .as_ref()
            .map(|p| p.amount)
            .filter(|a| *a > 0.0)
            .unwrap_or(1.0)
    }

    /// The price of one unit of the item.
    pub fn unit_price(&self) -> f64 {
        self.price / self.pack_amount()
    }
}

/// One item of the price book.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Item {
    /// The key: the same as the key of the parts list row.
    pub key: String,
    /// The name for people.
    pub name: String,
    /// The unit of the needed amount, for example `m2`, `m` or `pcs`.
    pub unit: String,
    /// The shop of the offer to use. `None`: the cheapest offer.
    pub pick: Option<String>,
    /// The offers.
    pub offers: Vec<Offer>,
    /// Proposals that wait for the user.
    pub proposals: Vec<Offer>,
}

impl Item {
    /// A new item with no offers.
    pub fn new(key: &str, name: &str, unit: &str) -> Item {
        Item {
            key: key.into(),
            name: name.into(),
            unit: unit.into(),
            pick: None,
            offers: Vec::new(),
            proposals: Vec::new(),
        }
    }

    /// The offer that counts: the offer of the picked shop, else the
    /// cheapest offer by unit price.
    pub fn chosen(&self) -> Option<&Offer> {
        if let Some(shop) = &self.pick
            && let Some(o) = self.offers.iter().find(|o| &o.shop == shop)
        {
            return Some(o);
        }
        self.offers
            .iter()
            .min_by(|a, b| a.unit_price().total_cmp(&b.unit_price()))
    }
}

/// A shop that the user prefers.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Shop {
    /// The name as the user says it.
    pub name: String,
    /// The town, if the user gave one.
    pub town: Option<String>,
}

/// A price book.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PriceBook {
    /// The currency of all prices, for example `EUR`.
    pub currency: String,
    /// `included` or `excluded`, if known.
    pub tax: Option<String>,
    /// The preferred shops.
    pub shops: Vec<Shop>,
    /// The items, in the order of the file.
    pub items: Vec<Item>,
}

impl PriceBook {
    /// An empty book.
    pub fn new(currency: &str) -> PriceBook {
        PriceBook {
            currency: currency.into(),
            tax: None,
            shops: Vec::new(),
            items: Vec::new(),
        }
    }

    /// The item with this key.
    pub fn item(&self, key: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.key == key)
    }

    /// The item with this key, to change.
    pub fn item_mut(&mut self, key: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.key == key)
    }

    /// Puts `item` in place of the item with the same key, or adds it at
    /// the end. `None` removes the item with `key`.
    pub fn put(&mut self, key: &str, item: Option<Item>) {
        let at = self.items.iter().position(|i| i.key == key);
        match (at, item) {
            (Some(i), Some(it)) => self.items[i] = it,
            (None, Some(it)) => self.items.push(it),
            (Some(i), None) => {
                self.items.remove(i);
            }
            (None, None) => {}
        }
    }
}

// ---- Read -----------------------------------------------------------------

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => crate::paste::parse_number(s),
        _ => None,
    }
    .filter(|x| x.is_finite())
}

fn unknown(obj: &Map<String, Value>, known: &[&str], at: &str, w: &mut Vec<String>) {
    for k in obj.keys() {
        if !known.contains(&k.as_str()) {
            w.push(format!("{at}: unknown key \"{k}\" is ignored"));
        }
    }
}

fn offer(v: &Value, at: &str, w: &mut Vec<String>) -> Result<Offer, String> {
    let o = v
        .as_object()
        .ok_or_else(|| format!("{at}: an offer must be a mapping"))?;
    unknown(
        o,
        &[
            "shop", "price", "pack", "date", "link", "product", "by", "locked",
        ],
        at,
        w,
    );
    let shop = o
        .get("shop")
        .and_then(text)
        .ok_or_else(|| format!("{at}: the offer has no shop"))?;
    let price = o
        .get("price")
        .and_then(number)
        .ok_or_else(|| format!("{at}: the offer has no price"))?;
    let pack = match o.get("pack") {
        None | Some(Value::Null) => None,
        Some(Value::Object(p)) => Some(Pack {
            amount: p
                .get("amount")
                .and_then(number)
                .ok_or_else(|| format!("{at}: the pack has no amount"))?,
            text: p.get("text").and_then(text),
        }),
        Some(p) => Some(Pack {
            amount: number(p).ok_or_else(|| format!("{at}: the pack is not valid"))?,
            text: None,
        }),
    };
    let date = o.get("date").and_then(text);
    if let Some(d) = &date
        && crate::date::Date::parse(d).is_none()
    {
        w.push(format!("{at}: date \"{d}\" is not YYYY-MM-DD"));
    }
    let by = match o.get("by").and_then(Value::as_str) {
        None | Some("user") => By::User,
        Some("agent") => By::Agent,
        Some("import") => By::Import,
        Some(other) => {
            w.push(format!("{at}: by \"{other}\" is not user, agent or import"));
            By::User
        }
    };
    Ok(Offer {
        shop,
        price,
        pack,
        date,
        link: o.get("link").and_then(text),
        product: o.get("product").and_then(text),
        by,
        locked: o.get("locked").and_then(Value::as_bool).unwrap_or(false),
    })
}

fn offers(v: Option<&Value>, at: &str, w: &mut Vec<String>) -> Result<Vec<Offer>, String> {
    match v {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => a
            .iter()
            .enumerate()
            .map(|(i, o)| offer(o, &format!("{at}[{}]", i + 1), w))
            .collect(),
        Some(_) => Err(format!("{at} must be a list")),
    }
}

fn item(key: &str, v: &Value, w: &mut Vec<String>) -> Result<Item, String> {
    let empty = Map::new();
    let o = match v {
        Value::Object(o) => o,
        Value::Null => &empty,
        _ => return Err(format!("item {key}: must be a mapping")),
    };
    unknown(
        o,
        &["name", "unit", "pick", "offers", "proposals"],
        &format!("item {key}"),
        w,
    );
    Ok(Item {
        key: key.to_string(),
        name: o
            .get("name")
            .and_then(text)
            .unwrap_or_else(|| key.to_string()),
        unit: o.get("unit").and_then(text).unwrap_or_else(|| "pcs".into()),
        pick: o.get("pick").and_then(text),
        offers: offers(o.get("offers"), &format!("item {key}: offers"), w)?,
        proposals: offers(o.get("proposals"), &format!("item {key}: proposals"), w)?,
    })
}

/// Reads a price book. Gives the book and the warnings (unknown keys, bad
/// dates), or an error text. A book without `cgeocad_prices` or with a
/// newer version is an error.
pub fn parse_book(text_in: &str) -> Result<(PriceBook, Vec<String>), String> {
    let root: Value = serde_yaml_ng::from_str(text_in)
        .map_err(|e| format!("the price book is not valid YAML: {e}"))?;
    let obj = root.as_object().ok_or("the price book must be a mapping")?;
    let version = match obj.get("cgeocad_prices") {
        Some(v) => v.as_u64().ok_or("cgeocad_prices must be a whole number")?,
        None => return Err("this is not a price book: cgeocad_prices is missing".into()),
    };
    if version == 0 || version > VERSION {
        return Err(format!(
            "price book version {version} is not known. This version of the plugin reads version {VERSION}"
        ));
    }
    let mut w = Vec::new();
    unknown(
        obj,
        &["cgeocad_prices", "currency", "tax", "shops", "items"],
        "price book",
        &mut w,
    );
    let currency = obj
        .get("currency")
        .and_then(text)
        .ok_or("the price book has no currency")?;
    let mut shops = Vec::new();
    for (i, s) in obj
        .get("shops")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        match s {
            Value::String(n) => shops.push(Shop {
                name: n.clone(),
                town: None,
            }),
            Value::Object(o) => match o.get("name").and_then(text) {
                Some(name) => shops.push(Shop {
                    name,
                    town: o.get("town").and_then(text),
                }),
                None => w.push(format!("shops[{}]: no name", i + 1)),
            },
            _ => w.push(format!("shops[{}]: not valid", i + 1)),
        }
    }
    let mut items = Vec::new();
    match obj.get("items") {
        None | Some(Value::Null) => {}
        Some(Value::Object(map)) => {
            for (k, v) in map {
                items.push(item(k, v, &mut w)?);
            }
        }
        Some(_) => return Err("items must be a mapping of keys".into()),
    }
    Ok((
        PriceBook {
            currency,
            tax: obj.get("tax").and_then(text),
            shops,
            items,
        },
        w,
    ))
}

// ---- Write ----------------------------------------------------------------

/// The YAML value of `k: <out>` reads back as `want`.
fn reads_as(out: &str, want: &Value) -> bool {
    serde_yaml_ng::from_str::<Value>(&format!("k: {out}\n"))
        .ok()
        .and_then(|v| v.get("k").cloned())
        .is_some_and(|v| v == *want)
}

/// Text as a YAML scalar on one line: plain when it reads back the same,
/// else in double quotes.
pub(crate) fn scalar(s: &str) -> String {
    let want = Value::String(s.to_string());
    if !s.is_empty()
        && !s.contains(['\n', '\r', '\t'])
        && !s.starts_with([' ', '{', '['])
        && reads_as(s, &want)
    {
        return s.to_string();
    }
    want.to_string()
}

/// A mapping key.
pub(crate) fn key(k: &str) -> String {
    let plain = !k.is_empty()
        && !k.contains(['\n', '\r', '\t'])
        && serde_yaml_ng::from_str::<Value>(&format!("{k}: 0\n"))
            .ok()
            .and_then(|v| v.as_object().map(|o| o.len() == 1 && o.contains_key(k)))
            .unwrap_or(false);
    if plain {
        k.to_string()
    } else {
        Value::String(k.to_string()).to_string()
    }
}

pub(crate) fn num(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

fn offer_yaml(o: &Offer, pad: &str) -> String {
    let mut out = format!("{pad}- shop: {}\n", scalar(&o.shop));
    let p = format!("{pad}  ");
    out += &format!("{p}price: {}\n", num(o.price));
    if let Some(pk) = &o.pack {
        match &pk.text {
            Some(t) => {
                let flow = format!("{{ amount: {}, text: {} }}", num(pk.amount), scalar(t));
                let want = serde_json::json!({ "amount": pk.amount, "text": t });
                if reads_as(&flow, &want) {
                    out += &format!("{p}pack: {flow}\n");
                } else {
                    out += &format!(
                        "{p}pack:\n{p}  amount: {}\n{p}  text: {}\n",
                        num(pk.amount),
                        scalar(t)
                    );
                }
            }
            None => out += &format!("{p}pack: {{ amount: {} }}\n", num(pk.amount)),
        }
    }
    if let Some(d) = &o.date {
        out += &format!("{p}date: {}\n", scalar(d));
    }
    if let Some(l) = &o.link {
        out += &format!("{p}link: {}\n", scalar(l));
    }
    if let Some(pr) = &o.product {
        out += &format!("{p}product: {}\n", scalar(pr));
    }
    out += &format!("{p}by: {}\n", o.by.as_str());
    if o.locked {
        out += &format!("{p}locked: true\n");
    }
    out
}

/// The YAML of one item, at an indent of two spaces, with a line break at
/// the end.
pub(crate) fn item_yaml(it: &Item) -> String {
    let mut out = format!("  {}:\n", key(&it.key));
    out += &format!("    name: {}\n", scalar(&it.name));
    out += &format!("    unit: {}\n", scalar(&it.unit));
    if let Some(p) = &it.pick {
        out += &format!("    pick: {}\n", scalar(p));
    }
    if !it.offers.is_empty() {
        out += "    offers:\n";
        for o in &it.offers {
            out += &offer_yaml(o, "      ");
        }
    }
    if !it.proposals.is_empty() {
        out += "    proposals:\n";
        for o in &it.proposals {
            out += &offer_yaml(o, "      ");
        }
    }
    out
}

/// The `shops` block, empty for no shops.
pub(crate) fn shops_yaml(shops: &[Shop]) -> String {
    if shops.is_empty() {
        return String::new();
    }
    let mut out = String::from("shops:\n");
    for s in shops {
        out += &format!("  - name: {}\n", scalar(&s.name));
        if let Some(t) = &s.town {
            out += &format!("    town: {}\n", scalar(t));
        }
    }
    out
}

/// The full file of a book.
pub fn book_to_yaml(b: &PriceBook) -> String {
    let mut out = format!(
        "cgeocad_prices: {VERSION}\ncurrency: {}\n",
        scalar(&b.currency)
    );
    if let Some(t) = &b.tax {
        out += &format!("tax: {}\n", scalar(t));
    }
    out += &shops_yaml(&b.shops);
    if b.items.is_empty() {
        out += "items: {}\n";
    } else {
        out += "items:\n";
        for it in &b.items {
            out += &item_yaml(it);
        }
    }
    out
}
