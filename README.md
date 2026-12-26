# i3cm-catalog

The article catalogue for i3cm: everything a business supplies or is supplied with.
Articles with their base unit, tax class, sales prices, sources of supply and subscription
rules, as the common reference for modules such as invoicing, contracts, stock and
procurement.

Pre-release for kernel 0.13.0-beta.1 or later; types and operations may still change before 0.1.0.

## Types

| Type | What it is |
|---|---|
| `catalog:Article` | a kind of thing or service: name, base unit, tax class; a variant names its base article |
| `catalog:Product` | attached to an article that is sold |
| `catalog:Part` | attached to an article that is bought, kept in stock or part of a set |
| `catalog:Subscription` | attached to a product: interval, term and notice |
| `catalog:Price` | part of a product: a sales price from a day on, normal or in a price list, with or without tax |
| `catalog:PriceList` | a named list of prices, e.g. for members |
| `catalog:SetItem` | part of a product that is a set: which part it holds and how much |
| `catalog:Source` | where a part can be bought: supplier, their number, purchase price, order unit |

An article can be product and part at once, such as a toner that is also resold. It has no quantity in
stock, no tax rate and no ledger account: those belong to the modules for stock and accounting, which
can attach types of their own to it.

A variant is an article of its own. It takes from its base article what it leaves empty: description,
tax class with its reason, `stocked`, prices, and the subscription rules as a whole. What tells it from
its siblings stands in `features`, one line each, such as `size: L`.

## Operations

Both only read and run with the rights of the caller. Other modules call them with `call-data`.

- `catalog:articleData` `{article}`: the article with everything a variant takes from its base
  article, whether it is product and part, its subscription rules and the items of a set.
- `catalog:priceOf` `{article, date, priceList?}`: the sales price of one base unit on that day. The
  price that began last holds. The article's own price in the list goes before its own normal price; a
  variant without either uses those of its base article. A set has a price of its own. If it names a tax
  class, it is taxed as one thing. If not, `items` splits its price over the parts in proportion to
  their own prices, so that each share can be taxed by its class; the price and its shares are then
  given in hundredths (19.995 as 20.00).

## Checks

At the end of every order the module refuses, among others: variants of variants, a variant in another
unit than its base article, a set that is also a part, an article with variants in a set or as a set,
negative prices, two prices of one list that begin on the same day, a second preferred source of a part,
and a feature that is not written as `name: value`.

What something else still names cannot be deleted, such as a price list with prices, an article with
variants, sources or a place in a set, or a supplier with sources: the kernel answers
`object.referenced`, and `integrity.violated` where only the type is to be taken off. Switch an article
off with `active` instead.

A clone of an article (`{"op": "clone"}`) takes its prices and set items along, but not its number, its
variants or its sources. The checks above hold for clones too. A clone names its original
(`clonedFrom`), which therefore cannot be deleted while the clone exists.

Known limits: a price whose price list the caller cannot read counts as a normal price, and a variant
whose base article the caller cannot read shows only its own values, so keep them where they are read
together. An article that is hidden cannot be changed until it is shown again.
References of frozen objects do not stop a delete: if the price list of a frozen product is deleted, its
price there counts as a normal price.

## Profiles

| Profile | May |
|---|---|
| `catalog:reader` | read articles, sales prices and price lists |
| `catalog:editor` | also change them |
| `catalog:source-reader` | also read sources of supply with their purchase prices, and all companies |
| `catalog:buyer` | also change the sources of supply |

## Layout

- `i3cm/`: module manifest, types, aspects, texts (`de`, `en`), icons
- `ops/logic`: checks and price lookup, free of host bindings, with tests
- `ops/component`: the WebAssembly component

## License

Apache License 2.0, see [LICENSE](LICENSE).
