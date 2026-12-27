//! Static inspection only: no LoadLibrary, no command-line probes, no running candidates.
#[cfg(target_os = "macos")]
pub use crate::apple_catalog::inspect;
use crate::{Error, Result, paths};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::{
    ffi::c_void,
    io::{Read, Seek, SeekFrom},
    os::windows::ffi::OsStrExt,
};
use std::{
    fs,
    path::{Path, PathBuf},
};
#[cfg(windows)]
use windows::{
    Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
    core::PCWSTR,
};

const MAX_VISITS: usize = 50_000;
const MAX_EXES: usize = 1000;

#[derive(Debug, Default, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub description: String,
    pub product: String,
    pub original: String,
    pub version: String,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
    pub info: Info,
    pub kind: &'static str,
    pub score: i32,
    pub reasons: Vec<&'static str>,
    pub eligible: bool,
    pub suggested_id: String,
    pub archive: bool,
}
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    pub root: PathBuf,
    pub candidates: Vec<Candidate>,
    pub recommended: Option<usize>,
    pub skipped: usize,
    pub truncated: bool,
    pub visited: usize,
}

/// Version-resource buffer returned by Windows. The buffer owns all VerQueryValue pointers.
#[cfg(windows)]
struct Resource(Vec<u8>);
#[cfg(windows)]
impl Resource {
    fn field(&self, key: &str, text: bool) -> Option<&[u8]> {
        let key: Vec<_> = key.encode_utf16().chain([0]).collect();
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut size = 0;
        // SAFETY: resource was filled by GetFileVersionInfoW; pass a terminated UTF-16 key
        // and valid out-pointers. Only return slices that point inside the backing allocation.
        unsafe {
            VerQueryValueW(
                self.0.as_ptr().cast(),
                PCWSTR(key.as_ptr()),
                &mut ptr,
                &mut size,
            )
        }
        .ok()
        .ok()?;
        let start = (ptr as usize).checked_sub(self.0.as_ptr() as usize)?;
        let count = (size as usize).checked_mul(if text { 2 } else { 1 })?;
        self.0.get(start..start.checked_add(count)?)
    }
    fn get(&self, langs: &[String], key: &str) -> String {
        langs
            .iter()
            .find_map(|lang| {
                let bytes = self.field(&format!(r"\StringFileInfo\{lang}\{key}"), true)?;
                let data = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|w| u16::from_le_bytes([w[0], w[1]]))
                    .take(256)
                    .take_while(|&w| w != 0)
                    .collect::<Vec<_>>();
                let text = String::from_utf16_lossy(&data)
                    .trim()
                    .replace(['\n', '\r', '\t'], " ");
                (!text.is_empty()).then_some(text)
            })
            .unwrap_or_default()
    }
}
#[cfg(windows)]
fn version(path: &Path) -> Info {
    let wide = path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    let file = PCWSTR(wide.as_ptr());
    // SAFETY: path is NUL-terminated and the destination uses the exact reported length.
    let len = unsafe { GetFileVersionInfoSizeW(file, None) };
    if len == 0 || len > 4 * 1024 * 1024 {
        return Info::default();
    }
    let mut res = Resource(vec![0; len as usize]);
    if unsafe { GetFileVersionInfoW(file, None, len, res.0.as_mut_ptr().cast()) }.is_err() {
        return Info::default();
    }
    let mut langs = res
        .field(r"\VarFileInfo\Translation", false)
        .unwrap_or_default()
        .as_chunks::<4>()
        .0
        .iter()
        .take(12)
        .map(|s| format!("{:02x}{:02x}{:02x}{:02x}", s[1], s[0], s[3], s[2]))
        .collect::<Vec<_>>();
    langs.extend(["040904b0".into(), "040904e4".into(), "080404b0".into()]);
    Info {
        description: res.get(&langs, "FileDescription"),
        product: res.get(&langs, "ProductName"),
        version: res.get(&langs, "FileVersion"),
        original: res.get(&langs, "OriginalFilename"),
    }
}

#[cfg(windows)]
fn pe_header(file: &mut fs::File) -> std::io::Result<bool> {
    let mut dos = [0u8; 64];
    file.read_exact(&mut dos)?;
    if !dos.starts_with(b"MZ") {
        return Ok(false);
    }
    let start = u32::from_le_bytes(dos[60..64].try_into().unwrap());
    if start < 64 {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(u64::from(start)))?;
    let mut pe = [0u8; 26];
    file.read_exact(&mut pe)?;
    let flags = u16::from_le_bytes([pe[22], pe[23]]);
    let magic = u16::from_le_bytes([pe[24], pe[25]]);
    Ok(pe.starts_with(b"PE\0\0") && flags & 0x2002 == 2 && (magic == 0x10b || magic == 0x20b))
}

