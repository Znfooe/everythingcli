//! Windows UI Automation, intentionally limited to visible non-password controls in
//! windows owned by the registered executable. No global mouse/keyboard listeners.
use crate::{
    Error, Result,
    flow::{Driver, Op, Selector, Step},
};
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
        UI::{
            Accessibility::*,
            WindowsAndMessaging::{
                EnumWindows, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindowVisible,
            },
        },
    },
    core::{BOOL, BSTR, PWSTR},
};

impl From<windows::core::Error> for Error {
    fn from(e: windows::core::Error) -> Self {
        Self::new("WINDOWS_ERROR", e.to_string())
    }
}

#[derive(Debug, Serialize, Clone)]
pub struct Control {
    pub label: String,
    pub target: Selector,
    pub writable: bool,
    pub clickable: bool,
    pub unique: bool,
}

fn image(pid: u32) -> Option<PathBuf> {
    let mut wide = vec![0u16; 32768];
    let mut len = wide.len() as u32;
    // SAFETY: Query only the process image name. The handle is closed on both paths.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let q =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(wide.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        q.ok()?;
    }
    Some(PathBuf::from(
        String::from_utf16(&wide[..len as usize]).ok()?,
    ))
}

unsafe extern "system" fn collect(hwnd: HWND, arg: LPARAM) -> BOOL {
    // SAFETY: EnumWindows is synchronous. The caller passes a live, exclusively
    // borrowed Vec<HWND>, and this callback never retains the pointer.
    unsafe {
        if IsWindowVisible(hwnd).as_bool() {
            (*(arg.0 as *mut Vec<HWND>)).push(hwnd);
        }
    }
    BOOL(1)
}
fn owner(hwnd: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: only the window handle and an out parameter are passed.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}
fn windows_for(path: &Path) -> Result<Vec<(HWND, u32)>> {
    let mut all = Vec::<HWND>::new();
    // SAFETY: collect only appends to this vector during EnumWindows.
    unsafe {
        EnumWindows(Some(collect), LPARAM((&mut all as *mut Vec<HWND>) as isize))?;
    }
    let mut images = HashMap::new();
    let mut matches = vec![];
    let mut minimized = false;
    for hwnd in all {
        let pid = owner(hwnd);
        if pid == 0 || pid == std::process::id() {
            continue;
        }
        if images.entry(pid).or_insert_with(|| image(pid)).as_deref() != Some(path) {
            continue;
        }
        // SAFETY: these calls are read-only and accept transient HWNDs.
        if unsafe { IsIconic(hwnd).as_bool() } {
            minimized = true;
            continue;
        }
        if unsafe { IsHungAppWindow(hwnd).as_bool() } {
            return Err(Error::new("WINDOW_BUSY", "目标窗口没有响应。"));
        }
        matches.push((hwnd, pid));
    }
    if matches.is_empty() {
        return Err(if minimized {
            Error::new("WINDOW_MINIMIZED", "请先将目标软件从最小化状态还原。")
        } else {
            Error::new("WINDOW_NOT_FOUND", "请先打开已登记的软件并显示目标窗口。")
        });
    }
    Ok(matches)
}

