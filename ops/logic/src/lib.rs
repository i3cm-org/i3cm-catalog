//! Operations and checks of the catalog module, written against a small `Host` trait so that they
//! can be tested without the kernel. The component (`catalog-ops`) implements `Host` on the
//! kernel's connection.

mod checks;
pub mod decimal;
mod read;

pub use checks::{check_articles, check_sources, check_variant, keep_in_use};
pub use read::{article_data, price_of};

use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::HashMap;

pub const ARTICLE: &str = "catalog:Article";
pub const PRODUCT: &str = "catalog:Product";
pub const PART: &str = "catalog:Part";
pub const PRICE_LIST: &str = "catalog:PriceList";
pub const SUBSCRIPTION: &str = "catalog:Subscription";
pub const SET_ITEM: &str = "catalog:SetItem";
pub const PRICE: &str = "catalog:Price";
pub const SOURCE: &str = "catalog:Source";

/// What the code needs from the kernel. Every call is checked against the rights of the caller, in
/// a check at the end of an order against those of the module's account.
pub trait Host {
    /// One object: `parts` with attributes per type, `references` (`{end: [id, …]}`, at most 100
    /// per end), `referencesTruncated`.
    fn get(&self, id: &str) -> Result<Value, String>;
    /// Ids at a reference end, from `offset`, at most `limit`.
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String>;
}

/// A host that reads each object once per call: an operation or check only reads, so nothing it has
/// read changes while it runs.
pub(crate) struct Cached<'a> {
    host: &'a dyn Host,
    seen: RefCell<HashMap<String, Value>>,
}

impl<'a> Cached<'a> {
    pub(crate) fn new(host: &'a dyn Host) -> Self {
        Cached {
            host,
            seen: RefCell::default(),
        }
    }
}

impl Host for Cached<'_> {
    fn get(&self, id: &str) -> Result<Value, String> {
        if let Some(v) = self.seen.borrow().get(id) {
            return Ok(v.clone());
        }
        let v = self.host.get(id)?;
        self.seen.borrow_mut().insert(id.into(), v.clone());
        Ok(v)
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        self.host.ends(id, end, offset, limit)
    }
}

/// A module error as the kernel expects it.
pub fn error(id: &str, status: u16, description: &str, hint: &str, params: Value) -> String {
    json!({ "error_id": id, "status": status, "description": description, "hint": hint, "params": params }).to_string()
}

/// The attributes an object has as type `t`; none if it does not carry the type.
fn part<'a>(view: &'a Value, t: &str) -> Option<&'a Map<String, Value>> {
    view["parts"].as_array()?.iter().find(|p| p["type"] == t)?["attributes"].as_object()
}

/// The value of an attribute; none if it is absent or null.
fn attr<'a>(view: &'a Value, t: &str, name: &str) -> Option<&'a Value> {
    part(view, t)?.get(name).filter(|v| !v.is_null())
}

fn text<'a>(view: &'a Value, t: &str, name: &str) -> Option<&'a str> {
    attr(view, t, name)?.as_str()
}

const PAGE: u32 = 500;

/// All ids at an end of an object already read, also when the view was truncated.
fn end_of(host: &dyn Host, view: &Value, id: &str, end: &str) -> Result<Vec<String>, String> {
    let truncated = view["referencesTruncated"]
        .as_array()
        .is_some_and(|a| a.iter().any(|e| e == end));
    if !truncated {
        return Ok(view["references"][end]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default());
    }
    let mut out = vec![];
    let mut offset = 0;
    loop {
        let page = host.ends(id, end, offset, PAGE)?;
        if page.is_empty() {
            return Ok(out);
        }
        out.extend(page);
        // the kernel leaves out what cannot be read after it has cut the page: a short page is not
        // the last one, and the offset counts what was looked at
        offset += PAGE;
    }
}

fn first(host: &dyn Host, view: &Value, id: &str, end: &str) -> Result<Option<String>, String> {
    Ok(end_of(host, view, id, end)?.into_iter().next())
}

#[cfg(test)]
mod tests;
