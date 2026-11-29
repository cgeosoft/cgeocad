//! The widget tree of the Prices tab.
//!
//! The state is the input object of `contract` with three more keys of the tab: `selected` (the row of the
//! items table), `proposal` (the row of the proposals table) and `shop` (the shop for a pasted price), and
//! `message` (the result of the last change, shown as a notice).

use crate::book::{Item, Offer, PriceBook};
use crate::contract::{Books, Settings, load_books, no_day, rows_of, settings_of, today_of};
use crate::propose::big_change;
use crate::totals::{Totals, totals};
use cgeocad_plugin_api::quantity;
use cgeocad_plugin_api::{Host, Level, Widget};
use serde_json::Value;

/// The id of the Prices tab.
pub const PRICES: &str = "prices";

/// What the tab shows: the books, the totals and the state.
pub struct View {
    /// The books of the store.
    pub books: Books,
    /// The totals of the rows with the merged book.
    pub totals: Totals,
    /// The settings.
    pub settings: Settings,
    /// `true` when the host gave the date of today.
    pub has_today: bool,
}

/// Reads the books and makes the totals of the state.
pub fn view(host: &mut dyn Host, state: &Value) -> View {
    let settings = settings_of(state);
    let books = load_books(host, &settings);
    let today = today_of(state);
    let totals = totals(
        &books.merged,
        &rows_of(state),
        &today.unwrap_or_else(no_day),
        settings.max_age,
    );
    View {
        books,
        totals,
        settings,
        has_today: today.is_some(),
    }
}

fn row(label: &str, item: Widget) -> Widget {
    Widget::Row {
        label: label.into(),
        item: Box::new(item),
    }
}

fn shown(value: String) -> Widget {
    Widget::Text {
        id: None,
        value,
        multiline: false,
    }
}

fn button(id: &str, label: &str, action: Option<&str>) -> Widget {
    Widget::Button {
        id: id.into(),
        label: label.into(),
        action: action.map(String::from),
        off: None,
    }
}

fn money(x: f64, c: &str) -> String {
    format!("{x:.2} {c}")
}