#[allow(non_upper_case_globals)]
fn kind(id: UIA_CONTROLTYPE_ID) -> Option<&'static str> {
    Some(match id {
        UIA_ButtonControlTypeId => "Button",
        UIA_EditControlTypeId => "Edit",
        UIA_TextControlTypeId => "Text",
        UIA_MenuItemControlTypeId => "MenuItem",
        UIA_HyperlinkControlTypeId => "Link",
        UIA_TabItemControlTypeId => "Tab",
        UIA_ListItemControlTypeId => "ListItem",
        UIA_RadioButtonControlTypeId => "Radio",
        UIA_TreeItemControlTypeId => "TreeItem",
        UIA_ComboBoxControlTypeId => "ComboBox",
        UIA_CheckBoxControlTypeId => "CheckBox",
        UIA_DocumentControlTypeId => "Document",
        UIA_CustomControlTypeId => "Custom",
        _ => return None,
    })
}
fn supports(el: &IUIAutomationElement, prop: UIA_PROPERTY_ID) -> bool {
    // SAFETY: cached properties are requested before enumeration, with COM initialized.
    unsafe { el.GetCachedPropertyValue(prop) }
        .ok()
        .and_then(|v| bool::try_from(&v).ok())
        .unwrap_or(false)
}
fn summarize(el: &IUIAutomationElement, pid: u32) -> Option<Control> {
    // SAFETY: called only on the creating MTA thread and only on cached elements.
    unsafe {
        if el.CachedProcessId().ok()? as u32 != pid
            || el.CachedIsOffscreen().ok()?.as_bool()
            || el.CachedIsPassword().ok()?.as_bool()
            || !el.CachedIsEnabled().ok()?.as_bool()
        {
            return None;
        }
        let kind = kind(el.CachedControlType().ok()?)?.to_owned();
        let id = el.CachedAutomationId().ok()?.to_string();
        let class = el.CachedClassName().ok()?.to_string();
        let title = el.CachedName().ok()?.to_string().trim().to_owned();
        if (id.is_empty() && title.is_empty())
            || [&id, &title, &class].iter().any(|s| s.len() > 1024)
        {
            return None;
        }
        let writable = matches!(kind.as_str(), "Edit" | "ComboBox")
            && supports(el, UIA_IsValuePatternAvailablePropertyId)
            && !supports(el, UIA_ValueIsReadOnlyPropertyId);
        let clickable = !matches!(kind.as_str(), "Edit" | "Document" | "Text")
            && (supports(el, UIA_IsInvokePatternAvailablePropertyId)
                || supports(el, UIA_IsSelectionItemPatternAvailablePropertyId));
        // IDs are preferable to display text for changing readouts. Never use an
        // editable value as a selector. Keep button captions to detect a changed action.
        let name = if !id.is_empty() && !clickable {
            String::new()
        } else {
            title.clone()
        };
        let label = if title.is_empty() {
            format!("{kind} · {id}")
        } else {
            title
        };
        Some(Control {
            target: Selector {
                id,
                class,
                kind,
                name,
            },
            label,
            writable,
            clickable,
            unique: true,
        })
    }
}
fn ambiguous() -> Error {
    Error::new(
        "CONTROL_AMBIGUOUS",
        "存在多个相同的控件，请关闭重复窗口或重新示范。",
    )
}
fn locate<'a>(controls: &'a [Node], target: &Selector) -> Result<&'a Node> {
    let mut found = controls.iter().filter(|c| c.info.target == *target);
    let first = found.next().ok_or_else(|| {
        Error::new(
            "CONTROL_MISSING",
            "当前窗口中找不到此控件，请检查界面或重新示范。",
        )
    })?;
    if found.next().is_some() {
        return Err(ambiguous());
    }
    Ok(first)
}

struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: paired with one successful CoInitializeEx on this thread.
        unsafe { CoUninitialize() }
    }
}
pub struct Desktop {
    path: PathBuf,
    bound_pid: Option<u32>,
    api: IUIAutomation2,
    _com: Com,
}
struct Node {
    info: Control,
    el: IUIAutomationElement,
    hwnd: HWND,
    pid: u32,
}

