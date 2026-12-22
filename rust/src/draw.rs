use crate::platform::*;
use std::{mem::*, ptr::*};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
};
pub type Color = u32;
pub const CENTER: u32 = DT_CENTER;
pub const RIGHT: u32 = DT_RIGHT;
fn rgb(v: Color) -> u32 {
    v.swap_bytes() >> 8
}
#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: Color,
    pub card: Color,
    pub edge: Color,
    pub text: Color,
    pub sub: Color,
    pub blue: Color,
    pub tint: Color,
    pub green: Color,
    pub amber: Color,
    pub red: Color,
    pub purple: Color,
}
impl Theme {
    pub fn new(light: bool) -> Self {
        if light {
            Self {
                bg: 0xf1f4f8,
                card: 0xffffff,
                edge: 0xdfe5ec,
                text: 0x152535,
                sub: 0x566c82,
                blue: 0x006bc1,
                tint: 0xe0efff,
                green: 0x008362,
                amber: 0xa15408,
                red: 0xc73745,
                purple: 0x754eb6,
            }
        } else {
            Self {
                bg: 0x191c21,
                card: 0x24282f,
                edge: 0x373f49,
                text: 0xf2f5f9,
                sub: 0xafbdcd,
                blue: 0x83c6ff,
                tint: 0x203f58,
                green: 0x6bddb4,
                amber: 0xffc77b,
                red: 0xff949e,
                purple: 0xc7abff,
            }
        }
    }
}
pub struct Canvas {
    pub dc: HDC,
    pub theme: Theme,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    pub hits: Vec<(RECT, u32)>,
}
impl Canvas {
    pub fn p(&self, v: i32) -> i32 {
        (self.scale * v as f32).round() as i32
    }
    pub fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: self.p(x),
            top: self.p(y),
            right: self.p(x + w),
            bottom: self.p(y + h),
        }
    }
    pub fn hit(&mut self, x: i32, y: i32, w: i32, h: i32, id: u32) {
        self.hits.push((self.rect(x, y, w, h), id))
    }
    pub fn fill(&self, x: i32, y: i32, w: i32, h: i32, col: Color) {
        unsafe {
            let b = CreateSolidBrush(rgb(col));
            FillRect(self.dc, &self.rect(x, y, w, h), b);
            DeleteObject(b);
        }
    }
    pub fn round(&self, x: i32, y: i32, w: i32, h: i32, r: i32, col: Color) {
        unsafe {
            let brush = CreateSolidBrush(rgb(col));
            let old = SelectObject(self.dc, brush);
            let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            RoundRect(
                self.dc,
                self.p(x),
                self.p(y),
                self.p(x + w) + 1,
                self.p(y + h) + 1,
                self.p(2 * r),
                self.p(2 * r),
            );
            SelectObject(self.dc, pen);
            SelectObject(self.dc, old);
            DeleteObject(brush);
        }
    }
    pub fn line(&self, x: i32, y: i32, x2: i32, y2: i32, n: i32, col: Color) {
        unsafe {
            let pen = CreatePen(PS_SOLID, self.p(n).max(1), rgb(col));
            let old = SelectObject(self.dc, pen);
            MoveToEx(self.dc, self.p(x), self.p(y), null_mut());
            LineTo(self.dc, self.p(x2), self.p(y2));
            SelectObject(self.dc, old);
            DeleteObject(pen);
        }
    }
    pub fn text(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        msg: &str,
        size: i32,
        col: Color,
        align: u32,
    ) {
        self.font(x, y, w, h, msg, size, col, align, "Microsoft YaHei UI")
    }
    pub fn font(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        msg: &str,
        size: i32,
        col: Color,
        align: u32,
        face: &str,
    ) {
        unsafe {
            if w <= 0 {
                return;
            }
            let font = CreateFontW(
                -self.p(size.abs()),
                0,
                0,
                0,
                if size < 0 { 600 } else { 400 },
                0,
                0,
                0,
                1,
                0,
                0,
                4,
                0,
                wide(face).as_ptr(),
            );
            let old = SelectObject(self.dc, font);
            SetTextColor(self.dc, rgb(col));
            SetBkMode(self.dc, TRANSPARENT as _);
            let mut rect = self.rect(x, y, w, h);
            DrawTextW(
                self.dc,
                wide(msg).as_ptr(),
                -1,
                &mut rect,
                DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | align,
            );
            SelectObject(self.dc, old);
            DeleteObject(font);
        }
    }
    pub fn button(&mut self, x: i32, y: i32, w: i32, label: &str, id: u32, active: bool) {
        let t = self.theme;
        self.round(x, y, w, 30, 6, if active { t.blue } else { t.card });
        self.text(
            x,
            y,
            w,
            30,
            label,
            13,
            if active { t.bg } else { t.text },
            CENTER,
        );
        self.hit(x, y, w, 30, id)
    }
    pub fn device(&self, i: usize, x: i32, y: i32, n: i32, color: Color) {
        let side = self.p(n) as usize;
        let px = crate::art::raster(side, |x, y| {
            if crate::art::shape(i, x * 24. / side as f32, y * 24. / side as f32, false) {
                0xff000000 | color
            } else {
                0xff000000 | self.theme.bg
            }
        });
        unsafe {
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
            info.bmiHeader.biWidth = side as i32;
            info.bmiHeader.biHeight = -(side as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            SetDIBitsToDevice(
                self.dc,
                self.p(x),
                self.p(y),
                side as _,
                side as _,
                0,
                0,
                0,
                side as _,
                px.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
        }
    }
}
pub unsafe fn paint(
    hwnd: HWND,
    scale: f32,
    light: bool,
    draw: impl FnOnce(&mut Canvas),
) -> Vec<(RECT, u32)> {
    let mut ps = zeroed();
    let target = BeginPaint(hwnd, &mut ps);
    let mut rc = zeroed();
    GetClientRect(hwnd, &mut rc);
    let (w, h) = (rc.right, rc.bottom);
    let dc = CreateCompatibleDC(target);
    let bmp = CreateCompatibleBitmap(target, w, h);
    let old = SelectObject(dc, bmp);
    let mut c = Canvas {
        dc,
        theme: Theme::new(light),
        w: (w as f32 / scale).round() as i32,
        h: (h as f32 / scale).round() as i32,
        scale,
        hits: vec![],
    };
    c.fill(0, 0, c.w + 1, c.h + 1, c.theme.bg);
    draw(&mut c);
    BitBlt(target, 0, 0, w, h, dc, 0, 0, SRCCOPY);
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    EndPaint(hwnd, &ps);
    c.hits
}
unsafe fn dib(size: i32) -> (HBITMAP, *mut u32) {
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
    info.bmiHeader.biWidth = size;
    info.bmiHeader.biHeight = -size;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut ptr = null_mut();
    let b = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
    (b, ptr.cast())
}
unsafe fn pixels(
    side: i32,
    device: usize,
    num: &str,
    pct: Option<u64>,
    charging: bool,
    style: &str,
    dark: bool,
) -> Vec<u32> {
    let mut out = crate::art::tray(side as usize, device, pct, charging, style, dark);
    if style == "bt_single" {
        return out;
    }
    // Measure the visible ink rather than the font's line box, including minus signs.
    let size = 256;
    let (bmp, bits) = dib(size);
    if bits.is_null() {
        return out;
    }
    let dc = CreateCompatibleDC(null_mut());
    let old = SelectObject(dc, bmp);
    let c = Canvas {
        dc,
        theme: Theme::new(false),
        scale: 1.,
        w: size,
        h: size,
        hits: vec![],
    };
    c.fill(0, 0, size, size, 0);
    c.font(0, 0, size, size, num, -86, 0xffffff, CENTER, "Segoe UI");
    GdiFlush();
    let src = std::slice::from_raw_parts(bits, (size * size) as usize);
    let (mut l, mut t, mut r, mut b) = (size, size, 0, 0);
    for (j, p) in src.iter().enumerate() {
        if p & 255 != 0 {
            let x = j as i32 % size;
            let y = j as i32 / size;
            l = l.min(x);
            r = r.max(x + 1);
            t = t.min(y);
            b = b.max(y + 1)
        }
    }
    if l < r && t < b {
        let top = if style == "pct_only" {
            0
        } else {
            (side as f32 * 0.55).round() as i32
        };
        let height = if top == 0 {
            (side as f32 * 0.78).round() as i32
        } else {
            side - top
        };
        let scale =
            ((side - 1) as f32 / (r - l) as f32).min(height as f32 / (b - t).max(60) as f32);
        let w = ((r - l) as f32 * scale).round() as i32;
        let stretch = if top == 0 && num.chars().count() >= 3 {
            1.42
        } else {
            1.0
        };
        let h = (((b - t) as f32 * scale * stretch).round() as i32).clamp(1, height);
        let x0 = (side - w) / 2;
        let y0 = top + (side - top - h) / 2;
        let col: u32 = if charging {
            if dark {
                0x75efb0
            } else {
                0x007246
            }
        } else if pct.is_some_and(|v| v <= 20) {
            if dark {
                0xff8888
            } else {
                0xb32234
            }
        } else if dark {
            0xffffff
        } else {
            0x151c26
        };
        for y in 0..h {
            for x in 0..w {
                let mut a = 0;
                for v in 0..6 {
                    for u in 0..6 {
                        let sx = l + (12 * x + 2 * u + 1) * (r - l) / (12 * w);
                        let sy = t + (12 * y + 2 * v + 1) * (b - t) / (12 * h);
                        a += src[(sy * size + sx) as usize] & 255;
                    }
                }
                a = (a / 36 * 115 / 100).min(255);
                let ch = |k: u32| ((col >> k) & 255) * a / 255;
                out[((y + y0) * side + x + x0) as usize] =
                    (a << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0);
            }
        }
    }
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    out
}
pub unsafe fn glyph(
    device: usize,
    num: &str,
    pct: Option<u64>,
    charging: bool,
    style: &str,
) -> HICON {
    let side = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()).clamp(16, 64);
    let (dest, out) = dib(side);
    if out.is_null() {
        return null_mut();
    }
    let data = pixels(side, device, num, pct, charging, style, !light(true));
    std::ptr::copy_nonoverlapping(data.as_ptr(), out, data.len());
    let mask = CreateBitmap(side, side, 1, 1, null());
    let icon = CreateIconIndirect(&ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask,
        hbmColor: dest,
    });
    DeleteObject(mask);
    DeleteObject(dest);
    icon
}
pub unsafe fn notify(hwnd: HWND, id: u32, icon: HICON, tip: &str, balloon: &str) -> bool {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of_val(&n) as u32;
    n.hWnd = hwnd;
    n.uID = id;
    if icon.is_null() {
        return Shell_NotifyIconW(NIM_DELETE, &n) != 0;
    }
    n.hIcon = icon;
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.uCallbackMessage = WM_APP + 4;
    put(&mut n.szTip, tip);
    if !balloon.is_empty() {
        n.uFlags |= NIF_INFO;
        put(&mut n.szInfoTitle, "电量与硬件监测");
        put(&mut n.szInfo, balloon);
        n.dwInfoFlags = NIIF_INFO;
    }
    let ok = Shell_NotifyIconW(NIM_MODIFY, &n) != 0 || Shell_NotifyIconW(NIM_ADD, &n) != 0;
    DestroyIcon(icon);
    ok
}
#[test]
fn render_sheet() {
    let Ok(dir) = std::env::var("TRAY_PREVIEW") else {
        return;
    };
    for side in [16, 20, 24, 32] {
        let mut sheet = vec![];
        for dark in [true, false] {
            for style in ["bt_single", "dev_pct", "bat_pct", "pct_only"] {
                for (i, n, ch) in [
                    (0, Some(72), false),
                    (1, Some(31), false),
                    (2, Some(12), false),
                    (0, Some(85), true),
                    (2, Some(100), false),
                    (1, None, false),
                ] {
                    let num = n.map(|n: u64| n.to_string()).unwrap_or("–".into());
                    let px = unsafe { pixels(side, i, &num, n, ch, style, dark) };
                    for p in px {
                        sheet.extend(p.to_le_bytes())
                    }
                }
            }
        }
        std::fs::write(
            std::path::Path::new(&dir).join(format!("{side}.raw")),
            sheet,
        )
        .unwrap()
    }
}
