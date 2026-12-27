//! Synthetic platform fixtures for Windows adapter tests. No user's application is opened.
use crate::{
    engine::{self, Trial},
    flow::{Args, Flow, Op, Step},
    store::Store,
};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::{PCWSTR, w},
};

unsafe extern "system" fn delay_result(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: handling messages solely on the unit fixture window.
    unsafe {
        if msg == WM_COMMAND && w.0 == 102 {
            SetTimer(Some(hwnd), 1, 520, None);
            return LRESULT(0);
        }
        if msg == WM_TIMER && w.0 == 1 {
            let _ = KillTimer(Some(hwnd), 1);
            if let (Ok(input), Ok(output)) =
                (GetDlgItem(Some(hwnd), 101), GetDlgItem(Some(hwnd), 103))
            {
                let mut buf = [0u16; 128];
                GetWindowTextW(input, &mut buf);
                let _ = SetWindowTextW(output, PCWSTR(buf.as_ptr()));
            }
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}

pub fn seven_zip() -> PathBuf {
    std::env::var_os("EVERYTHINGCLI_TEST_7Z")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\7-Zip\7z.exe"))
}

#[test]
fn fake_window_process() {
    let Some(root) = std::env::var_os("EVERYTHINGCLI_FIXTURE_OWNED").map(PathBuf::from) else {
        return;
    };
    // SAFETY: all controls and their message loop belong to this short-lived test process.
    unsafe {
        let name = w!("WindowFixture");
        let class = WNDCLASSW {
            lpszClassName: name,
            lpfnWndProc: Some(delay_result),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0);
        let parent = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            name,
            w!("everythingcli unit control fixture"),
            WS_OVERLAPPEDWINDOW,
            34,
            34,
            360,
            278,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        for (class, title, id, y, extra) in [
            (w!("EDIT"), w!("original"), 101, 10, 0),
            (w!("BUTTON"), w!("Apply"), 102, 45, 0),
            (w!("STATIC"), w!("Visible"), 103, 86, 0),
            (w!("EDIT"), w!("private"), 104, 120, ES_PASSWORD as u32),
            (w!("EDIT"), w!("read only"), 105, 155, ES_READONLY as u32),
        ] {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                title,
                WS_VISIBLE | WS_CHILD | WINDOW_STYLE(extra),
                14,
                y,
                275,
                30,
                Some(parent),
                Some(HMENU(id as usize as *mut _)),
                None,
                None,
            )
            .unwrap();
        }
        // Keep the synthetic fixture behind normal desktop windows even during a long run.
        SetWindowPos(
            parent,
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
        .unwrap();
        fs::write(root.join("ready"), "ok").unwrap();
        let start = Instant::now();
        let mut msg = MSG::default();
        while start.elapsed() < Duration::from_secs(120)
            && !root.join("stop").is_file()
            && IsWindow(Some(parent)).as_bool()
        {
            if root.join("minimize").is_file() && !IsIconic(parent).as_bool() {
                let _ = ShowWindow(parent, SW_SHOWMINNOACTIVE);
                fs::write(root.join("minimized"), "ok").unwrap();
            }
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            thread::sleep(Duration::from_millis(5));
        }
        let _ = DestroyWindow(parent);
    }
}

struct Fixture(std::process::Child, PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::write(self.1.join("stop"), "stop");
        let _ = self.0.wait();
    }
}

#[test]
fn uia_guarded_value_invoke_read_and_publication() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("WindowFixture.exe");
    fs::copy(std::env::current_exe().unwrap(), &path).unwrap();
    let store = Store::at(d.path().join("isolated")).unwrap();
    store.add("fixture", &path, false, true, None).unwrap();
    let child = Command::new(&path)
        .env("EVERYTHINGCLI_FIXTURE_OWNED", d.path())
        .args(["--exact", "platform_tests::fake_window_process"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let _fixture = Fixture(child, d.path().to_owned());
    let start = Instant::now();
    while !d.path().join("ready").exists() {
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(20));
    }
    crate::native::tests::check_fixture(&path, pid);
    let v = engine::teaching_controls(&store, "fixture").unwrap();
    let controls = v["controls"].as_array().unwrap();
    assert!(!v.to_string().contains("private"));
    let step = |id: &str, op| {
        let item = controls
            .iter()
            .find(|c| c["target"]["id"] == id)
            .unwrap_or_else(|| panic!("{v}"));
        Step {
            op,
            param: if op == Op::Text {
                "text".into()
            } else {
                String::new()
            },
            target: serde_json::from_value(item["target"].clone()).unwrap(),
        }
    };
    assert!(!controls.iter().any(|c| c["target"]["id"] == "104"));
    let plan = Flow {
        name: "change".into(),
        title: "Change text".into(),
        read_root: None,
        write_root: None,
        format: String::new(),
        steps: vec![
            step("101", Op::Text),
            step("102", Op::Click),
            step("103", Op::Changed),
        ],
    };
    let mut params = Args::from([("text".into(), "新内容".into())]);
    let test = Trial::test(&store, "fixture", plan.clone(), &params).unwrap();
    assert_eq!(test.outcome["value"], "新内容");
    test.publish(&store).unwrap();
    assert_eq!(
        Trial::test(&store, "fixture", plan, &params)
            .err()
            .unwrap()
            .code,
        "ACTION_EXISTS"
    );
    params.insert("text".into(), "updated".into());
    assert_eq!(
        engine::run(&store, "fixture", "change", &params).unwrap()["value"],
        "updated"
    );
    let bad = Flow {
        name: "incorrect".into(),
        title: "Guard".into(),
        read_root: None,
        write_root: None,
        format: String::new(),
        steps: vec![step("103", Op::Click), step("103", Op::Read)],
    };
    assert_eq!(
        Trial::test(&store, "fixture", bad, &Args::new())
            .err()
            .unwrap()
            .code,
        "CONTROL_UNSUPPORTED"
    );
    let read = Flow {
        name: "status".into(),
        title: "Guard".into(),
        read_root: None,
        write_root: None,
        format: String::new(),
        steps: vec![step("101", Op::Read)],
    };
    assert_eq!(
        Trial::test(&store, "fixture", read.clone(), &Args::new())
            .unwrap()
            .outcome["value"],
        "updated"
    );
    confirm_trial_transactions(&store, &read);

    // The adapter must refuse rather than attempt to restore a minimized window.
    fs::write(d.path().join("minimize"), "now").unwrap();
    let start = Instant::now();
    while !d.path().join("minimized").exists() {
        assert!(start.elapsed() < Duration::from_secs(4));
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        engine::teaching_controls(&store, "fixture")
            .unwrap_err()
            .code,
        "WINDOW_MINIMIZED"
    );
}

fn confirm_trial_transactions(store: &Store, plan: &Flow) {
    use serde_json::Value;
    let file = store.home.join("draft.json");
    let params = store.home.join("params.json");
    fs::write(&file, serde_json::to_vec(plan).unwrap()).unwrap();
    fs::write(&params, "{}").unwrap();
    let cli = |args: &[&str], input: &[u8]| {
        let mut out = vec![];
        let mut diag = vec![];
        let words = ["everythingcli", "--json", "apps"]
            .into_iter()
            .chain(args.iter().copied())
            .map(Into::into)
            .collect();
        assert_eq!(
            crate::command::execute(words, Some(&store.home), input, &mut out, &mut diag),
            0,
            "{out:?}"
        );
        if args[0] == "teach" {
            assert!(String::from_utf8(diag).unwrap().contains("PUBLISH"));
        }
        serde_json::from_slice::<Value>(&out).unwrap()
    };
    let file = file.to_str().unwrap();
    let canceled = cli(&["teach", "fixture", file, "--yes"], b"NO\n");
    assert_eq!(canceled["published"], false);
    assert!(!store.app("fixture").unwrap().flows.contains_key("status"));
    let published = cli(
        &[
            "teach",
            "fixture",
            file,
            "--params",
            params.to_str().unwrap(),
            "--yes",
        ],
        b"PUBLISH\n",
    );
    assert_eq!(published["action"], "status");
    assert_eq!(
        cli(&["forget", "fixture", "status", "--yes"], b"")["removed"],
        "status"
    );
    #[cfg(feature = "desktop")]
    {
        use serde_json::json;
        let mut ui = crate::bridge::Session::new(store.clone(), store.home.clone(), None);
        let m = json!({"type":"trial","id":"fixture","flow":plan,"args":{}});
        assert_eq!(ui.handle(m.clone()).unwrap()["value"], "updated");
        ui.handle(json!({"type":"discard"})).unwrap();
        assert_eq!(
            ui.handle(json!({"type":"publish"})).unwrap_err().code,
            "NO_TRIAL"
        );
        ui.handle(m).unwrap();
        assert_eq!(
            ui.handle(json!({"type":"publish"})).unwrap()["action"],
            "status"
        );
        assert_eq!(
            ui.handle(json!({"type":"publish"})).unwrap_err().code,
            "NO_TRIAL"
        );
        ui.handle(json!({"type":"forget","id":"fixture","action":"status"}))
            .unwrap();
        assert!(!store.app("fixture").unwrap().flows.contains_key("status"));
    }
}

#[test]
fn launch_reports_missing_entry() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(
        crate::native::launch(&d.path().join("missing.exe"))
            .unwrap_err()
            .code,
        "LAUNCH_FAILED"
    );
}
