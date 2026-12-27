//! CLI parsing and JSON contract. Do not pass user-supplied arguments to an OS shell.
use crate::{
    Error, Result, catalog,
    engine::{self, Trial},
    envelope,
    flow::{Args, Flow},
    mcp,
    store::Store,
};
use clap::{Parser, Subcommand, error::ErrorKind};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    fs,
    io::{BufRead, Write},
    path::{Path, PathBuf},
};

#[derive(Parser)]
#[command(
    name = "everythingcli",
    version,
    about = "everythingcli · 在本机调用已授权的软件动作",
    after_help = "示例：\n  everythingcli --json apps list\n  everythingcli --json apps describe labels\n  everythingcli --json labels export-png --text 样品 --out <新文件绝对路径>\n\n使用 --json 时请放在软件标识之前。"
)]
struct Cli {
    /// 返回结构化结果；错误也写入 stdout 并使用非零退出码。
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Cmd,
}
#[derive(Subcommand)]
enum Cmd {
    /// 检查数据目录与本机运行模式。
    Doctor,
    /// 静态扫描文件夹、EXE 或 Mac 应用包，不运行扫描到的文件。
    Scan { path: PathBuf },
    /// 管理本机软件、权限和动作。
    Apps {
        #[command(subcommand)]
        action: Admin,
    },
    /// 查看最近 200 条调用摘要，不记录参数。
    History,
    /// 通过标准输入输出提供 MCP 工具。
    Mcp,
    /// 运行某个软件的已授权动作。
    #[command(external_subcommand)]
    Run(Vec<String>),
}
#[derive(Subcommand)]
enum Admin {
    /// 列出本机已接入的软件。
    List,
    /// 显示可用动作及其参数。
    Describe { id: String },
    /// 登记受信任的 EXE 或 .app；不推断或授予任何未指定的权限。
    Add {
        exe: PathBuf,
        #[arg(long)]
        id: String,
        #[arg(long)]
        launch: bool,
        #[arg(long)]
        inspect: bool,
        #[arg(long)]
        archive_root: Option<PathBuf>,
        #[arg(long)]
        yes: bool,
    },
    /// 撤销接入，保留原软件及用户文件。
    Remove {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// 撤销某个已示范动作。
    Forget {
        id: String,
        name: String,
        #[arg(long)]
        yes: bool,
    },
    /// 用本地 JSON 配方试运行一次；核对结果后输入 PUBLISH 才会保存。
    Teach {
        id: String,
        file: PathBuf,
        #[arg(long)]
        params: Option<PathBuf>,
        #[arg(long)]
        yes: bool,
    },
}
fn confirmed(yes: bool) -> Result<()> {
    if yes {
        Ok(())
    } else {
        Err(Error::new(
            "CONFIRMATION_REQUIRED",
            "未操作。请核对授权，确认后加 --yes。",
        ))
    }
}
fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T> {
    let p = crate::paths::local(p)?;
    if !p.is_file() || p.metadata()?.len() > 256 * 1024 {
        return Err(Error::bad("请选择不超过 256 KB 的 JSON 文件。"));
    }
    let value = fs::read_to_string(p)?;
    Ok(serde_json::from_str(value.trim_start_matches('\u{feff}'))?)
}
pub fn doctor(store: &Store) -> Value {
    json!({"version":env!("CARGO_PKG_VERSION"),"home":store.home,"apps":store.apps().map(|a|a.len()).ok(),
        "mode":"local","apiKeyRequired":false,"mcp":"stdio","platform":std::env::consts::OS})
}
fn admin(
    store: &Store,
    a: Admin,
    input: &mut impl BufRead,
    diag: &mut impl Write,
) -> Result<Value> {
    match a {
        Admin::List => {
            Ok(json!({"apps":store.apps()?.iter().map(|a|a.summary()).collect::<Vec<_>>()}))
        }
        Admin::Describe { id } => {
            let a = store.app(&id)?;
            a.check()?;
            Ok(a.describe())
        }
        Admin::Add {
            exe,
            id,
            launch,
            inspect,
            archive_root,
            yes,
        } => {
            confirmed(yes)?;
            Ok(store
                .add(&id, &exe, launch, inspect, archive_root.as_deref())?
                .describe())
        }
        Admin::Remove { id, yes } => {
            confirmed(yes)?;
            store.remove(&id)?;
            Ok(json!({"removed":id}))
        }
        Admin::Forget { id, name, yes } => {
            confirmed(yes)?;
            store.forget(&id, &name)?;
            Ok(json!({"app":id,"removed":name}))
        }
        Admin::Teach {
            id,
            file,
            params,
            yes,
        } => {
            confirmed(yes)?;
            let plan: Flow = read_json(&file)?;
            let args = match params {
                Some(p) => read_json(&p)?,
                None => Args::new(),
            };
            let test = Trial::test(store, &id, plan, &args)?;
            writeln!(
                diag,
                "试运行结果：{}\n确认结果正确且允许今后重复调用？输入 PUBLISH 保存；其他输入取消。",
                test.outcome
            )?;
            diag.flush()?;
            let mut line = String::new();
            input.read_line(&mut line)?;
            if line.trim() == "PUBLISH" {
                test.publish(store)
            } else {
                Ok(json!({"published":false,"result":test.outcome}))
            }
        }
    }
}
fn parse_args(action: &str, rest: &[String]) -> Result<Args> {
    if action == "list" && rest.len() == 1 {
        return Ok(Args::from([("archive".into(), rest[0].clone())]));
    }
    if !rest.len().is_multiple_of(2) {
        return Err(Error::bad("动作参数格式为 --参数名 值。"));
    }
    let mut args = Args::new();
    for pair in rest.as_chunks::<2>().0 {
        let name = pair[0]
            .strip_prefix("--")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Error::bad("缺少 --参数名。"))?;
        if args.insert(name.into(), pair[1].clone()).is_some() {
            return Err(Error::bad("同一参数只能提供一次。"));
        }
    }
    Ok(args)
}

