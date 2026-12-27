#![cfg_attr(windows, windows_subsystem = "windows")]
//! Native WebView2 / WebKit shell. Assets are embedded; there is no web server.
use everythingcli::{Error, bridge::Session, envelope, store::Store};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{path::PathBuf, sync::mpsc};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Icon, WindowBuilder},
};
#[cfg(windows)]
use wry::WebViewBuilderExtWindows;
use wry::{DragDropEvent, NewWindowResponse, WebContext, WebViewBuilder};

// WebView2's NavigateToString can report a data: URL during NavigationStarting.
// A single in-memory origin lets us reject all other navigation and IPC sources.
const ASSET_URL: &str = "everythingcli://localhost/";
#[cfg(windows)]
const VIEW_URL: &str = "https://everythingcli.localhost/";
#[cfg(target_os = "macos")]
const VIEW_URL: &str = ASSET_URL;
fn document(
    request: &wry::http::Request<Vec<u8>>,
) -> wry::http::Response<std::borrow::Cow<'static, [u8]>> {
    let valid = request.method() == wry::http::Method::GET && request.uri() == ASSET_URL;
    wry::http::Response::builder()
        .status(if valid { 200 } else { 404 })
        .header("Content-Type", "text/html; charset=utf-8")
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(std::borrow::Cow::Owned(if valid {
            page().into_bytes()
        } else {
            Vec::new()
        }))
        .expect("valid static headers")
}
fn page() -> String {
    include_str!("../../ui/index.html")
        .replace("@@STYLE@@", include_str!("../../ui/app.css"))
        .replace("@@SYMBOLS@@", include_str!("../../ui/symbols.svg"))
        .replace(
            "@@CODE@@",
            concat!(
                include_str!("../../ui/app.js"),
                "\n",
                include_str!("../../ui/connect.js"),
                "\n",
                include_str!("../../ui/library.js"),
                "\n",
                include_str!("../../ui/teach.js")
            ),
        )
}
#[path = "../../packaging/logo.rs"]
mod logo;
fn icon() -> Option<Icon> {
    Icon::from_rgba(logo::rgba(64, false), 64, 64).ok()
}

#[derive(Deserialize)]
struct Job {
    ticket: u32,
    request: Value,
}
fn start() -> Result<(), Box<dyn std::error::Error>> {
    let store = Store::open()?;
    let mut context = WebContext::new(Some(store.home.join("webview")));
    let exe = std::env::current_exe()?;
    let input = std::env::args_os()
        .nth(1)
        .filter(|s| !s.to_string_lossy().starts_with("-psn_"))
        .map(PathBuf::from);
    let mut session = Session::new(store, exe.parent().unwrap().to_owned(), input);
    let events = EventLoopBuilder::<Value>::with_user_event().build();
    let mut builder = WindowBuilder::new()
        .with_title("everythingcli")
        .with_window_icon(icon())
        .with_min_inner_size(LogicalSize::new(760., 540.));
    if let Some(screen) = events.primary_monitor() {
        let s = screen.size().to_logical::<f64>(screen.scale_factor());
        let w = (s.width - 70.).clamp(760., 1280.);
        let h = (s.height - 125.).clamp(540., 836.);
        builder = builder
            .with_inner_size(LogicalSize::new(w, h))
            .with_position(LogicalPosition::new(
                (s.width - w) / 2.,
                ((s.height - h) / 2. - 24.).max(0.),
            ));
    } else {
        builder = builder.with_inner_size(LogicalSize::new(1140., 760.))
    }
    let window = builder.build(&events)?;
    let (tx, rx) = mpsc::channel::<Job>();
    let back = events.create_proxy();
    std::thread::spawn(move || {
        for job in rx {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                session.handle(job.request)
            }))
            .unwrap_or_else(|_| Err(Error::new("INTERNAL", "操作中断，请重新检查目标状态。")));
            if back
                .send_event(json!({"ticket":job.ticket,"result":envelope(result)}))
                .is_err()
            {
                break;
            }
        }
    });
    let drag = events.create_proxy();
    let web = WebViewBuilder::new_with_web_context(&mut context);
    #[cfg(windows)]
    let web = web
        .with_https_scheme(true)
        .with_browser_accelerator_keys(false);
    let view = web
        .with_custom_protocol("everythingcli".into(), |_, request| document(&request))
        .with_url(ASSET_URL)
        .with_background_color((240, 245, 239, 255))
        .with_devtools(false)
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_navigation_handler(|url| url == VIEW_URL)
        .with_permission_handler(|_| wry::PermissionResponse::Deny)
        .with_drag_drop_handler(move |event| {
            if let DragDropEvent::Drop { paths, .. } = event
                && let Some(first) = paths.first()
            {
                let _ = drag.send_event(json!({"dropPath":first}));
            }
            true
        })
        .with_ipc_handler(move |message| {
            if message.uri() == VIEW_URL
                && message.body().len() <= 1024 * 1024
                && let Ok(job) = serde_json::from_str::<Job>(message.body())
            {
                let _ = tx.send(job);
            }
        })
        .build(&window)?;
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *flow = ControlFlow::Exit,
            Event::UserEvent(response) => {
                let _ = view.evaluate_script(&format!("window.receive?.({response})"));
            }
            _ => {}
        }
    });
}

fn main() {
    if let Err(e) = start() {
        rfd::MessageDialog::new()
            .set_title("everythingcli 启动失败")
            .set_description(format!(
                "请检查数据目录写入权限和{}运行环境。\n{e}",
                if cfg!(windows) {
                    " Microsoft Edge WebView2 "
                } else {
                    "系统 WebKit "
                }
            ))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn serves_only_the_embedded_document() {
        for (url, method, allowed) in [
            (super::ASSET_URL, "GET", true),
            (super::ASSET_URL, "POST", false),
            ("everythingcli://localhost/icons", "GET", false),
            ("everythingcli://other/", "GET", false),
        ] {
            let req = wry::http::Request::builder()
                .method(method)
                .uri(url)
                .body(Vec::new())
                .unwrap();
            let res = super::document(&req);
            assert_eq!(res.status().is_success(), allowed);
            assert_eq!(res.body().is_empty(), !allowed);
        }
    }
    #[test]
    fn bundled_assets() {
        let doc = super::page();
        assert!(doc.len() < 2 * 1024 * 1024);
        for s in ["@@STYLE@@", "@@SYMBOLS@@", "@@CODE@@"] {
            assert!(!doc.contains(s))
        }
        assert!(doc.contains("default-src 'none'"));
        assert!(super::icon().is_some());
    }
}
