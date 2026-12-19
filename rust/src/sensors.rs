use crate::platform::*;
use serde_json::Value;
use std::{collections::HashMap, mem::*, ptr::*, time::Instant};
use windows_sys::{
    core::GUID,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::*, Performance::*, Power::*, SystemInformation::*, IO::*},
    },
};
delayed!("pdh.dll",PdhOpenQueryW,(data:*const u16,u:usize,p:*mut isize)->u32,1);
delayed!("pdh.dll",PdhAddEnglishCounterW,(h:isize,path:*const u16,u:usize,p:*mut isize)->u32,1);
delayed!("pdh.dll",PdhCollectQueryData,(h:isize)->u32,1);
delayed!("pdh.dll",PdhCloseQuery,(h:isize)->u32,1);
delayed!("pdh.dll",PdhGetFormattedCounterArrayW,(h:isize,format:u32,bytes:*mut u32,count:*mut u32,data:*mut PDH_FMT_COUNTERVALUE_ITEM_W)->u32,1);
pub const GROUPS: [&str; 10] = [
    "全部",
    "电池",
    "输入估算",
    "CPU",
    "显卡",
    "内存",
    "温度",
    "磁盘",
    "网络",
    "核心",
];
#[derive(Clone, Debug)]
pub struct Row {
    pub key: String,
    pub name: String,
    pub group: usize,
    pub unit: &'static str,
    pub value: f64,
}
impl Row {
    pub fn format(&self, v: f64) -> String {
        let n = match self.unit {
            "MHz" | "次" => 0,
            "%" | "°C" | "MiB" => 1,
            _ => 2,
        };
        format!("{v:.n$} {}", self.unit)
    }
}
#[derive(Default, Debug)]
pub struct Sample {
    pub rows: Vec<Row>,
    pub ac: Option<bool>,
    pub info: Vec<String>,
    pub nv_failed: bool,
}
impl Sample {
    pub fn add(&mut self, key: &str, name: &str, group: usize, unit: &'static str, value: f64) {
        if value.is_finite() {
            self.rows.push(Row {
                key: key.into(),
                name: name.into(),
                group,
                unit,
                value,
            })
        }
    }
    pub fn get(&self, k: &str) -> Option<f64> {
        self.rows.iter().find(|x| x.key == k).map(|r| r.value)
    }
    pub fn fmt(&self, k: &str) -> String {
        self.rows
            .iter()
            .find(|x| x.key == k)
            .map(|r| r.format(r.value))
            .unwrap_or("—".into())
    }
    pub fn estimate(&mut self, c: &Value, nv: bool) {
        let (Some(pkg), Some(bat), Some(gpu)) = (
            self.get("package"),
            self.get("battery"),
            if nv { self.get("nv_w") } else { Some(0.) },
        ) else {
            return;
        };
        if self.ac != Some(true) || bat < 0. || pkg <= 0. {
            return;
        }
        let [low, high, emin, emax] = model(c);
        let sum = pkg + bat + gpu;
        self.add("low", "输入功率估算下界", 2, "W", (sum + low) * 100. / emax);
        self.add(
            "high",
            "输入功率估算上界",
            2,
            "W",
            (sum + high) * 100. / emin,
        );
    }
}
pub fn model(c: &Value) -> [f64; 4] {
    let a = ["other_min", "other_max", "eff_min", "eff_max"].map(|k| c[k].as_f64().unwrap_or(-1.));
    if a[0] >= 0. && a[0] <= a[1] && a[1] <= 1000. && a[2] > 0. && a[2] <= a[3] && a[3] <= 100. {
        a
    } else {
        [13., 24., 88., 94.]
    }
}
fn ioctl(h: HANDLE, code: u32, request: &[u32], size: usize) -> Vec<u8> {
    unsafe {
        let mut buf = vec![0u8; size];
        let mut n = 0;
        if DeviceIoControl(
            h,
            code,
            request.as_ptr().cast(),
            size_of_val(request) as u32,
            buf.as_mut_ptr().cast(),
            size as u32,
            &mut n,
            null_mut(),
        ) == 0
        {
            return vec![];
        }
        buf.truncate(n as usize);
        buf
    }
}
fn word(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
fn battery_data(
    s: &mut Sample,
    flags: u32,
    full: u32,
    left: u32,
    rate: i32,
    mv: u32,
    design: u32,
    relative: bool,
) {
    s.ac = Some(flags & 1 != 0);
    if full > 0 && full != u32::MAX && left != u32::MAX {
        s.add(
            "level",
            "剩余电量",
            1,
            "%",
            (left as f64 * 100. / full as f64).min(100.),
        );
        if !relative {
            s.add("left", "剩余容量", 1, "Wh", left as f64 / 1000.);
            s.add("full", "满充容量", 1, "Wh", full as f64 / 1000.);
        }
        if design > 0 && design != u32::MAX {
            if !relative {
                s.add("design", "设计容量", 1, "Wh", design as f64 / 1000.)
            }
            s.add(
                "health",
                "电池健康度",
                1,
                "%",
                100. * full as f64 / design as f64,
            )
        }
    }
    if mv != u32::MAX && mv > 0 {
        s.add("voltage", "电池电压", 1, "V", mv as f64 / 1000.)
    }
    if relative || rate.unsigned_abs() > 2_000_000 || flags & 6 == 0 && rate != 0 {
        return;
    }
    let power = if flags & 2 != 0 { -rate.abs() } else { rate } as f64 / 1000.;
    s.add("battery", "电池充放电功率", 1, "W", power);
    if let Some(v) = s.get("voltage") {
        s.add("current", "电池电流", 1, "A", power / v)
    }
    if power < -0.5 {
        if let Some(left) = s.get("left") {
            s.add("remaining", "预计续航", 1, "分钟", -60. * left / power)
        }
    }
}
pub fn battery(s: &mut Sample) {
    let paths = interfaces(GUID::from_u128(0x72631e54_78a4_11d0_bcf7_00aa00b7b32a));
    if let [path] = paths.as_slice() {
        if let Some(f) = file(path, GENERIC_READ, 0) {
            let tag = ioctl(f.0, 0x294040, &[0], 4);
            if tag.len() == 4 && word(&tag, 0) > 0 {
                let t = word(&tag, 0);
                let info = ioctl(f.0, 0x294044, &[t, 0, 0], 4096);
                let status = ioctl(f.0, 0x29404c, &[t, 0, 0, 0, 0], 16);
                if info.len() >= 36 && status.len() == 16 && word(&info, 0) & 0x80000000 != 0 {
                    battery_data(
                        s,
                        word(&status, 0),
                        word(&info, 16),
                        word(&status, 4),
                        word(&status, 12) as i32,
                        word(&status, 8),
                        word(&info, 12),
                        word(&info, 0) & 0x40000000 != 0,
                    );
                    let cycles = word(&info, 32);
                    if cycles > 0 && cycles != u32::MAX {
                        s.add("cycles", "循环次数", 1, "次", cycles as f64)
                    }
                    return;
                }
            }
        }
    }
    unsafe {
        let mut b: SYSTEM_BATTERY_STATE = zeroed();
        if CallNtPowerInformation(
            5,
            null(),
            0,
            (&mut b as *mut SYSTEM_BATTERY_STATE).cast(),
            size_of_val(&b) as u32,
        ) == 0
        {
            s.ac = Some(b.AcOnLine != 0);
            if b.BatteryPresent != 0 {
                battery_data(
                    s,
                    b.AcOnLine as u32 + 2 * b.Discharging as u32 + 4 * b.Charging as u32,
                    b.MaxCapacity,
                    b.RemainingCapacity,
                    b.Rate as i32,
                    0,
                    0,
                    false,
                )
            }
        }
    }
}
fn memory(s: &mut Sample) {
    unsafe {
        let mut m: MEMORYSTATUSEX = zeroed();
        m.dwLength = size_of_val(&m) as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 {
            return;
        }
        let used = m.ullTotalPhys.saturating_sub(m.ullAvailPhys);
        s.add(
            "ram",
            "物理内存使用率",
            5,
            "%",
            used as f64 * 100. / m.ullTotalPhys as f64,
        );
        for (k, name, v) in [
            ("used", "已用内存", used),
            ("free", "可用内存", m.ullAvailPhys),
            ("physical", "物理内存总量", m.ullTotalPhys),
            (
                "commit",
                "已提交内存",
                m.ullTotalPageFile.saturating_sub(m.ullAvailPageFile),
            ),
        ] {
            s.add(k, name, 5, "GiB", v as f64 / 1073741824.);
        }
    }
}
fn inventory() -> Vec<String> {
    let bios = r"HARDWARE\DESCRIPTION\System\BIOS";
    let mut info = vec![
        reg(bios, "SystemProductName"),
        reg(
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "ProcessorNameString",
        ),
        format!(
            "主板  {}     BIOS  {}",
            reg(bios, "BaseBoardProduct"),
            reg(bios, "BIOSVersion")
        ),
    ];
    for i in 0..16 {
        let g = reg(
            &format!(
                r"SYSTEM\CurrentControlSet\Control\Class\{{4d36e968-e325-11ce-bfc1-08002be10318}}\{i:04}"
            ),
            "DriverDesc",
        );
        if !g.is_empty() && !g.to_lowercase().contains("virtual") && !info.contains(&g) {
            info.push(g)
        }
    }
    info
}
fn disks() -> Sample {
    let mut s = Sample::default();
    for i in 0..8 {
        let Some(h) = file(&format!(r"\\.\PhysicalDrive{i}"), 0, 0) else {
            continue;
        };
        let desc = ioctl(h.0, 0x2d1400, &[0, 0, 0], 4096);
        if desc.len() >= 20 {
            let j = word(&desc, 16) as usize;
            if j > 0 && j < desc.len() {
                s.info.push(format!(
                    "磁盘 {i}    {}",
                    String::from_utf8_lossy(
                        desc[j..].split(|&x| x == 0).next().unwrap_or_default()
                    )
                    .trim()
                ))
            }
        }
        let temp = ioctl(h.0, 0x2d1400, &[52, 0, 0], 4096);
        if temp.len() >= 28 && temp[12..14] != [0, 0] {
            let t = i16::from_le_bytes([temp[26], temp[27]]);
            if (-50..150).contains(&t) {
                s.add(
                    &format!("ssd{i}"),
                    &format!("磁盘 {i} 温度"),
                    6,
                    "°C",
                    t as f64,
                )
            }
        }
    }
    s
}
const PATHS: [(&str, &str); 14] = [
    ("energy", r"\Energy Meter(*)\Power"),
    ("cpu", r"\Processor(_Total)\% Processor Time"),
    ("cores", r"\Processor(*)\% Processor Time"),
    (
        "speed",
        r"\Processor Information(_Total)\Processor Frequency",
    ),
    (
        "perf",
        r"\Processor Information(_Total)\% Processor Performance",
    ),
    ("thermal", r"\Thermal Zone Information(*)\Temperature"),
    ("read", r"\PhysicalDisk(_Total)\Disk Read Bytes/sec"),
    ("write", r"\PhysicalDisk(_Total)\Disk Write Bytes/sec"),
    ("busy", r"\PhysicalDisk(_Total)\% Idle Time"),
    ("recv", r"\Network Interface(*)\Bytes Received/sec"),
    ("send", r"\Network Interface(*)\Bytes Sent/sec"),
    ("engine", r"\GPU Engine(*)\Utilization Percentage"),
    ("dedicated", r"\GPU Adapter Memory(*)\Dedicated Usage"),
    ("shared", r"\GPU Adapter Memory(*)\Shared Usage"),
];
struct Pdh {
    query: isize,
    counters: Vec<(&'static str, isize)>,
}
impl Drop for Pdh {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}
impl Pdh {
    fn new() -> Self {
        unsafe {
            let mut pd = Self {
                query: 0,
                counters: vec![],
            };
            if PdhOpenQueryW(null(), 0, &mut pd.query) == 0 {
                for (k, path) in PATHS {
                    let mut counter = 0;
                    if PdhAddEnglishCounterW(pd.query, wide(path).as_ptr(), 0, &mut counter) == 0 {
                        pd.counters.push((k, counter))
                    }
                }
                PdhCollectQueryData(pd.query);
            }
            pd
        }
    }
    fn values(h: isize) -> Vec<(String, f64)> {
        unsafe {
            let (mut size, mut count) = (0, 0);
            PdhGetFormattedCounterArrayW(h, 0x8200, &mut size, &mut count, null_mut());
            if size == 0 || size > 32_000_000 {
                return vec![];
            }
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let ptr = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(h, 0x8200, &mut size, &mut count, ptr) != 0
                || count as usize * size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() > buf.len() * 8
            {
                return vec![];
            }
            let mut rows = vec![];
            for item in std::slice::from_raw_parts(ptr, count as usize) {
                if item.FmtValue.CStatus > 1 || item.szName.is_null() {
                    continue;
                }
                let a = item.szName as usize;
                let b = ptr as usize;
                if a < b || a >= b + buf.len() * 8 || a % 2 != 0 {
                    continue;
                }
                let chars = std::slice::from_raw_parts(item.szName, (b + buf.len() * 8 - a) / 2);
                let value = item.FmtValue.Anonymous.doubleValue;
                if value.is_finite() {
                    rows.push((decode(chars), value))
                }
            }
            rows
        }
    }
    fn read(&self, s: &mut Sample) {
        if self.query == 0 || unsafe { PdhCollectQueryData(self.query) } != 0 {
            return;
        }
        for &(k, h) in &self.counters {
            let vals = Self::values(h);
            if vals.is_empty() {
                continue;
            }
            let first = vals[0].1;
            let total = vals.iter().map(|v| v.1).sum::<f64>() / 1048576.;
            match k {
                "energy" => {
                    let mut pkg = 0.;
                    for (name, mw) in vals {
                        if !(0.0..2_000_000.).contains(&mw) {
                            continue;
                        }
                        if name.starts_with("RAPL_Package") && name.ends_with("_PKG") {
                            pkg += mw / 1000.
                        }
                        if let Some(i) = name
                            .strip_prefix("RAPL_Package0_Core")
                            .and_then(|s| s.strip_suffix("_CORE"))
                        {
                            s.add(
                                &format!("w{i}"),
                                &format!("核心 {i} 功耗"),
                                9,
                                "W",
                                mw / 1000.,
                            )
                        }
                    }
                    if pkg > 0. {
                        s.add("package", "CPU 封装功耗", 3, "W", pkg)
                    }
                }
                "cpu" => s.add(k, "CPU 总使用率", 3, "%", first.clamp(0., 100.)),
                "cores" => {
                    for (name, v) in vals {
                        if let Ok(i) = name.parse::<u32>() {
                            s.add(
                                &format!("t{i}"),
                                &format!("逻辑处理器 {i} 使用率"),
                                9,
                                "%",
                                v.clamp(0., 100.),
                            )
                        }
                    }
                }
                "speed" => s.add(k, "系统报告频率", 3, "MHz", first),
                "perf" => {
                    if let Some(v) = s.get("speed") {
                        s.add("effective", "活动频率估算", 3, "MHz", v * first / 100.)
                    }
                }
                "thermal" => {
                    for (name, v) in vals {
                        if (220.0..440.0).contains(&v) {
                            s.add(
                                &format!("zone{name}"),
                                &format!("ACPI 热区 {name}"),
                                6,
                                "°C",
                                v - 273.15,
                            )
                        }
                    }
                }
                "read" => s.add(k, "磁盘读取", 7, "MiB/s", total),
                "write" => s.add(k, "磁盘写入", 7, "MiB/s", total),
                "busy" => s.add(k, "磁盘活动时间", 7, "%", (100. - first).clamp(0., 100.)),
                "recv" => s.add(k, "下载速度", 8, "MiB/s", total),
                "send" => s.add(k, "上传速度", 8, "MiB/s", total),
                "engine" => {
                    let mut engines = HashMap::new();
                    for (name, v) in &vals {
                        if let Some((_, id)) = name.split_once("_luid_") {
                            *engines.entry(id).or_insert(0.) += *v
                        }
                    }
                    if !engines.is_empty() {
                        s.add(
                            "gpu",
                            "最繁忙 GPU 引擎",
                            4,
                            "%",
                            engines.into_values().fold(0., f64::max).min(100.),
                        )
                    }
                }
                "dedicated" => s.add(k, "专用显存占用", 4, "MiB", total),
                "shared" => s.add(k, "共享显存占用", 4, "MiB", total),
                _ => (),
            }
        }
    }
}
// Resolve NVML only on request, from System32. No bundled display driver.
struct Nvidia {
    lib: HMODULE,
    dev: usize,
    initialized: bool,
}
impl Drop for Nvidia {
    fn drop(&mut self) {
        unsafe {
            if self.initialized {
                if let Some(f) = GetProcAddress(self.lib, c"nvmlShutdown".as_ptr().cast()) {
                    let shutdown: unsafe extern "C" fn() -> i32 = transmute(f);
                    shutdown();
                }
            }
            FreeLibrary(self.lib);
        }
    }
}
impl Nvidia {
    fn new() -> Option<Self> {
        unsafe {
            let lib = LoadLibraryExW(
                wide("nvml.dll").as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if lib.is_null() {
                return None;
            }
            let mut n = Self {
                lib,
                dev: 0,
                initialized: false,
            };
            let init: unsafe extern "C" fn() -> i32 =
                transmute(GetProcAddress(lib, c"nvmlInit_v2".as_ptr().cast())?);
            if init() != 0 {
                return None;
            }
            n.initialized = true;
            let dev: unsafe extern "C" fn(u32, *mut usize) -> i32 = transmute(GetProcAddress(
                lib,
                c"nvmlDeviceGetHandleByIndex_v2".as_ptr().cast(),
            )?);
            if dev(0, &mut n.dev) != 0 {
                return None;
            }
            Some(n)
        }
    }
    fn read(&self, s: &mut Sample) {
        unsafe {
            for (key, name, call, arg, unit) in [
                ("nv_w", "独显功耗", "PowerUsage", None, "W"),
                ("nv_temp", "独显温度", "Temperature", Some(0), "°C"),
                ("nv_freq", "独显核心频率", "ClockInfo", Some(0), "MHz"),
                ("nv_mem", "显存频率", "ClockInfo", Some(2), "MHz"),
                ("nv_fan", "独显风扇转速比", "FanSpeed", None, "%"),
                (
                    "nv_limit",
                    "独显功率限制",
                    "PowerManagementLimit",
                    None,
                    "W",
                ),
            ] {
                let Some(f) = GetProcAddress(self.lib, format!("nvmlDeviceGet{call}\0").as_ptr())
                else {
                    continue;
                };
                let mut v = 0u32;
                let rc = if let Some(a) = arg {
                    let f: unsafe extern "C" fn(usize, u32, *mut u32) -> i32 = transmute(f);
                    f(self.dev, a, &mut v)
                } else {
                    let f: unsafe extern "C" fn(usize, *mut u32) -> i32 = transmute(f);
                    f(self.dev, &mut v)
                };
                if rc == 0 && v != u32::MAX {
                    s.add(
                        key,
                        name,
                        4,
                        unit,
                        v as f64 / if unit == "W" { 1000. } else { 1. },
                    )
                }
            }
            if let Some(f) =
                GetProcAddress(self.lib, c"nvmlDeviceGetUtilizationRates".as_ptr().cast())
            {
                let get: unsafe extern "C" fn(usize, *mut u32) -> i32 = transmute(f);
                let mut v = [0u32; 2];
                if get(self.dev, v.as_mut_ptr()) == 0 {
                    s.add("nv_load", "独显使用率", 4, "%", v[0] as f64)
                }
            }
            if let Some(f) = GetProcAddress(self.lib, c"nvmlDeviceGetMemoryInfo".as_ptr().cast()) {
                let get: unsafe extern "C" fn(usize, *mut u64) -> i32 = transmute(f);
                let mut v = [0u64; 3];
                if get(self.dev, v.as_mut_ptr()) == 0 {
                    s.add("nv_used", "独显已用显存", 4, "MiB", v[2] as f64 / 1048576.);
                    s.add("nv_total", "独显显存总量", 4, "MiB", v[0] as f64 / 1048576.)
                }
            }
        }
    }
}
pub struct Sensors {
    pdh: Pdh,
    nv: Option<Nvidia>,
    disk: Sample,
    updated: Instant,
    info: Vec<String>,
}
impl Sensors {
    pub fn new() -> Self {
        Self {
            pdh: Pdh::new(),
            nv: None,
            disk: disks(),
            updated: Instant::now(),
            info: inventory(),
        }
    }
    pub fn read(&mut self, c: &Value, nv: bool) -> Sample {
        let mut s = Sample::default();
        battery(&mut s);
        self.pdh.read(&mut s);
        memory(&mut s);
        if self.updated.elapsed().as_secs() >= 10 {
            self.disk = disks();
            self.updated = Instant::now()
        }
        s.rows.extend_from_slice(&self.disk.rows);
        s.info = self.info.clone();
        s.info.extend_from_slice(&self.disk.info);
        if nv {
            if self.nv.is_none() {
                self.nv = Nvidia::new()
            }
            if let Some(n) = &self.nv {
                n.read(&mut s)
            }
            if s.get("nv_w").is_none() {
                s.nv_failed = true;
                self.nv = None;
            }
        } else {
            self.nv = None
        }
        s.estimate(c, nv);
        s.rows.sort_by_key(|r| {
            (
                r.group,
                if r.key == "battery" || r.key == "package" {
                    0
                } else {
                    1
                },
            )
        });
        s
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discharge() {
        let mut s = Sample::default();
        battery_data(&mut s, 2, 79000, 30000, -30000, 15000, 90000, false);
        assert_eq!(s.get("remaining"), Some(60.));
        assert_eq!(s.get("current"), Some(-2.));
        assert_eq!(s.get("battery"), Some(-30.));
    }
    #[test]
    fn relative() {
        let mut s = Sample::default();
        battery_data(&mut s, 5, 100, 50, 123, 16000, 0, true);
        assert_eq!(s.get("level"), Some(50.));
        assert!(s.get("battery").is_none());
    }
    #[test]
    fn estimate() {
        let mut s = Sample::default();
        battery_data(&mut s, 5, 80000, 30000, 10000, 15000, 90000, false);
        s.add("package", "", 3, "W", 27.);
        s.estimate(&Value::Null, true);
        assert_eq!(s.get("low"), None);
        s.estimate(&Value::Null, false);
        assert_eq!(s.get("low"), Some(5000. / 94.));
    }
}
