//! The AppKit/Accessibility adapter exposes exactly the same operations as UIA.
//! A request is local, synchronous, and contains no script or shell command.
use crate::{
    Error, Result, apple_catalog,
    flow::{Driver, Op, Step},
};
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

unsafe extern "C" {
    fn ec_apple(request: *const c_char) -> *mut c_char;
    fn ec_release(result: *mut c_char);
}

fn system_error() -> Error {
    Error::new("MAC_ERROR", "Mac 未能完成操作，请检查窗口和系统权限。")
}

fn call(path: &Path, mut request: Value) -> Result<Value> {
    request["path"] = json!(path);
    request["binary"] = json!(apple_catalog::entry(path)?);
    let input = CString::new(request.to_string()).map_err(|_| Error::bad("请求包含无效字符。"))?;
    // SAFETY: the bridge copies the JSON before returning and never retains input.
    // Its only non-null return is a NUL-terminated allocation released exactly once.
    let raw = unsafe { ec_apple(input.as_ptr()) };
    if raw.is_null() {
        return Err(system_error());
    }
    let response = unsafe {
        let bytes = CStr::from_ptr(raw).to_bytes();
        let decoded = serde_json::from_slice::<Value>(bytes);
        ec_release(raw);
        decoded?
    };
    if let Some(code) = response["error"].as_str() {
        let (key, detail) = match code {
            "ACCESSIBILITY_REQUIRED" => (
                "ACCESSIBILITY_REQUIRED",
                "请在“系统设置 → 隐私与安全性 → 辅助功能”中允许实际发起操作的应用（everythingcli、终端或客户端），然后重新打开该应用。",
            ),
            "WINDOW_NOT_FOUND" => ("WINDOW_NOT_FOUND", "请先打开已接入的软件并显示目标窗口。"),
            "WINDOW_MINIMIZED" => ("WINDOW_MINIMIZED", "请先将目标软件从最小化状态还原。"),
            "WINDOW_BUSY" => ("WINDOW_BUSY", "应用暂时没有响应。"),
            "INSTANCE_CHANGED" => ("INSTANCE_CHANGED", "此次操作绑定的应用实例已关闭。"),
            "CONTROL_AMBIGUOUS" => (
                "CONTROL_AMBIGUOUS",
                "匹配到多个相同控件，请关闭多余的窗口。",
            ),
            "CONTROL_MISSING" => ("CONTROL_MISSING", "未找到匹配控件，请确认当前页面。"),
            "CONTROL_CHANGED" => ("CONTROL_CHANGED", "目标控件已改变，请重新识别。"),
            "CONTROL_UNSUPPORTED" => ("CONTROL_UNSUPPORTED", "此控件不支持指定操作。"),
            "VALUE_MISMATCH" => ("VALUE_MISMATCH", "输入未被完整接受。"),
            "RESULT_TOO_LARGE" => ("RESULT_TOO_LARGE", "结果超过 8192 字节。"),
            "TOO_MANY_CONTROLS" => ("TOO_MANY_CONTROLS", "窗口过于复杂，请收起不相关的内容。"),
            "LAUNCH_FAILED" => ("LAUNCH_FAILED", "启动失败，请检查应用和系统设置。"),
            "NOT_TARGET" => ("NOT_TARGET", "指针不在所选应用的可定位控件上。"),
            _ => return Err(system_error()),
        };
        return Err(Error::new(key, detail));
    }
    Ok(response)
}
fn pid(response: &Value) -> Result<u32> {
    response["pid"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
        .ok_or_else(system_error)
}

pub fn launch(path: &Path) -> Result<u32> {
    pid(&call(path, json!({"op":"launch"}))?)
}

pub struct Desktop {
    path: PathBuf,
    bound: Option<u32>,
}
impl Desktop {
    pub fn attach(path: &Path) -> Result<Self> {
        Ok(Self {
            path: path.to_owned(),
            bound: None,
        })
    }
    pub fn inspect(&self) -> Result<Value> {
        let mut r = call(&self.path, json!({"op":"inspect"}))?;
        if !r["controls"].is_array() {
            return Err(system_error());
        }
        Ok(r["controls"].take())
    }
    #[cfg(feature = "desktop")]
    pub fn under_pointer(&self) -> Result<Value> {
        let mut r = call(&self.path, json!({"op":"capture"}))?;
        if !r["control"].is_object() {
            return Err(system_error());
        }
        Ok(r["control"].take())
    }
}

impl Driver for Desktop {
    fn act(&mut self, step: &Step, value: Option<&str>) -> Result<Option<String>> {
        let start = Instant::now();
        loop {
            let input = json!({"op":step.op,"target":step.target,"value":value,"pid":self.bound});
            let result = match call(&self.path, input) {
                Err(e)
                    if e.code == "CONTROL_MISSING" && start.elapsed() < Duration::from_secs(3) =>
                {
                    thread::sleep(Duration::from_millis(150));
                    continue;
                }
                result => result?,
            };
            let current = pid(&result)?;
            if self.bound.is_some_and(|p| p != current) {
                return Err(Error::new("INSTANCE_CHANGED", "绑定实例改变。"));
            }
            self.bound = Some(current);
            if step.op == Op::Click {
                thread::sleep(Duration::from_millis(175))
            }
            if matches!(step.op, Op::Read | Op::Changed) {
                return result["value"]
                    .as_str()
                    .map(|s| Some(s.to_owned()))
                    .ok_or_else(system_error);
            }
            return Ok(None);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_implicit_launch_or_prompt_on_invalid_bundle() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(Desktop::attach(tmp.path()).unwrap().inspect().is_err());
        assert!(pid(&json!({"pid":0})).is_err());
        assert_eq!(pid(&json!({"pid":123})).unwrap(), 123);
    }
}
