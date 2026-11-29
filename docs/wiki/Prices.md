# Prices

The plugin **Price list** gives the prices of the parts to buy, the totals and a shopping list. You set the prices. An AI assistant can find prices for you and propose them. See [Plugins](Plugins) for how a model includes a plugin.

CgeoCAD sends no price data and no parts list to a shop. CgeoCAD has no shop client. An AI assistant that you connect with MCP gets the parts list when it asks for it. See [Privacy](Privacy).

## Let an AI assistant find the prices

This is the fastest way.

1. Connect an AI assistant. See [AI assistant](AI-assistant).
2. Open the model, and include the price list (the notice in the **Parameters** tab).
3. Ask the assistant, for example: "Find the prices of the missing items at my local hardware store."
4. The assistant reads the items with the tool `get_price_items`, finds real products with its own tools, and sends them with `propose_prices`. The MCP prompt `fill_prices` gives the assistant the rules.
5. The **Prices** tab shows each proposal next to the present price: shop, product, pack and date.
6. Click **Accept all**, or click an item and click **Accept** or **Reject**. **Accept all** is off while no item has a proposal that you can accept.

A proposal never replaces a price that you typed or locked. A proposal with a different unit or currency is refused with the reason, so that the assistant can repair it. A price that changes by more than 3 times gets a mark.

## The Prices tab

- **Totals**: **Net** is the amount times the unit price. **Buy** is the cost of whole packs, sheets and beams. **No price** is the number of rows without a price: they do not count as 0, and the totals do not include them.
- **Items**: each item with its needed amount and its state:

| State | Meaning |
|---|---|
| set | The item has a price |
| proposed | A proposal waits for you |
| old | The price is older than 30 days (**Old after** in the settings) |
| missing | The item has no price |

- The panel shows the first columns of the table. **Show full table** opens a window with all columns: the price, the shop, the date and the proposal. See [Plugins](Plugins#the-tables-of-a-plugin-tab).
- Click an item to see its offers and proposals. **Lock the chosen offer** keeps the price when an assistant proposes another one.
- To set a price yourself, type the shop in **Shop** and the price for one unit in **Price per …**, for example `0,12`, and click **Set price**. **Paste price** reads a price that you copied, for example "29,49 €". The price gets the date of today.
- **Export CSV**, **Export Markdown** and **Shopping list** (PDF or Markdown, by shop).
- **Undo** writes back the price book as it was before the last change. CgeoCAD keeps only this one step.

## The price books

The prices are in two files:

- The user book: `prices.yml` in the settings folder of CgeoCAD. It holds the prices for all your models.
- The project book: `prices.yml` next to the model. When it exists, its prices win, and the changes go to it.

You can edit both files in a text editor.

## Command line

```bash
cgeocad parts-list rack.scad --mode net    # amount times unit price
cgeocad parts-list rack.scad --mode buy    # whole packs
```

Each row shows its state and its price. The last line gives the total and the number of rows without a price. See [Command line](Command-line).
