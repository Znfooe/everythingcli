//! Read application metadata as data. Never ask Finder to open a candidate while scanning.
use crate::{
    Error, Result,
    catalog::{Candidate, Info, compact, suggest},
    paths,
};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

fn invalid() -> Error {
    Error::new(
        "NOT_EXECUTABLE",
        "请指定包含有效可执行程序的 Mac 应用（.app）。",
    )
}

fn metadata(root: &Path) -> Result<(Info, PathBuf)> {
    let contents = root.join("Contents");
    let file = paths::local(&contents.join("Info.plist"))?;
    if !file.is_file() || file.metadata()?.len() > 2 * 1024 * 1024 {
        return Err(invalid());
    }
    let value = plist::Value::from_file(&file).map_err(|_| invalid())?;
    let dict = value.as_dictionary().ok_or_else(invalid)?;
    let text = |key: &str| {
        dict.get(key)
            .and_then(plist::Value::as_string)
            .unwrap_or("")
            .trim()
    };
    if !matches!(text("CFBundlePackageType"), "APPL" | "") {
        return Err(invalid());
    }
    let original = text("CFBundleExecutable");
    if original.is_empty()
        || original.chars().any(char::is_control)
        || Path::new(original).file_name().and_then(|n| n.to_str()) != Some(original)
        || original.contains(['/', '\\', ':'])
    {
        return Err(invalid());
    }
    let binary = paths::local(&contents.join("MacOS").join(original))?;
    if !binary.starts_with(root) || !binary.is_file() {
        return Err(invalid());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if binary.metadata()?.permissions().mode() & 0o111 == 0 {
            return Err(invalid());
        }
    }
    let mut magic = [0; 4];
    fs::File::open(&binary)?.read_exact(&mut magic)?;
    if !matches!(
        u32::from_be_bytes(magic),
        0xfeedfacf | 0xcffaedfe | 0xcafebabe | 0xbebafeca | 0xcafebabf | 0xbfbafeca
    ) {
        return Err(invalid());
    }
    let field = |keys: [&str; 2]| {
        keys.into_iter()
            .map(text)
            .find(|s| !s.is_empty())
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_control())
            .take(256)
            .collect()
    };
    Ok((
        Info {
            description: field(["CFBundleIdentifier", "CFBundleName"]),
            product: field(["CFBundleDisplayName", "CFBundleName"]),
            original: original.into(),
            version: field(["CFBundleShortVersionString", "CFBundleVersion"]),
        },
        binary,
    ))
}
pub(crate) fn entry(root: &Path) -> Result<PathBuf> {
    Ok(metadata(root)?.1)
}
pub fn inspect(p: &Path) -> Result<Candidate> {
    let root = paths::local(p)?;
    if !root.is_dir()
        || !root
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("app"))
    {
        return Err(invalid());
    }
    let name = root
        .file_name()
        .ok_or_else(invalid)?
        .to_string_lossy()
        .into_owned();
    let stem = root.file_stem().ok_or_else(invalid)?.to_string_lossy();
    let key = compact(&stem);
    let mut item = Candidate {
        name,
        path: root.clone(),
        bytes: 0,
        info: Info::default(),
        kind: "invalid",
        score: -120,
        reasons: vec!["应用信息不完整或入口无效"],
        eligible: false,
        suggested_id: suggest(&stem),
        archive: false,
    };
    let Ok((info, exe)) = metadata(&root) else {
        return Ok(item);
    };
    item.bytes = exe.metadata()?.len();
    let main = compact(&info.original);
    let contains = |suffix: &str| key.contains(suffix) || main.contains(suffix);
    let (kind, score, reason) = if contains("uninstall") || contains("卸载") {
        ("uninstall", -110, "卸载工具")
    } else if contains("updater") || contains("autoupdate") {
        ("update", -100, "更新工具")
    } else if contains("installer") || contains("安装程序") {
        ("installer", -90, "安装工具")
    } else if contains("helper") || contains("crashpad") || contains("crashreport") {
        ("helper", -80, "辅助工具")
    } else {
        ("application", 40, "应用程序包")
    };
    item.kind = kind;
    item.eligible = score > 0;
    item.score = score;
    item.reasons = vec![reason];
    if item.eligible && !key.is_empty() && (key == main || key == compact(&info.product)) {
        item.score += 20;
        item.reasons.push("应用名称匹配");
    }
    item.info = info;
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::scan_with;
    fn write_app(dir: &Path, stem: &str, name: &str) -> PathBuf {
        let root = dir.join(format!("{stem}.app"));
        let mac = root.join("Contents/MacOS");
        fs::create_dir_all(&mac).unwrap();
        fs::write(mac.join("Editor"), [0xcf, 0xfa, 0xed, 0xfe, 1, 2, 3, 4]).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(mac.join("Editor"), fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut plist = plist::Dictionary::new();
        for (key, val) in [
            ("CFBundlePackageType", "APPL"),
            ("CFBundleName", stem),
            ("CFBundleShortVersionString", "2.3.1"),
            ("CFBundleExecutable", name),
        ] {
            plist.insert(key.into(), val.into());
        }
        plist::Value::Dictionary(plist)
            .to_file_binary(root.join("Contents/Info.plist"))
            .unwrap();
        paths::local(&root).unwrap()
    }

    #[test]
    fn bundles_are_atomic_and_only_valid_main_bundles_are_recommended() {
        let d = tempfile::tempdir().unwrap();
        let app = write_app(d.path(), "Art Studio", "Editor");
        write_app(&app.join("Contents/Helpers"), "Internals", "Editor");
        write_app(d.path(), "User Helper", "Editor");
        write_app(d.path(), "Uninstaller", "Editor");
        let bad = write_app(d.path(), "Bad", "../Editor");
        let corrupt = write_app(d.path(), "Corrupt", "Editor");
        fs::write(corrupt.join("Contents/MacOS/Editor"), b"nope").unwrap();
        let result = scan_with(d.path(), true, inspect).unwrap();
        assert_eq!(result.candidates.len(), 5);
        assert_eq!(result.recommended, Some(0));
        assert_eq!(result.candidates[0].path, app);
        assert_eq!(result.candidates[0].info.version, "2.3.1");
        assert_eq!(result.candidates[0].suggested_id, "art-studio");
        assert_eq!(result.candidates.iter().filter(|c| c.eligible).count(), 1);
        assert_eq!(scan_with(&app, true, inspect).unwrap().candidates.len(), 1);
        assert!(entry(&bad).is_err());
        assert!(entry(&corrupt).is_err());
        assert!(inspect(d.path()).is_err());
        let file = app.join("Contents/MacOS/Editor");
        assert!(scan_with(&file, true, inspect).is_err());
        assert_eq!(entry(&app).unwrap(), file);
        let other = write_app(d.path(), "Other", "Editor");
        assert!(inspect(&other).unwrap().eligible);
        assert!(
            scan_with(d.path(), true, inspect)
                .unwrap()
                .recommended
                .is_none()
        );
    }

    #[test]
    fn invalid_metadata_is_not_a_registration() {
        let d = tempfile::tempdir().unwrap();
        let app = write_app(d.path(), "Example", "Editor");
        for value in [
            b"<plist/>".as_slice(),
            b"not a plist",
            b"<plist><dict/></plist>",
        ] {
            fs::write(app.join("Contents/Info.plist"), value).unwrap();
            assert_eq!(inspect(&app).unwrap().kind, "invalid");
        }
        fs::write(
            app.join("Contents/Info.plist"),
            vec![0; 2 * 1024 * 1024 + 1],
        )
        .unwrap();
        assert!(!inspect(&app).unwrap().eligible);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_app_changes_invalidate_the_grant_without_launching_it() {
        let d = tempfile::tempdir().unwrap();
        let store = crate::store::Store::at(d.path().join("state")).unwrap();
        let path = write_app(d.path(), "Desktop", "Editor");
        assert!(
            store
                .add("target", &path, false, false, Some(d.path()))
                .is_err()
        );
        let app = store.add("target", &path, true, false, None).unwrap();
        assert!(app.check().is_ok());
        let info = path.join("Contents/Info.plist");
        let previous = fs::read(&info).unwrap();
        let mut document = plist::Value::from_file(&info).unwrap();
        document
            .as_dictionary_mut()
            .unwrap()
            .insert("CFBundleName".into(), "Renamed".into());
        document.to_file_binary(&info).unwrap();
        assert_eq!(app.check().unwrap_err().code, "ENTRY_CHANGED");
        fs::write(&info, previous).unwrap();
        app.check().unwrap();
        let file = path.join("Contents/MacOS/Editor");
        fs::write(&file, [0xcf, 0xfa, 0xed, 0xfe, 1, 2, 3, 5]).unwrap();
        assert_eq!(app.check().unwrap_err().code, "ENTRY_CHANGED");
        store.remove("target").unwrap();
        assert!(file.exists());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_app_entry_must_be_executable_and_not_a_redirect() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let d = tempfile::tempdir().unwrap();
        let app = write_app(d.path(), "Editor", "Editor");
        let file = app.join("Contents/MacOS/Editor");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!inspect(&app).unwrap().eligible);
        let real = d.path().join("external");
        fs::rename(&file, &real).unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o755)).unwrap();
        symlink(&real, &file).unwrap();
        assert!(!inspect(&app).unwrap().eligible);
    }
}