pub(crate) fn compact(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}
pub fn suggest(stem: &str) -> String {
    let slug = stem
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    let slug = slug
        .chars()
        .take(32)
        .collect::<String>()
        .trim_end_matches('-')
        .to_owned();
    if slug.is_empty() || reserved(&slug) {
        "my-app".into()
    } else {
        slug
    }
}
pub fn reserved(s: &str) -> bool {
    matches!(
        s,
        "apps"
            | "help"
            | "doctor"
            | "mcp"
            | "scan"
            | "version"
            | "gui"
            | "history"
            | "teach"
            | "flow"
    )
}
pub fn validate_id(s: &str) -> Result<()> {
    if s.is_empty()
        || s.len() > 32
        || s.starts_with('-')
        || s.ends_with('-')
        || reserved(s)
        || !s
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(Error::bad(
            "标识须为 1–32 位小写英文、数字或中间短横线，不能与内置命令重名。",
        ));
    }
    Ok(())
}
fn executable(p: &Path) -> bool {
    p.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
}

#[cfg(windows)]
pub fn inspect(p: &Path) -> Result<Candidate> {
    let path = paths::local(p)?;
    if !executable(&path) || !path.is_file() {
        return Err(Error::new("NOT_EXECUTABLE", "请指定 Windows EXE 文件。"));
    }
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
    let key = compact(&stem);
    let parent = path
        .parent()
        .and_then(Path::file_name)
        .unwrap_or_default()
        .to_string_lossy();
    let valid = fs::File::open(&path)
        .and_then(|mut f| pe_header(&mut f))
        .unwrap_or(false);
    let bytes = path.metadata()?.len();
    let info = if valid {
        version(&path)
    } else {
        Info::default()
    };
    let desc = compact(&info.description);
    // Metadata is a compatibility signal, not proof of publisher trust.
    let archive = valid
        && ["7z", "7za", "7zz"].contains(&stem.to_ascii_lowercase().as_str())
        && compact(&info.product) == "7zip"
        && info.description.to_lowercase().contains("console")
        && (info.original.is_empty() || info.original.eq_ignore_ascii_case(&name));
    let looks_like = |needles: &[&str]| needles.iter().any(|s| key.contains(s) || desc.contains(s));
    let mut reasons = Vec::new();
    let (kind, eligible, mut score) = if !valid {
        ("invalid", false, -120)
    } else if looks_like(&["unins", "卸载", "unwise", "removeonly"]) {
        ("uninstall", false, -110)
    } else if looks_like(&[
        "updater",
        "autoupdate",
        "updatehelper",
        "更新程序",
        "更新服务",
    ]) || key == "update"
    {
        ("update", false, -100)
    } else if looks_like(&[
        "installer",
        "setup",
        "installshield",
        "安装程序",
        "bootstrapper",
    ]) || key == "install"
    {
        ("installer", false, -90)
    } else if looks_like(&[
        "crashpad",
        "crashreport",
        "crashhandler",
        "helper",
        "diagnostic",
        "redist",
        "webviewhost",
        "squirrel",
        "reporter",
        "elevationservice",
    ]) || matches!(
        key.as_str(),
        "elevate" | "sudo" | "winsw" | "winswx64" | "winswx86"
    ) {
        ("helper", false, -80)
    } else if archive {
        reasons.push("7-Zip 命令入口");
        ("archive", true, 65)
    } else {
        ("application", true, 30)
    };
    if eligible {
        if !key.is_empty() && compact(&parent) == key {
            score += 40;
            reasons.push("文件名与目录匹配")
        }
        if !key.is_empty() && compact(&info.product) == key {
            score += 30;
            reasons.push("文件名与产品匹配")
        }
        if !info.description.is_empty() {
            score += 6;
            reasons.push("含文件描述")
        }
        if info.original.eq_ignore_ascii_case(&name) {
            score += 8;
            reasons.push("原始文件名一致")
        }
        if key == "7zfm" {
            score += 18;
            reasons.push("7-Zip 图形入口")
        }
        if bytes >= 1_048_576 {
            score += 2
        }
        if reasons.is_empty() {
            reasons.push("可执行文件，需人工确认")
        }
    }
    Ok(Candidate {
        path,
        name,
        bytes,
        info,
        kind,
        eligible,
        score,
        reasons,
        suggested_id: if archive {
            "7zip".into()
        } else {
            suggest(
                stem.strip_suffix("MusicPlayer")
                    .filter(|p| !p.is_empty())
                    .unwrap_or(&stem),
            )
        },
        archive,
    })
}

