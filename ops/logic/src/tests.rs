use crate::decimal::{Dec, cents_text, split};
use crate::*;
use std::collections::BTreeMap;

/// Objects by id, with references kept at both ends like the kernel's view: at most 100 per end in
/// `get`, and what is hidden left out after a page is cut.
#[derive(Default)]
struct Store {
    objects: BTreeMap<String, Value>,
    hidden: Vec<String>,
}

impl Store {
    fn add(&mut self, id: &str, types: &[(&str, Value)]) -> &mut Self {
        let parts: Vec<Value> = types
            .iter()
            .map(|(t, a)| json!({ "type": t, "attributes": a }))
            .collect();
        self.objects.insert(
            id.into(),
            json!({ "id": id, "parts": parts, "references": {} }),
        );
        self
    }
    fn link(&mut self, from: &str, end: &str, to: &str, back: &str) -> &mut Self {
        for (a, e, b) in [(from, end, to), (to, back, from)] {
            let refs = &mut self.objects.get_mut(a).unwrap()["references"][e];
            if refs.is_null() {
                *refs = json!([]);
            }
            refs.as_array_mut().unwrap().push(json!(b));
        }
        self
    }
    /// Sets an attribute at the first type of the object.
    fn set(&mut self, id: &str, name: &str, v: Value) -> &mut Self {
        self.objects.get_mut(id).unwrap()["parts"][0]["attributes"][name] = v;
        self
    }
    fn attach(&mut self, id: &str, t: &str, a: Value) -> &mut Self {
        let parts = self.objects.get_mut(id).unwrap()["parts"]
            .as_array_mut()
            .unwrap();
        parts.retain(|p| p["type"] != t);
        parts.push(json!({ "type": t, "attributes": a }));
        self
    }
    /// An article that is both product and part.
    fn article(&mut self, id: &str, tax: &str) -> &mut Self {
        let a = json!({ "name": id, "unit": "piece", "active": true, "taxClass": tax });
        self.add(id, &[(ARTICLE, a), (PRODUCT, json!({})), (PART, json!({}))])
    }
    fn variant(&mut self, id: &str, base: &str) -> &mut Self {
        let a = json!({ "name": id, "unit": "piece", "active": true });
        self.add(id, &[(ARTICLE, a), (PRODUCT, json!({})), (PART, json!({}))]);
        self.link(id, "variantOf", base, "variants")
    }
    fn price(
        &mut self,
        id: &str,
        article: &str,
        amount: &str,
        from: Option<&str>,
        list: Option<&str>,
    ) -> &mut Self {
        self.add(id, &[(PRICE, json!({ "amount": { "amount": amount, "currency": "EUR" }, "includesTax": true, "validFrom": from }))]);
        self.link(id, "product", article, "prices");
        if let Some(l) = list {
            self.link(id, "priceList", l, "listPrices");
        }
        self
    }
    fn item(&mut self, id: &str, set: &str, article: &str, quantity: &str) -> &mut Self {
        self.add(id, &[(SET_ITEM, json!({ "quantity": quantity }))]);
        self.link(id, "set", set, "setItems")
            .link(id, "article", article, "inSets")
    }
    fn source(&mut self, id: &str, article: &str, attributes: Value) -> &mut Self {
        self.add(id, &[(SOURCE, attributes)])
            .link(id, "article", article, "sources")
    }
    fn check(&self, id: &str) -> Result<Value, String> {
        check_articles(self, &json!({ "changed": [{ "id": id }] }))
    }
    fn price_on(&self, article: &str, date: &str, list: Option<&str>) -> Result<Value, String> {
        price_of(
            self,
            &json!({ "article": article, "date": date, "priceList": list }),
        )
    }
    fn amount(&self, article: &str, list: Option<&str>) -> String {
        let p = self.price_on(article, "2027-01-01", list).unwrap();
        p["price"]["amount"].as_str().unwrap().into()
    }
    fn data(&self, article: &str) -> Value {
        article_data(self, &json!({ "article": article })).unwrap()
    }
    fn end(&self, id: &str, end: &str) -> Vec<String> {
        self.objects[id]["references"][end]
            .as_array()
            .map(|a| a.iter().map(|x| x.as_str().unwrap().to_string()).collect())
            .unwrap_or_default()
    }
    fn readable(&self, ids: impl Iterator<Item = String>) -> Vec<String> {
        ids.filter(|i| !self.hidden.contains(i)).collect()
    }
}

