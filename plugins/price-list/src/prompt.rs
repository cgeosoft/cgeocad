//! The text of the MCP prompt `fill_prices`.

/// The name of the MCP prompt.
pub const FILL_PRICES_NAME: &str = "fill_prices";

/// The instruction text of the MCP prompt `fill_prices` for an AI agent.
pub const FILL_PRICES: &str = "\
Fill the missing prices of the CgeoCAD price list.

1. Call get_price_items with the filter \"missing\" (or \"old\" when the user \
asks for new prices). Each item has a key, a description, a size, the needed \
amount, a unit and the currency of the price book. The result also has the \
preferred shops of the user.
2. Look for each item at the preferred shops. When the user names a shop or a \
town in the request, use them first.
3. Use only real products that you find on a page of the shop now. Do not \
guess a price. Do not make up a product, a link or a shop. Do not use a price \
of a different product.
4. Send one offer for each item: the best match at one shop. Each offer needs \
the item key, the price of one pack, the currency, the pack amount in the unit \
of the item, that unit, the shop name, the date of today (YYYY-MM-DD) and the \
product name of the shop. Add the link to the product page.
5. Give the pack amount in the unit of the item. Example: a sheet of \
250 x 125 cm for an item in m2 has a pack amount of 3.125. Give the price in \
the currency of the price book. If CgeoCAD refuses an offer, read the error \
text, repair the offer and send it again.
6. Send the offers with propose_prices. The offers are proposals: the user \
accepts them in CgeoCAD.
7. At the end, tell the user which items you did not find, and why.";
