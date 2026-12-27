//! A deliberately small, non-scriptable vocabulary for taught actions.
use crate::{Error, Result, catalog, paths};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, TempPath};

pub type Args = BTreeMap<String, String>;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selector {
    pub id: String,
    pub class: String,
    pub kind: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Text,
    Input,
    Output,
    Click,
    Read,
    Changed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub op: Op,
    pub target: Selector,
    #[serde(default)]
    pub param: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Flow {
    pub name: String,
    pub title: String,
    pub steps: Vec<Step>,
    pub read_root: Option<PathBuf>,
    pub write_root: Option<PathBuf>,
    #[serde(default)]
    pub format: String,
}

pub struct Prepared {
    args: Args,
    output: Option<Output>,
}

pub trait Driver {
    /// Resolve the target afresh, never reuse a screen coordinate or stale UIA object.
    fn act(&mut self, step: &Step, value: Option<&str>) -> Result<Option<String>>;
}
// A missing observation is not a value. In particular, a failed read must not
// be considered different from a real pre-action value and verify a change.
fn act_checked(
    driver: &mut impl Driver,
    step: &Step,
    value: Option<&str>,
) -> Result<Option<String>> {
    let reply = driver.act(step, value)?;
    if matches!(step.op, Op::Read | Op::Changed) && reply.is_none() {
        return Err(Error::new(
            "RESULT_UNVERIFIED",
            "未读到结果，不能确认动作是否完成。",
        ));
    }
    Ok(reply)
}
struct Output {
    _dir: TempDir,
    dest: PathBuf,
    staged: PathBuf,
    format: String,
}
impl Output {
    fn new(dest: PathBuf, format: &str) -> Result<Self> {
        if !dest
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case(format))
        {
            return Err(Error::bad(format!("输出路径必须以 .{format} 结尾。")));
        }
        // The external application never receives the final destination. Publish only a
        // verified file on the same volume, without replacing a racing writer.
        let dir = tempfile::Builder::new()
            .prefix("everythingcli-")
            .tempdir_in(dest.parent().unwrap())?;
        let staged = dir.path().join(dest.file_name().unwrap());
        Ok(Self {
            _dir: dir,
            dest,
            staged,
            format: format.into(),
        })
    }
    fn publish(&self, timeout: Duration) -> Result<u64> {
        let start = Instant::now();
        loop {
            if let Some(n) = validated_file(&self.staged, &self.format) {
                let path = TempPath::try_from_path(&self.staged)?;
                path.persist_noclobber(&self.dest).map_err(|e| {
                    if self.dest.exists() {
                        Error::new("OUTPUT_EXISTS", "输出文件已出现，未覆盖。")
                    } else {
                        Error::new("RESULT_UNVERIFIED", e.error.to_string())
                    }
                })?;
                return Ok(n);
            }
            if start.elapsed() >= timeout {
                return Err(Error::new(
                    "RESULT_UNVERIFIED",
                    "没有检测到完整的导出文件；检查软件中的对话框，未自动重试。",
                ));
            }
            thread::sleep(Duration::from_millis(150));
        }
    }
}

