//! All three frontends go through this single action dispatcher.
use crate::{
    Error, Result,
    flow::{Args, Flow},
    native::Desktop,
    store::{App, Store, unavailable},
};
use serde_json::{Value, json};
#[cfg(windows)]
use {crate::archive, std::path::Path};

fn no_args(args: &Args) -> Result<()> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(Error::bad("此动作不接受参数。"))
    }
}

fn controls(app: &App) -> Result<Value> {
    let controls = Desktop::attach(&app.path)?.inspect()?;
    Ok(json!({"app":app.id,"controls":controls}))
}

/// For the explicitly opened, local teaching dialog. Never an MCP tool.
pub fn teaching_controls(store: &Store, id: &str) -> Result<Value> {
    let app = store.app(id)?;
    app.check()?;
    let _lock = store.action_lock(&app)?;
    controls(&app)
}

fn perform(store: &Store, id: &str, action: &str, args: &Args) -> Result<Value> {
    let app = store.app(id)?;
    match action {
        "launch" if app.launch => {
            no_args(args)?;
            app.check()?;
            let pid = crate::native::launch(&app.path)?;
            Ok(json!({"app":id,"action":action,"pid":pid}))
        }
        "controls" if app.inspect => {
            no_args(args)?;
            app.check()?;
            let _guard = store.action_lock(&app)?;
            controls(&app)
        }
        #[cfg(windows)]
        "list" if app.archive_root.is_some() => {
            if args.len() != 1 || !args.contains_key("archive") {
                return Err(Error::bad("请提供一个压缩包的完整路径。"));
            }
            app.check()?;
            archive::list(
                &app.path,
                app.archive_root.as_ref().unwrap(),
                Path::new(&args["archive"]),
            )
        }
        name => {
            let f = app.flows.get(name).ok_or_else(unavailable)?;
            app.check()?;
            let _guard = store.action_lock(&app)?;
            let ready = f.prepare(args)?;
            f.execute(Desktop::attach(&app.path)?, ready)
        }
    }
}
pub fn run(store: &Store, id: &str, action: &str, args: &Args) -> Result<Value> {
    let result = perform(store, id, action, args);
    // An inability to append telemetry must never turn a successful side effect into a retry.
    let _ = store.log(id, action, &result);
    result
}

pub struct Trial {
    app: App,
    plan: Flow,
    pub outcome: Value,
}

impl Trial {
    pub fn test(store: &Store, id: &str, plan: Flow, args: &Args) -> Result<Self> {
        let app = store.app(id)?;
        app.check()?;
        if matches!(plan.name.as_str(), "controls") || app.flows.contains_key(&plan.name) {
            return Err(Error::new("ACTION_EXISTS", "动作名称已使用，请更名。"));
        }
        let plan = plan.normalized()?;
        let _guard = store.action_lock(&app)?;
        let result = plan
            .prepare(args)
            .and_then(|prepared| plan.execute(Desktop::attach(&app.path)?, prepared));
        let _ = store.log(id, "trial", &result);
        Ok(Self {
            app,
            plan,
            outcome: result?,
        })
    }
    /// The saved plan is exactly the one tested, never a second caller-supplied plan.
    pub fn publish(self, store: &Store) -> Result<Value> {
        let response = json!({"app":self.app.id,"action":self.plan.name,"result":self.outcome});
        store.install(&self.app, self.plan)?;
        Ok(response)
    }
}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    use super::*;
    #[test]
    fn archive_dispatch_rejects_bad_input_before_start() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("files");
        std::fs::create_dir(&root).unwrap();
        let s = Store::at(d.path().join("home")).unwrap();
        let exe = d.path().join("7z.exe");
        std::fs::copy(crate::platform_tests::seven_zip(), &exe).unwrap();
        s.add("archive", &exe, false, false, Some(&root)).unwrap();
        assert_eq!(
            run(&s, "archive", "list", &Args::new()).unwrap_err().code,
            "INVALID_ARGUMENT"
        );
        let filename = root.join("missing.7z");
        let args = Args::from([("archive".into(), filename.display().to_string())]);
        assert_eq!(
            run(&s, "archive", "list", &args).unwrap_err().code,
            "INPUT_UNAVAILABLE"
        );
        let args = Args::from([("archive".into(), exe.display().to_string())]);
        assert_eq!(
            run(&s, "archive", "list", &args).unwrap_err().code,
            "PATH_NOT_ALLOWED"
        );
        s.permissions("archive", false, false, None).unwrap();
        assert_eq!(
            run(&s, "archive", "list", &args).unwrap_err().code,
            "ACTION_UNAVAILABLE"
        );
    }
    #[test]
    fn disabled_or_unknown_actions_do_not_start_files() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::at(d.path().join("home")).unwrap();
        let exe = d.path().join("seven.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        s.add("ex", &exe, false, false, None).unwrap();
        for a in ["launch", "list", "controls", "make-up"] {
            assert_eq!(
                run(&s, "ex", a, &Args::new()).unwrap_err().code,
                "ACTION_UNAVAILABLE"
            )
        }
        s.permissions("ex", true, true, None).unwrap();
        let extra = Args::from([("raw".into(), "no".into())]);
        assert_eq!(
            run(&s, "ex", "launch", &extra).unwrap_err().code,
            "INVALID_ARGUMENT"
        );
        assert_eq!(
            run(&s, "ex", "controls", &extra).unwrap_err().code,
            "INVALID_ARGUMENT"
        );
        assert_eq!(
            run(&s, "ex", "controls", &Args::new()).unwrap_err().code,
            "WINDOW_NOT_FOUND"
        );
        assert_eq!(s.history().unwrap().len(), 7);
        std::fs::write(&exe, "changed").unwrap();
        assert_eq!(
            run(&s, "ex", "launch", &Args::new()).unwrap_err().code,
            "ENTRY_CHANGED"
        );
        s.remove("ex").unwrap();
        assert_eq!(
            run(&s, "ex", "launch", &Args::new()).unwrap_err().code,
            "APP_NOT_REGISTERED"
        )
    }
}
