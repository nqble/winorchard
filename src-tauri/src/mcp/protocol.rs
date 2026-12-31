//! MCP's messages (JSON-RPC 2.0), written by hand because WinOrchard needs so few of them. Two kinds of clients exist:
//! since 2026-07-28 each request names its protocol version; older clients agree on one with `initialize` first.
//! https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning

use serde_json::{Map, Value, json};

use super::tools;
use crate::app_info;

const MODERN: &str = "2026-07-28";
/// Newest first. 2025-03-26 is left out: it also asks for several requests in one message.
const LEGACY: [&str; 3] = ["2025-11-25", "2025-06-18", "2024-11-05"];

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;
const UNSUPPORTED_VERSION: i32 = -32022;

/// The list of tools only changes with WinOrchard itself.
const KEEP_FOR_MS: u32 = 3_600_000;

struct Problem {
    code: i32,
    message: String,
    data: Option<Value>,
}

fn problem(code: i32, message: impl Into<String>) -> Problem {
    Problem {
        code,
        message: message.into(),
        data: None,
    }
}

/// `call` runs a tool by name. Nothing is answered to a notification, which has no id.
pub fn answer(line: &str, call: impl Fn(&str, &Value) -> Option<tools::Answer>) -> Option<Value> {
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return Some(failure(&Value::Null, problem(PARSE_ERROR, "Not valid JSON")));
    };
    if !message.is_object() {
        return Some(failure(&Value::Null, problem(INVALID_REQUEST, "One request per line")));
    }
    let id = message.get("id")?;
    let method = message["method"].as_str()?;
    Some(match result(method, &message["params"], call) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(problem) => failure(id, problem),
    })
}

fn failure(id: &Value, problem: Problem) -> Value {
    let mut error = json!({ "code": problem.code, "message": problem.message });
    if let Some(data) = problem.data {
        error["data"] = data;
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": error })
}

fn result(
    method: &str,
    params: &Value,
    call: impl Fn(&str, &Value) -> Option<tools::Answer>,
) -> Result<Value, Problem> {
    let modern = is_modern(method, params)?;
    let mut result = match method {
        "initialize" => initialize(params),
        "ping" => json!({}),
        "server/discover" => json!({
            "supportedVersions": [MODERN],
            "capabilities": { "tools": {} },
            "instructions": tools::INSTRUCTIONS,
        }),
        "tools/list" => json!({ "tools": tools::list() }),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let answer = call(name, &params["arguments"])
                .ok_or_else(|| problem(INVALID_PARAMS, format!("Unknown tool: {name}")))?;
            json!({ "content": [{ "type": "text", "text": answer.text }], "isError": answer.is_error })
        }
        _ => return Err(problem(METHOD_NOT_FOUND, format!("Method not found: {method}"))),
    };
    if let (true, Some(result)) = (modern, result.as_object_mut()) {
        add_modern_fields(method, result);
    }
    Ok(result)
}

/// Whether the request names its own protocol version, and one spoken here.
fn is_modern(method: &str, params: &Value) -> Result<bool, Problem> {
    let meta = &params["_meta"];
    let Some(version) = meta[VERSION_KEY].as_str() else {
        // Only modern clients know this one, and they have to name their version.
        if method == "server/discover" {
            return Err(problem(INVALID_PARAMS, format!("_meta needs {VERSION_KEY}")));
        }
        return Ok(false);
    };
    if version != MODERN {
        return Err(Problem {
            data: Some(json!({ "supported": [MODERN], "requested": version })),
            ..problem(UNSUPPORTED_VERSION, "Unsupported protocol version")
        });
    }
    if !meta[CAPABILITIES_KEY].is_object() {
        return Err(problem(INVALID_PARAMS, format!("_meta needs {CAPABILITIES_KEY}")));
    }
    Ok(true)
}

fn initialize(params: &Value) -> Value {
    let asked = params["protocolVersion"].as_str().unwrap_or_default();
    let version = LEGACY.into_iter().find(|known| *known == asked).unwrap_or(LEGACY[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": server_info(),
        "instructions": tools::INSTRUCTIONS,
    })
}