fn validated_file(path: &Path, format: &str) -> Option<u64> {
    #[cfg(windows)]
    use std::os::windows::fs::OpenOptionsExt;
    let m = path.symlink_metadata().ok()?;
    if paths::is_link(&m) || !m.is_file() || m.len() == 0 || m.len() > 128 * 1024 * 1024 {
        return None;
    }
    // A writer still saving the file must finish before validation.
    #[cfg(windows)]
    let file = File::options().read(true).share_mode(1).open(path).ok()?;
    #[cfg(target_os = "macos")]
    let file = {
        // POSIX has no Windows-style share-deny-write. Wait for a stable sample.
        thread::sleep(Duration::from_millis(180));
        let f = File::open(path).ok()?;
        let now = f.metadata().ok()?;
        if now.len() != m.len() || now.modified().ok()? != m.modified().ok()? {
            return None;
        }
        f
    };
    let mut reader = BufReader::new(file);
    match format {
        "png" => {
            let mut decoder = png::Decoder::new(reader).read_info().ok()?;
            let n = decoder.output_buffer_size()?;
            if n > 64 * 1024 * 1024 {
                return None;
            }
            decoder.next_frame(&mut vec![0; n]).ok()?;
            decoder.finish().ok()?;
        }
        "pdf" => {
            let mut header = [0; 5];
            reader.read_exact(&mut header).ok()?;
            if &header != b"%PDF-" {
                return None;
            }
            use std::io::{Seek, SeekFrom};
            reader
                .seek(SeekFrom::Start(m.len().saturating_sub(1024)))
                .ok()?;
            let mut tail = Vec::new();
            reader.read_to_end(&mut tail).ok()?;
            if !tail.windows(5).any(|x| x == b"%%EOF") {
                return None;
            }
        }
        "txt" => {
            if m.len() > 16 * 1024 * 1024 {
                return None;
            }
            let mut text = String::new();
            reader.read_to_string(&mut text).ok()?;
            if text.contains('\0') {
                return None;
            }
        }
        _ => return None,
    }
    Some(m.len())
}

impl Step {
    pub fn arg(&self) -> Option<&str> {
        match self.op {
            Op::Text => Some(&self.param),
            Op::Input => Some("input"),
            Op::Output => Some("out"),
            _ => None,
        }
    }
}

