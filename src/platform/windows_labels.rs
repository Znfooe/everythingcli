//! A tiny, real desktop label maker for practicing guided teaching. It neither links
//! everythingcli nor accepts automation arguments. Only standard Win32 controls are exposed.
use std::{io::Write, path::PathBuf};
use windows::{
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{
                DPI_AWARENESS_CONTEXT_SYSTEM_AWARE, GetDpiForSystem, SetProcessDpiAwarenessContext,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

const TEXT: i32 = 101;
const OUTPUT: i32 = 102;
const EXPORT: i32 = 103;
const STATUS: i32 = 104;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn font(height: i32, weight: i32) -> HFONT {
    // SAFETY: the family name is a static Windows string; caller owns the returned font.
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Microsoft YaHei UI"),
        )
    }
}

fn render(text: &str) -> Result<Vec<u8>, String> {
    let mut chars: Vec<_> = text.encode_utf16().collect();
    if text.trim().is_empty() || chars.len() > 36 {
        return Err("请输入 1–36 个标签字符。".into());
    }
    const W: i32 = 1000;
    const H: i32 = 320;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biWidth: W,
            biHeight: -H,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut ptr = std::ptr::null_mut();
    // SAFETY: 32-bit top-down DIB; stride is exactly 4*W. Copy all pixels before
    // deselecting and freeing GDI objects; no borrowed GDI memory is returned.
    let pixels = unsafe {
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut ptr, None, 0)
            .map_err(|e| e.to_string())?;
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() || ptr.is_null() {
            let _ = DeleteObject(bitmap.into());
            return Err("无法建立画布。".into());
        }
        let old = SelectObject(dc, bitmap.into());
        let bg = CreateSolidBrush(COLORREF(0x00e5f6e9));
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: W,
            bottom: H,
        };
        FillRect(dc, &rect, bg);
        let face = font((890 / chars.len().max(1) as i32).min(86), 600);
        let prev = SelectObject(dc, face.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00285c10));
        let height = DrawTextW(
            dc,
            &mut chars,
            &mut rect,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
        let _ = GdiFlush();
        let mut bytes = Vec::with_capacity((W * H * 3) as usize);
        for p in std::slice::from_raw_parts(ptr.cast::<u8>(), (W * H * 4) as usize)
            .as_chunks::<4>()
            .0
        {
            bytes.extend_from_slice(&[p[2], p[1], p[0]]);
        }
        SelectObject(dc, prev);
        SelectObject(dc, old);
        let _ = DeleteObject(bg.into());
        let _ = DeleteObject(face.into());
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        if height == 0 {
            return Err("无法绘制文字。".into());
        }
        bytes
    };
    let mut buf = vec![];
    let mut enc = png::Encoder::new(&mut buf, W as u32, H as u32);
    enc.set_color(png::ColorType::Rgb);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&pixels)
        .map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(buf)
}

