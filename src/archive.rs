//! Only 7-Zip's directory listing is supported. No shell, extraction, or password prompts.
use crate::{Error, Result, paths};
use serde_json::{Value, json};
use std::{
    io::Read,
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn entries(bytes: &[u8]) -> Result<Vec<String>> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Error::new("ARCHIVE_ERROR", "压缩包列表不是 UTF-8。"))?;
    let mut list = Vec::new();
    for key in text.lines().filter_map(|s| s.strip_prefix("Path = ")) {
        if list.len() >= 10_000 {
            return Err(Error::new("RESULT_TOO_LARGE", "压缩包超过 10,000 个条目。"));
        }
        list.push(key.into());
    }
    Ok(list)
}

pub fn list(exe: &Path, root: &Path, file: &Path) -> Result<Value> {
    let p = paths::scoped(root, file, false)?;
    let mut job = Command::new(exe);
    job.current_dir(exe.parent().unwrap())
        .args(["l", "-slt", "-ba", "-sccUTF-8", "-p-", "-spd", "--"])
        .arg(&p);
    collect(&mut job, Duration::from_secs(20))
}
fn collect(job: &mut Command, timeout: Duration) -> Result<Value> {
    let mut child = job
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x08000000)
        .spawn()?;
    let out = child.stdout.take().unwrap();
    const LIMIT: u64 = 8 * 1024 * 1024;
    let reader = thread::spawn(move || {
        let mut buf = Vec::new();
        out.take(LIMIT + 1).read_to_end(&mut buf).map(|_| buf)
    });
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::new("TIMEOUT", "读取列表超时。"));
        }
        thread::sleep(Duration::from_millis(25));
    };
    let bytes = reader
        .join()
        .map_err(|_| Error::new("ARCHIVE_ERROR", "无法接收列表。"))??;
    if bytes.len() as u64 > LIMIT {
        return Err(Error::new("RESULT_TOO_LARGE", "列表输出超过 8 MB。"));
    }
    if !status.success() {
        return Err(Error::new(
            "ARCHIVE_ERROR",
            "无法读取压缩包，文件可能损坏或需要密码。",
        ));
    }
    let names = entries(&bytes)?;
    Ok(json!({"entries":names,"count":names.len()}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_file_does_not_fall_back_to_another_executable() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("archive with spaces.7z");
        std::fs::write(&file, "archive").unwrap();
        // Deliberately absent, so no application needs to be run.
        assert_eq!(
            list(&tmp.path().join("nonexistent.exe"), tmp.path(), &file)
                .unwrap_err()
                .code,
            "IO_ERROR"
        );
    }
    #[test]
    fn bounded_child_output() {
        let new_job = || {
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact", "archive::tests::archive_fixture", "--nocapture"]);
            cmd
        };
        let result = collect(&mut new_job(), Duration::from_secs(5)).unwrap();
        assert_eq!(result["entries"], json!(["pic.png"]));
        assert_eq!(
            collect(new_job().arg("--not-a-test-option"), Duration::from_secs(5))
                .unwrap_err()
                .code,
            "ARCHIVE_ERROR"
        );
        assert_eq!(
            collect(
                new_job().env("EVERYTHINGCLI_FIXTURE_DELAY", "1"),
                Duration::ZERO
            )
            .unwrap_err()
            .code,
            "TIMEOUT"
        );
    }
    #[test]
    fn archive_fixture() {
        if std::env::var_os("EVERYTHINGCLI_FIXTURE_DELAY").is_some() {
            thread::sleep(Duration::from_millis(500))
        }
        println!("\nPath = pic.png");
    }
    #[test]
    fn only_list_fields_are_returned() {
        let data = "Path = hello world.txt\r\nSize = 42\r\n\r\nPath = 示例.pdf\r\n";
        assert_eq!(
            entries(data.as_bytes()).unwrap(),
            ["hello world.txt", "示例.pdf"]
        );
        assert!(entries(&[255]).is_err());
        assert!(entries("Path = a\n".repeat(10001).as_bytes()).is_err());
    }
}