impl Desktop {
    pub fn attach(path: &Path) -> Result<Self> {
        // SAFETY: initialized on a CLI or worker thread, never the WebView's STA.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let guard = Com;
            let api: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            api.SetConnectionTimeout(2500)?;
            api.SetTransactionTimeout(3500)?;
            Ok(Self {
                path: path.to_owned(),
                bound_pid: None,
                api,
                _com: guard,
            })
        }
    }
    fn nodes(&self) -> Result<Vec<Node>> {
        let mut nodes = Vec::new();
        let mut windows = windows_for(&self.path)?;
        if let Some(bound) = self.bound_pid {
            windows.retain(|(_, pid)| *pid == bound);
            if windows.is_empty() {
                return Err(Error::new(
                    "INSTANCE_CHANGED",
                    "已绑定的软件实例已关闭，未切换到其他窗口。",
                ));
            }
        }
        // SAFETY: the request, elements and automation client remain in this MTA.
        unsafe {
            let cache = self.api.CreateCacheRequest()?;
            for property in [
                UIA_ProcessIdPropertyId,
                UIA_ControlTypePropertyId,
                UIA_IsPasswordPropertyId,
                UIA_IsEnabledPropertyId,
                UIA_IsOffscreenPropertyId,
                UIA_AutomationIdPropertyId,
                UIA_ClassNamePropertyId,
                UIA_NamePropertyId,
                UIA_IsInvokePatternAvailablePropertyId,
                UIA_IsSelectionItemPatternAvailablePropertyId,
                UIA_IsValuePatternAvailablePropertyId,
                UIA_ValueIsReadOnlyPropertyId,
            ] {
                cache.AddProperty(property)?;
            }
            let condition = self.api.ControlViewCondition()?;
            let mut visited = 0;
            for (hwnd, pid) in windows {
                let root = self.api.ElementFromHandle(hwnd)?;
                if root.CurrentProcessId()? as u32 != pid {
                    continue;
                }
                let elements = root.FindAllBuildCache(TreeScope_Descendants, &condition, &cache)?;
                let count = elements.Length()?;
                visited += count;
                if visited > 6000 {
                    return Err(Error::new(
                        "TOO_MANY_CONTROLS",
                        "当前窗口过于复杂，请收起多余内容后重试。",
                    ));
                }
                for index in 0..count {
                    let el = elements.GetElement(index)?;
                    if let Some(info) = summarize(&el, pid) {
                        nodes.push(Node {
                            info,
                            el,
                            hwnd,
                            pid,
                        });
                    }
                }
            }
        }
        Ok(nodes)
    }
    #[cfg(feature = "desktop")]
    pub fn under_pointer(&self) -> Result<Control> {
        use windows::Win32::{
            Foundation::POINT,
            UI::WindowsAndMessaging::{GetCursorPos, WindowFromPoint},
        };
        let mut pt = POINT::default();
        // SAFETY: only a cursor position and the owning window are queried. No input hook.
        let hwnd = unsafe {
            GetCursorPos(&mut pt)?;
            WindowFromPoint(pt)
        };
        self.at_point(pt, owner(hwnd))
    }
    #[cfg(feature = "desktop")]
    fn at_point(&self, pt: windows::Win32::Foundation::POINT, pid: u32) -> Result<Control> {
        if image(pid).as_deref() != Some(&self.path) {
            return Err(Error::new("NOT_TARGET", "指针未停在已选择的软件上。"));
        }
        let nodes = self.nodes()?;
        let mut hits = vec![];
        for node in nodes.iter().filter(|n| n.pid == pid) {
            // SAFETY: the UIA client and node are both alive on this thread.
            if let Ok(r) = unsafe { node.el.CurrentBoundingRectangle() }
                && pt.x >= r.left
                && pt.x < r.right
                && pt.y >= r.top
                && pt.y < r.bottom
            {
                hits.push((
                    (i64::from(r.right) - i64::from(r.left))
                        .saturating_mul(i64::from(r.bottom) - i64::from(r.top)),
                    node,
                ))
            }
        }
        let node = hits
            .iter()
            .min_by_key(|v| v.0)
            .ok_or_else(|| Error::new("CONTROL_MISSING", "此处没有可定位的界面控件。"))?
            .1;
        locate(&nodes, &node.info.target)?;
        Ok(node.info.clone())
    }
    pub fn inspect(&self) -> Result<Vec<Control>> {
        let mut nodes = self.nodes()?;
        // Some Chromium windows build their accessibility tree on the first request.
        for _ in 0..5 {
            if !nodes.is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(300));
            nodes = self.nodes()?;
        }
        let mut counts = HashMap::new();
        for node in &nodes {
            *counts.entry(&node.info.target).or_insert(0) += 1
        }
        Ok(nodes
            .iter()
            .map(|n| Control {
                unique: counts[&n.info.target] == 1,
                ..n.info.clone()
            })
            .collect())
    }
    fn perform(&self, n: &Node, op: Op, value: Option<&str>) -> Result<Option<String>> {
        let el = &n.el;
        // SAFETY: revalidate the same process/window and control immediately before the action.
        unsafe {
            if owner(n.hwnd) != n.pid
                || image(n.pid).as_deref() != Some(&self.path)
                || el.CurrentProcessId()? as u32 != n.pid
                || el.CurrentIsPassword()?.as_bool()
                || el.CurrentIsOffscreen()?.as_bool()
                || !el.CurrentIsEnabled()?.as_bool()
                || el.CurrentAutomationId()? != n.info.target.id.as_str()
                || el.CurrentClassName()? != n.info.target.class.as_str()
                || kind(el.CurrentControlType()?) != Some(n.info.target.kind.as_str())
                || (!n.info.target.name.is_empty()
                    && el.CurrentName()?.to_string().trim() != n.info.target.name)
            {
                return Err(Error::new(
                    "CONTROL_CHANGED",
                    "目标控件状态已改变，请重新定位。",
                ));
            }
            match op {
                Op::Text | Op::Input | Op::Output if n.info.writable => {
                    let pat: IUIAutomationValuePattern =
                        el.GetCurrentPatternAs(UIA_ValuePatternId)?;
                    if pat.CurrentIsReadOnly()?.as_bool() {
                        return Err(Error::bad("此控件只读。"));
                    }
                    let value = value.ok_or_else(|| Error::bad("缺少输入值。"))?;
                    pat.SetValue(&BSTR::from(value))?;
                    if pat.CurrentValue()? != value {
                        return Err(Error::new("VALUE_MISMATCH", "输入内容未被完整接受。"));
                    }
                }
                Op::Click if n.info.clickable => {
                    if let Ok(pat) =
                        el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    {
                        pat.Invoke()?;
                    } else {
                        el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                            UIA_SelectionItemPatternId,
                        )?
                        .Select()?;
                    }
                    thread::sleep(Duration::from_millis(175));
                }
                Op::Read | Op::Changed => {
                    let text = if matches!(n.info.target.kind.as_str(), "Edit" | "ComboBox") {
                        el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)?
                            .CurrentValue()?
                            .to_string()
                    } else {
                        el.CurrentName()?.to_string()
                    };
                    if text.len() > 8192 {
                        return Err(Error::new(
                            "RESULT_TOO_LARGE",
                            "结果超过 8192 字节，未返回内容。",
                        ));
                    }
                    return Ok(Some(text));
                }
                _ => return Err(Error::new("CONTROL_UNSUPPORTED", "此控件不支持指定操作。")),
            }
        }
        Ok(None)
    }
}
impl Driver for Desktop {
    fn act(&mut self, step: &Step, value: Option<&str>) -> Result<Option<String>> {
        let start = Instant::now();
        loop {
            let nodes = self.nodes()?;
            match locate(&nodes, &step.target) {
                Err(e)
                    if e.code == "CONTROL_MISSING" && start.elapsed() < Duration::from_secs(3) =>
                {
                    thread::sleep(Duration::from_millis(150))
                }
                Err(e) => return Err(e),
                Ok(node) => {
                    self.bound_pid = Some(node.pid);
                    return self.perform(node, step.op, value);
                }
            }
        }
    }
}