fn export(hwnd: HWND) -> Result<(), String> {
    let field = |id| -> Result<String, String> {
        let mut buf = vec![0; 32768];
        // SAFETY: only controls belonging to this window are queried.
        let n = unsafe {
            GetWindowTextW(
                GetDlgItem(Some(hwnd), id).map_err(|e| e.to_string())?,
                &mut buf,
            )
        };
        Ok(String::from_utf16_lossy(&buf[..n as usize]))
    };
    let path = PathBuf::from(field(OUTPUT)?);
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("png"))
    {
        return Err("请填写完整的新 PNG 文件路径。".into());
    }
    let png = render(&field(TEXT)?)?;
    let mut f = std::fs::File::create_new(path).map_err(|e| format!("无法新建文件：{e}"))?;
    f.write_all(&png).map_err(|e| e.to_string())
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: standard window procedure, parameters are provided by Windows.
    unsafe {
        match msg {
            WM_COMMAND if (w.0 & 0xffff) == EXPORT as usize && (w.0 >> 16) == 0 => {
                let status = export(hwnd)
                    .err()
                    .unwrap_or_else(|| "导出成功 · PNG 1000 × 320".into());
                if let Ok(label) = GetDlgItem(Some(hwnd), STATUS) {
                    let _ = SetWindowTextW(label, PCWSTR(wide(&status).as_ptr()));
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

fn start() -> windows::core::Result<()> {
    // SAFETY: this process owns the registered class, loop, children and fonts.
    // Text buffers are copied by CreateWindowExW before returning.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let dpi = GetDpiForSystem() as i32;
        let px = |n: i32| n * dpi / 96;
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = w!("everythingcliExampleLabelDesk");
        let window = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: class,
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut _),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            // Build-time RT_GROUP_ICON identifier (MAKEINTRESOURCE).
            hIcon: LoadIconW(Some(instance), PCWSTR(101usize as *const u16)).unwrap_or_default(),
            ..Default::default()
        };
        if RegisterClassW(&window) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut bounds = RECT {
            left: 0,
            top: 0,
            right: px(530),
            bottom: px(300),
        };
        AdjustWindowRectEx(&mut bounds, style, false, WINDOW_EX_STYLE::default())?;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!("LabelDesk · 标签编辑器"),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            None,
            None,
            Some(instance),
            None,
        )?;
        let normal = font(px(16), 400);
        let title = font(px(22), 600);
        let add = |id: i32,
                   class: PCWSTR,
                   text: &str,
                   extra: WINDOW_STYLE,
                   area: [i32; 4]|
         -> windows::core::Result<()> {
            let ex = if id == TEXT || id == OUTPUT {
                WS_EX_CLIENTEDGE
            } else {
                WINDOW_EX_STYLE::default()
            };
            let [x, y, w, h] = area.map(px);
            let item = CreateWindowExW(
                ex,
                class,
                PCWSTR(wide(text).as_ptr()),
                WS_CHILD | WS_VISIBLE | extra,
                x,
                y,
                w,
                h,
                Some(hwnd),
                Some(HMENU(id as usize as *mut _)),
                Some(instance),
                None,
            )?;
            let face = if id == 201 { title } else { normal };
            SendMessageW(
                item,
                WM_SETFONT,
                Some(WPARAM(face.0 as usize)),
                Some(LPARAM(1)),
            );
            Ok(())
        };
        add(
            201,
            w!("STATIC"),
            "LabelDesk   /   制作标签",
            WINDOW_STYLE::default(),
            [24, 18, 480, 34],
        )?;
        add(
            202,
            w!("STATIC"),
            "标签文字",
            WINDOW_STYLE::default(),
            [24, 65, 480, 22],
        )?;
        add(
            TEXT,
            w!("EDIT"),
            "样品 01",
            WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            [24, 92, 480, 32],
        )?;
        add(
            203,
            w!("STATIC"),
            "输出路径",
            WINDOW_STYLE::default(),
            [24, 142, 480, 22],
        )?;
        add(
            OUTPUT,
            w!("EDIT"),
            "",
            WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            [24, 170, 480, 32],
        )?;
        add(
            EXPORT,
            w!("BUTTON"),
            "导出 PNG",
            WS_TABSTOP,
            [372, 234, 132, 40],
        )?;
        add(
            STATUS,
            w!("STATIC"),
            "仅新建文件，不覆盖已有标签。",
            WINDOW_STYLE::default(),
            [24, 231, 338, 60],
        )?;
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if !IsDialogMessageW(hwnd, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let _ = DeleteObject(normal.into());
        let _ = DeleteObject(title.into());
    }
    Ok(())
}
pub fn run() {
    if let Err(e) = start() {
        // SAFETY: static title and valid message for the duration of the call.
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(wide(&e.to_string()).as_ptr()),
                w!("LabelDesk"),
                MB_ICONERROR,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn label_text_changes_pixels() {
        assert!(super::render("").is_err());
        assert!(super::render(&"w".repeat(37)).is_err());
        let a = super::render("样品 01").unwrap();
        let b = super::render("样品 02").unwrap();
        assert_eq!(&a[..8], b"\x89PNG\r\n\x1a\n");
        assert_ne!(a, b);
    }
}
