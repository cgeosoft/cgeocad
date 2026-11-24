//! The shopping list: what to buy, grouped by shop, with links.

use crate::csv::{md_link, md_text};
use crate::totals::Totals;
use serde::Serialize;
use serde_json::{Value, json};

/// One line of the shopping list.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ShopLine {
    /// The key of the item.
    pub key: String,
    /// The item name.
    pub label: String,
    /// The product name of the shop.
    pub product: Option<String>,
    /// The number of packs.
    pub packs: u64,
    /// The text of the pack.
    pub pack_text: Option<String>,
    /// The price of one pack.
    pub price: f64,
    /// `packs` times `price`.
    pub cost: f64,
    /// The link of the product.
    pub link: Option<String>,
}

/// The lines of one shop.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ShopGroup {
    /// The shop name.
    pub shop: String,
    /// The lines, in the order of the rows.
    pub lines: Vec<ShopLine>,
    /// The sum of the costs.
    pub total: f64,
}

/// The shopping list.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ShoppingList {
    /// The currency.
    pub currency: String,
    /// One group for each shop, in the order of the first row of the shop.
    pub shops: Vec<ShopGroup>,
    /// Labels of the rows with no price.
    pub missing: Vec<String>,
    /// The sum of all groups.
    pub total: f64,
}

/// Groups the rows of the totals by the shop of their chosen offer. Rows
/// with no price go to `missing`. Rows with 0 packs are left out.
pub fn shopping_list(t: &Totals) -> ShoppingList {
    let mut shops: Vec<ShopGroup> = Vec::new();
    let mut missing = Vec::new();
    for r in &t.rows {
        let (Some(shop), Some(price), Some(packs)) = (&r.shop, r.price, r.packs) else {
            missing.push(r.label.clone());
            continue;
        };
        if packs == 0 {
            continue;
        }
        let line = ShopLine {
            key: r.key.clone(),
            label: r.label.clone(),
            product: r.product.clone(),
            packs,
            pack_text: r.pack_text.clone(),
            price,
            cost: packs as f64 * price,
            link: r.link.clone(),
        };
        match shops.iter_mut().find(|g| &g.shop == shop) {
            Some(g) => {
                g.total += line.cost;
                g.lines.push(line);
            }
            None => shops.push(ShopGroup {
                shop: shop.clone(),
                total: line.cost,
                lines: vec![line],
            }),
        }
    }
    let total = shops.iter().map(|g| g.total).sum();
    ShoppingList {
        currency: t.currency.clone(),
        shops,
        missing,
        total,
    }
}

fn line_text(l: &ShopLine) -> String {
    let mut s = format!("{} x {}", l.packs, l.label);
    if let Some(p) = &l.product
        && p != &l.label
    {
        s += &format!(" ({p})");
    }
    if let Some(p) = &l.pack_text {
        s += &format!(", {p}");
    }
    s
}

/// The shopping list as Markdown: a heading for each shop, a check box
/// line for each item with its link, and the totals. Names of shops and
/// products are plain text.
pub fn shopping_list_markdown(list: &ShoppingList) -> String {
    let c = md_text(&list.currency);
    let mut out = String::from("# Shopping list\n");
    for g in &list.shops {
        out += &format!("\n## {}\n\n", md_text(&g.shop));
        for l in &g.lines {
            out += &format!(
                "- [ ] {}: {:.2} {c} each, {:.2} {c}",
                md_text(&line_text(l)),
                l.price,
                l.cost
            );
            if let Some(u) = l.link.as_deref().and_then(md_link) {
                out += &format!(" [link]({u})");
            }
            out += "\n";
        }
        out += &format!("\nTotal at {}: {:.2} {c}\n", md_text(&g.shop), g.total);
    }
    out += &format!("\nTotal: {:.2} {c}\n", list.total);
    if !list.missing.is_empty() {
        out += &format!(
            "\nNo price: {}. The total does not include them.\n",
            list.missing
                .iter()
                .map(|m| md_text(m))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    out
}

/// The shopping list as drawing pages (A4 portrait, 1:1, sizes in mm), on
/// the layers `text` and `lines`. A new page starts when a page is full.
pub fn shopping_list_pages(list: &ShoppingList) -> Vec<Value> {
    const TOP: f64 = 280.0;
    const BOTTOM: f64 = 20.0;
    let mut pages: Vec<Vec<Value>> = vec![Vec::new()];
    let mut y = TOP;
    let put = |pages: &mut Vec<Vec<Value>>, y: &mut f64, size: f64, x: f64, t: String| {
        if *y < BOTTOM {
            pages.push(Vec::new());
            *y = TOP;
        }
        pages.last_mut().expect("a page").push(json!({
            "d": "text", "layer": "text", "at": [x, *y], "size": size, "text": t, "align": "l" }));
        *y -= size * 1.6;
    };
    let c = list.currency.clone();
    put(&mut pages, &mut y, 6.0, 15.0, "Shopping list".into());
    for g in &list.shops {
        y -= 3.0;
        put(&mut pages, &mut y, 4.5, 15.0, g.shop.clone());
        pages.last_mut().expect("a page").push(json!({
            "d": "path", "layer": "lines", "closed": false, "points": [[15.0, y + 5.0], [195.0, y + 5.0]], "bulges": [0, 0] }));
        for l in &g.lines {
            put(
                &mut pages,
                &mut y,
                3.2,
                18.0,
                format!(
                    "{}: {:.2} {c} each, {:.2} {c}",
                    line_text(l),
                    l.price,
                    l.cost
                ),
            );
            if let Some(u) = &l.link {
                put(&mut pages, &mut y, 2.4, 22.0, u.clone());
            }
        }
        put(
            &mut pages,
            &mut y,
            3.2,
            18.0,
            format!("Total: {:.2} {c}", g.total),
        );
    }
    y -= 3.0;
    put(
        &mut pages,
        &mut y,
        4.0,
        15.0,
        format!("Total: {:.2} {c}", list.total),
    );
    if !list.missing.is_empty() {
        put(
            &mut pages,
            &mut y,
            3.2,
            15.0,
            format!("No price: {}", list.missing.join(", ")),
        );
    }
    pages
        .into_iter()
        .map(|items| json!({ "size": [210.0, 297.0], "unit": "mm", "scale": 1.0, "layers": ["text", "lines"], "items": items }))
        .collect()
}
