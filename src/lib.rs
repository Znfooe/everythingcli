//! Shared everythingcli engine. The desktop client and CLI use the same catalog and policy.
#[cfg(any(target_os = "macos", test))]
mod apple_catalog;
#[cfg(feature = "desktop")]
pub mod bridge;
pub mod catalog;
pub mod paths;

use serde::Serialize;
use serde_json::{Value, json};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Serialize, Clone)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
}
impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn response(&self) -> Value {
        json!({"ok":false,"error":self})
    }
    pub fn bad(msg: impl Into<String>) -> Self {
        Self::new("INVALID_ARGUMENT", msg)
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::new("IO_ERROR", e.to_string())
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::new("INVALID_JSON", e.to_string())
    }
}

pub fn envelope(result: Result<Value>) -> Value {
    match result {
        Ok(mut v) => {
            v["ok"] = json!(true);
            v
        }
        Err(e) => e.response(),
    }
}

#[cfg(windows)]
mod archive;
pub mod command;
pub mod engine;
pub mod flow;
pub mod mcp;
#[cfg(windows)]
mod native;
#[cfg(target_os = "macos")]
#[path = "platform/apple_native.rs"]
mod native;
pub mod store;

#[cfg(test)]
#[cfg(windows)]
mod platform_tests;