fn run(store: &Store, cmd: Cmd, input: &mut impl BufRead, diag: &mut impl Write) -> Result<Value> {
    match cmd {
        Cmd::Doctor => {
            store.apps()?;
            Ok(doctor(store))
        }
        Cmd::Scan { path } => Ok(serde_json::to_value(catalog::scan(&path)?)?),
        Cmd::Apps { action } => admin(store, action, input, diag),
        Cmd::History => Ok(json!({"history":store.history()?})),
        Cmd::Run(words) => {
            let id = &words[0];
            if words.len() == 1
                || words.get(1).is_some_and(|s| s == "--help" || s == "-h")
                || words.get(2).is_some_and(|s| s == "--help" || s == "-h")
            {
                let app = store.app(id)?;
                app.check()?;
                return Ok(app.describe());
            }
            engine::run(store, id, &words[1], &parse_args(&words[1], &words[2..])?)
        }
        Cmd::Mcp => unreachable!(),
    }
}

/// Return the exit code separately to keep all output, including error paths, testable.
pub fn execute(
    args: Vec<OsString>,
    home: Option<&Path>,
    mut input: impl BufRead,
    mut out: impl Write,
    mut diag: impl Write,
) -> i32 {
    let mut json = args.iter().any(|s| s == "--json");
    let job = match Cli::try_parse_from(args) {
        Err(err)
            if matches!(
                err.kind(),
                ErrorKind::DisplayHelp
                    | ErrorKind::DisplayVersion
                    | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
            ) =>
        {
            if json {
                let _ = writeln!(out, "{}", json!({"ok":true,"help":err.to_string()}));
            } else {
                let _ = write!(out, "{err}");
            }
            return 0;
        }
        Err(err) => Err(Error::bad(err.to_string())),
        Ok(cli) => {
            json = cli.json;
            let store = match home {
                Some(p) => Store::at(p.to_owned()),
                None => Store::open(),
            };
            match (store, cli.command) {
                (Ok(s), Cmd::Mcp) => {
                    return match mcp::serve(&s, input, &mut out) {
                        Ok(()) => 0,
                        Err(e) => {
                            let _ = writeln!(diag, "{e}");
                            1
                        }
                    };
                }
                (Err(e), Cmd::Mcp) => {
                    let _ = writeln!(diag, "{e}");
                    return 1;
                }
                (Ok(s), c) => run(&s, c, &mut input, &mut diag),
                (Err(e), _) => Err(e),
            }
        }
    };
    let code = i32::from(job.is_err());
    let sent = if json {
        writeln!(out, "{}", envelope(job))
    } else {
        match job {
            Ok(v) => writeln!(out, "{v:#}"),
            Err(e) => writeln!(diag, "{e}"),
        }
    };
    if sent.is_err() { 1 } else { code }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    fn call(d: &Path, args: &[&str], code: i32) -> Value {
        let mut out = vec![];
        let words = ["everythingcli", "--json"]
            .iter()
            .chain(args)
            .map(OsString::from)
            .collect();
        let status = execute(words, Some(d), &b""[..], &mut out, Vec::new());
        let answer: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(status, code, "{answer}");
        assert_eq!(answer["ok"], status == 0);
        answer
    }
    #[test]
    #[cfg(windows)]
    fn cli_contract() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let p = home.join("test.exe");
        fs::copy(std::env::current_exe().unwrap(), &p).unwrap();
        let path = p.to_str().unwrap();
        assert_eq!(call(home, &["doctor"], 0)["apiKeyRequired"], false);
        assert_eq!(
            call(home, &["scan", path], 0)["candidates"][0]["name"],
            "test.exe"
        );
        assert_eq!(
            call(home, &["apps", "add", path, "--id", "ex"], 1)["error"]["code"],
            "CONFIRMATION_REQUIRED"
        );
        assert_eq!(
            call(home, &["apps", "add", path, "--id", "ex", "--yes"], 0)["id"],
            "ex"
        );
        assert_eq!(call(home, &["apps", "list"], 0)["apps"][0]["id"], "ex");
        assert_eq!(
            call(home, &["apps", "describe", "ex"], 0)["actions"],
            json!([])
        );
        assert_eq!(call(home, &["ex", "--help"], 0)["actions"], json!([]));
        assert_eq!(
            call(home, &["ex", "launch"], 1)["error"]["code"],
            "ACTION_UNAVAILABLE"
        );
        assert_eq!(
            call(home, &["history"], 0)["history"][0]["action"],
            "launch"
        );
        call(home, &["apps", "forget", "ex", "x", "--yes"], 1);
        call(home, &["apps", "teach", "ex", path, "--yes"], 1);
        call(home, &["apps", "remove", "ex", "--yes"], 0);
        assert_eq!(
            call(home, &["apps", "describe", "ex"], 1)["error"]["code"],
            "APP_NOT_REGISTERED"
        );
        call(home, &["scan"], 1);
        call(home, &["--help"], 0);
        assert_eq!(
            execute(
                vec!["everythingcli".into(), "mcp".into()],
                Some(home),
                &b""[..],
                Vec::new(),
                Vec::new()
            ),
            0
        );
        assert_eq!(
            execute(
                vec!["everythingcli".into(), "doctor".into()],
                Some(home),
                &b""[..],
                Vec::new(),
                Vec::new()
            ),
            0
        );
    }
    #[test]
    fn dynamic_flags() {
        let words = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_args("list", &words(&["demo"])).unwrap()["archive"],
            "demo"
        );
        assert_eq!(
            parse_args("try", &words(&["--test", "a b"])).unwrap()["test"],
            "a b"
        );
        for v in [&["a", "b"][..], &["--x", "1", "--x", "2"], &["--x"]] {
            assert!(parse_args("try", &words(v)).is_err())
        }
    }
}