impl Host for Store {
    fn get(&self, id: &str) -> Result<Value, String> {
        let mut v = self
            .objects
            .get(id)
            .filter(|_| !self.hidden.iter().any(|h| h == id))
            .cloned()
            .ok_or_else(|| format!("not found: {id}"))?;
        let ends: Vec<String> = v["references"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        let mut truncated = vec![];
        for e in ends {
            let mut ids = self.readable(self.end(id, &e).into_iter());
            if ids.len() > 100 {
                ids.truncate(100);
                truncated.push(e.clone());
            }
            v["references"][e] = json!(ids);
        }
        v["referencesTruncated"] = json!(truncated);
        Ok(v)
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        let page = self
            .end(id, end)
            .into_iter()
            .skip(offset as usize)
            .take(limit as usize);
        Ok(self.readable(page))
    }
}

#[track_caller]
fn refused(r: Result<Value, String>, id: &str) {
    let e: Value = serde_json::from_str(&r.expect_err("refused")).unwrap();
    assert_eq!(e["error_id"], id, "{e}");
}

/// A shirt and a book, a price list, and a set of both that names no tax class.
fn shop() -> Store {
    let mut s = Store::default();
    s.article("shirt", "standard").article("book", "reduced");
    let pack = json!({ "name": "pack", "unit": "piece", "active": true });
    s.add("pack", &[(ARTICLE, pack), (PRODUCT, json!({}))]);
    s.add("members", &[(PRICE_LIST, json!({ "name": "Members" }))]);
    s.price("p1", "shirt", "15.00", None, None)
        .price("p2", "book", "10.00", None, None);
    s.price("ps", "pack", "20.00", None, None);
    s.item("i1", "pack", "shirt", "1")
        .item("i2", "pack", "book", "1");
    s
}

#[test]
fn decimals() {
    assert_eq!(Dec::parse("12.5"), Dec::parse("12.500000000"));
    for bad in [
        "",
        ".",
        "1,5",
        "1.1234567",
        "+1",
        "1e3",
        "-",
        "1234567890123456",
    ] {
        assert_eq!(Dec::parse(bad), None, "{bad}");
    }
    assert_eq!(
        Dec::parse("0.0125")
            .unwrap()
            .times(Dec::parse("100").unwrap())
            .cents(),
        125
    );
    assert_eq!(Dec::parse("0.005").unwrap().cents(), 1);
    assert_eq!(Dec::parse("-0.005").unwrap().cents(), -1);
    assert_eq!(cents_text(-5), "-0.05");
    assert_eq!(cents_text(1200), "12.00");
}

#[test]
fn splitting_keeps_the_total() {
    let w = |v: &[&str]| v.iter().map(|x| Dec::parse(x).unwrap()).collect::<Vec<_>>();
    assert_eq!(split(2000, &w(&["15", "10"])), Some(vec![1200, 800]));
    assert_eq!(split(1000, &w(&["1", "1", "1"])), Some(vec![334, 333, 333]));
    assert_eq!(split(0, &w(&["0", "0"])), Some(vec![0, 0]));
    assert_eq!(split(5, &w(&["0", "0"])), None);
    assert_eq!(split(-100, &w(&["1", "1", "1"])), None);
    assert_eq!(split(100, &w(&["2", "-1"])), None);
}

#[test]
fn the_price_that_began_last_holds() {
    let mut s = Store::default();
    s.article("fee", "none");
    s.price("old", "fee", "96.00", None, None).price(
        "new",
        "fee",
        "108.00",
        Some("2027-01-01"),
        None,
    );
    let amount = |d: &str| s.price_on("fee", d, None).unwrap()["price"]["amount"].clone();
    assert_eq!(amount("2026-12-31"), "96.00");
    assert_eq!(amount("2027-01-01"), "108.00");
}

#[test]
fn no_price_before_the_first_begins() {
    let mut s = Store::default();
    s.article("a", "none")
        .price("p", "a", "1.00", Some("2027-01-01"), None);
    refused(s.price_on("a", "2026-12-31", None), "catalog.no_price");
}

#[test]
fn a_free_article_costs_zero() {
    let mut s = Store::default();
    s.article("honorary", "none")
        .price("p", "honorary", "0.00", None, None);
    assert!(s.check("honorary").is_ok());
    assert_eq!(
        s.price_on("honorary", "2027-01-01", None).unwrap()["price"]["amount"],
        "0.00"
    );
}

#[test]
fn parameters_are_checked() {
    let s = shop();
    refused(
        price_of(&s, &json!({ "article": "shirt" })),
        "catalog.parameter_missing",
    );
    refused(s.price_on("shirt", "01.01.2027", None), "catalog.bad_date");
    for bad in [
        "2027-13-01",
        "2027-02-29",
        "2027-00-10",
        "2027-04-31",
        "2027-1-1",
    ] {
        refused(s.price_on("shirt", bad, None), "catalog.bad_date");
    }
    assert!(s.price_on("shirt", "2028-02-29", None).is_ok());
    refused(
        s.price_on("shirt", "2027-01-01", Some("book")),
        "catalog.not_a_price_list",
    );
    refused(
        s.price_on("p1", "2027-01-01", None),
        "catalog.not_an_article",
    );
}

#[test]
fn prices_are_not_negative_and_begin_once() {
    let mut s = shop();
    s.set(
        "p1",
        "amount",
        json!({ "amount": "-1.00", "currency": "EUR" }),
    );
    refused(s.check("shirt"), "catalog.bad_price");
    let mut s = shop();
    s.price("m", "shirt", "12.00", None, Some("members"));
    assert!(s.check("shirt").is_ok());
    s.price("p3", "shirt", "16.00", None, None);
    refused(s.check("shirt"), "catalog.price_twice");
}

#[test]
fn deleted_and_detached_objects_are_passed_over() {
    let mut s = Store::default();
    s.add("x", &[("base:Company", json!({}))]);
    assert!(
        check_articles(
            &s,
            &json!({ "changed": [{ "id": "gone", "deleted": true }, { "id": "x" }] })
        )
        .is_ok()
    );
}

#[test]
fn sources() {
    let mut s = shop();
    s.source("s1", "shirt", json!({ "orderUnit": "box", "unitsPerOrderUnit": "5", "price": { "amount": "50.00", "currency": "EUR" }, "preferred": true }));
    s.source("s2", "shirt", json!({}));
    let check = |s: &Store, id: &str| check_sources(s, &json!({ "changed": [{ "id": id }] }));
    assert!(check(&s, "s1").is_ok() && check(&s, "s2").is_ok());
    s.set("s2", "preferred", json!(true));
    refused(check(&s, "s2"), "catalog.preferred_twice");
    s.set("s2", "preferred", json!(false))
        .set("s2", "orderUnit", json!("box"));
    refused(check(&s, "s2"), "catalog.bad_source");
    s.set("s2", "unitsPerOrderUnit", json!("0"));
    refused(check(&s, "s2"), "catalog.bad_source");
    s.set("s1", "price", json!({ "amount": "-1", "currency": "EUR" }));
    refused(check(&s, "s1"), "catalog.bad_price");
}

#[test]
fn a_long_end_is_read_to_its_last_page() {
    let mut s = Store::default();
    s.article("a", "none");
    for i in 0..1100 {
        s.price(
            &format!("p{i}"),
            "a",
            "1.00",
            Some(&format!("{:04}-01-01", 900 + i)),
            None,
        );
    }
    // a page with something hidden is short, but not the last
    s.hidden = vec!["p3".into(), "p700".into()];
    let p = s.price_on("a", "2027-01-01", None).unwrap();
    assert_eq!(p["origin"]["price"], "p1099");
    assert!(s.check("a").is_ok());
}

#[test]
fn a_list_price_goes_before_the_normal_one() {
    let mut s = shop();
    s.price("m", "shirt", "12.00", None, Some("members"));
    assert_eq!(s.amount("shirt", Some("members")), "12.00");
    assert_eq!(s.amount("shirt", None), "15.00");
    assert_eq!(s.amount("book", Some("members")), "10.00");
}

#[test]
fn a_variant_uses_its_own_prices_or_those_of_its_base() {
    let mut s = Store::default();
    s.article("shirt", "standard")
        .variant("l", "shirt")
        .variant("xxl", "shirt");
    s.add("members", &[(PRICE_LIST, json!({ "name": "Members" }))]);
    s.price("p", "shirt", "15.00", None, None)
        .price("m", "shirt", "12.00", None, Some("members"));
    s.price("x", "xxl", "17.00", None, None);
    assert_eq!(
        (s.amount("l", None), s.amount("l", Some("members"))),
        ("15.00".into(), "12.00".into())
    );
    // not the members' price of the base article, which is for the cheaper sizes
    assert_eq!(
        (s.amount("xxl", None), s.amount("xxl", Some("members"))),
        ("17.00".into(), "17.00".into())
    );
    s.price("xm", "xxl", "14.00", None, Some("members"));
    assert_eq!(s.amount("xxl", Some("members")), "14.00");
}

#[test]
fn a_variant_takes_what_it_leaves_empty() {
    let mut s = Store::default();
    s.article("shirt", "standard")
        .attach("shirt", PART, json!({ "stocked": true }));
    s.attach(
        "shirt",
        SUBSCRIPTION,
        json!({ "interval": 1, "intervalUnit": "year" }),
    );
    s.variant("l", "shirt")
        .variant("s", "shirt")
        .attach("s", PART, json!({ "stocked": false }));
    let l = s.data("l");
    assert_eq!(
        (l["stocked"].clone(), l["taxClass"].clone()),
        (json!(true), json!("standard"))
    );
    assert_eq!(
        (l["name"].clone(), l["variantOf"].clone()),
        (json!("l"), json!("shirt"))
    );
    assert_eq!(l["subscription"]["intervalUnit"], "year");
    assert_eq!(s.data("s")["stocked"], false);
    // switching the base article off switches its variants off
    s.set("shirt", "active", json!(false));
    assert_eq!(s.data("l")["active"], false);
}

#[test]
fn product_and_part_are_told_apart() {
    let mut s = shop();
    let paper = json!({ "name": "paper", "unit": "pack", "active": true });
    s.add(
        "paper",
        &[(ARTICLE, paper), (PART, json!({ "stocked": true }))],
    );
    let d = s.data("paper");
    assert_eq!(
        (d["product"].clone(), d["part"].clone()),
        (json!(false), json!(true))
    );
    assert_eq!(
        (
            s.data("pack")["part"].clone(),
            s.data("pack")["stocked"].clone()
        ),
        (json!(false), json!(false))
    );
    refused(
        s.price_on("paper", "2027-01-01", None),
        "catalog.not_a_product",
    );
}

#[test]
fn a_set_without_a_tax_class_is_split_over_its_items() {
    let s = shop();
    assert!(s.check("pack").is_ok());
    let p = s.price_on("pack", "2027-01-01", None).unwrap();
    assert_eq!(p["price"]["amount"], "20.00");
    assert_eq!(p["items"][0]["amount"]["amount"], "12.00");
    assert_eq!(p["items"][1]["amount"]["amount"], "8.00");
    assert_eq!(p["items"][1]["taxClass"], "reduced");
}

#[test]
fn a_set_with_a_tax_class_needs_no_prices_of_its_items() {
    let mut s = shop();
    let bolt = json!({ "name": "bolt", "unit": "piece", "active": true });
    s.add("bolt", &[(ARTICLE, bolt), (PART, json!({}))])
        .item("i3", "pack", "bolt", "4");
    assert!(s.check("pack").is_ok());
    refused(
        s.price_on("pack", "2027-01-01", None),
        "catalog.set_not_divisible",
    );
    s.set("pack", "taxClass", json!("standard"));
    let p = s.price_on("pack", "2027-01-01", None).unwrap();
    assert_eq!(
        (p["price"]["amount"].clone(), p["items"].clone()),
        (json!("20.00"), Value::Null)
    );
}

#[test]
fn the_shares_add_up_to_the_price_given() {
    let mut s = shop();
    s.set(
        "ps",
        "amount",
        json!({ "amount": "19.995", "currency": "EUR" }),
    );
    let p = s.price_on("pack", "2027-01-01", None).unwrap();
    assert_eq!(p["price"]["amount"], "20.00");
    assert_eq!(p["items"][0]["amount"]["amount"], "12.00");
}

#[test]
fn a_set_has_a_price_of_its_own() {
    let mut s = shop();
    s.set("ps", "validFrom", json!("2028-01-01"));
    refused(s.price_on("pack", "2027-01-01", None), "catalog.no_price");
}

#[test]
fn shares_need_prices_of_one_kind() {
    let mut s = shop();
    s.set("p2", "includesTax", json!(false));
    refused(
        s.price_on("pack", "2027-01-01", None),
        "catalog.set_not_divisible",
    );
    let mut s = shop();
    s.hidden = vec!["book".into()];
    refused(
        s.price_on("pack", "2027-01-01", None),
        "catalog.item_not_readable",
    );
    refused(s.check("pack"), "catalog.item_not_readable");
}

#[test]
fn variants_have_one_level_and_one_unit() {
    let mut s = Store::default();
    s.article("shirt", "standard")
        .variant("v", "shirt")
        .variant("w", "v");
    assert!(s.check("shirt").is_ok());
    refused(s.check("v"), "catalog.variant_nested");
    refused(
        check_variant(&s, &s, &json!({ "id": "w" })),
        "catalog.variant_nested",
    );
    let mut s = Store::default();
    s.article("book", "reduced").variant("v", "book");
    assert!(check_variant(&s, &s, &json!({ "id": "v" })).is_ok());
    // linked and deleted in one order: gone for both; what only the caller can read is refused
    let gone = Store::default();
    assert!(check_variant(&gone, &gone, &json!({ "id": "v" })).is_ok());
    assert!(check_variant(&gone, &s, &json!({ "id": "v" })).is_err());
    s.set("v", "unit", json!("box"));
    refused(s.check("v"), "catalog.variant_unit");
    refused(s.check("book"), "catalog.variant_unit");
}

#[test]
fn a_set_holds_single_parts_once() {
    let mut twice = shop();
    twice.item("i3", "pack", "shirt", "1");
    refused(twice.check("pack"), "catalog.set_item_twice");
    let mut part = shop();
    part.attach("pack", PART, json!({}));
    refused(part.check("pack"), "catalog.set_is_part");
    let mut zero = shop();
    zero.set("i1", "quantity", json!("0"));
    refused(zero.check("pack"), "catalog.bad_quantity");
}

#[test]
fn an_article_with_variants_stays_out_of_sets() {
    let mut s = shop();
    s.variant("l", "shirt");
    refused(s.check("pack"), "catalog.base_in_set");
    refused(
        check_variant(&s, &s, &json!({ "id": "l" })),
        "catalog.base_in_set",
    );
    let mut s = shop();
    s.variant("big", "pack");
    refused(s.check("pack"), "catalog.base_in_set");
}

#[test]
fn what_others_depend_on_is_not_deleted() {
    let mut s = shop();
    let keep = |s: &Store, t: &str, id: &str| keep_in_use(s, &json!({ "type": t, "id": id }));
    assert!(keep(&s, PRICE_LIST, "members").is_ok() && keep(&s, ARTICLE, "shirt").is_ok());
    s.price("m", "shirt", "12.00", None, Some("members"))
        .variant("l", "shirt");
    refused(keep(&s, PRICE_LIST, "members"), "catalog.in_use");
    refused(keep(&s, ARTICLE, "shirt"), "catalog.in_use");
}

#[test]
fn names_and_subscription_rules() {
    let mut s = shop();
    s.set("shirt", "name", json!("  "));
    refused(s.check("shirt"), "catalog.value_blank");
    let features = |f: Value| {
        let mut s = shop();
        s.set("shirt", "features", f);
        s.check("shirt")
    };
    assert!(features(json!(["size: L", "ratio: 1:2"])).is_ok());
    for bad in ["L", ": L", "size: "] {
        refused(features(json!(["color: blue", bad])), "catalog.bad_feature");
    }
    let rules = |r: Value| shop().attach("shirt", SUBSCRIPTION, r).check("shirt");
    assert!(
        rules(json!({ "interval": 1, "intervalUnit": "year", "notice": 3, "noticeUnit": "month" }))
            .is_ok()
    );
    refused(
        rules(json!({ "interval": 0, "intervalUnit": "year" })),
        "catalog.bad_subscription",
    );
    refused(
        rules(json!({ "interval": 1, "notice": 3 })),
        "catalog.bad_subscription",
    );
}

#[test]
fn the_reason_for_no_tax_stays_with_its_class() {
    let mut s = Store::default();
    s.article("fee", "none")
        .set("fee", "taxReason", json!("outside"));
    s.variant("family", "fee").variant("course", "fee").set(
        "course",
        "taxClass",
        json!("standard"),
    );
    assert!(s.check("fee").is_ok() && s.check("course").is_ok());
    let tax = |id: &str| {
        (
            s.data(id)["taxClass"].clone(),
            s.data(id)["taxReason"].clone(),
        )
    };
    assert_eq!(tax("family"), (json!("none"), json!("outside")));
    assert_eq!(tax("course"), (json!("standard"), Value::Null));
    s.set("fee", "taxClass", json!("reduced"));
    refused(s.check("fee"), "catalog.tax_reason");
}