pub fn scan(p: &Path) -> Result<Scan> {
    scan_with(p, cfg!(target_os = "macos"), inspect)
}
pub(crate) fn scan_with(
    p: &Path,
    bundles: bool,
    inspect: fn(&Path) -> Result<Candidate>,
) -> Result<Scan> {
    let bundle = |p: &Path| bundles && p.extension().is_some_and(|v| v.eq_ignore_ascii_case("app"));
    let root = paths::local(p).map_err(|_| {
        Error::new(
            "PATH_UNAVAILABLE",
            "无法读取所选路径，请检查权限或重新选择本地目录。",
        )
    })?;
    let mut result = Scan {
        root: root.clone(),
        ..Default::default()
    };
    if root.is_file() || bundle(&root) {
        result.visited = 1;
        result.candidates.push(inspect(&root)?);
    } else {
        let mut todo = vec![root];
        'walk: while let Some(dir) = todo.pop() {
            let Ok(entries) = dir.read_dir() else {
                result.skipped += 1;
                continue;
            };
            for entry in entries {
                if result.visited >= MAX_VISITS || result.candidates.len() >= MAX_EXES {
                    result.truncated = true;
                    break 'walk;
                }
                result.visited += 1;
                let Ok(entry) = entry else {
                    result.skipped += 1;
                    continue;
                };
                let Ok(m) = entry.metadata() else {
                    result.skipped += 1;
                    continue;
                };
                if paths::is_link(&m) {
                    result.skipped += 1;
                    continue;
                }
                if bundle(&entry.path()) || (!bundles && !m.is_dir() && executable(&entry.path())) {
                    match inspect(&entry.path()) {
                        Ok(c) => result.candidates.push(c),
                        Err(_) => result.skipped += 1,
                    }
                } else if m.is_dir() {
                    todo.push(entry.path())
                }
            }
        }
    }
    result
        .candidates
        .sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    if !result.truncated
        && let Some(first) = result.candidates.first()
        && first.eligible
        && result
            .candidates
            .get(1)
            .is_none_or(|other| first.score - other.score >= 10)
    {
        result.recommended = Some(0)
    }
    Ok(result)
}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    use super::*;
    #[test]
    fn empty_dir_is_not_silently_registered() {
        let dir = tempfile::tempdir().unwrap();
        let scan = scan(dir.path()).unwrap();
        assert!(scan.candidates.is_empty());
        assert_eq!(scan.recommended, None);
    }

    fn fixture(p: &Path) {
        fs::copy(std::env::current_exe().unwrap(), p).unwrap();
    }
    #[test]
    fn scan_recursive_ranks_without_executing() {
        let d = tempfile::tempdir().unwrap();
        let base = d.path().join("汉字 Demo");
        fs::create_dir(&base).unwrap();
        for n in [
            "汉字 Demo.EXE",
            "update.exe",
            "setup.exe",
            "unins001.exe",
            "crashpad_handler.exe",
            "winsw.exe",
            "elevate.exe",
            "sudo.exe",
            "Tool.exe",
        ] {
            fixture(&base.join(n))
        }
        fs::write(base.join("bad.exe"), "not executable").unwrap();
        fs::write(base.join("sample.txt"), "ok").unwrap();
        let s = scan(d.path()).unwrap();
        assert_eq!(s.candidates.len(), 10);
        assert_eq!(s.recommended, Some(0));
        assert_eq!(s.candidates[0].suggested_id, "demo");
        assert_eq!(s.candidates.iter().filter(|c| c.eligible).count(), 2);
        assert_eq!(s.candidates.last().unwrap().kind, "invalid");
        assert!(scan(&base.join("sample.txt")).is_err());
        assert!(scan(&base.join("missing")).is_err());
        assert_eq!(scan(&base.join("Tool.exe")).unwrap().recommended, Some(0));
        assert_eq!(scan(&base.join("bad.exe")).unwrap().recommended, None);
    }
    #[test]
    fn ambiguity_and_ids() {
        let d = tempfile::tempdir().unwrap();
        fixture(&d.path().join("one.exe"));
        fixture(&d.path().join("two.exe"));
        assert_eq!(scan(d.path()).unwrap().recommended, None);
        assert_eq!(suggest("123--Tool !"), "123-tool");
        assert_eq!(suggest("中文"), "my-app");
        for bad in [
            "",
            "a/",
            "-ok",
            "x-",
            "apps",
            "aB",
            "a b",
            "汉",
            "ab1234567890123456789012345678901234",
        ] {
            assert!(validate_id(bad).is_err());
        }
        assert!(validate_id("7-zip").is_ok());
        let sys = Path::new(r"C:\Windows\System32\cmd.exe");
        if sys.exists() {
            let item = inspect(sys).unwrap();
            assert!(!item.info.version.is_empty());
        }
        let seven = Path::new(r"C:\Program Files\7-Zip\7z.exe");
        if seven.exists() {
            assert!(inspect(seven).unwrap().archive);
        }
    }
}
