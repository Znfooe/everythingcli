//! Strongly typed, in-process RPC for the bundled local page. No local HTTP port.
use crate::{
    Error, Result, catalog,
    engine::{self, Trial},
    flow::{Args, Flow},
    native::Desktop,
    store::{Preferences, Store},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Request {
    Snapshot,
    Rendered,
    Scan {
        path: PathBuf,
    },
    Add {
        exe: PathBuf,
        id: String,
        launch: bool,
        inspect: bool,
        archive_root: Option<PathBuf>,
    },
    Permissions {
        id: String,
        launch: bool,
        inspect: bool,
        archive_root: Option<PathBuf>,
    },
    Remove {
        id: String,
    },
    Forget {
        id: String,
        action: String,
    },
    Run {
        id: String,
        action: String,
        args: Args,
    },
    Controls {
        id: String,
    },
    Capture {
        id: String,
    },
    Trial {
        id: String,
        flow: Flow,
        args: Args,
    },
    Publish,
    Discard,
    Clear,
    Preferences {
        prefs: Preferences,
    },
    Pick {
        kind: String,
        start: Option<PathBuf>,
        name: Option<String>,
    },
    Import,
    Export {
        id: String,
        action: String,
    },
}

enum Selection {
    Folder,
    File,
    Save,
}
type PickDialog = Box<dyn Fn(Selection, rfd::FileDialog) -> Option<PathBuf> + Send>;

pub struct Session {
    pub store: Store,
    dir: PathBuf,
    first_path: Option<PathBuf>,
    trial: Option<Trial>,
    dialog: PickDialog,
}

fn preview(mut result: Value) -> Value {
    let path = result["path"].as_str().map(Path::new);
    if let Some(p) = path
        && p.extension().is_some_and(|v| v.eq_ignore_ascii_case("png"))
        && result["bytes"].as_u64().is_some_and(|n| n <= 2_000_000)
        && let Ok(bytes) = fs::read(p)
        && bytes.len() <= 2_000_000
        && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
    {
        result["preview"] = json!(format!("data:image/png;base64,{}", STANDARD.encode(bytes)));
    }
    result
}

fn read_flow(path: &Path) -> Result<Flow> {
    if path.metadata()?.len() > 256 * 1024 {
        return Err(Error::bad("动作文件超过 256 KB。"));
    }
    let f: Flow = serde_json::from_str(fs::read_to_string(path)?.trim_start_matches('\u{feff}'))?;
    f.validate()?;
    Ok(f)
}

impl Session {
    // An opt-in native runner check. The page can neither supply a file name
    // nor replace a file. Normal desktop sessions never write this receipt.
    fn receipt(&self) -> Option<PathBuf> {
        let expected = self.store.home.join("smoke-ready.json");
        let specified = std::env::var_os("EVERYTHINGCLI_SMOKE_FILE")?;
        (std::env::var_os("EVERYTHINGCLI_HOME").is_some() && Path::new(&specified) == expected)
            .then_some(expected)
    }
    pub fn new(store: Store, dir: PathBuf, first_path: Option<PathBuf>) -> Self {
        Self {
            store,
            dir,
            first_path,
            trial: None,
            dialog: Box::new(|mode, file| match mode {
                Selection::Folder => file.pick_folder(),
                Selection::File => file.pick_file(),
                Selection::Save => file.save_file(),
            }),
        }
    }
    pub fn handle(&mut self, message: Value) -> Result<Value> {
        let request = serde_json::from_value(message)?;
        self.invoke(request)
    }
    fn invoke(&mut self, request: Request) -> Result<Value> {
        let store = &self.store;
        match request {
            Request::Snapshot => {
                let mut snap = store.snapshot()?;
                #[cfg(windows)]
                let example = {
                    let bundled = self.dir.join("examples").join("LabelDesk.exe");
                    let local = self.dir.join("labeldesk.exe");
                    if bundled.is_file() {
                        Some(bundled)
                    } else if local.is_file() {
                        Some(local)
                    } else {
                        None
                    }
                };
                #[cfg(target_os = "macos")]
                let example = self
                    .dir
                    .parent()
                    .map(|p| p.join("Helpers/LabelDesk.app"))
                    .filter(|p| p.is_dir());
                snap["example"] = json!(example);
                snap["platform"] = json!(std::env::consts::OS);
                snap["renderCheck"] = json!(self.receipt().is_some());
                snap["cli"] = json!(
                    self.dir
                        .join(format!("everythingcli{}", std::env::consts::EXE_SUFFIX))
                );
                snap["version"] = json!(env!("CARGO_PKG_VERSION"));
                snap["playerExample"] =
                    serde_json::from_str(include_str!("../examples/read-nav.json"))?;
                snap["initial"] = json!(self.first_path.take());
                return Ok(snap);
            }
            Request::Rendered => {
                let path = self
                    .receipt()
                    .ok_or_else(|| Error::bad("未启用启动验证。"))?;
                serde_json::to_writer(
                    fs::File::create_new(path)?,
                    &json!({"ok":true,"platform":std::env::consts::OS}),
                )?;
            }
            Request::Scan { path } => return Ok(serde_json::to_value(catalog::scan(&path)?)?),
            Request::Add {
                exe,
                id,
                launch,
                inspect,
                archive_root,
            } => {
                return Ok(store
                    .add(&id, &exe, launch, inspect, archive_root.as_deref())?
                    .describe());
            }
            Request::Permissions {
                id,
                launch,
                inspect,
                archive_root,
            } => store.permissions(&id, launch, inspect, archive_root.as_deref())?,
            Request::Remove { id } => store.remove(&id)?,
            Request::Forget { id, action } => store.forget(&id, &action)?,
            Request::Run { id, action, args } => {
                return engine::run(store, &id, &action, &args).map(preview);
            }
            Request::Controls { id } => return engine::teaching_controls(store, &id),
            Request::Capture { id } => {
                let app = store.app(&id)?;
                app.check()?;
                let _lock = store.action_lock(&app)?;
                let c = Desktop::attach(&app.path)?.under_pointer()?;
                return Ok(json!({"control":c}));
            }
            Request::Trial { id, flow, args } => {
                self.trial = None;
                let trial = Trial::test(store, &id, flow, &args)?;
                let result = preview(trial.outcome.clone());
                self.trial = Some(trial);
                return Ok(result);
            }
            Request::Publish => {
                return self
                    .trial
                    .take()
                    .ok_or_else(|| Error::new("NO_TRIAL", "请先试运行。"))?
                    .publish(store);
            }
            Request::Discard => self.trial = None,
            Request::Clear => store.clear()?,
            Request::Preferences { prefs } => store.preferences(prefs)?,
            Request::Pick { kind, start, name } => {
                let mut dialog = rfd::FileDialog::new();
                if let Some(dir) = start.filter(|s| s.is_dir()) {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(name) = name {
                    dialog = dialog.set_file_name(name)
                }
                let path = match kind.as_str() {
                    "folder" => {
                        (self.dialog)(Selection::Folder, dialog.set_title("选择本地文件夹"))
                    }
                    #[cfg(windows)]
                    "exe" => (self.dialog)(
                        Selection::File,
                        dialog
                            .set_title("选择主程序")
                            .add_filter("Windows 程序", &["exe"]),
                    ),
                    #[cfg(target_os = "macos")]
                    "exe" => (self.dialog)(
                        Selection::File,
                        dialog
                            .set_title("选择 Mac 应用")
                            .add_filter("Mac 应用", &["app"]),
                    ),
                    "file" => (self.dialog)(Selection::File, dialog.set_title("选择输入文件")),
                    "out" => (self.dialog)(Selection::Save, dialog.set_title("选择新建文件路径")),
                    _ => return Err(Error::bad("未知选择类型。")),
                };
                return Ok(json!({"path":path}));
            }
            Request::Import => {
                let Some(path) = (self.dialog)(
                    Selection::File,
                    rfd::FileDialog::new()
                        .set_title("导入动作草稿（需重新验证）")
                        .add_filter("JSON", &["json"]),
                ) else {
                    return Ok(json!({"flow":null}));
                };
                let mut flow = read_flow(&path)?;
                // Permission roots are never transferred between installations.
                flow.read_root = None;
                flow.write_root = None;
                return Ok(json!({"flow":flow}));
            }
            Request::Export { id, action } => {
                let a = store.app(&id)?;
                let flow = a.flows.get(&action).ok_or_else(crate::store::unavailable)?;
                let Some(path) = (self.dialog)(
                    Selection::Save,
                    rfd::FileDialog::new()
                        .set_title("另存为动作草稿")
                        .add_filter("JSON", &["json"])
                        .set_file_name(format!("{}-{}.json", id, action)),
                ) else {
                    return Ok(json!({"path":null}));
                };
                let mut copy = flow.clone();
                // A placeholder denotes a required grant but does not disclose its location.
                if copy.read_root.is_some() {
                    copy.read_root = Some(PathBuf::from("select-folder"))
                }
                if copy.write_root.is_some() {
                    copy.write_root = Some(PathBuf::from("select-folder"))
                }
                let f = fs::File::create_new(&path)?;
                serde_json::to_writer_pretty(f, &copy)?;
                return Ok(json!({"path":path}));
            }
        }
        Ok(json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn player_example_is_a_single_read_only_unpublished_step() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let mut ui = Session::new(Store::at(dir.to_owned()).unwrap(), dir.to_owned(), None);
        let snap = ui.handle(json!({"type":"snapshot"})).unwrap();
        let f: Flow = serde_json::from_value(snap["playerExample"].clone()).unwrap();
        f.validate().unwrap();
        assert!(f.read_root.is_none() && f.write_root.is_none());
        assert_eq!(f.steps.len(), 1);
        assert_eq!(f.steps[0].op, crate::flow::Op::Read);
        assert!(f.steps[0].target.name.ends_with("首页"));
        assert_eq!(
            ui.handle(json!({"type":"publish"})).unwrap_err().code,
            "NO_TRIAL"
        );
    }
    #[test]
    #[cfg(windows)]
    fn file_picker_and_flow_transfer_are_separate_from_permission_grants() {
        let temp = tempfile::tempdir().unwrap();
        let d = temp.path();
        let store = Store::at(d.to_owned()).unwrap();
        let exe = d.join("labeldesk.exe");
        fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let a = store.add("fixture", &exe, false, false, None).unwrap();
        let mut ui = Session::new(store, d.to_owned(), None);
        let snapshot = ui.handle(json!({"type":"snapshot"})).unwrap();
        assert_eq!(snapshot["example"], json!(exe));
        let publish_path = d.join("flow.json");
        let chosen = publish_path.clone();
        ui.dialog = Box::new(move |_, _| Some(chosen.clone()));
        for kind in ["folder", "exe", "file", "out"] {
            let picked = ui
                .handle(json!({"type":"pick","kind":kind,"start":d,"name":"test"}))
                .unwrap();
            assert_eq!(picked["path"], json!(publish_path));
        }
        let flow: Flow = serde_json::from_value(json!({
            "name":"sample","title":"Export","readRoot":d,"writeRoot":d,"format":"png",
            "steps":[
                {"op":"input","target":{"kind":"Edit","name":"","id":"1","class":""}},
                {"op":"output","target":{"kind":"Edit","name":"","id":"2","class":""}},
                {"op":"click","target":{"kind":"Button","name":"Go","id":"3","class":""}}
            ]
        }))
        .unwrap();
        ui.store.install(&a, flow).unwrap();
        let export = json!({"type":"export","id":"fixture","action":"sample"});
        let import = json!({"type":"import"});
        let saved = ui.handle(export.clone()).unwrap();
        assert_eq!(saved["path"], json!(publish_path));
        assert!(ui.handle(export.clone()).is_err());
        let exported = read_flow(&publish_path).unwrap();
        assert_eq!(exported.read_root, Some(PathBuf::from("select-folder")));
        assert_eq!(exported.write_root, Some(PathBuf::from("select-folder")));
        let imported = ui.handle(import.clone()).unwrap();
        assert_eq!(imported["flow"]["name"], "sample");
        assert!(imported["flow"]["readRoot"].is_null() && imported["flow"]["writeRoot"].is_null());
        assert!(ui.handle(json!({"type":"publish"})).is_err());
        ui.dialog = Box::new(|_, _| None);
        assert!(ui.handle(import).unwrap()["flow"].is_null());
        assert!(ui.handle(export).unwrap()["path"].is_null());
    }
    #[test]
    #[cfg(windows)]
    fn local_messages_and_permissions_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::at(d.path().to_owned()).unwrap();
        let target = d.path().join("test.exe");
        fs::copy(std::env::current_exe().unwrap(), &target).unwrap();
        let mut ui = Session::new(store, d.path().to_owned(), Some(target.clone()));
        let init = ui.handle(json!({"type":"snapshot"})).unwrap();
        assert_eq!(init["initial"], json!(target));
        let scan = ui.handle(json!({"type":"scan","path":target})).unwrap();
        assert_eq!(scan["recommended"], 0);
        ui.handle(json!({"type":"add","exe":target,"id":"test","launch":false,"inspect":false}))
            .unwrap();
        assert!(
            ui.handle(json!({"type":"run","id":"test","action":"launch","args":{}}))
                .is_err()
        );
        ui.handle(json!({"type":"permissions","id":"test","launch":true,"inspect":false}))
            .unwrap();
        ui.handle(json!({"type":"preferences","prefs":{"theme":"dark","solid":true}}))
            .unwrap();
        let view = ui.handle(json!({"type":"snapshot"})).unwrap();
        assert!(view["initial"].is_null());
        assert_eq!(view["apps"][0]["launch"], true);
        assert_eq!(view["prefs"]["theme"], "dark");
        assert_eq!(view["history"][0]["code"], "ACTION_UNAVAILABLE");
        assert!(ui.handle(json!({"type":"controls","id":"test"})).is_err());
        assert!(ui.handle(json!({"type":"pick","kind":"unknown"})).is_err());
        assert!(
            ui.handle(json!({"type":"forget","id":"test","action":"launch"}))
                .is_err()
        );
        ui.handle(json!({"type":"discard"})).unwrap();
        assert_eq!(
            ui.handle(json!({"type":"publish"})).unwrap_err().code,
            "NO_TRIAL"
        );
        assert!(ui.handle(json!({"type":"executeShell"})).is_err());
        assert!(ui.handle(json!({"type":"rendered"})).is_err());
        ui.handle(json!({"type":"clear"})).unwrap();
        ui.handle(json!({"type":"remove","id":"test"})).unwrap();
        assert_eq!(
            ui.handle(json!({"type":"snapshot"})).unwrap()["apps"],
            json!([])
        );
    }
    #[test]
    fn preview_and_import_guards() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("x.png");
        fs::write(&png, b"\x89PNG\r\n\x1a\n").unwrap();
        assert!(
            preview(json!({"path":png,"bytes":8}))["preview"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;")
        );
        assert_eq!(preview(json!({})), json!({}));
        let path = dir.path().join("test.json");
        fs::write(&path,r#"{"name":"read","title":"Read","steps":[{"op":"read","target":{"id":"x","class":"","kind":"Text","name":""}}]}"#).unwrap();
        assert_eq!(read_flow(&path).unwrap().name, "read");
        fs::write(&path, vec![b'a'; 270000]).unwrap();
        assert!(read_flow(&path).is_err())
    }
}
