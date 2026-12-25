import type { ProfileDef, OperationDef, HookDef, CarrierDef, FilterDef } from "@i3cm/lib";

export const module = { name: "catalog", requires: ["base"], version: "0.1.0-alpha.1", minKernel: "0.13.0-alpha.2" };
/** The room that holds articles, price lists and sources of supply. */
export const rooms: string[] = ["catalog"];
export const profiles: ProfileDef[] = [
  /** Sees articles with their sales prices, not where they are bought and for how much. */
  { name: "reader", assign: "person", rights: [
    { sign: "+", art: ["read"], types: ["catalog:Article", "catalog:Product", "catalog:Part", "catalog:Subscription", "catalog:SetItem", "catalog:Price", "catalog:PriceList"], room: "catalog" } ] },
  /** Maintains articles, sales prices and price lists. */
  { name: "editor", assign: "person", includes: ["catalog:reader"], rights: [
    { sign: "+", art: ["write", "create", "delete"], types: ["catalog:Article", "catalog:Product", "catalog:Part", "catalog:Subscription", "catalog:SetItem", "catalog:Price", "catalog:PriceList"], room: "catalog" } ] },
  /** Sees the sources of supply with their purchase prices, e.g. who approves orders. */
  { name: "source-reader", assign: "person", includes: ["catalog:reader"], rights: [
    { sign: "+", art: ["read"], types: ["catalog:Source"], room: "catalog" },
    { sign: "+", art: ["read"], types: ["base:Company"], room: "root" } ] },
  /** Maintains the sources of supply. */
  { name: "buyer", assign: "person", includes: ["catalog:source-reader"], rights: [
    { sign: "+", art: ["write", "create", "delete"], types: ["catalog:Source"], room: "catalog" } ] },
  /** Only for the module's account: reads what the checks at the end of an order compare. */
  { name: "system", assign: "account", rights: [
    { sign: "+", art: ["read"], types: ["catalog:Article", "catalog:Product", "catalog:Part", "catalog:Subscription", "catalog:SetItem", "catalog:Price", "catalog:PriceList", "catalog:Source"], room: "root" } ] },
];
export const carriers: CarrierDef[] = [ { name: "system", profiles: ["system"] } ];
export const filters: Record<string, FilterDef> = {
  /** Articles that can still be chosen: a variant only while its base article can. */
  active: { type: "catalog:Article", where: "active = true and (variantOf.empty() or variantOf.active = true)" },
};
/**
 * Code in ops/. `articleData` gives an article as others use it, with the values a variant takes from
 * its base article; `priceOf` gives the sales price of a product on a day. Both only read, with the
 * caller's rights.
 */
export const operations: OperationDef[] = [
  { name: "articleData", dataSource: true },
  { name: "priceOf", dataSource: true },
  { name: "checkArticles", hookOnly: true },
  { name: "checkVariant", hookOnly: true, impersonates: ["system"] },
  { name: "checkSources", hookOnly: true },
  { name: "keepInUse", hookOnly: true, impersonates: ["system"] },
];
/**
 * The checks at the end of an order see its end state, as the module's account; a change of a price
 * or a set item reaches the product as `part`. They do not listen to links: an invoice that names
 * an article must not have the article checked. Links to a base article are checked on their own, also
 * on the end state. Every check reads as the module's account, so that what the caller cannot see counts.
 * `keepInUse` refuses to delete a price list with prices (they would turn into normal prices) and an
 * article with variants, because the kernel ends optional references when their target is deleted.
 */
export const hooks: HookDef[] = [
  { type: "catalog:Article", phase: "transaction", on: ["create", "update", "attach", "detach"], op: "checkArticles" },
  { type: "catalog:Product", phase: "transaction", on: ["part"], op: "checkArticles" },
  { type: "catalog:Article", on: "link", end: "variantOf", phase: "commit", op: "checkVariant" },
  { type: "catalog:Source", phase: "transaction", on: ["create", "update", "attach", "link"], op: "checkSources" },
  { type: "catalog:Article", on: "delete", phase: "before", op: "keepInUse" },
  { type: "catalog:PriceList", on: "delete", phase: "before", op: "keepInUse" },
];
