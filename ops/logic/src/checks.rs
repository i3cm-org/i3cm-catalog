//! Checks at the end of an order. They read the end state as the module's account and refuse the
//! whole order; they never write.

use crate::decimal::Dec;
use crate::{
    ARTICLE, Cached, Host, PART, PRICE, PRICE_LIST, SET_ITEM, SOURCE, SUBSCRIPTION, attr, end_of,
    error, first, part, text,
};
use serde_json::{Value, json};
use std::collections::HashSet;

fn refuse(id: &str, description: &str, hint: &str, params: Value) -> Result<(), String> {
    Err(error(id, 409, description, hint, params))
}

/// The ids of the changed objects that still exist.
fn changed(params: &Value) -> impl Iterator<Item = &str> {
    params["changed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["deleted"] != true)
        .filter_map(|c| c["id"].as_str())
}

pub fn check_articles(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let host = &Cached::new(host);
    for id in changed(params) {
        let view = host.get(id)?;
        // detached: no article any more
        if part(&view, ARTICLE).is_none() {
            continue;
        }
        check_values(id, &view)?;
        check_family(host, id, &view)?;
        check_set(host, id, &view)?;
        check_prices(host, id, &view)?;
    }
    Ok(Value::Null)
}

fn check_values(id: &str, view: &Value) -> Result<(), String> {
    for name in ["name", "unit"] {
        if text(view, ARTICLE, name).is_none_or(|s| s.trim().is_empty()) {
            return refuse(
                "catalog.value_blank",
                "an article needs a name and a base unit",
                "Fill in the attribute.",
                json!({ "id": id, "attribute": name }),
            );
        }
    }
    let feature = |f: &Value| {
        f.as_str()
            .and_then(|s| s.split_once(':'))
            .is_some_and(|(name, value)| !name.trim().is_empty() && !value.trim().is_empty())
    };
    if let Some(bad) = attr(view, ARTICLE, "features")
        .and_then(Value::as_array)
        .and_then(|all| all.iter().find(|f| !feature(f)))
    {
        return refuse(
            "catalog.bad_feature",
            "a feature is written as name: value",
            "Write one feature per line, such as \"size: L\".",
            json!({ "id": id, "feature": bad }),
        );
    }
    if attr(view, ARTICLE, "taxReason").is_some() && text(view, ARTICLE, "taxClass") != Some("none")
    {
        return refuse(
            "catalog.tax_reason",
            "a reason for no tax goes only with the tax class none",
            "Set taxClass to none, or take the reason away.",
            json!({ "id": id }),
        );
    }
    if part(view, SUBSCRIPTION).is_none() {
        return Ok(());
    }
    let number = |n: &str| attr(view, SUBSCRIPTION, n).and_then(Value::as_i64);
    let unit = attr(view, SUBSCRIPTION, "noticeUnit").is_some();
    let good = number("interval").is_some_and(|n| n >= 1)
        && number("termMonths").is_none_or(|n| n >= 0)
        && number("notice").is_none_or(|n| n >= 0)
        && number("notice").is_some() == unit;
    if !good {
        return refuse(
            "catalog.bad_subscription",
            "the subscription rules do not fit together",
            "The interval is at least 1, term and notice are not negative, and notice and noticeUnit are given together.",
            json!({ "id": id }),
        );
    }
    Ok(())
}

/// At the end of an order that linked a variant to its base article (`{id}` is the variant). The
/// kernel runs it also for a variant the same order deleted again: neither the module's account nor
/// the caller can read that one, and there is nothing left to check.
pub fn check_variant(host: &dyn Host, caller: &dyn Host, params: &Value) -> Result<Value, String> {
    let host = &Cached::new(host);
    let Some(id) = params["id"].as_str() else {
        return Ok(Value::Null);
    };
    match host.get(id) {
        Ok(view) => check_family(host, id, &view)?,
        Err(_) if caller.get(id).is_err() => {}
        Err(e) => return Err(e),
    }
    Ok(Value::Null)
}

/// One level of variants, all in the base unit of their base article (prices are inherited). A base
/// article with variants is neither a set nor an item of one.
fn check_family(host: &dyn Host, id: &str, view: &Value) -> Result<(), String> {
    let variants = end_of(host, view, id, "variants")?;
    let unit = text(view, ARTICLE, "unit");
    if let Some(base) = first(host, view, id, "variantOf")? {
        let b = host.get(&base)?;
        if base == id || !variants.is_empty() || first(host, &b, &base, "variantOf")?.is_some() {
            return refuse(
                "catalog.variant_nested",
                "a variant cannot have variants of its own",
                "Name the topmost article as variantOf.",
                json!({ "id": id, "variantOf": base }),
            );
        }
        if text(&b, ARTICLE, "unit") != unit {
            return unit_differs(id, &base);
        }
        check_base(host, &base, &b)?;
    }
    if !variants.is_empty() {
        check_base(host, id, view)?;
    }
    for v in &variants {
        if text(&host.get(v)?, ARTICLE, "unit") != unit {
            return unit_differs(v, id);
        }
    }
    Ok(())
}

fn check_base(host: &dyn Host, id: &str, view: &Value) -> Result<(), String> {
    if end_of(host, view, id, "setItems")?.is_empty()
        && end_of(host, view, id, "inSets")?.is_empty()
    {
        return Ok(());
    }
    refuse(
        "catalog.base_in_set",
        "an article with variants is neither a set nor an item of one",
        "Put the variants into the set, or make each variant a set.",
        json!({ "id": id }),
    )
}

fn unit_differs(id: &str, base: &str) -> Result<(), String> {
    refuse(
        "catalog.variant_unit",
        "a variant has the base unit of its base article",
        "Give both the same unit, in one order.",
        json!({ "id": id, "variantOf": base }),
    )
}

/// A set is a product and no part, so it is never stocked and never in another set. It holds each
/// part once, of an article with variants the variant meant.
fn check_set(host: &dyn Host, id: &str, view: &Value) -> Result<(), String> {
    let items = end_of(host, view, id, "setItems")?;
    if items.is_empty() {
        return Ok(());
    }
    if part(view, PART).is_some() {
        return refuse(
            "catalog.set_is_part",
            "a set is not a part: it is not stocked, bought or put into another set",
            "Take catalog:Part from the article, or its items.",
            json!({ "id": id }),
        );
    }
    let mut seen = HashSet::new();
    for item in items {
        let v = host.get(&item)?;
        if text(&v, SET_ITEM, "quantity")
            .and_then(Dec::parse)
            .is_none_or(|q| q <= Dec::ZERO)
        {
            return refuse(
                "catalog.bad_quantity",
                "the quantity of a set item is above zero",
                "Write a positive quantity in the base unit of the part.",
                json!({ "id": id, "setItem": item }),
            );
        }
        let Some(article) = first(host, &v, &item, "article")? else {
            return refuse(
                "catalog.item_not_readable",
                "an item of the set cannot be read, it may be hidden",
                "Show the article again, or take the item out of the set.",
                json!({ "id": id, "setItem": item }),
            );
        };
        if !end_of(host, &host.get(&article)?, &article, "variants")?.is_empty() {
            return refuse(
                "catalog.base_in_set",
                "an article with variants is neither a set nor an item of one",
                "Put the variant meant into the set.",
                json!({ "id": article }),
            );
        }
        if !seen.insert(article.clone()) {
            return refuse(
                "catalog.set_item_twice",
                "an article stands twice in the set",
                "Keep one item and raise its quantity.",
                json!({ "id": id, "article": article }),
            );
        }
    }
    Ok(())
}

/// The amount of a money value, if it is not negative.
fn amount(v: &Value) -> Option<Dec> {
    v["amount"]
        .as_str()
        .and_then(Dec::parse)
        .filter(|d| *d >= Dec::ZERO)
}

fn check_prices(host: &dyn Host, id: &str, view: &Value) -> Result<(), String> {
    let mut seen = HashSet::new();
    for price in end_of(host, view, id, "prices")? {
        let v = host.get(&price)?;
        if attr(&v, PRICE, "amount").and_then(amount).is_none() {
            return bad_price(&price);
        }
        let list = first(host, &v, &price, "priceList")?;
        let from = text(&v, PRICE, "validFrom").map(String::from);
        if !seen.insert((list, from.clone())) {
            return refuse(
                "catalog.price_twice",
                "two prices of one list begin on the same day",
                "Change one of them or let it begin on another day.",
                json!({ "id": id, "price": price, "validFrom": from }),
            );
        }
    }
    Ok(())
}

fn bad_price(id: &str) -> Result<(), String> {
    refuse(
        "catalog.bad_price",
        "a price is zero or more, with at most twelve digits before and six after the point",
        "Write the amount as a number that is not negative.",
        json!({ "id": id }),
    )
}

pub fn check_sources(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let host = &Cached::new(host);
    for id in changed(params) {
        let view = host.get(id)?;
        if part(&view, SOURCE).is_none() {
            continue;
        }
        if attr(&view, SOURCE, "price").is_some_and(|p| amount(p).is_none()) {
            bad_price(id)?;
        }
        let positive = |n: &str| {
            attr(&view, SOURCE, n).is_none_or(|v| {
                v.as_str()
                    .and_then(Dec::parse)
                    .is_some_and(|d| d > Dec::ZERO)
            })
        };
        let lead =
            attr(&view, SOURCE, "leadDays").is_none_or(|v| v.as_i64().is_some_and(|n| n >= 0));
        let unit = text(&view, SOURCE, "orderUnit").is_some_and(|s| !s.trim().is_empty());
        let factor = attr(&view, SOURCE, "unitsPerOrderUnit").is_some();
        if !positive("unitsPerOrderUnit") || !positive("minQuantity") || !lead || unit != factor {
            refuse(
                "catalog.bad_source",
                "the values of the source of supply do not fit together",
                "orderUnit and unitsPerOrderUnit are given together, quantities are above zero, leadDays is not negative.",
                json!({ "id": id }),
            )?;
        }
        if attr(&view, SOURCE, "preferred") == Some(&json!(true)) {
            check_preferred(host, id, &view)?;
        }
    }
    Ok(Value::Null)
}

fn check_preferred(host: &dyn Host, id: &str, view: &Value) -> Result<(), String> {
    let Some(article) = first(host, view, id, "article")? else {
        return Ok(());
    };
    for other in end_of(host, &host.get(&article)?, &article, "sources")? {
        if other != id && attr(&host.get(&other)?, SOURCE, "preferred") == Some(&json!(true)) {
            return refuse(
                "catalog.preferred_twice",
                "an article has at most one preferred source",
                "Take the mark from the other source in the same order.",
                json!({ "article": article, "source": other }),
            );
        }
    }
    Ok(())
}

/// Before an article or a price list is deleted (`{type, id}`).
pub fn keep_in_use(host: &dyn Host, params: &Value) -> Result<Value, String> {
    let (end, hint) = match params["type"].as_str() {
        Some(ARTICLE) => (
            "variants",
            "Delete the variants first, or switch the article off with active.",
        ),
        Some(PRICE_LIST) => ("listPrices", "Delete the prices of the list first."),
        _ => return Ok(Value::Null),
    };
    // a detach of the type runs the hook as well
    let Some(id) = params["id"].as_str() else {
        return Ok(Value::Null);
    };
    if !end_of(host, &host.get(id)?, id, end)?.is_empty() {
        refuse(
            "catalog.in_use",
            "other objects of the catalogue still depend on this one",
            hint,
            json!({ "id": id, "end": end }),
        )?;
    }
    Ok(Value::Null)
}
