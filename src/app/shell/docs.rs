//! The links from the window to the documentation, the wiki of the
//! repository. Help > Documentation opens the first page. A click on the
//! info icon of a card opens the page of that card.

/// The address of the wiki.
pub(crate) const WIKI: &str = "https://github.com/cgeosoft/cgeocad/wiki";

/// The wiki page of each card of the app that has an info icon, by the
/// title of the card: the name of the page, with the anchor of a heading.
const PAGES: [(&str, &str); 16] = [
    ("Objects", "Projects#the-project-tab"),
    ("Object", "Projects#the-project-tab"),
    ("Parts list", "Parts-list#the-parts-list"),
    ("Checks", "Parts-list#checks"),
    ("Part", "Parts#select-a-part"),
    ("Parts", "Parts#the-parts-card"),
    ("Explode", "Parts#explode"),
    ("Plate", "Optimize#plate"),
    ("Orientation", "Optimize#orientation"),
    ("Check", "Optimize#check"),
    ("Layers", "Optimize#layers"),
    ("Printer", "Optimize#printer"),
    ("Print settings", "Optimize#print-settings"),
    ("Material", "Render#material"),
    ("Quality", "Render#quality"),
    ("Unit", "Units"),
];

/// The wiki page of the card with the title `card`. The card of a unit
/// has the id of the unit in its title (`Unit shelf`). `None` for a card
/// without a page.
pub(crate) fn page_of(card: &str) -> Option<&'static str> {
    let title = if card.starts_with("Unit ") {
        "Unit"
    } else {
        card
    };
    (PAGES.iter().find(|(t, _)| *t == title)).map(|(_, page)| *page)
}

/// The address of the wiki page `page` (`Parts#explode`).
pub(crate) fn url(page: &str) -> String {
    format!("{WIKI}/{page}")
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/docs.rs"]
mod tests;
