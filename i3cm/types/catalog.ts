import { ns, partOf, requires, requiresAll, indexed, searchable, unique, defaultView, iconWeight, Ref, Enum, LocalDate, Money, Decimal, Int, Text, Struct } from "@i3cm/lib";
import { Company } from "@i3cm/base";

/**
 * A kind of thing or service the business supplies or is supplied with: a toner, an hour of
 * consulting, a family membership. It has no quantity in stock. What it is used for says the type
 * attached to it: `Product` for what is sold, `Part` for what is bought, stocked or built in; a toner
 * that is also resold carries both. An article that is no longer used is switched off with
 * `active`, not deleted.
 *
 * A variant is an article of its own that names its base article (`variantOf`, one level) and
 * carries its own `Product` and `Part`. Values it leaves empty it takes from the base article:
 * description, tax class with its reason, `stocked`, prices and subscription rules.
 */
@ns("catalog") @defaultView({ icon: "article.svg", views: ["catalog:articles"] }) @iconWeight(50)
export class Article {
  @indexed @searchable name!: string;
  /** The business's own article number. */
  @unique @indexed @searchable number?: string;
  description?: Text<"MD">;
  /** The base unit: prices, set quantities and stock count in it, e.g. "piece" or "hour". */
  unit!: string;
  /** Code of the unit for electronic invoices (UN/ECE Recommendation 20), e.g. "HUR". */
  unitCode?: string;
  /** What kind of tax applies when it is sold. The rate on a given day belongs to accounting. */
  @indexed taxClass?: Enum<"standard" | "reduced" | "none">;
  /** Why no tax applies, only with the tax class `none`: exempt by law, or outside the scope of the
   *  tax, such as a membership fee. */
  taxReason?: Enum<"exempt" | "outside">;
  @indexed active!: boolean;
  variantOf?: Ref<Article, "variants">;
  /** What tells a variant from its siblings, e.g. size: L. */
  features?: Struct<{ name: string; value: string }>[];
}

/** Attached to an article that is sold: it can have sales prices and subscription rules. A set is a
 *  product with items and a price of its own. */
@ns("catalog") @requires(Article) @defaultView({ icon: "product.svg", views: ["catalog:products"] }) @iconWeight(20)
export class Product {}

/** Attached to an article that is bought, kept in stock or part of a product, also office supplies
 *  and services from others. Never attached to a set. */
@ns("catalog") @requires(Article) @defaultView({ icon: "part.svg", views: ["catalog:parts"] }) @iconWeight(15)
export class Part {
  /** Whether a stock module keeps quantities of it. */
  @indexed stocked?: boolean;
}

/** The rules of a product sold as a subscription. The single subscription is a contract elsewhere. */
@ns("catalog") @requiresAll(Article, Product) @defaultView({ icon: "subscription.svg", views: ["catalog:subscriptions"] }) @iconWeight(10)
export class Subscription {
  /** Billed every `interval` units of `intervalUnit`; the price is for one such interval. */
  interval!: Int;
  @indexed intervalUnit!: Enum<"month" | "year">;
  /** Shortest term in months. */
  termMonths?: Int;
  /** Notice before the end of the term; both or neither. */
  notice?: Int;
  noticeUnit?: Enum<"day" | "month">;
}

/** One line of a set: which part it holds and how much of it. */
@ns("catalog") @defaultView({ icon: "set-item.svg" }) @iconWeight(10)
export class SetItem {
  @partOf set!: Ref<Product, "setItems">;
  article!: Ref<Part, "inSets">;
  /** In the base unit of the part. */
  quantity!: Decimal<12, 3>;
}

/** A named list of sales prices, e.g. for members. Prices without a list are the normal ones. */
@ns("catalog") @defaultView({ icon: "price-list.svg", views: ["catalog:priceLists"] }) @iconWeight(40)
export class PriceList {
  @unique @indexed @searchable name!: string;
}

/** A sales price for one base unit (for a subscription: one interval), from a day on. */
@ns("catalog") @defaultView({ icon: "price.svg" }) @iconWeight(10)
export class Price {
  @partOf product!: Ref<Product, "prices">;
  amount!: Money;
  /** Whether the amount includes value added tax. */
  includesTax!: boolean;
  /** First day it holds; without one it holds from the start. It ends when a later one begins. */
  @indexed validFrom?: LocalDate;
  priceList?: Ref<PriceList, "listPrices">;
}

/**
 * Where an article can be bought. An object of its own, not a part of the article, so that purchase
 * prices can be kept from those who only sell.
 */
@ns("catalog") @defaultView({ icon: "source.svg", views: ["catalog:sources"] }) @iconWeight(40)
export class Source {
  article!: Ref<Part, "sources">;
  supplier!: Ref<Company, "supplies">;
  /** The supplier's article number. */
  @indexed @searchable supplierNumber?: string;
  /** The unit it is ordered in, if not the base unit, e.g. "box". */
  orderUnit?: string;
  /** How many base units one order unit holds. */
  unitsPerOrderUnit?: Decimal<12, 4>;
  /** Current purchase price of one order unit, without tax. */
  price?: Money;
  /** Smallest quantity per order, in order units. */
  minQuantity?: Decimal<12, 3>;
  leadDays?: Int;
  /** At most one per article. */
  preferred?: boolean;
}
