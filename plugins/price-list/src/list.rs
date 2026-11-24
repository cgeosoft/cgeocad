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

/// A text that fits in `width` paper mm at `size`, with "..." at the end
/// when it is cut. The width of a letter is taken as 0.6 of the size.
fn fit(text: &str, size: f64, width: f64) -> String {
    let max = (width / (0.6 * size)).floor().max(4.0) as usize;
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut t: String = text.chars().take(max - 3).collect();
    t += "...";
    t
}

/// The pages of the shopping list while they are made.
struct Pages {
    pages: Vec<Vec<Value>>,
    y: f64,
}

/// The paper of the shopping list: A4 portrait, in mm.
const PAPER: [f64; 2] = [210.0, 297.0];
const LEFT: f64 = 15.0;
const RIGHT: f64 = 195.0;
const TOP: f64 = 280.0;
const BOTTOM: f64 = 20.0;

impl Pages {
    /// Makes room for a line of `size`: a new page when the page is full.
    fn line(&mut self, size: f64) -> f64 {
        if self.y - size < BOTTOM {
            self.pages.push(Vec::new());
            self.y = TOP;
        }
        let y = self.y;
        self.y -= size * 1.6;
        y
    }

    fn text(&mut self, at: [f64; 2], size: f64, t: &str, align: &str) {
        self.pages.last_mut().expect("a page").push(json!({
            "d": "text", "layer": "text", "at": at, "size": size, "text": t, "align": align }));
    }

    fn rule(&mut self, y: f64) {
        self.pages.last_mut().expect("a page").push(json!({
            "d": "path", "layer": "lines", "closed": false, "points": [[LEFT, y], [RIGHT, y]], "bulges": [0, 0] }));
    }
}

/// The shopping list as drawing pages: A4 portrait at 1:1, y up, sizes in
/// mm, on the layers `text` and `lines`. One block for each shop with a
/// line for each item (packs, name, product and pack at the left, the price
/// of one pack and the cost at the right, the link below), then the totals.
/// Long texts are cut to fit the paper. A new page starts when a page is
/// full.
pub fn shopping_list_pages(list: &ShoppingList) -> Vec<Value> {
    let mut p = Pages {
        pages: vec![Vec::new()],
        y: TOP,
    };
    let c = list.currency.clone();
    let y = p.line(6.0);
    p.text([LEFT, y], 6.0, "Shopping list", "l");
    for g in &list.shops {
        p.y -= 3.0;
        let y = p.line(4.5);
        p.text([LEFT, y], 4.5, &fit(&g.shop, 4.5, 110.0), "l");
        p.text([RIGHT - 30.0, y], 3.0, "Each", "r");
        p.text([RIGHT, y], 3.0, "Cost", "r");
        p.rule(y - 1.5);
        for l in &g.lines {
            let y = p.line(3.2);
            p.text([LEFT + 3.0, y], 3.2, &fit(&line_text(l), 3.2, 125.0), "l");
            p.text([RIGHT - 30.0, y], 3.2, &format!("{:.2} {c}", l.price), "r");
            p.text([RIGHT, y], 3.2, &format!("{:.2} {c}", l.cost), "r");
            if let Some(u) = &l.link {
                let y = p.line(2.4);
                p.text([LEFT + 6.0, y], 2.4, &fit(u, 2.4, RIGHT - LEFT - 6.0), "l");
            }
        }
        let y = p.line(3.2);
        p.text(
            [RIGHT, y],
            3.2,
            &format!("Total at this shop: {:.2} {c}", g.total),
            "r",
        );
    }
    p.y -= 3.0;
    let y = p.line(4.0);
    p.rule(y + 4.0);
    p.text(
        [RIGHT, y],
        4.0,
        &format!("Total: {:.2} {c}", list.total),
        "r",
    );
    if !list.missing.is_empty() {
        let y = p.line(3.2);
        let t = format!("No price: {}", list.missing.join(", "));
        p.text([LEFT, y], 3.2, &fit(&t, 3.2, RIGHT - LEFT), "l");
    }
    if list.shops.is_empty() && list.missing.is_empty() {
        let y = p.line(3.2);
        p.text([LEFT, y], 3.2, "Nothing to buy.", "l");
    }
    p.pages
        .into_iter()
        .map(|items| json!({ "size": PAPER, "unit": "mm", "scale": 1.0, "layers": ["text", "lines"], "items": items }))
        .collect()
}
