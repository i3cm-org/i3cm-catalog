//! The catalog module's code as a WebAssembly component (world `i3cm:module`): dispatches
//! operations by name to `catalog-logic`, with the kernel's connection as host.

wit_bindgen::generate!({ path: "../wit", world: "module" });

use catalog_logic::Host;
use serde_json::{Value, json};

struct Catalog;

/// The kernel's connection of the call, or one acting as the module's account.
enum Kernel<'a> {
    Call(&'a Connection),
    System(Connection),
}

impl Kernel<'_> {
    fn conn(&self) -> &Connection {
        match self {
            Kernel::Call(c) => c,
            Kernel::System(c) => c,
        }
    }
}

fn parse(text: Result<String, String>) -> Result<Value, String> {
    serde_json::from_str(&text?).map_err(|e| e.to_string())
}

impl Host for Kernel<'_> {
    fn get(&self, id: &str) -> Result<Value, String> {
        parse(self.conn().get(id))
    }

    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        let v = parse(self.conn().ends(id, end, offset, limit))?;
        Ok(v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default())
    }
}

impl Guest for Catalog {
    fn run(conn: &Connection, op: String, params: String) -> Result<String, String> {
        let params: Value = serde_json::from_str(&params).unwrap_or(Value::Null);
        let host = Kernel::Call(conn);
        let system = || conn.impersonate("system").map(Kernel::System);
        let out = match op.as_str() {
            "articleData" => catalog_logic::article_data(&host, &params),
            "priceOf" => catalog_logic::price_of(&host, &params),
            "checkArticles" => catalog_logic::check_articles(&host, &params),
            "checkVariant" => catalog_logic::check_variant(&system()?, &host, &params),
            "keepInUse" => catalog_logic::keep_in_use(&system()?, &params),
            "checkSources" => catalog_logic::check_sources(&host, &params),
            other => Err(catalog_logic::error(
                "catalog.unknown_operation",
                404,
                "no such operation",
                "See the operations in the module's README.",
                json!({ "op": other }),
            )),
        };
        out.map(|v| v.to_string())
    }
}

export!(Catalog);