impl Flow {
    pub fn schema(&self) -> BTreeMap<String, String> {
        self.steps
            .iter()
            .filter_map(|s| {
                Some((
                    s.arg()?.into(),
                    match s.op {
                        Op::Input => "existing-file".into(),
                        Op::Output => format!("new-{}-path", self.format),
                        _ => "string".into(),
                    },
                ))
            })
            .collect()
    }
    pub fn describe(&self) -> Value {
        let required: BTreeMap<_, _> = self
            .schema()
            .into_iter()
            .map(|(k, v)| (format!("--{k}"), v))
            .collect();
        json!({"name":self.name,"title":self.title,"type":"uia","required":required,
           "readRoot":self.read_root,"writeRoot":self.write_root,"overwrite":false})
    }
    pub fn validate(&self) -> Result<()> {
        catalog::validate_id(&self.name)?;
        if matches!(
            self.name.as_str(),
            "launch" | "list" | "describe" | "controls"
        ) || self.name.len() > 30
            || self.title.trim().is_empty()
            || self.title.chars().count() > 64
            || self.title.chars().any(char::is_control)
        {
            return Err(Error::bad("请填写简短的动作标题和独立的命令名称。"));
        }
        if self.steps.is_empty() || self.steps.len() > 24 {
            return Err(Error::bad("界面流程需要 1–24 个步骤。"));
        }
        let mut inputs = 0;
        let mut outputs = 0;
        let mut export_clicked = false;
        for (i, s) in self.steps.iter().enumerate() {
            let t = &s.target;
            if (t.id.is_empty() && t.name.is_empty())
                || t.kind.is_empty()
                || [&t.id, &t.kind, &t.name, &t.class]
                    .iter()
                    .any(|v| v.len() > 1024 || v.contains('\0'))
            {
                return Err(Error::bad("无法稳定定位控件，请重新选择。"));
            }
            if s.arg().is_some()
                && self.steps[..i]
                    .iter()
                    .any(|prev| prev.arg().is_some() && prev.target == s.target)
            {
                return Err(Error::bad(
                    "同一控件不能被多个输入步骤覆盖，请为每个参数选择独立控件。",
                ));
            }
            match s.op {
                Op::Text => {
                    catalog::validate_id(&s.param)?;
                    if matches!(
                        s.param.as_str(),
                        "input" | "out" | "json" | "yes" | "launch"
                    ) {
                        return Err(Error::bad("此参数名已保留，请换一个名称。"));
                    }
                }
                Op::Input => inputs += 1,
                Op::Output => outputs += 1,
                Op::Click => {
                    if outputs > 0 {
                        export_clicked = true
                    }
                }
                Op::Changed if i == 0 => {
                    return Err(Error::bad("等待结果变化前请添加需要验证的操作。"));
                }
                Op::Read | Op::Changed if i + 1 != self.steps.len() => {
                    return Err(Error::bad("读取结果必须是最后一个步骤。"));
                }
                _ => {}
            }
        }
        if inputs > 1
            || outputs > 1
            || self.read_root.is_some() != (inputs == 1)
            || self.write_root.is_some() != (outputs == 1)
        {
            return Err(Error::bad(
                "输入、输出路径各限一个，并且必须分别选择授权目录。",
            ));
        }
        if outputs == 1
            && (!matches!(self.format.as_str(), "png" | "txt" | "pdf") || !export_clicked)
        {
            return Err(Error::bad(
                "请选择输出类型，并在填写输出路径后添加导出按钮。",
            ));
        }
        if outputs == 0 && !matches!(self.steps.last().unwrap().op, Op::Read | Op::Changed) {
            return Err(Error::bad("请选择读取结果控件，或添加输出路径与导出按钮。"));
        }
        Ok(())
    }
    pub fn normalized(mut self) -> Result<Self> {
        self.validate()?;
        for root in [&mut self.read_root, &mut self.write_root]
            .into_iter()
            .flatten()
        {
            *root = paths::directory(root)?;
        }
        Ok(self)
    }
    pub fn prepare(&self, params: &Args) -> Result<Prepared> {
        self.validate()?;
        if self.schema().keys().ne(params.keys()) {
            return Err(Error::bad(format!(
                "参数与动作定义不符，需要：{}",
                self.schema()
                    .keys()
                    .map(|s| format!("--{s}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            )));
        }
        if params
            .values()
            .any(|s| s.trim().is_empty() || s.contains('\0') || s.len() > 8192)
        {
            return Err(Error::bad("参数不能为空、含空字符或超过 8192 字节。"));
        }
        let mut args = params.clone();
        if let Some(root) = &self.read_root {
            let file = paths::scoped(root, Path::new(&params["input"]), false)?;
            args.insert("input".into(), file.display().to_string());
        }
        let output = if let Some(root) = &self.write_root {
            let file = paths::scoped(root, Path::new(&params["out"]), true)?;
            let o = Output::new(file, &self.format)?;
            args.insert("out".into(), o.staged.display().to_string());
            Some(o)
        } else {
            None
        };
        Ok(Prepared { args, output })
    }
    pub fn execute(&self, mut driver: impl Driver, prepared: Prepared) -> Result<Value> {
        let mut result = json!({"action":self.name});
        let mut before = None;
        if let Some(last) = self.steps.last().filter(|s| s.op == Op::Changed) {
            before = act_checked(&mut driver, last, None)?;
        }
        for (i, step) in self.steps.iter().enumerate() {
            let value = step
                .arg()
                .and_then(|k| prepared.args.get(k))
                .map(String::as_str);
            let mut reply = act_checked(&mut driver, step, value)
                .map_err(|err| Error::new(err.code, format!("第 {} 步：{}", i + 1, err.message)))?;
            if step.op == Op::Changed {
                let start = Instant::now();
                while reply == before {
                    if start.elapsed() > Duration::from_secs(5) {
                        return Err(Error::new(
                            "RESULT_UNVERIFIED",
                            "控件内容未发生变化，未确认动作完成。",
                        ));
                    }
                    thread::sleep(Duration::from_millis(150));
                    reply = act_checked(&mut driver, step, None)?;
                }
            }
            if let Some(s) = reply {
                result["value"] = json!(s);
            }
        }
        if let Some(o) = prepared.output {
            result["bytes"] = json!(o.publish(Duration::from_secs(8))?);
            result["path"] = json!(o.dest);
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn step(op: Op, id: &str, param: &str) -> Step {
        Step {
            op,
            target: Selector {
                id: id.into(),
                kind: "Edit".into(),
                class: "Edit".into(),
                name: "".into(),
            },
            param: param.into(),
        }
    }
    fn recipe(dir: &Path) -> Flow {
        Flow {
            name: "export-png".into(),
            title: "标签".into(),
            read_root: None,
            write_root: Some(dir.into()),
            format: "png".into(),
            steps: vec![
                step(Op::Text, "1", "text"),
                step(Op::Output, "2", ""),
                step(Op::Click, "3", ""),
            ],
        }
    }
    #[test]
    fn guard_all_parameters_before_touching_the_window() {
        let d = tempfile::tempdir().unwrap();
        let recipe = recipe(d.path());
        let mut args = Args::from([
            ("text".into(), "New label".into()),
            ("out".into(), d.path().join("one.png").display().to_string()),
        ]);
        assert!(recipe.prepare(&args).is_ok());
        args.insert("out".into(), "unscoped.png".into());
        assert_eq!(
            recipe.prepare(&args).err().unwrap().code,
            "PATH_NOT_ALLOWED"
        );
        args.remove("out");
        assert_eq!(
            recipe.prepare(&args).err().unwrap().code,
            "INVALID_ARGUMENT"
        );
    }

    struct Fake {
        file: Option<String>,
        text: Option<String>,
    }
    impl Driver for Fake {
        fn act(&mut self, step: &Step, v: Option<&str>) -> Result<Option<String>> {
            match step.op {
                Op::Text => self.text = v.map(str::to_owned),
                Op::Output => self.file = v.map(str::to_owned),
                Op::Click => fs::write(self.file.as_ref().unwrap(), self.text.as_ref().unwrap())?,
                Op::Read => return Ok(Some("completed".into())),
                _ => {}
            }
            Ok(None)
        }
    }
    #[test]
    fn publishing_respects_destination_and_verifies_readback() {
        let d = tempfile::tempdir().unwrap();
        let mut f = recipe(d.path());
        f.format = "txt".into();
        f.steps.push(step(Op::Read, "4", ""));
        let f = f.normalized().unwrap();
        assert_eq!(f.describe()["required"]["--out"], "new-txt-path");
        let out = d.path().join("label.txt");
        let args = Args::from([
            ("text".into(), "item B".into()),
            ("out".into(), out.display().to_string()),
        ]);
        let action = f.prepare(&args).unwrap();
        let result = f
            .execute(
                Fake {
                    file: None,
                    text: None,
                },
                action,
            )
            .unwrap();
        assert_eq!(result["value"], "completed");
        assert_eq!(result["bytes"], 6);
        assert_eq!(fs::read_to_string(&out).unwrap(), "item B");
        assert_eq!(f.prepare(&args).err().unwrap().code, "OUTPUT_EXISTS");
        let dest = d.path().join("racing.txt");
        let pending = Output::new(dest.clone(), "txt").unwrap();
        fs::write(&pending.staged, "new").unwrap();
        fs::write(&dest, "original").unwrap();
        assert_eq!(
            pending.publish(Duration::ZERO).unwrap_err().code,
            "OUTPUT_EXISTS"
        );
        assert_eq!(fs::read_to_string(dest).unwrap(), "original");
    }
    #[test]
    fn typed_files_are_checked() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("x.png");
        let output = Output::new(path.clone(), "png").unwrap();
        assert_eq!(
            output.publish(Duration::ZERO).unwrap_err().code,
            "RESULT_UNVERIFIED"
        );
        assert!(Output::new(path.clone(), "pdf").is_err());
        fs::write(&path, b"").unwrap();
        assert_eq!(validated_file(&path, "txt"), None);
        fs::write(&path, b"unexpected\0nul").unwrap();
        assert_eq!(validated_file(&path, "txt"), None);
        fs::write(&path, b"%PDF-1.7\ntruncated").unwrap();
        assert_eq!(validated_file(&path, "pdf"), None);
        fs::write(&path, b"not-a-real-file").unwrap();
        for fmt in ["gif", "png", "pdf"] {
            assert_eq!(validated_file(&path, fmt), None)
        }
        fs::write(&path, b"%PDF-1.7\n%%EOF").unwrap();
        assert!(validated_file(&path, "pdf").is_some());
        let mut w = png::Encoder::new(File::create(&path).unwrap(), 1, 1)
            .write_header()
            .unwrap();
        w.write_image_data(&[0]).unwrap();
        w.finish().unwrap();
        assert!(validated_file(&path, "png").is_some());
    }

    #[test]
    fn a_missing_observation_does_not_count_as_a_change() {
        struct Missing {
            reads: usize,
            fail_on: usize,
            edited: bool,
        }
        impl Driver for Missing {
            fn act(&mut self, s: &Step, _value: Option<&str>) -> Result<Option<String>> {
                if s.op == Op::Text {
                    self.edited = true;
                    return Ok(None);
                }
                self.reads += 1;
                if self.reads == self.fail_on {
                    assert_eq!(self.edited, self.fail_on > 1);
                    Ok(None)
                } else {
                    Ok(Some("abc".into()))
                }
            }
        }
        let d = tempfile::tempdir().unwrap();
        let mut flow = recipe(d.path());
        flow.format.clear();
        flow.write_root = None;
        flow.steps = vec![step(Op::Text, "1", "text"), step(Op::Changed, "result", "")];
        let args = Args::from([("text".into(), "value".into())]);
        for fail_on in [1, 2, 3] {
            let driver = Missing {
                reads: 0,
                fail_on,
                edited: false,
            };
            let error = flow
                .execute(driver, flow.prepare(&args).unwrap())
                .unwrap_err();
            assert_eq!(error.code, "RESULT_UNVERIFIED");
        }
    }
    #[test]
    fn stale_readback_cannot_be_published_as_a_verified_change() {
        let d = tempfile::tempdir().unwrap();
        let mut flow = recipe(d.path());
        flow.write_root = None;
        flow.format.clear();
        flow.steps = vec![step(Op::Changed, "result", "")];
        assert!(flow.validate().is_err());
        flow.steps.insert(0, step(Op::Text, "1", "text"));
        let action = flow
            .prepare(&Args::from([("text".into(), "value".into())]))
            .unwrap();
        let err = flow
            .execute(
                Fake {
                    file: None,
                    text: None,
                },
                action,
            )
            .unwrap_err();
        assert_eq!(err.code, "RESULT_UNVERIFIED");
    }
    #[test]
    fn read_and_invalid_recipes() {
        let d = tempfile::tempdir().unwrap();
        let base = recipe(d.path());
        let mut f = base.clone();
        f.steps[1].target = f.steps[0].target.clone();
        assert!(f.validate().is_err());
        f.steps.clear();
        assert!(f.validate().is_err());
        f = base.clone();
        f.name = "launch".into();
        assert!(f.validate().is_err());
        f = base.clone();
        f.steps[0].target.id.clear();
        assert!(f.validate().is_err());
        f = base.clone();
        f.steps[0].param = "out".into();
        assert!(f.validate().is_err());
        f = base.clone();
        f.steps[0].op = Op::Read;
        assert!(f.validate().is_err());
        f = base.clone();
        f.steps.pop();
        assert!(f.validate().is_err());
        f = base.clone();
        f.steps = vec![step(Op::Input, "i", "")];
        assert!(f.validate().is_err());
        f.read_root = f.write_root.take();
        assert!(f.validate().is_err());
        f.steps.push(step(Op::Read, "r", ""));
        f.validate().unwrap();
        let input = d.path().join("example.txt");
        fs::write(&input, "hi").unwrap();
        let mut args = Args::from([("input".into(), input.display().to_string())]);
        assert!(f.prepare(&args).is_ok());
        args.insert("input".into(), " ".into());
        assert!(f.prepare(&args).is_err());
    }
}
