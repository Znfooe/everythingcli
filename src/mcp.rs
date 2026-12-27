//! Newline-delimited JSON-RPC over stdio. Only registered actions are exported.
//! Management, permission changes and training are not available to MCP callers.
use crate::{Error, Result, engine, envelope, flow::Args, store::Store};
use serde_json::{Value, json};
use std::io::{BufRead, Write};

const SUPPORTED: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const LIMIT: usize = 1_048_576;
fn fault(id: &Value, code: i32, msg: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":msg}})
}

fn tools(store: &Store) -> Result<Value> {
    let mut items = Vec::new();
    for app in store.apps()? {
        if app.check().is_err() {
            continue;
        }
        for action in app.actions() {
            let name = action["name"].as_str().unwrap();
            let mut properties = json!({});
            let mut required = vec![];
            for (arg, ty) in action["required"].as_object().unwrap() {
                let arg = arg.trim_start_matches("--");
                let scope = if arg == "out" {
                    &action["writeRoot"]
                } else {
                    &action["readRoot"]
                };
                let desc = match (ty.as_str(), scope.as_str()) {
                    (Some("existing-file"), Some(p)) => {
                        format!("授权目录 {p} 内既有文件的绝对路径")
                    }
                    (Some(t), Some(p)) if arg == "out" => {
                        format!("授权目录 {p} 内的新文件绝对路径 ({t})；不能覆盖")
                    }
                    _ => format!("参数 {arg}，非空字符串"),
                };
                properties[arg] = json!({"type":"string","minLength":1,"description":desc});
                required.push(arg);
            }
            items.push(json!({
                "name":format!("{}__{name}",app.id),
                "description":format!("{} / {}：{}",app.name,app.id,action["title"].as_str().unwrap()),
                "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
                "annotations":{"readOnlyHint":matches!(name,"list"|"controls"),"openWorldHint":true}
            }))
        }
    }
    Ok(json!({"tools":items}))
}

fn dispatch(store: &Store, request: Value) -> Option<Value> {
    let id = &request["id"];
    let Some(method) = request["method"].as_str() else {
        return Some(fault(id, -32600, "Invalid request"));
    };
    if request["jsonrpc"] != "2.0" || !(id.is_null() || id.is_string() || id.is_number()) {
        return Some(fault(id, -32600, "Invalid request"));
    }
    request.get("id")?;
    let params = &request["params"];
    let result = match method {
        "initialize" => {
            let v = params["protocolVersion"]
                .as_str()
                .filter(|s| SUPPORTED.contains(s))
                .unwrap_or(SUPPORTED[0]);
            json!({"protocolVersion":v,"serverInfo":{"name":"everythingcli","version":env!("CARGO_PKG_VERSION")},
                "capabilities":{"tools":{"listChanged":false}}})
        }
        "ping" => json!({}),
        "tools/list" => match tools(store) {
            Ok(t) => t,
            Err(e) => return Some(fault(id, -32603, &e.message)),
        },
        "tools/call" => {
            let Some((app, action)) = params["name"].as_str().and_then(|n| n.split_once("__"))
            else {
                return Some(fault(id, -32602, "Invalid tool name"));
            };
            let args: Args = match params.get("arguments") {
                Some(v) => match serde_json::from_value(v.clone()) {
                    Ok(args) => args,
                    Err(_) => {
                        return Some(fault(id, -32602, "Expected an object of string arguments"));
                    }
                },
                None => Args::new(),
            };
            let result = envelope(engine::run(store, app, action, &args));
            json!({"content":[{"type":"text","text":result.to_string()}],"structuredContent":result,"isError":result["ok"]!=true})
        }
        _ => return Some(fault(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
pub fn serve(store: &Store, mut input: impl BufRead, mut out: impl Write) -> Result<()> {
    loop {
        let mut line = Vec::new();
        if std::io::Read::take(&mut input, (LIMIT + 1) as u64).read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if line.len() > LIMIT {
            return Err(Error::bad("MCP request exceeds 1 MiB"));
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let response = match serde_json::from_slice(&line) {
            Ok(doc) => dispatch(store, doc),
            Err(_) => Some(fault(&Value::Null, -32700, "Parse error")),
        };
        if let Some(msg) = response {
            serde_json::to_writer(&mut out, &msg)?;
            out.write_all(b"\n")?;
            out.flush()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn call(s: &Store, method: &str, params: Value) -> Value {
        dispatch(
            s,
            json!({"jsonrpc":"2.0","method":method,"id":1,"params":params}),
        )
        .unwrap()
    }
    #[test]
    fn framing_and_failed_requests() {
        let temp = tempfile::tempdir().unwrap();
        let s = Store::at(temp.path().to_owned()).unwrap();
        let stream=b"\n{broken}\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n";
        let mut out = vec![];
        serve(&s, &stream[..], &mut out).unwrap();
        let replies = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0]["error"]["code"], -32700);
        assert_eq!(replies[1]["id"], 7);
        assert!(serve(&s, &vec![b'x'; LIMIT + 1][..], Vec::new()).is_err());
        assert_eq!(
            call(&s, "initialize", json!({"protocolVersion":"2025-06-18"}))["result"]["protocolVersion"],
            "2025-06-18"
        );
        assert_eq!(call(&s, "apps/add", Value::Null)["error"]["code"], -32601);
        assert_eq!(
            call(&s, "tools/call", json!({"name":"bad"}))["error"]["code"],
            -32602
        );
        assert_eq!(
            call(&s, "tools/call", json!({"name":"bad__x","arguments":[1]}))["error"]["code"],
            -32602
        );
        assert!(dispatch(&s, json!({})).unwrap()["error"].is_object());
        assert!(dispatch(&s, json!({"method":"aa"})).unwrap()["error"].is_object());
    }
    #[test]
    #[cfg(windows)]
    fn tools_are_scoped_and_revocation_is_immediate() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::at(d.path().to_owned()).unwrap();
        let exe = d.path().join("7z.exe");
        std::fs::copy(crate::platform_tests::seven_zip(), &exe).unwrap();
        s.add("seven", &exe, false, false, Some(d.path())).unwrap();
        let catalog = call(&s, "tools/list", Value::Null);
        assert_eq!(catalog["result"]["tools"][0]["name"], "seven__list");
        assert_eq!(
            catalog["result"]["tools"][0]["inputSchema"]["required"],
            json!(["archive"])
        );
        assert_eq!(
            call(&s, "tools/call", json!({"name":"seven__launch"}))["result"]["isError"],
            true
        );
        s.remove("seven").unwrap();
        let v = call(
            &s,
            "tools/call",
            json!({"name":"seven__list","arguments":{"archive":"a.zip"}}),
        );
        assert_eq!(
            v["result"]["structuredContent"]["error"]["code"],
            "APP_NOT_REGISTERED"
        );
        assert_eq!(
            call(&s, "tools/list", Value::Null)["result"]["tools"],
            json!([])
        );
    }
}