/// Start the exact approved binary without inheriting pipe handles from a calling
/// terminal or MCP host. The Windows GUI outlives the one-shot CLI command.
pub fn launch(path: &Path) -> Result<u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::System::Threading::{
            CREATE_NEW_PROCESS_GROUP, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW,
        },
        core::PCWSTR,
    };
    let exe: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let parent: Vec<_> = path
        .parent()
        .ok_or_else(|| Error::bad("无效的程序路径。"))?
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let mut cmd: Vec<_> = format!("\"{}\"", path.display())
        .encode_utf16()
        .chain([0])
        .collect();
    let info = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: all three buffers are terminated and valid across CreateProcessW. Windows
    // may edit the command line. Neither the process nor primary thread handle escapes.
    unsafe {
        CreateProcessW(
            PCWSTR(exe.as_ptr()),
            Some(PWSTR(cmd.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NEW_PROCESS_GROUP,
            None,
            PCWSTR(parent.as_ptr()),
            &info,
            &mut process,
        )
        .map_err(|e| Error::new("LAUNCH_FAILED", e.to_string()))?;
        let _ = CloseHandle(process.hThread);
        let _ = CloseHandle(process.hProcess);
    }
    Ok(process.dwProcessId)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    #[test]
    fn exposed_types_have_stable_identifiers() {
        for (id, name) in [
            (UIA_ButtonControlTypeId, "Button"),
            (UIA_EditControlTypeId, "Edit"),
            (UIA_TextControlTypeId, "Text"),
            (UIA_MenuItemControlTypeId, "MenuItem"),
            (UIA_HyperlinkControlTypeId, "Link"),
            (UIA_TabItemControlTypeId, "Tab"),
            (UIA_ListItemControlTypeId, "ListItem"),
            (UIA_RadioButtonControlTypeId, "Radio"),
            (UIA_TreeItemControlTypeId, "TreeItem"),
            (UIA_ComboBoxControlTypeId, "ComboBox"),
            (UIA_CheckBoxControlTypeId, "CheckBox"),
            (UIA_DocumentControlTypeId, "Document"),
            (UIA_CustomControlTypeId, "Custom"),
        ] {
            assert_eq!(kind(id), Some(name));
        }
        assert_eq!(kind(UIA_PaneControlTypeId), None);
        let failure: Error = windows::core::Error::from_hresult(windows::core::HRESULT(-1)).into();
        assert_eq!(failure.code, "WINDOWS_ERROR");
    }

    /// Only called on the private window fixture. No cursor movement, global input or
    /// interaction with any application on the user's desktop.
    pub(crate) fn check_fixture(path: &Path, pid: u32) {
        let mut desk = Desktop::attach(path).unwrap();
        let mut nodes = desk.nodes().unwrap();
        let field = nodes.iter().find(|n| n.info.target.id == "101").unwrap();
        assert_eq!(field.pid, pid);
        assert!(field.info.writable);
        // A provider can contain a larger value than our public parameters allow.
        // Never relay an unbounded edit buffer to an external client.
        desk.perform(field, Op::Text, Some(&"字".repeat(2800)))
            .unwrap();
        assert_eq!(
            desk.perform(field, Op::Read, None).unwrap_err().code,
            "RESULT_TOO_LARGE"
        );
        desk.perform(field, Op::Text, Some("original")).unwrap();
        let target = field.info.target.clone();
        #[cfg(feature = "desktop")]
        {
            use windows::Win32::Foundation::POINT;
            // SAFETY: field is a live child in this synthetic fixture, COM is initialized.
            let rect = unsafe { field.el.CurrentBoundingRectangle().unwrap() };
            let pt = POINT {
                x: rect.left + 4,
                y: rect.top + 4,
            };
            assert_eq!(desk.at_point(pt, pid).unwrap().target, target);
            assert_eq!(desk.at_point(pt, 0).unwrap_err().code, "NOT_TARGET");
            assert_eq!(
                desk.at_point(
                    POINT {
                        x: i32::MIN,
                        y: i32::MIN
                    },
                    pid
                )
                .unwrap_err()
                .code,
                "CONTROL_MISSING"
            );
        }
        let read_only = nodes.iter().find(|n| n.info.target.id == "105").unwrap();
        assert!(!read_only.info.writable);
        assert_eq!(
            desk.perform(read_only, Op::Text, Some("X"))
                .unwrap_err()
                .code,
            "CONTROL_UNSUPPORTED"
        );
        let mut absent = target.clone();
        absent.id = "missing".into();
        assert_eq!(
            locate(&nodes, &absent).err().unwrap().code,
            "CONTROL_MISSING"
        );
        let stale = nodes
            .iter_mut()
            .find(|n| n.info.target.id == "102")
            .unwrap();
        stale.info.target = target.clone();
        assert_eq!(
            desk.perform(stale, Op::Read, None).unwrap_err().code,
            "CONTROL_CHANGED"
        );
        assert_eq!(
            locate(&nodes, &target).err().unwrap().code,
            "CONTROL_AMBIGUOUS"
        );
        desk.bound_pid = Some(pid.wrapping_add(1));
        assert_eq!(desk.nodes().err().unwrap().code, "INSTANCE_CHANGED");
        desk.bound_pid = Some(pid);
        let step = Step {
            op: Op::Read,
            target: absent,
            param: String::new(),
        };
        assert_eq!(desk.act(&step, None).unwrap_err().code, "CONTROL_MISSING");
    }
}
