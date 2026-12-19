use crate::{devices::*, draw::*, history::*, platform::*, sensors::*, view::*};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    mem::*,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    ptr::*,
    sync::mpsc::{channel, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{Diagnostics::Debug::MessageBeep, LibraryLoader::*},
    UI::{Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
pub const STYLES: [&str; 4] = ["dev_pct", "bt_single", "bat_pct", "pct_only"];
pub const MODES: [&str; 3] = ["smart", "lowest", "all"];
const INTERVALS: [u32; 7] = [30, 60, 120, 300, 600, 900, 1800];
const READY: u32 = WM_APP + 1;
const OPEN: u32 = WM_APP + 2;
const TRAY: u32 = WM_APP + 4;
const CLOCK: u32 = WM_APP + 6;
type Request = (u64, Value, bool);
enum ResultData {
    Hid(Value),
    Sensors(u64, Sample),
}
pub struct App {
    pub cfg: Value,
    pub devices: Value,
    pub pc: Sample,
    pub status: String,
    pub light: bool,
    pub startup: bool,
    pub hover: Option<i32>,
    pub settings: bool,
    pub pending: bool,
    pub compact: bool,
    pub ss: Session,
    pub scroll: usize,
    pub group: usize,
    pub key: String,
    pub span: i32,
    pub seconds: u32,
    pub nv: bool,
    pub paused: bool,
    pub search: String,
    pub typing: bool,
    pub sensor_icon: bool,
    pub overlay: u32,
    pub field: usize,
    pub inputs: [String; 4],
    pub above: bool,
    pub invalid: bool,
    replace: bool,
    monitor: bool,
    hwnd: HWND,
    hits: Vec<(RECT, u32)>,
    taskbar: u32,
    scale: f32,
    queued: bool,
    epoch: u64,
    last: [Option<Instant>; 3],
    low: [bool; 3],
    watch: u32,
    logfile: Option<PathBuf>,
    tx: Sender<ResultData>,
    rx: Receiver<ResultData>,
    worker: Option<Sender<Request>>,
    bounds: RECT,
}
fn command(arg: &str) -> Command {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.arg(arg).creation_flags(0x08000000);
    cmd
}
// A device driver may stall in a synchronous HID feature request. Only our own
// short-lived reader is subject to the deadline, never the shell or the UI.
fn isolated() -> Option<Value> {
    let mut p = command("--poll").stdout(Stdio::piped()).spawn().ok()?;
    let start = Instant::now();
    loop {
        if let Ok(Some(_)) = p.try_wait() {
            let out = p.wait_with_output().ok()?;
            return serde_json::from_slice(&out.stdout).ok();
        }
        if start.elapsed().as_secs() >= 9 {
            let _ = p.kill();
            let _ = p.wait();
            return None;
        }
        thread::sleep(Duration::from_millis(80));
    }
}
fn post(hwnd: usize, tx: &Sender<ResultData>, v: ResultData) {
    if tx.send(v).is_ok() {
        unsafe {
            PostMessageW(hwnd as HWND, READY, 0, 0);
        }
    }
}
fn worker(hwnd: usize, tx: Sender<ResultData>) -> Sender<Request> {
    let (send, rx) = channel::<Request>();
    thread::spawn(move || {
        let mut sam = None;
        let mut last = Instant::now();
        while let Ok((epoch, cfg, nv)) = rx.recv() {
            if sam.is_none() || last.elapsed().as_secs() > 40 {
                sam = Some(Sensors::new());
                thread::sleep(Duration::from_millis(600))
            }
            let s = sam.as_mut().unwrap().read(&cfg, nv);
            last = Instant::now();
            post(hwnd, &tx, ResultData::Sensors(epoch, s));
        }
    });
    send
}
fn mouse_input() -> u32 {
    unsafe {
        let mut l: LASTINPUTINFO = zeroed();
        l.cbSize = size_of_val(&l) as _;
        GetLastInputInfo(&mut l);
        l.dwTime
    }
}
fn message(hwnd: HWND, s: &str) {
    unsafe {
        MessageBoxW(
            hwnd,
            wide(s).as_ptr(),
            wide("电量与硬件监测 · Rust 2.0").as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}
unsafe fn menu(hwnd: HWND, items: &[&str]) -> Option<usize> {
    let m = CreatePopupMenu();
    for (i, v) in items.iter().enumerate() {
        AppendMenuW(m, MF_STRING, i + 1, wide(v).as_ptr());
    }
    let mut p = zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let id = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(m);
    (id as usize).checked_sub(1)
}
fn save_path(hwnd: HWND, name: &str) -> Option<PathBuf> {
    unsafe {
        let mut path = [0u16; 2048];
        put(
            &mut path,
            &format!("{}_{}.csv", name, now().replace([' ', ':'], "-")),
        );
        let mut dlg: OPENFILENAMEW = zeroed();
        dlg.lStructSize = size_of_val(&dlg) as _;
        dlg.hwndOwner = hwnd;
        let filter = wide("CSV 文件\0*.csv\0");
        let suffix = wide("csv");
        dlg.lpstrDefExt = suffix.as_ptr();
        dlg.lpstrFilter = filter.as_ptr();
        dlg.lpstrFile = path.as_mut_ptr();
        dlg.nMaxFile = path.len() as _;
        dlg.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetSaveFileNameW(&mut dlg) == 0 {
            None
        } else {
            Some(decode(&path).into())
        }
    }
}
unsafe fn workarea() -> RECT {
    let mut rc = zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut rc as *mut RECT).cast(), 0);
    rc
}
impl App {
    unsafe fn new(hwnd: HWND, monitor: bool, scale: f32) -> Self {
        let cfg = config();
        let (tx, rx) = channel();
        let seconds = cfg["sensor_secs"].as_u64().unwrap_or(2).clamp(1, 10) as u32;
        Self {
            hover: None,
            settings: std::env::args().any(|x| x == "--settings"),
            cfg,
            devices: json!([{}, {}, {}]),
            pc: Default::default(),
            status: String::new(),
            light: light(false),
            startup: startup(None),
            pending: false,
            compact: false,
            ss: Default::default(),
            scroll: 0,
            group: 0,
            key: "battery".into(),
            span: 60,
            seconds,
            nv: false,
            paused: false,
            search: String::new(),
            typing: false,
            sensor_icon: false,
            overlay: 0,
            field: 0,
            inputs: Default::default(),
            above: true,
            invalid: false,
            replace: true,
            monitor,
            hwnd,
            hits: vec![],
            taskbar: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            scale,
            queued: false,
            epoch: 0,
            last: [None; 3],
            low: [false; 3],
            watch: 0,
            logfile: None,
            worker: monitor.then(|| worker(hwnd as usize, tx.clone())),
            tx,
            rx,
            bounds: zeroed(),
        }
    }
    pub fn interval(&self) -> u32 {
        self.cfg["interval"].as_u64().unwrap_or(60).clamp(30, 1800) as u32
    }
    fn commit(&mut self, keys: &[&str]) {
        let mut c = config();
        for k in keys {
            c[*k] = self.cfg[*k].clone()
        }
        if let Err(e) = save(&c) {
            self.status = format!("设置保存失败  {e}");
        } else {
            self.cfg = c
        }
    }
    unsafe fn timer(&self) {
        let slow = self.monitor
            && IsIconic(self.hwnd) != 0
            && !self.sensor_icon
            && self.ss.log.is_none()
            && !self.ss.stats.values().any(|s| s.limit.is_some());
        SetTimer(
            self.hwnd,
            1,
            if slow {
                10000
            } else if self.monitor {
                self.seconds * 1000
            } else {
                self.interval() * 1000
            },
            None,
        );
    }
    fn request(&mut self) {
        if self.paused {
            return;
        }
        if self.pending {
            self.queued = true;
            return;
        }
        self.pending = true;
        if let Some(w) = &self.worker {
            let _ = w.send((self.epoch, self.cfg.clone(), self.nv));
        } else {
            let hwnd = self.hwnd as usize;
            let tx = self.tx.clone();
            thread::spawn(move || {
                post(
                    hwnd,
                    &tx,
                    ResultData::Hid(isolated().unwrap_or(Value::Null)),
                )
            });
        }
    }
    unsafe fn complete(&mut self) {
        while let Ok(result) = self.rx.try_recv() {
            self.pending = false;
            match result {
                ResultData::Hid(mut v) => {
                    let ok = v.as_array().is_some_and(|x| x.len() == 3);
                    if !ok {
                        v = json!([{"msg":"读取超时"},{"msg":"读取超时"},{"msg":"读取超时"}]);
                        SetTimer(self.hwnd, 3, 15000, None);
                    }
                    let mut alarm = String::new();
                    for i in 0..3 {
                        if let Some(n) = level(&v[i]) {
                            self.last[i] = Some(Instant::now());
                            let lim = self.cfg["low_alert"].as_u64().unwrap_or(20);
                            let low = lim > 0 && n <= lim && v[i]["charging"] != true;
                            if low && !self.low[i] {
                                alarm = format!("{}  电量 {}%", NAMES[i], n)
                            }
                            self.low[i] = low;
                        } else if (v[i]["sleep"] == true || !ok)
                            && self.last[i].is_some_and(|t| t.elapsed().as_secs() < 1800)
                        {
                            v[i]["level"] = self.devices[i]["level"].clone();
                            v[i]["cached"] = json!(true);
                            v[i]["msg"] = json!("上次读数 · 等待唤醒");
                        }
                    }
                    if v[0]["sleep"] == true {
                        self.watch = mouse_input();
                        SetTimer(self.hwnd, 5, 2500, None);
                    } else {
                        KillTimer(self.hwnd, 5);
                    }
                    self.devices = v;
                    self.status = if ok {
                        format!("上次更新  {}", &now()[11..])
                    } else {
                        "读取超时，将自动重试".into()
                    };
                    self.icons(&alarm);
                }
                ResultData::Sensors(epoch, s) => {
                    if self.epoch == epoch && !self.paused {
                        if let Err(err) = self.ss.push(s) {
                            self.status = format!("记录中断  {err}");
                            self.ss.log = None;
                            self.logfile = None
                        }
                        if !self.ss.alarm.is_empty() {
                            MessageBeep(MB_ICONEXCLAMATION);
                            self.status = self.ss.alarm.clone()
                        }
                        if self.ss.samples == 1 {
                            self.ensure_selected()
                        }
                        if self.sensor_icon {
                            self.live_icon()
                        }
                    }
                }
            }
            if self.queued {
                self.queued = false;
                self.request()
            }
            self.redraw();
        }
    }
    unsafe fn redraw(&self) {
        if IsWindowVisible(self.hwnd) != 0 {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    unsafe fn icons(&self, alarm: &str) {
        let mut errors = false;
        let single = self.cfg["tray_mode"] != "all";
        let chosen = pick(&self.cfg, &self.devices);
        let mut tip = String::new();
        for i in 0..3 {
            if !enabled(&self.cfg, i) {
                continue;
            }
            let v = &self.devices[i];
            let note = if v["cached"] == true {
                " 上次"
            } else if v["charging"] == true {
                " 充电中"
            } else {
                ""
            };
            tip += &format!("{}  {}{}\n", NAMES[i], display(v), note);
        }
        tip += &format!("Rust 2.0   ·   {}", &now()[11..]);
        for i in 0..3 {
            let id = i as u32 + 1;
            let v = &self.devices[i];
            let show = if single {
                i == 0
            } else {
                (enabled(&self.cfg, i) && (self.cfg["hide_offline"] != true || level(v).is_some()))
                    || i == chosen
            };
            if !show {
                notify(self.hwnd, id, null_mut(), "", "");
                continue;
            }
            let d = if single { chosen } else { i };
            let r = &self.devices[d];
            let n = level(r);
            let num = n.map(|x| x.to_string()).unwrap_or("–".into());
            let icon = glyph(
                d,
                &num,
                n,
                r["charging"] == true,
                self.cfg["style"].as_str().unwrap_or("dev_pct"),
            );
            if !notify(
                self.hwnd,
                id,
                icon,
                &tip,
                if d == chosen { alarm } else { "" },
            ) {
                errors = true
            }
        }
        if errors {
            SetTimer(self.hwnd, 4, 5000, None);
        } else {
            KillTimer(self.hwnd, 4);
        }
    }
    unsafe fn live_icon(&self) {
        let Some(r) = self.ss.catalog.iter().find(|r| r.key == self.key) else {
            return;
        };
        let num = self
            .ss
            .sample
            .get(&self.key)
            .map(|v| {
                if v.abs() < 1000. {
                    format!("{v:.0}")
                } else {
                    "…".into()
                }
            })
            .unwrap_or("–".into());
        let tip = format!(
            "{}   {}   ·   {}",
            r.name,
            self.ss.sample.fmt(&self.key),
            if self.paused { "暂停" } else { "实时" }
        );
        notify(
            self.hwnd,
            80,
            glyph(0, &num, None, false, "pct_only"),
            &tip,
            &self.ss.alarm,
        );
    }
    unsafe fn show(&mut self) {
        if self.monitor {
            if IsIconic(self.hwnd) != 0 {
                ShowWindow(self.hwnd, SW_RESTORE);
            } else {
                ShowWindow(self.hwnd, SW_SHOW);
            }
            SetForegroundWindow(self.hwnd);
            return;
        }
        self.pc = Sample::default();
        battery(&mut self.pc);
        self.startup = startup(None);
        let r = workarea();
        let (w, h) = ((408. * self.scale) as i32, (627. * self.scale) as i32);
        if self.settings {
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            };
            AdjustWindowRect(&mut rc, WS_CAPTION | WS_SYSMENU, 0);
            SetWindowPos(
                self.hwnd,
                HWND_TOP,
                (r.right + r.left - w) / 2,
                (r.bottom + r.top - h) / 2 - 18,
                rc.right - rc.left,
                rc.bottom - rc.top,
                SWP_SHOWWINDOW,
            );
        } else {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                r.right - w - 14,
                r.bottom - h - 14,
                w,
                h,
                SWP_SHOWWINDOW,
            );
        }
        SetForegroundWindow(self.hwnd);
        SetTimer(self.hwnd, 7, 3000, None);
        self.redraw();
    }
    unsafe fn hide(&self) {
        ShowWindow(self.hwnd, SW_HIDE);
        KillTimer(self.hwnd, 7);
    }
    unsafe fn device_action(&mut self, id: u32) {
        match id {
            1 => self.request(),
            2 => self.hide(),
            3 => {
                AllowSetForegroundWindow(u32::MAX);
                if command("--monitor").spawn().is_ok() {
                    self.hide()
                }
            }
            5 => {
                if let Some(i) = menu(
                    self.hwnd,
                    &[
                        "30 秒",
                        "1 分钟",
                        "2 分钟",
                        "5 分钟",
                        "10 分钟",
                        "15 分钟",
                        "30 分钟",
                    ],
                ) {
                    self.cfg["interval"] = json!(INTERVALS[i]);
                    self.commit(&["interval"]);
                    self.timer()
                }
            }
            6 => {
                if !self.startup&&MessageBoxW(self.hwnd,wide("是否为 Rust 版开启自启？若 Python 版已自启，请先在旧版关闭，避免重复图标。").as_ptr(),wide("Rust 版开机自启").as_ptr(),MB_YESNO|MB_ICONQUESTION)!=IDYES{return}
                self.startup = startup(Some(!self.startup))
            }
            7 => {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            }
            8 => {
                let mut txt = scan();
                if txt.is_empty() {
                    txt = "未检测到支持的 HID 接口".into()
                }
                for i in 0..3 {
                    txt += &format!(
                        "\n{}  {}   {}",
                        NAMES[i],
                        display(&self.devices[i]),
                        self.devices[i]["msg"].as_str().unwrap_or("等待中")
                    )
                }
                txt += "\n\n点击设备卡片可启用或停用。雷蛇标定沿用 config.json。";
                message(self.hwnd, &txt);
            }
            20..=22 => {
                let i = (id - 20) as usize;
                if menu(
                    self.hwnd,
                    &[
                        if enabled(&self.cfg, i) {
                            "停用此设备"
                        } else {
                            "启用此设备"
                        },
                        "取消",
                    ],
                ) == Some(0)
                {
                    if enabled(&self.cfg, i)
                        && (0..3).filter(|&j| enabled(&self.cfg, j)).count() == 1
                    {
                        self.status = "至少保留一个启用的设备".into();
                        return;
                    }
                    self.cfg["enabled"][IDS[i]] = json!(!enabled(&self.cfg, i));
                    self.commit(&["enabled"]);
                    self.request();
                }
            }
            30..=32 => {
                self.cfg["tray_mode"] = json!(MODES[id as usize - 30]);
                self.commit(&["tray_mode"]);
                self.icons("")
            }
            40..=43 => {
                self.cfg["style"] = json!(STYLES[id as usize - 40]);
                self.commit(&["style"]);
                self.icons("")
            }
            _ => (),
        }
    }
    fn ensure_selected(&mut self) {
        let list = visible(self);
        if !list.iter().any(|&i| self.ss.catalog[i].key == self.key) {
            if let Some(&i) = list.first() {
                self.key = self.ss.catalog[i].key.clone();
            }
        }
    }
    fn change_group(&mut self, g: usize) {
        self.group = g;
        self.scroll = 0;
        self.search.clear();
        self.ensure_selected()
    }
    unsafe fn compact(&mut self) {
        if !self.compact {
            if self.ss.catalog.is_empty() {
                return;
            }
            self.compact = true;
            GetWindowRect(self.hwnd, &mut self.bounds);
            SetWindowLongPtrW(
                self.hwnd,
                GWL_STYLE,
                (WS_VISIBLE | WS_POPUP | WS_BORDER) as isize,
            );
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                self.bounds.left,
                self.bounds.top,
                (278. * self.scale) as i32,
                (76. * self.scale) as i32,
                SWP_FRAMECHANGED,
            );
        } else {
            self.compact = false;
            let r = self.bounds;
            SetWindowLongPtrW(
                self.hwnd,
                GWL_STYLE,
                (WS_VISIBLE | WS_OVERLAPPEDWINDOW) as isize,
            );
            SetWindowPos(
                self.hwnd,
                HWND_NOTOPMOST,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_FRAMECHANGED,
            );
        }
    }
    fn set_model(&mut self, v: [f64; 4]) {
        self.inputs = v.map(|x| x.to_string());
        self.field = 0;
        self.replace = true;
    }
    fn apply(&mut self) {
        let values = self
            .inputs
            .clone()
            .map(|x| x.parse::<f64>().unwrap_or(f64::NAN));
        if self.overlay == 2 {
            let [lo, hi, e, f] = values;
            if !(lo >= 0. && lo <= hi && hi <= 1000. && e > 0. && e <= f && f <= 100.) {
                self.invalid = true;
                return;
            }
            let keys = ["other_min", "other_max", "eff_min", "eff_max"];
            for (k, v) in keys.into_iter().zip(values) {
                self.cfg[k] = json!(v)
            }
            self.commit(&keys);
            self.ss.reset_model();
            self.epoch += 1;
            self.request();
            self.key = "low".into();
            self.change_group(2);
        } else if self.overlay == 3 {
            if !values[0].is_finite() {
                self.invalid = true;
                return;
            }
            if let Some(s) = self.ss.stats.get_mut(&self.key) {
                s.limit = Some((self.above, values[0]));
                s.alarming = false;
            }
        }
        self.overlay = 0;
    }
    unsafe fn monitor_action(&mut self, id: u32) {
        self.status.clear();
        self.typing = id == 110;
        match id {
            100 if self.ss.log.is_some() => {
                self.ss.log = None;
                self.logfile = None;
                self.status = "CSV 记录已保存".into()
            }
            100 | 101 => {
                if let Some(path) = save_path(
                    self.hwnd,
                    if id == 100 {
                        "传感器记录"
                    } else {
                        "硬件统计"
                    },
                ) {
                    if self.logfile.as_ref().is_some_and(|p| {
                        p.to_string_lossy()
                            .eq_ignore_ascii_case(&path.to_string_lossy())
                    }) {
                        self.status = "文件正在记录中，请选择其他文件".into();
                        return;
                    }
                    let res = if id == 100 {
                        self.ss.log(&path)
                    } else {
                        self.ss.export(&path)
                    };
                    if let Err(e) = res {
                        self.status = format!("写入失败  {e}")
                    } else if id == 100 {
                        self.logfile = Some(path)
                    } else {
                        self.status = "统计已导出".into()
                    }
                }
            }
            102 => {
                self.ss.reset();
                self.epoch += 1;
                self.request()
            }
            103 => {
                self.paused = !self.paused;
                self.epoch += 1;
                if !self.paused {
                    self.request()
                }
            }
            104 => self.overlay = 1,
            105 => {
                self.nv = !self.nv;
                self.paused = false;
                self.ss.reset_model();
                self.epoch += 1;
                self.request()
            }
            106 => {
                if let Some(i) = menu(
                    self.hwnd,
                    &["1 分钟", "3 分钟", "5 分钟", "15 分钟", "30 分钟"],
                ) {
                    self.span = [60, 180, 300, 900, 1800][i]
                }
            }
            107 => {
                if let Some(st) = self.ss.stats.get(&self.key) {
                    self.overlay = 3;
                    self.invalid = false;
                    self.field = 0;
                    self.replace = true;
                    let (a, v) = st
                        .limit
                        .unwrap_or((true, self.ss.sample.get(&self.key).unwrap_or(0.)));
                    self.above = a;
                    self.inputs[0] = format!("{v:.2}");
                }
            }
            108 => {
                self.sensor_icon = !self.sensor_icon;
                if !self.sensor_icon {
                    notify(self.hwnd, 80, null_mut(), "", "");
                }
            }
            109 => self.compact(),
            111 => {
                self.search.clear();
                self.scroll = 0;
                self.ensure_selected()
            }
            112 => {
                if let Some(i) = menu(self.hwnd, &["1 秒", "2 秒", "5 秒", "10 秒"]) {
                    self.seconds = [1, 2, 5, 10][i];
                    self.cfg["sensor_secs"] = json!(self.seconds);
                    self.commit(&["sensor_secs"]);
                    self.timer()
                }
            }
            115 => self.scroll = self.scroll.saturating_sub(6),
            116 => self.scroll += 6,
            120..=122 => {
                let (k, g) = [("battery", 1), ("package", 3), ("gpu", 4)][(id - 120) as usize];
                self.key = k.into();
                self.change_group(g)
            }
            123 => {
                self.invalid = false;
                self.overlay = 2;
                self.set_model(model(&self.cfg))
            }
            140..=149 => self.change_group((id - 140) as usize),
            200 => self.overlay = 0,
            201 => self.set_model([13., 24., 88., 94.]),
            202 => self.above = !self.above,
            203 => {
                if let Some(s) = self.ss.stats.get_mut(&self.key) {
                    s.limit = None;
                    s.alarming = false
                }
                self.overlay = 0
            }
            204 => self.apply(),
            210..=213 => {
                self.field = (id - 210) as usize;
                self.replace = true
            }
            1000.. => {
                if let Some(r) = self.ss.catalog.get(id as usize - 1000) {
                    self.key = r.key.clone()
                }
            }
            _ => (),
        }
        if self.sensor_icon {
            self.live_icon()
        }
    }
    unsafe fn character(&mut self, ch: char) {
        if !self.monitor {
            if ch == '\x1b' {
                self.hide()
            }
            return;
        }
        if ch == '\x1b' {
            if self.overlay > 0 {
                self.overlay = 0
            } else if self.compact {
                self.compact()
            } else {
                self.search.clear();
                self.typing = false;
                self.ensure_selected()
            }
        } else if self.overlay >= 2 {
            let s = &mut self.inputs[self.field];
            match ch {
                '\r' => self.apply(),
                '\t' => {
                    self.field = (self.field + 1) % if self.overlay == 2 { 4 } else { 1 };
                    self.replace = true
                }
                '\x08' => {
                    s.pop();
                    self.replace = false
                }
                '0'..='9' | '.' | '-' => {
                    if self.replace {
                        s.clear();
                        self.replace = false
                    }
                    if s.len() < 9 {
                        s.push(ch)
                    }
                }
                _ => (),
            }
        } else if self.overlay == 0 {
            if ch == '\x06' {
                self.typing = true
            } else if ch == '\x13' {
                self.monitor_action(101)
            } else if self.typing {
                if ch == '\x08' {
                    self.search.pop();
                } else if ch == '\r' {
                    self.typing = false
                } else if !ch.is_control() && self.search.len() < 48 {
                    self.search.push(ch)
                }
                self.scroll = 0;
                self.ensure_selected()
            }
        }
        self.redraw()
    }
    unsafe fn dispatch(&mut self, m: u32, w: usize, l: isize) -> Option<isize> {
        let h = self.hwnd;
        if m == self.taskbar && m != 0 {
            if !self.monitor {
                self.icons("")
            } else if self.sensor_icon {
                self.live_icon()
            }
            return Some(0);
        }
        match m {
            READY => self.complete(),
            OPEN => self.show(),
            CLOCK => {
                self.timer();
                if !self.monitor {
                    self.icons("")
                }
                self.request();
                if w == 1 {
                    self.show()
                }
            }
            WM_PAINT => {
                self.hits = paint(h, self.scale, self.light, |c| {
                    if self.monitor {
                        monitor(self, c)
                    } else {
                        flyout(self, c)
                    }
                });
            }
            WM_ERASEBKGND => return Some(1),
            WM_LBUTTONDOWN => {
                let x = l as i16 as i32;
                let y = (l >> 16) as i16 as i32;
                let id = self
                    .hits
                    .iter()
                    .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
                    .map(|i| i.1);
                if let Some(id) = id {
                    if self.monitor {
                        self.monitor_action(id)
                    } else {
                        self.device_action(id)
                    }
                } else if self.compact {
                    ReleaseCapture();
                    PostMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                }
                self.redraw();
            }
            WM_SIZE if self.monitor => {
                self.timer();
                if w == SIZE_RESTORED as usize && !self.pending {
                    self.request()
                }
                self.redraw();
                return None;
            }
            WM_MOUSEMOVE if self.monitor && !self.compact && self.overlay == 0 => {
                let mut rc = zeroed();
                GetClientRect(h, &mut rc);
                let x = (l as i16 as f32 / self.scale) as i32;
                let y = (l >> 16) as i32;
                let dy = ((rc.bottom - y) as f32 / self.scale) as i32;
                let hover = if (80..=166).contains(&dy)
                    && x >= 98
                    && x < (rc.right as f32 / self.scale) as i32 - 32
                {
                    Some(x)
                } else {
                    None
                };
                if self.hover != hover {
                    self.hover = hover;
                    self.redraw()
                }
            }
            WM_CHAR => {
                if let Some(ch) = char::from_u32(w as u32) {
                    self.character(ch)
                }
            }
            WM_MOUSEWHEEL if self.monitor && self.overlay == 0 => {
                let mut r = zeroed();
                GetClientRect(h, &mut r);
                let n = capacity((r.bottom as f32 / self.scale) as i32);
                let max = visible(self).len().saturating_sub(n);
                self.scroll = self.scroll.min(max);
                if (w >> 16) as i16 > 0 {
                    self.scroll = self.scroll.saturating_sub(3)
                } else {
                    self.scroll = (self.scroll + 3).min(max)
                }
                self.redraw();
            }
            WM_GETMINMAXINFO if self.monitor && !self.compact => {
                let mm = &mut *(l as *mut MINMAXINFO);
                mm.ptMinTrackSize = POINT {
                    x: (875. * self.scale) as i32,
                    y: (675. * self.scale) as i32,
                };
            }
            WM_TIMER => match w {
                1 => {
                    if !self.monitor || !self.pending {
                        self.request()
                    }
                }
                2 | 3 | 6 => {
                    KillTimer(h, w);
                    self.request()
                }
                4 => self.icons(""),
                5 => {
                    let m = mouse_input();
                    if m != self.watch {
                        self.watch = m;
                        KillTimer(h, 5);
                        SetTimer(h, 2, 1200, None);
                    }
                }
                7 => {
                    self.pc = Sample::default();
                    battery(&mut self.pc);
                    self.redraw()
                }
                10 => {
                    KillTimer(h, 10);
                    self.complete()
                }
                8 => {
                    KillTimer(h, 8);
                    if GetForegroundWindow() != h {
                        self.hide()
                    }
                }
                _ => (),
            },
            WM_ACTIVATE if !self.monitor && !self.settings && w & 65535 == 0 => {
                SetTimer(h, 8, 230, None);
            }
            WM_POWERBROADCAST if matches!(w, 6 | 7 | 18) => {
                self.epoch += 1;
                SetTimer(h, 2, 2000, None);
                if !self.monitor {
                    SetTimer(h, 3, 9000, None);
                    SetTimer(h, 6, 24000, None);
                }
                return Some(1);
            }
            WM_DEVICECHANGE if !self.monitor => {
                SetTimer(h, 2, 1300, None);
            }
            WM_THEMECHANGED | WM_SETTINGCHANGE | WM_DISPLAYCHANGE => {
                self.light = light(false);
                if !self.monitor {
                    self.icons("")
                }
                self.redraw()
            }
            WM_DPICHANGED => {
                self.scale = (w & 65535) as f32 / 96.;
                let rc = *(l as *const RECT);
                SetWindowPos(
                    h,
                    null_mut(),
                    rc.left,
                    rc.top,
                    rc.right - rc.left,
                    rc.bottom - rc.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                self.redraw()
            }
            TRAY => match l as u32 {
                WM_LBUTTONUP if !self.monitor => self.request(),
                WM_RBUTTONUP | WM_LBUTTONUP => {
                    if self.monitor && self.compact {
                        self.compact()
                    }
                    self.show()
                }
                _ => (),
            },
            WM_CLOSE => {
                for id in [1, 2, 3, 80] {
                    notify(h, id, null_mut(), "", "");
                }
                self.ss.log = None;
                PostQuitMessage(0)
            }
            _ => return None,
        }
        Some(0)
    }
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
unsafe extern "system" fn wndproc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    let result = APP.with(|app| {
        if let Ok(mut state) = app.try_borrow_mut() {
            state.as_mut().and_then(|a| a.dispatch(m, w, l))
        } else {
            if m == READY {
                SetTimer(h, 10, 120, None);
            }
            None
        }
    });
    result.unwrap_or_else(|| DefWindowProcW(h, m, w, l))
}
pub fn quit_tray() {
    unsafe {
        let h = FindWindowW(wide("RustWirelessBatteryTray2").as_ptr(), null());
        if !h.is_null() {
            PostMessageW(h, WM_CLOSE, 0, 0);
        }
    }
}
pub fn run(monitor: bool, panel: bool) {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let name = if monitor {
            "RustWirelessMonitor2"
        } else {
            "RustWirelessBatteryTray2"
        };
        let class = wide(name);
        let Some(_guard) = lock(&format!(r"Local\{name}"), 0) else {
            let h = FindWindowW(class.as_ptr(), null());
            if !h.is_null() {
                AllowSetForegroundWindow(u32::MAX);
                PostMessageW(h, OPEN, 0, 0);
            }
            return;
        };
        let instance = GetModuleHandleW(null());
        let ico = include_bytes!("../icon.ico");
        let offset = u32::from_le_bytes(ico[18..22].try_into().unwrap()) as usize;
        let data = &ico[offset..];
        let icon =
            CreateIconFromResourceEx(data.as_ptr(), data.len() as u32, 1, 0x30000, 32, 32, 0);
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = instance;
        wc.hIcon = icon;
        wc.style = CS_HREDRAW | CS_VREDRAW;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.lpszClassName = class.as_ptr();
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let r = workarea();
        let sw = r.right - r.left;
        let sh = r.bottom - r.top;
        let scale = (GetDpiForSystem() as f32 / 96.)
            .min(sh as f32 / if monitor { 690. } else { 652. })
            .min(sw as f32 / if monitor { 900. } else { 438. });
        let width = ((1070. * scale) as i32).min(sw - 20);
        let height = ((825. * scale) as i32).min(sh - 25);
        let title = if monitor {
            "硬件监测 · Rust 2.0"
        } else {
            "无线外设电量 · Rust 2.0"
        };
        let settings = std::env::args().any(|s| s == "--settings");
        let hwnd = CreateWindowExW(
            if monitor || settings {
                0
            } else {
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST
            },
            class.as_ptr(),
            wide(title).as_ptr(),
            if monitor {
                WS_OVERLAPPEDWINDOW
            } else if settings {
                WS_CAPTION | WS_SYSMENU
            } else {
                WS_POPUP
            },
            r.left + (sw - width) / 2,
            r.top + (sh - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let dark = (!light(false)) as u32;
        DwmSetWindowAttribute(hwnd, 20, (&dark as *const u32).cast(), 4);
        let corner = 2u32;
        DwmSetWindowAttribute(hwnd, 33, (&corner as *const u32).cast(), 4);
        APP.with(|a| *a.borrow_mut() = Some(App::new(hwnd, monitor, scale)));
        PostMessageW(hwnd, CLOCK, (panel || monitor) as usize, 0);
        let mut msg = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        APP.with(|a| {
            a.borrow_mut().take();
        });
        DestroyWindow(hwnd);
        UnregisterClassW(class.as_ptr(), instance);
        DestroyIcon(icon);
    }
}