fn add_modern_fields(method: &str, result: &mut Map<String, Value>) {
    result.insert("resultType".into(), json!("complete"));
    result.insert("_meta".into(), json!({ SERVER_KEY: server_info() }));
    if matches!(method, "server/discover" | "tools/list") {
        result.insert("ttlMs".into(), json!(KEEP_FOR_MS));
        result.insert("cacheScope".into(), json!("public"));
    }
}

fn server_info() -> Value {
    json!({ "name": app_info::NAME, "version": app_info::VERSION })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(message: Value) -> Option<Value> {
        answer(&message.to_string(), |name, arguments| {
            (name == "echo").then(|| tools::Answer {
                text: arguments.to_string(),
                is_error: false,
            })
        })
    }

    fn modern(method: &str, version: &str) -> Value {
        let meta = json!({ VERSION_KEY: version, CAPABILITIES_KEY: {} });
        json!({ "jsonrpc": "2.0", "id": "a", "method": method, "params": { "_meta": meta } })
    }

    #[test]
    fn an_older_client_agrees_on_its_version_or_gets_the_newest_older_one() {
        let version = |asked: &str| {
            let request =
                json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": asked } });
            ask(request).unwrap()["result"]["protocolVersion"].clone()
        };
        assert_eq!(version("2025-06-18"), "2025-06-18");
        assert_eq!(version("2025-03-26"), "2025-11-25");
        let listed = ask(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })).unwrap();
        assert_eq!(listed["result"]["tools"], tools::list());
        assert!(listed["result"].get("resultType").is_none());
    }

    #[test]
    fn a_modern_client_needs_no_handshake() {
        let found = ask(modern("server/discover", MODERN)).unwrap();
        assert_eq!(found["id"], "a");
        assert_eq!(found["result"]["supportedVersions"], json!([MODERN]));
        assert_eq!(found["result"]["resultType"], "complete");
        assert_eq!(found["result"]["_meta"][SERVER_KEY]["name"], "WinOrchard");
        assert_eq!(
            ask(modern("tools/list", MODERN)).unwrap()["result"]["cacheScope"],
            "public"
        );
        let refused = ask(modern("tools/list", "2030-01-01")).unwrap();
        assert_eq!(refused["error"]["code"], UNSUPPORTED_VERSION);
        assert_eq!(refused["error"]["data"]["supported"], json!([MODERN]));
    }

    #[test]
    fn a_modern_request_without_what_it_has_to_name_is_refused() {
        let mut request = modern("tools/list", MODERN);
        request["params"]["_meta"]
            .as_object_mut()
            .unwrap()
            .remove(CAPABILITIES_KEY);
        assert_eq!(ask(request).unwrap()["error"]["code"], INVALID_PARAMS);
        let probe = json!({ "jsonrpc": "2.0", "id": 1, "method": "server/discover" });
        assert_eq!(ask(probe).unwrap()["error"]["code"], INVALID_PARAMS);
    }

    #[test]
    fn a_tool_gets_its_arguments_and_an_unknown_one_is_an_error() {
        let call = |name: &str| {
            let params = json!({ "name": name, "arguments": { "id": "A.A" } });
            ask(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params })).unwrap()
        };
        assert_eq!(call("echo")["result"]["content"][0]["text"], r#"{"id":"A.A"}"#);
        assert_eq!(call("delete")["error"]["code"], INVALID_PARAMS);
    }

    #[test]
    fn notifications_get_no_answer_and_nonsense_gets_an_error() {
        assert_eq!(
            ask(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })),
            None
        );
        let none = |_: &str, _: &Value| None;
        assert_eq!(answer("{ broken", none).unwrap()["error"]["code"], PARSE_ERROR);
        assert_eq!(answer("[]", none).unwrap()["error"]["code"], INVALID_REQUEST);
        let unknown = json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" });
        assert_eq!(ask(unknown).unwrap()["error"]["code"], METHOD_NOT_FOUND);
    }
}