fn amount(x: f64) -> String {
    let t = format!("{x:.3}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn pack(o: &Offer) -> String {
    match &o.pack {
        Some(p) => match &p.text {
            Some(t) => format!("{} ({t})", amount(p.amount)),
            None => amount(p.amount),
        },
        None => "1".into(),
    }
}

/// The text of the first proposal of an item, with a mark for a change of more than 3 times.
fn proposal_text(item: &Item, currency: &str) -> String {
    let Some(p) = item.proposals.first() else {
        return String::new();
    };
    let mut t = format!("{} at {}", money(p.price, currency), p.shop);
    if item.chosen().is_some_and(|o| big_change(o, p)) {
        t += " (x3)";
    }
    if item.proposals.len() > 1 {
        t += &format!(" and {} more", item.proposals.len() - 1);
    }
    t
}

fn totals_card(v: &View) -> Widget {
    let t = &v.totals;
    let c = &t.currency;
    let mut items = vec![
        row("Net", shown(money(t.net, c))),
        row("Buy", shown(money(t.buy, c))),
        row("No price", shown(t.missing.to_string())),
    ];
    if t.missing > 0 {
        items.push(Widget::Notice {
            level: Level::Warning,
            text: format!(
                "{} rows have no price. The totals do not include them.",
                t.missing
            ),
        });
    }
    // Accept all has work when an item has a proposal that no lock keeps.
    let open = (v.books.merged.items.iter()).any(|i| {
        (i.proposals.iter()).any(|p| !i.offers.iter().any(|o| o.shop == p.shop && o.locked))
    });
    items.push(Widget::Button {
        id: "accept_all".into(),
        label: "Accept all".into(),
        action: None,
        off: (!open).then(|| "No item has a proposal to accept.".to_string()),
    });
    items.push(button("export_csv", "Export CSV", Some("export_csv")));
    items.push(button(
        "export_markdown",
        "Export Markdown",
        Some("export_markdown"),
    ));
    items.push(button(
        "shopping-list",
        "Shopping list",
        Some("shopping-list"),
    ));
    Widget::Card {
        title: "Totals".into(),
        note: Some(c.clone()),
        items,
    }
}

fn items_card(v: &View, selected: Option<usize>) -> Widget {
    let book = &v.books.merged;
    let c = &book.currency;
    let mut rows = Vec::new();
    for r in &v.totals.rows {
        let item = book.item(&r.key);
        let date = item
            .and_then(Item::chosen)
            .and_then(|o| o.date.clone())
            .unwrap_or_default();
        rows.push(vec![
            quantity::times(&r.label),
            quantity::amount(r.needed, &r.unit),
            r.state.as_str().to_string(),
            r.price.map(|p| money(p, c)).unwrap_or_default(),
            r.shop.clone().unwrap_or_default(),
            date,
            item.map(|i| proposal_text(i, c)).unwrap_or_default(),
        ]);
    }
    let cols = [
        "Item", "Needed", "State", "Price", "Shop", "Date", "Proposal",
    ];
    Widget::Card {
        title: "Items".into(),
        note: Some(v.totals.rows.len().to_string()),
        items: vec![Widget::Table {
            id: "items".into(),
            columns: cols.iter().map(|s| s.to_string()).collect(),
            align: ["l", "r", "l", "r", "l", "l", "l"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            rows,
            facts: Vec::new(),
            selected,
        }],
    }
}

/// The shop for a pasted price: the `shop` of the state, else the shop of the chosen offer, else the first
/// preferred shop.
pub fn paste_shop(state: &Value, item: Option<&Item>, book: &PriceBook) -> String {
    state
        .get("shop")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(String::from)
        .or_else(|| item.and_then(Item::chosen).map(|o| o.shop.clone()))
        .or_else(|| book.shops.first().map(|s| s.name.clone()))
        .unwrap_or_default()
}

fn offer_row(o: &Offer, c: &str) -> Vec<String> {
    vec![
        o.shop.clone(),
        money(o.price, c),
        pack(o),
        o.date.clone().unwrap_or_default(),
        o.product.clone().unwrap_or_default(),
        if o.locked {
            "locked".into()
        } else {
            o.by.as_str().into()
        },
    ]
}

fn item_card(v: &View, state: &Value, key: &str, label: &str) -> Widget {
    let book = &v.books.merged;
    let c = &book.currency;
    let item = book.item(key);
    let mut items = Vec::new();
    let cols: Vec<String> = ["Shop", "Price", "Pack", "Date", "Product", "By"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    if let Some(it) = item {
        let chosen = it.chosen();
        items.push(Widget::Table {
            id: "offers".into(),
            columns: cols.clone(),
            align: Vec::new(),
            rows: it.offers.iter().map(|o| offer_row(o, c)).collect(),
            facts: Vec::new(),
            selected: chosen.and_then(|ch| it.offers.iter().position(|o| o == ch)),
        });
        if let Some(ch) = chosen {
            items.push(Widget::Toggle {
                id: "lock".into(),
                value: ch.locked,
                label: Some("Lock the chosen offer".into()),
            });
            if let Some(link) = &ch.link {
                items.push(row("Link", shown(link.clone())));
            }
        }
        if !it.proposals.is_empty() {
            let sel = state
                .get("proposal")
                .and_then(Value::as_u64)
                .map(|x| x as usize)
                .filter(|&i| i < it.proposals.len());
            items.push(Widget::Table {
                id: "proposals".into(),
                columns: cols,
                align: Vec::new(),
                rows: it.proposals.iter().map(|o| offer_row(o, c)).collect(),
                facts: Vec::new(),
                selected: sel,
            });
            items.push(button("accept", "Accept", None));
            items.push(button("reject", "Reject", None));
        }
    }
    items.push(row(
        "Shop",
        Widget::Text {
            id: Some("shop".into()),
            value: paste_shop(state, item, book),
            multiline: false,
        },
    ));
    // A price that the user types: for one unit of the item, in the
    // currency of the price book.
    let unit = (v.totals.rows.iter().find(|r| r.key == key))
        .map(|r| r.unit.clone())
        .or_else(|| item.map(|i| i.unit.clone()))
        .unwrap_or_else(|| "pcs".into());
    items.push(row(
        &format!("Price per {} ({c})", quantity::unit(&unit)),
        Widget::Text {
            id: Some("price".into()),
            value: (state.get("price").and_then(Value::as_str))
                .unwrap_or("")
                .to_string(),
            multiline: false,
        },
    ));
    items.push(button("set_price", "Set price", None));
    items.push(button("paste", "Paste price", None));
    if !v.has_today {
        items.push(Widget::Notice {
            level: Level::Note,
            text: "The host gave no date. Paste price needs the date of today.".into(),
        });
    }
    // The title has no key: the key of the item is for the price book file.
    Widget::Card {
        title: label.into(),
        note: None,
        items,
    }
}

/// The widget tree of the Prices tab.
pub fn prices(v: &View, state: &Value) -> Widget {
    let selected = state
        .get("selected")
        .and_then(Value::as_u64)
        .map(|x| x as usize)
        .filter(|&i| i < v.totals.rows.len());
    let mut items = Vec::new();
    if let Some(m) = state.get("message").and_then(Value::as_str) {
        items.push(Widget::Notice {
            level: Level::Note,
            text: m.to_string(),
        });
    }
    for n in &v.books.notes {
        items.push(Widget::Notice {
            level: Level::Warning,
            text: n.clone(),
        });
    }
    items.push(totals_card(v));
    items.push(items_card(v, selected));
    if let Some(r) = selected.map(|i| &v.totals.rows[i]) {
        items.push(item_card(v, state, &r.key, &r.label));
    }
    if v.totals.rows.is_empty() {
        items.push(Widget::Notice {
            level: Level::Note,
            text: "The parts list has no rows to price.".into(),
        });
    }
    let auto = v.settings.auto_accept;
    items.push(Widget::Toggle {
        id: "auto_accept".into(),
        value: auto,
        label: Some("Accept proposals without a click".into()),
    });
    Widget::Column { items }
}

/// The key of the selected row of the state, if one.
pub fn selected_key(v: &View, state: &Value) -> Option<String> {
    let i = state.get("selected").and_then(Value::as_u64)? as usize;
    v.totals.rows.get(i).map(|r| r.key.clone())
}
