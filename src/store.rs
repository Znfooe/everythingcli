//! Portable JSON catalog. One locked, atomic replace per edit; no request payloads in history.
use crate::{Error, Result, catalog, flow::Flow, paths};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    fs::{self, File, TryLockError},
    io::Write,
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn stamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn digest(p: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    #[cfg(target_os = "macos")]
    let path = {
        let binary = crate::apple_catalog::entry(p)?;
        let info = paths::local(&p.join("Contents/Info.plist"))?;
        let mut metadata = File::open(info)?;
        hash.update(metadata.metadata()?.len().to_le_bytes());
        std::io::copy(&mut metadata, &mut hash)?;
        binary
    };
    #[cfg(windows)]
    let path = p;
    let mut f = File::open(path)?;
    std::io::copy(&mut f, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct App {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub version: String,
    pub fingerprint: String,
    pub launch: bool,
    pub inspect: bool,
    pub archive_root: Option<PathBuf>,
    pub flows: BTreeMap<String, Flow>,
    pub added: u64,
}

impl App {
    fn available(&self) -> bool {
        if cfg!(target_os = "macos") {
            self.path.is_dir()
        } else {
            self.path.is_file()
        }
    }
    pub fn check(&self) -> Result<()> {
        let file = paths::local(&self.path)
            .map_err(|_| Error::new("ENTRY_MISSING", "已登记入口不可用，请重新选择并授权。"))?;
        if file != self.path || digest(&file)? != self.fingerprint {
            return Err(Error::new(
                "ENTRY_CHANGED",
                "主程序内容已变化，请重新接入并验证动作。",
            ));
        }
        Ok(())
    }
    pub fn actions(&self) -> Vec<Value> {
        let mut actions = Vec::new();
        if self.launch {
            actions.push(json!({"name":"launch","title":"启动软件","type":"launch","required":{}}))
        }
        if let Some(dir) = &self.archive_root {
            actions.push(
                json!({"name":"list","title":"列出压缩包内容","type":"archive",
                "required":{"archive":"existing-file"},"readRoot":dir}),
            )
        }
        if self.inspect {
            actions.push(
                json!({"name":"controls","title":"查看可操作控件","type":"controls","required":{}}),
            )
        }
        actions.extend(self.flows.values().map(Flow::describe));
        actions
    }
    pub fn describe(&self) -> Value {
        json!({"app":self.id,"id":self.id,"name":self.name,"path":self.path,"version":self.version,
            "added":self.added,"launch":self.launch,"inspect":self.inspect,"archiveRoot":self.archive_root,
            "available":self.available(),"actions":self.actions()})
    }
    pub fn summary(&self) -> Value {
        json!({"id":self.id,"name":self.name,"available":self.available(),
            "actions":self.actions().iter().map(|a|a["name"].clone()).collect::<Vec<_>>()})
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Log {
    pub time: u64,
    pub app: String,
    pub action: String,
    pub code: String,
}
#[derive(Debug, Default, Serialize, Deserialize, Clone)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}
#[derive(Debug, Default, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Preferences {
    theme: Theme,
    reduce_motion: bool,
    solid: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    prefs: Preferences,
    apps: BTreeMap<String, App>,
    history: VecDeque<Log>,
}

#[derive(Clone, Debug)]
pub struct Store {
    pub home: PathBuf,
}

fn unknown() -> Error {
    Error::new(
        "APP_NOT_REGISTERED",
        "找不到已接入的软件，请先通过 everythingcli 接入。",
    )
}
pub fn unavailable() -> Error {
    Error::new("ACTION_UNAVAILABLE", "此动作未授权或已移除。")
}

impl Store {
    pub fn open() -> Result<Self> {
        let home = match std::env::var_os("EVERYTHINGCLI_HOME").filter(|s| !s.is_empty()) {
            Some(p) => PathBuf::from(p),
            #[cfg(windows)]
            None => {
                let exe = std::env::current_exe()?;
                let parent = exe.parent().unwrap();
                if parent.join("installed.flag").is_file() {
                    let local = std::env::var_os("LOCALAPPDATA")
                        .ok_or_else(|| Error::bad("找不到本地应用数据目录。"))?;
                    PathBuf::from(local).join("everythingcli").join("data")
                } else {
                    parent.join("data")
                }
            }
            #[cfg(target_os = "macos")]
            None => std::env::home_dir()
                .ok_or_else(|| Error::bad("找不到用户主目录。"))?
                .join("Library/Application Support/everythingcli"),
        };
        Self::at(home)
    }
    pub fn at(home: PathBuf) -> Result<Self> {
        fs::create_dir_all(&home)?;
        let home = paths::directory(&home)?;
        Ok(Self { home })
    }
    fn lock(&self, name: &str, attempts: usize) -> Result<File> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.home.join(name))?;
        for _ in 0..attempts {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(15)),
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
        }
        Err(Error::new("BUSY", "此操作正在进行中，请稍后再试。"))
    }
    pub fn action_lock(&self, app: &App) -> Result<File> {
        // One GUI worker per installation, even if it is registered under two aliases.
        let mut hash = Sha256::new();
        hash.update(app.path.to_string_lossy().to_lowercase());
        self.lock(&format!("ui-{:x}.lock", hash.finalize()), 1)
    }
    fn read(&self) -> Result<State> {
        let file = match File::open(self.home.join("registry.json")) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(State::default()),
            Err(e) => return Err(e.into()),
        };
        if file.metadata()?.len() > 16 * 1024 * 1024 {
            return Err(Error::new("INVALID_STORE", "注册表过大，请先备份并检查。"));
        }
        serde_json::from_reader(std::io::BufReader::new(file)).map_err(|_| {
            Error::new(
                "INVALID_STORE",
                "配置损坏，已保留原文件。请备份后检查 registry.json。",
            )
        })
    }
    fn edit<T>(&self, f: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
        let _guard = self.lock("registry.lock", 200)?;
        let mut state = self.read()?;
        let output = f(&mut state)?;
        let bytes = serde_json::to_vec_pretty(&state)?;
        if bytes.len() > 16 * 1024 * 1024 {
            return Err(Error::new(
                "STORE_FULL",
                "配置超过 16 MB，请移除不用的流程。",
            ));
        }
        let mut temp = tempfile::NamedTempFile::new_in(&self.home)?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(self.home.join("registry.json"))
            .map_err(|e| e.error)?;
        Ok(output)
    }
    pub fn apps(&self) -> Result<Vec<App>> {
        Ok(self.read()?.apps.into_values().collect())
    }
    pub fn app(&self, id: &str) -> Result<App> {
        self.read()?.apps.remove(id).ok_or_else(unknown)
    }
    pub fn add(
        &self,
        id: &str,
        p: &Path,
        launch: bool,
        inspect: bool,
        root: Option<&Path>,
    ) -> Result<App> {
        catalog::validate_id(id)?;
        let candidate = catalog::inspect(p)?;
        if !candidate.eligible {
            return Err(Error::new(
                "NOT_ELIGIBLE",
                "此文件不是可接入的主程序，不能启用。",
            ));
        }
        if root.is_some() && !candidate.archive {
            return Err(Error::bad("只有 7-Zip 命令入口允许授权压缩包目录。"));
        }
        let mut name = candidate.info.product;
        if name.is_empty() {
            name = candidate
                .path
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .into_owned();
        }
        let app = App {
            id: id.into(),
            name,
            launch,
            inspect,
            archive_root: root.map(paths::directory).transpose()?,
            fingerprint: digest(&candidate.path)?,
            version: candidate.info.version,
            path: candidate.path,
            flows: BTreeMap::new(),
            added: stamp(),
        };
        self.edit(|state| {
            if state.apps.contains_key(id) {
                return Err(Error::new(
                    "ID_IN_USE",
                    "此标识已被使用，请更改标识或在软件库中管理原授权。",
                ));
            }
            state.apps.insert(id.into(), app.clone());
            Ok(app)
        })
    }
    pub fn remove(&self, id: &str) -> Result<()> {
        self.edit(|s| {
            s.apps.remove(id).ok_or_else(unknown)?;
            Ok(())
        })
    }
    pub fn permissions(
        &self,
        id: &str,
        launch: bool,
        inspect: bool,
        root: Option<&Path>,
    ) -> Result<()> {
        let a = self.app(id)?;
        a.check()?;
        if root.is_some() && !catalog::inspect(&a.path)?.archive {
            return Err(Error::bad("请选择 7-Zip 命令入口。"));
        }
        let root = root.map(paths::directory).transpose()?;
        self.edit(|s| {
            let entry = s.apps.get_mut(id).ok_or_else(unknown)?;
            if entry.added != a.added {
                return Err(unavailable());
            }
            entry.launch = launch;
            entry.inspect = inspect;
            entry.archive_root = root;
            Ok(())
        })
    }
    pub(crate) fn install(&self, expected: &App, flow: Flow) -> Result<()> {
        expected.check()?;
        let flow = flow.normalized()?;
        if flow.name == "controls" {
            return Err(Error::bad("名称 controls 已保留。"));
        }
        self.edit(|s| {
            let entry = s.apps.get_mut(&expected.id).ok_or_else(unknown)?;
            if entry.added != expected.added || entry.fingerprint != expected.fingerprint {
                return Err(unavailable());
            }
            if entry.flows.contains_key(&flow.name) {
                return Err(Error::new(
                    "ACTION_EXISTS",
                    "同名动作已存在，请先移除或更名。",
                ));
            }
            entry.flows.insert(flow.name.clone(), flow);
            Ok(())
        })
    }
    pub fn forget(&self, id: &str, name: &str) -> Result<()> {
        self.edit(|s| {
            s.apps
                .get_mut(id)
                .ok_or_else(unknown)?
                .flows
                .remove(name)
                .ok_or_else(unavailable)?;
            Ok(())
        })
    }
    pub fn log(&self, id: &str, action: &str, result: &Result<Value>) -> Result<()> {
        if catalog::validate_id(id).is_err() || catalog::validate_id(action).is_err() {
            return Ok(());
        }
        self.edit(|s| {
            s.history.push_front(Log {
                time: stamp(),
                app: id.into(),
                action: action.into(),
                code: result.as_ref().err().map_or("OK", |e| e.code).into(),
            });
            s.history.truncate(200);
            Ok(())
        })
    }
    pub fn history(&self) -> Result<VecDeque<Log>> {
        Ok(self.read()?.history)
    }
    pub fn preferences(&self, prefs: Preferences) -> Result<()> {
        self.edit(|s| {
            s.prefs = prefs;
            Ok(())
        })
    }
    pub fn snapshot(&self) -> Result<Value> {
        let state = self.read()?;
        let apps: Vec<_> = state
            .apps
            .values()
            .map(|app| {
                let mut item = app.describe();
                item["archive"] = json!(
                    app.path
                        .file_name()
                        .is_some_and(|v| ["7z.exe", "7za.exe", "7zz.exe"]
                            .iter()
                            .any(|n| v.eq_ignore_ascii_case(n)))
                        && catalog::inspect(&app.path).is_ok_and(|c| c.archive)
                );
                item["flows"] = json!(app.flows);
                item
            })
            .collect();
        Ok(json!({"apps":apps,"prefs":state.prefs,"history":state.history,"home":self.home}))
    }
    pub fn clear(&self) -> Result<()> {
        self.edit(|s| {
            s.history.clear();
            Ok(())
        })
    }
}
#[cfg(test)]
#[cfg(windows)]
mod tests {
    use super::*;
    fn setup() -> (tempfile::TempDir, Store, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let s = Store::at(d.path().join("home")).unwrap();
        let p = d.path().join("Example.exe");
        fs::copy(std::env::current_exe().unwrap(), &p).unwrap();
        (d, s, p)
    }
    #[test]
    fn grant_is_explicit_persistent_and_revocable() {
        let (d, s, p) = setup();
        assert!(s.apps().unwrap().is_empty());
        let a = s.add("example", &p, true, false, None).unwrap();
        assert!(a.launch);
        assert_eq!(
            s.add("example", &p, true, false, None).unwrap_err().code,
            "ID_IN_USE"
        );
        let fresh = Store::at(d.path().join("home")).unwrap();
        assert_eq!(fresh.app("example").unwrap().path, p);
        fresh.remove("example").unwrap();
        assert_eq!(s.app("example").unwrap_err().code, "APP_NOT_REGISTERED");
        assert!(p.exists());
    }

