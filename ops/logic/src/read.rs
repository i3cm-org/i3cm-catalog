//! Reading an article as others use it: `articleData` and `priceOf`.

use crate::decimal::{Dec, cents_text, split};
use crate::{
    ARTICLE, Cached, Host, PART, PRICE, PRICE_LIST, PRODUCT, SET_ITEM, SUBSCRIPTION, attr, end_of,
    error, first, part, text,
};
use serde_json::{Value, json};

/// An article with its base article, if it is a variant.
struct Article {
    id: String,
    view: Value,
    base: Option<(String, Value)>,
}

impl Article {
    fn read(host: &dyn Host, id: &str) -> Result<Article, String> {
        let view = host.get(id)?;
        if part(&view, ARTICLE).is_none() {
            return Err(error(
                "catalog.not_an_article",
                404,
                "the object is not an article",
                "Pass the id of a catalog:Article.",
                json!({ "id": id }),
            ));
        }
        let base = match first(host, &view, id, "variantOf")? {
            Some(b) => {
                let v = host.get(&b)?;
                Some((b, v))
            }
            None => None,
        };
        Ok(Article {
            id: id.into(),
            view,
            base,
        })
    }

    /// The article itself, then its base article.
    fn chain(&self) -> impl Iterator<Item = (&str, &Value)> {
        std::iter::once((self.id.as_str(), &self.view))
            .chain(self.base.iter().map(|(id, v)| (id.as_str(), v)))
    }

    /// An attribute, taken from the base article where the variant leaves it empty.
    fn value(&self, name: &str) -> Value {
        self.chain()
            .find_map(|(_, v)| attr(v, ARTICLE, name))
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// Tax class and reason, both from the article that names the class.
    fn tax(&self) -> (Value, Value) {
        self.chain()
            .find(|(_, v)| attr(v, ARTICLE, "taxClass").is_some())
            .map_or((Value::Null, Value::Null), |(_, v)| {
                (
                    json!(attr(v, ARTICLE, "taxClass")),
                    json!(attr(v, ARTICLE, "taxReason")),
                )
            })
    }
}

fn required<'a>(params: &'a Value, key: &str) -> Result<&'a str, String> {
    params[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            error(
                "catalog.parameter_missing",
                400,
                "a parameter is missing",
                "articleData takes article; priceOf takes article, date (YYYY-MM-DD) and optionally priceList.",
                json!({ "parameter": key }),
            )
        })
}

/// Whether the text is a day of the calendar, written YYYY-MM-DD.
fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    let shape = b.len() == 10
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        });
    if !shape {
        return false;
    }
    let number = |r: std::ops::Range<usize>| s[r].parse::<u32>().unwrap_or(0);
    let (y, m, d) = (number(0..4), number(5..7), number(8..10));
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    (1..=days).contains(&d)
}

/// `{article}`: the article with the values a variant takes from its base article, its subscription
/// rules (as a whole) and the items of a set. A variant is active only while its base article is.
pub fn article_data(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let host = &Cached::new(host);
    let a = Article::read(host, required(params, "article")?)?;
    let subscription = a
        .chain()
        .find_map(|(_, v)| part(v, SUBSCRIPTION))
        .map_or(Value::Null, |s| json!(s));
    let items: Vec<Value> = set_items(host, &a)?
        .into_iter()
        .map(|(article, quantity)| json!({ "article": article, "quantity": quantity }))
        .collect();
    let is_part = part(&a.view, PART).is_some();
    let stocked = a
        .chain()
        .find_map(|(_, v)| attr(v, PART, "stocked")?.as_bool())
        .unwrap_or(false);
    let active = a
        .chain()
        .all(|(_, v)| attr(v, ARTICLE, "active") == Some(&json!(true)));
    let (tax_class, tax_reason) = a.tax();
    Ok(json!({
        "article": a.id,
        "variantOf": a.base.as_ref().map(|(id, _)| id),
        "product": part(&a.view, PRODUCT).is_some(),
        "part": is_part,
        "name": a.value("name"),
        "number": attr(&a.view, ARTICLE, "number"),
        "description": a.value("description"),
        "unit": a.value("unit"),
        "unitCode": a.value("unitCode"),
        "taxClass": tax_class,
        "taxReason": tax_reason,
        "stocked": is_part && stocked,
        "active": active,
        "features": attr(&a.view, ARTICLE, "features"),
        "subscription": subscription,
        "setItems": items,
    }))
}

/// Article and quantity of each item of a set, none for other articles.
fn set_items(host: &dyn Host, a: &Article) -> Result<Vec<(String, String)>, String> {
    let mut out = vec![];
    for id in end_of(host, &a.view, &a.id, "setItems")? {
        let item = host.get(&id)?;
        // both are required: what is missing cannot be read by the caller
        let (Some(article), Some(quantity)) = (
            first(host, &item, &id, "article")?,
            text(&item, SET_ITEM, "quantity"),
        ) else {
            return Err(error(
                "catalog.item_not_readable",
                409,
                "an item of the set cannot be read",
                "Read the set with rights on all articles in it.",
                json!({ "article": a.id, "setItem": id }),
            ));
        };
        out.push((article, quantity.to_string()));
    }
    Ok(out)
}

/// A price as found: the object, the article it hangs at and its values.
struct Found {
    id: String,
    article: String,
    amount: Dec,
    /// The amount as stored; prices of one unit may have more than two digits.
    raw: String,
    currency: String,
    includes_tax: bool,
    list: Option<String>,
}

