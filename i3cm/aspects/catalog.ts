import { aspect } from "@i3cm/lib";

/** All articles. */
export const articles = aspect("articles", {
  entry: { type: "catalog:Article" },
  icons: { "catalog:Article": "article.svg" },
  nodes: {
    "catalog:Article": {
      attributes: {
        name: "name", number: "number", unit: "unit", unitCode: "unitCode", taxClass: "taxClass", taxReason: "taxReason",
        active: "active", variantOf: "variantOf.name", features: "features", description: "description",
      },
      tabs: { variants: { path: "variants", columns: { name: "name", features: "features", number: "number", active: "active" } } },
    },
  },
});

/** What is sold, with prices and the items of sets. */
export const products = aspect("products", {
  entry: { type: "catalog:Product" },
  icons: { "catalog:Product": "product.svg" },
  nodes: {
    "catalog:Product": {
      attributes: { name: "name", features: "features", number: "number", unit: "unit", taxClass: "taxClass", active: "active" },
      tabs: {
        prices: { path: "prices", columns: { amount: "amount", includesTax: "includesTax", validFrom: "validFrom", priceList: "priceList.name" } },
        setItems: { path: "setItems", columns: { article: "article.name", quantity: "quantity" } },
      },
    },
  },
});

/** What is bought, stocked or built in, with its sources of supply. */
export const parts = aspect("parts", {
  entry: { type: "catalog:Part" },
  icons: { "catalog:Part": "part.svg" },
  nodes: {
    "catalog:Part": {
      attributes: { name: "name", features: "features", number: "number", unit: "unit", stocked: "stocked", active: "active" },
      tabs: { sources: { path: "sources", columns: { supplier: "supplier.name", supplierNumber: "supplierNumber", price: "price", preferred: "preferred" } } },
    },
  },
});

/** Articles sold as subscriptions. */
export const subscriptions = aspect("subscriptions", {
  entry: { type: "catalog:Subscription", groupBy: ["intervalUnit"] },
  icons: { "catalog:Subscription": "subscription.svg" },
  nodes: {
    "catalog:Subscription": {
      attributes: { name: "name", interval: "interval", intervalUnit: "intervalUnit", termMonths: "termMonths", notice: "notice", noticeUnit: "noticeUnit" },
      tabs: { prices: { path: "prices", columns: { amount: "amount", validFrom: "validFrom" } } },
    },
  },
});

/** Price lists with their prices. */
export const priceLists = aspect("priceLists", {
  entry: { type: "catalog:PriceList" },
  icons: { "catalog:PriceList": "price-list.svg" },
  nodes: {
    "catalog:PriceList": {
      attributes: { name: "name" },
      tabs: { prices: { path: "listPrices", columns: { article: "product.name", amount: "amount", validFrom: "validFrom" } } },
    },
  },
});

/** Sources of supply. */
export const sources = aspect("sources", {
  entry: { type: "catalog:Source" },
  icons: { "catalog:Source": "source.svg" },
  nodes: {
    "catalog:Source": {
      attributes: {
        article: "article.name", supplier: "supplier.name", supplierNumber: "supplierNumber", orderUnit: "orderUnit",
        unitsPerOrderUnit: "unitsPerOrderUnit", price: "price", minQuantity: "minQuantity", leadDays: "leadDays", preferred: "preferred",
      },
    },
  },
});
