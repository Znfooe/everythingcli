//! Local drive paths only. Never follow junctions when selecting an executable or a file grant.
use crate::{Error, Result};
#[cfg(windows)]
use std::os::windows::fs::MetadataExt;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

#[cfg(windows)]
pub fn is_link(m: &fs::Metadata) -> bool {
    m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
}
#[cfg(target_os = "macos")]
pub fn is_link(m: &fs::Metadata) -> bool {
    m.file_type().is_symlink()
}
fn denied() -> Error {
    Error::new(
        "PATH_NOT_ALLOWED",
        "请选择授权目录内的本地路径，不使用链接、设备名或父目录跳转。",
    )
}
#[cfg(windows)]
fn safe_part(p: &str) -> bool {
    let key = p
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let device = ["LPT", "COM"]
        .iter()
        .filter_map(|prefix| key.strip_prefix(prefix))
        .any(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || "¹²³".contains(c)));
    !(p.is_empty()
        || p.ends_with(['.', ' '])
        || p.contains([':', '*', '?', '"', '<', '>', '|'])
        || p.chars().any(char::is_control)
        || device
        || matches!(
            key.as_str(),
            "NUL" | "PRN" | "AUX" | "CON" | "CONIN$" | "CONOUT$" | "CLOCK$"
        ))
}
fn check(p: &Path) -> Result<()> {
    #[cfg(windows)]
    let Some(std::path::Prefix::Disk(_)) = p.components().next().and_then(|c| match c {
        Component::Prefix(x) => Some(x.kind()),
        _ => None,
    }) else {
        return Err(denied());
    };
    if !p.is_absolute() {
        return Err(denied());
    }
    for c in p.components() {
        match c {
            Component::ParentDir => return Err(denied()),
            #[cfg(windows)]
            Component::Normal(n) if !n.to_str().is_some_and(safe_part) => return Err(denied()),
            #[cfg(target_os = "macos")]
            Component::Normal(n)
                if !n.to_str().is_some_and(|s| !s.chars().any(char::is_control)) =>
            {
                return Err(denied());
            }
            _ => {}
        }
    }
    Ok(())
}

// macOS exposes these OS-level aliases even for its standard temporary directory.
// Normalize only the two known prefixes, not arbitrary user-controlled symlinks.
#[cfg(target_os = "macos")]
fn absolute_alias(path: &Path) -> PathBuf {
    for base in ["/var", "/tmp"] {
        if let Ok(tail) = path.strip_prefix(base) {
            return PathBuf::from(format!("/private{base}")).join(tail);
        }
    }
    path.to_owned()
}
/// Normalize existing files without publishing extended-length prefixes to applications.
pub fn local(path: &Path) -> Result<PathBuf> {
    if path.as_os_str().is_empty() {
        return Err(denied());
    }
    let abs = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()?.join(path)
    };
    #[cfg(target_os = "macos")]
    let abs = absolute_alias(&abs);
    check(&abs)?;
    let mut current = PathBuf::new();
    for part in abs.components() {
        current.push(part);
        if matches!(part, Component::Normal(_)) && is_link(&current.symlink_metadata()?) {
            return Err(denied());
        }
    }
    let canon = abs.canonicalize()?;
    let s = canon.to_str().ok_or_else(denied)?;
    let simple = PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(s));
    check(&simple)?;
    Ok(simple)
}

pub fn directory(p: &Path) -> Result<PathBuf> {
    let root = local(p)?;
    if !root.is_dir() {
        return Err(Error::bad("请选择已有的文件夹。"));
    }
    Ok(root)
}

/// All host-supplied filenames must be absolute. Both the lexical and canonical
/// parent must remain inside the original grant, even if a folder was moved.
pub fn scoped(root: &Path, path: &Path, create: bool) -> Result<PathBuf> {
    #[cfg(target_os = "macos")]
    let (root_buf, path_buf) = (absolute_alias(root), absolute_alias(path));
    #[cfg(target_os = "macos")]
    let (root, path) = (root_buf.as_path(), path_buf.as_path());
    check(path)?;
    let parent = path.parent().ok_or_else(denied)?;
    let name = path.file_name().ok_or_else(denied)?;
    if !parent.starts_with(root) {
        return Err(denied());
    }
    let actual = directory(parent).map_err(|_| denied())?;
    if !actual.starts_with(root) {
        return Err(denied());
    }
    let file = actual.join(name);
    if create {
        match file.symlink_metadata() {
            Ok(_) => {
                return Err(Error::new(
                    "OUTPUT_EXISTS",
                    "文件已存在，请更换输出文件名。",
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(denied()),
        }
    } else if !file.is_file() || !local(&file)?.starts_with(root) {
        return Err(Error::new("INPUT_UNAVAILABLE", "找不到授权的输入文件。"));
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    #[test]
    fn rejects_symlinks_and_parent_escape_on_mac() {
        let d = tempfile::tempdir().unwrap();
        let root = directory(d.path()).unwrap();
        let folder = root.join("safe");
        fs::create_dir(&folder).unwrap();
        let link = root.join("shortcut");
        std::os::unix::fs::symlink(&folder, &link).unwrap();
        assert!(scoped(&root, &link.join("new.png"), true).is_err());
        assert!(scoped(&root, &folder.join("../escape.png"), true).is_err());
        assert!(scoped(&root, &folder.join("new.png"), true).is_ok());
        assert!(scoped(&root, Path::new("relative.png"), true).is_err());
    }
    #[cfg(windows)]
    #[test]
    fn write_must_be_new_local_and_scoped() {
        let d = tempfile::tempdir().unwrap();
        let root = directory(d.path()).unwrap();
        let p = root.join("测试.png");
        assert_eq!(scoped(&root, &p, true).unwrap(), p);
        assert_eq!(
            scoped(&root, &p, false).unwrap_err().code,
            "INPUT_UNAVAILABLE"
        );
        fs::write(&p, b"abc").unwrap();
        assert_eq!(scoped(&root, &p, true).unwrap_err().code, "OUTPUT_EXISTS");
        assert_eq!(scoped(&root, &p, false).unwrap(), p);
        assert!(directory(&p).is_err());
        for file in [
            "a.png:evil",
            "file.",
            "CON.txt",
            "com1.x",
            "LPT².abc",
            "a?b",
            "bad ",
            "../a.png",
            "../CONIN$",
            "missing/a.png",
        ] {
            assert_eq!(
                scoped(&root, &root.join(file), true).unwrap_err().code,
                "PATH_NOT_ALLOWED",
                "{file}"
            );
        }
        for file in [
            r"\\?\C:\out.png",
            r"\\server\test\a.png",
            "abc.png",
            "C:\\",
            "",
        ] {
            assert!(scoped(&root, Path::new(file), true).is_err());
        }
        assert!(local(Path::new("")).is_err());
        assert!(local(Path::new("Cargo.toml")).is_ok());
    }
}