/// The prices of one article that have begun on `date`, the latest first.
fn begun(host: &dyn Host, id: &str, view: &Value, date: &str) -> Result<Vec<Found>, String> {
    let mut out: Vec<(String, Found)> = vec![];
    for price in end_of(host, view, id, "prices")? {
        let v = host.get(&price)?;
        let from = text(&v, PRICE, "validFrom").unwrap_or("").to_string();
        if from.as_str() > date {
            continue;
        }
        let money = attr(&v, PRICE, "amount").cloned().unwrap_or(Value::Null);
        let raw = money["amount"].as_str().unwrap_or("").to_string();
        let Some(amount) = Dec::parse(&raw) else {
            return Err(error(
                "catalog.bad_amount",
                409,
                "a price cannot be read as an amount",
                "Write the amount again, with at most twelve digits before and six after the point.",
                json!({ "price": price }),
            ));
        };
        let list = first(host, &v, &price, "priceList")?;
        out.push((
            from,
            Found {
                id: price,
                article: id.into(),
                amount,
                raw,
                currency: money["currency"].as_str().unwrap_or("").into(),
                includes_tax: attr(&v, PRICE, "includesTax")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                list,
            },
        ));
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(out.into_iter().map(|(_, f)| f).collect())
}

/// The article's own price, in the list, else the normal one; only when it has neither, that of its
/// base article in the same way. A variant with a price of its own never falls back to a list price
/// of its base article.
fn find_price(
    host: &dyn Host,
    a: &Article,
    date: &str,
    list: Option<&str>,
) -> Result<Option<Found>, String> {
    for (id, view) in a.chain() {
        let mut prices = begun(host, id, view, date)?;
        let at = list
            .and_then(|l| prices.iter().position(|p| p.list.as_deref() == Some(l)))
            .or_else(|| prices.iter().position(|p| p.list.is_none()));
        if let Some(i) = at {
            return Ok(Some(prices.swap_remove(i)));
        }
    }
    Ok(None)
}

fn no_price(article: &str, date: &str) -> String {
    error(
        "catalog.no_price",
        404,
        "the article has no price on this day",
        "Add a catalog:Price that begins on or before the day.",
        json!({ "article": article, "date": date }),
    )
}

/// `{article, date, priceList?}`: the price of one base unit of a product on that day. A set that
/// names no tax class is taxed by its items: `items` then splits its price over them, in proportion
/// to their own prices.
pub fn price_of(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let host = &Cached::new(host);
    let id = required(params, "article")?;
    let date = required(params, "date")?;
    if !is_date(date) {
        return Err(error(
            "catalog.bad_date",
            400,
            "date is not a day",
            "Write it as YYYY-MM-DD.",
            json!({ "date": date }),
        ));
    }
    let list = params["priceList"].as_str().filter(|s| !s.is_empty());
    if let Some(l) = list
        && part(&host.get(l)?, PRICE_LIST).is_none()
    {
        return Err(error(
            "catalog.not_a_price_list",
            404,
            "the object is not a price list",
            "Pass the id of a catalog:PriceList, or none for the normal price.",
            json!({ "id": l }),
        ));
    }
    let a = Article::read(host, id)?;
    if part(&a.view, PRODUCT).is_none() {
        return Err(error(
            "catalog.not_a_product",
            409,
            "the article is not sold",
            "Attach catalog:Product to the article to give it a price.",
            json!({ "article": id }),
        ));
    }
    let f = find_price(host, &a, date, list)?.ok_or_else(|| no_price(id, date))?;
    let (tax_class, tax_reason) = a.tax();
    let mut out = json!({
        "article": a.id,
        "date": date,
        "unit": a.value("unit"),
        "taxClass": tax_class,
        "taxReason": tax_reason,
        "price": { "amount": f.raw, "currency": f.currency },
        "includesTax": f.includes_tax,
        "origin": { "price": f.id, "article": f.article, "priceList": f.list },
    });
    let items = set_items(host, &a)?;
    if tax_class.is_null() && !items.is_empty() {
        out["items"] = shares(host, &a.id, &f, items, date, list)?;
        // the shares are in hundredths and add up to this
        out["price"]["amount"] = json!(cents_text(f.amount.cents()));
    }
    Ok(out)
}

/// The price of a set split over its items, each with its tax class.
fn shares(
    host: &dyn Host,
    set: &str,
    price: &Found,
    items: Vec<(String, String)>,
    date: &str,
    list: Option<&str>,
) -> Result<Value, String> {
    let refuse = |item: Option<&str>| {
        error(
            "catalog.set_not_divisible",
            409,
            "the price of the set cannot be split over its items",
            "Name a tax class for the set, or give every item a price of the same kind (currency, with or without tax), at least one above zero.",
            json!({ "article": set, "item": item }),
        )
    };
    let mut out = vec![];
    let mut weights = vec![];
    for (id, quantity) in items {
        let item = Article::read(host, &id)?;
        let own = find_price(host, &item, date, list)?.ok_or_else(|| refuse(Some(&id)))?;
        let q = Dec::parse(&quantity).ok_or_else(|| refuse(Some(&id)))?;
        if own.currency != price.currency || own.includes_tax != price.includes_tax {
            return Err(refuse(Some(&id)));
        }
        weights.push(own.amount.times(q));
        let (tax_class, tax_reason) = item.tax();
        out.push(json!({ "article": id, "quantity": quantity, "taxClass": tax_class, "taxReason": tax_reason }));
    }
    let parts = split(price.amount.cents(), &weights).ok_or_else(|| refuse(None))?;
    for (share, c) in out.iter_mut().zip(parts) {
        share["amount"] = json!({ "amount": cents_text(c), "currency": price.currency });
    }
    Ok(json!(out))
}