    #[test]
    fn binary_identity_and_permissions() {
        let (d, s, p) = setup();
        assert!(s.add("invalid", &p, false, false, Some(d.path())).is_err());
        let a = s.add("example", &p, false, false, None).unwrap();
        a.check().unwrap();
        assert_eq!(a.actions().len(), 0);
        assert_eq!(a.summary()["id"], "example");
        s.permissions(&a.id, true, true, None).unwrap();
        assert_eq!(
            s.app(&a.id).unwrap().describe()["actions"][1]["name"],
            "controls"
        );
        assert!(s.permissions(&a.id, false, false, Some(d.path())).is_err());
        let lock = s.action_lock(&a).unwrap();
        assert!(s.action_lock(&a).is_err());
        drop(lock);
        fs::write(&p, "invalid").unwrap();
        assert_eq!(a.check().unwrap_err().code, "ENTRY_CHANGED");
        assert_eq!(
            s.add("other", &p, true, false, None).unwrap_err().code,
            "NOT_ELIGIBLE"
        );
        fs::remove_file(&p).unwrap();
        assert_eq!(a.check().unwrap_err().code, "ENTRY_MISSING");
        assert!(s.remove("nothing").is_err());
    }
    #[test]
    fn no_payload_history_and_corrupt_registry_not_overwritten() {
        let (_d, s, _p) = setup();
        s.log("example", "launch", &Ok(json!({"password":"private"})))
            .unwrap();
        s.log("example", "unknown", &Err(unavailable())).unwrap();
        s.log("@bad", "launch", &Err(unavailable())).unwrap();
        let h = s.history().unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].code, "ACTION_UNAVAILABLE");
        let path = s.home.join("registry.json");
        assert!(!fs::read_to_string(&path).unwrap().contains("private"));
        s.clear().unwrap();
        assert!(s.history().unwrap().is_empty());
        fs::write(&path, "corrupt").unwrap();
        assert_eq!(s.clear().unwrap_err().code, "INVALID_STORE");
        assert_eq!(fs::read_to_string(&path).unwrap(), "corrupt");
    }
    #[test]
    fn register_archive_action_and_verified_flow() {
        use crate::flow::{Op, Selector, Step};
        let (d, s, p) = setup();
        let z = d.path().join("7z.exe");
        fs::rename(p, &z).unwrap();
        assert!(s.add("fake", &z, false, false, Some(d.path())).is_err());
        fs::copy(crate::platform_tests::seven_zip(), &z).unwrap();
        let app = s.add("arch", &z, false, false, Some(d.path())).unwrap();
        assert_eq!(app.actions()[0]["name"], "list");
        let f = Flow {
            name: "read".into(),
            title: "名称".into(),
            read_root: None,
            write_root: None,
            format: String::new(),
            steps: vec![Step {
                op: Op::Read,
                param: "".into(),
                target: Selector {
                    id: "a".into(),
                    kind: "Text".into(),
                    class: "".into(),
                    name: "".into(),
                },
            }],
        };
        s.install(&app, f.clone()).unwrap();
        assert_eq!(s.install(&app, f).unwrap_err().code, "ACTION_EXISTS");
        assert_eq!(s.app("arch").unwrap().actions().len(), 2);
        s.forget("arch", "read").unwrap();
        assert_eq!(
            s.forget("arch", "read").unwrap_err().code,
            "ACTION_UNAVAILABLE"
        );
    }
}
