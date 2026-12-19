use serde_json::{json, Value};
use std::{fs, mem::*, path::PathBuf, ptr::*};
use windows_sys::{
    core::GUID,
    Win32::{
        Devices::DeviceAndDriverInstallation::*,
        Foundation::*,
        Storage::FileSystem::*,
        System::{Registry::*, SystemInformation::*, Threading::*},
    },
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn decode(s: &[u16]) -> String {
    String::from_utf16_lossy(s.split(|&v| v == 0).next().unwrap_or(&[]))
}
pub fn put(buf: &mut [u16], s: &str) {
    buf.fill(0);
    let n = buf.len() - 1;
    for (x, v) in buf[..n].iter_mut().zip(s.encode_utf16()) {
        *x = v
    }
}
pub fn home() -> PathBuf {
    std::env::current_exe().unwrap().parent().unwrap().into()
}
pub fn now() -> String {
    unsafe {
        let mut t = zeroed();
        GetLocalTime(&mut t);
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        )
    }
}
pub fn config() -> Value {
    let path = home().join("config.json");
    let mut cfg = fs::read_to_string(path)
        .ok()
        .and_then(|x| serde_json::from_str::<Value>(x.trim_start_matches('\u{feff}')).ok())
        .filter(|x| x.is_object())
        .unwrap_or(json!({}));
    let base = json!({"interval":60,"tray_mode":"smart","style":"dev_pct","enabled":{"mouse":true,"headset":true,"gamepad":true},"low_alert":20,"extra_pids":[],"transaction_ids":["1F","3F","FF","9F"],"battery_cmd":["07","80","02"],"charge_cmd":["07","84","02"],"value_index":9,"value_scale":255,"sensor_secs":2,"tray_sensor":"battery","other_min":13.0,"other_max":24.0,"eff_min":88.0,"eff_max":94.0});
    for (k, v) in base.as_object().unwrap() {
        if cfg[k].is_null() {
            cfg[k] = v.clone()
        }
    }
    cfg
}
pub fn save(cfg: &Value) -> std::io::Result<()> {
    let p = home().join("config.json");
    let t = home().join(format!("config-{}.tmp", std::process::id()));
    fs::write(&t, serde_json::to_vec_pretty(cfg)?)?;
    fs::rename(t, p)
}
pub fn reg(path: &str, name: &str) -> String {
    unsafe {
        let mut data = [0u16; 1024];
        let mut n = size_of_val(&data) as u32;
        if RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut n,
        ) == 0
        {
            decode(&data)
        } else {
            String::new()
        }
    }
}
pub fn light(taskbar: bool) -> bool {
    unsafe {
        let mut n = 4;
        let mut v = 0u32;
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide(if taskbar {
                "SystemUsesLightTheme"
            } else {
                "AppsUseLightTheme"
            })
            .as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut v as *mut u32).cast(),
            &mut n,
        );
        v != 0
    }
}
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub fn startup(change: Option<bool>) -> bool {
    unsafe {
        let mut key = null_mut();
        let access = KEY_QUERY_VALUE | if change.is_some() { KEY_SET_VALUE } else { 0 };
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), 0, access, &mut key) != 0 {
            return false;
        }
        let name = wide("WirelessBatteryTrayRust");
        let exe = wide(&format!(
            "\"{}\"",
            std::env::current_exe().unwrap().display()
        ));
        if let Some(on) = change {
            if on {
                RegSetValueExW(
                    key,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    exe.as_ptr().cast(),
                    (exe.len() * 2) as u32,
                );
            } else {
                RegDeleteValueW(key, name.as_ptr());
            }
        }
        let mut buf = [0u16; 2048];
        let mut size = size_of_val(&buf) as u32;
        let ok = RegQueryValueExW(
            key,
            name.as_ptr(),
            null(),
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        ) == 0
            && decode(&buf) == decode(&exe);
        RegCloseKey(key);
        ok
    }
}
pub struct Owned(pub HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub fn file(path: &str, access: u32, flags: u32) -> Option<Owned> {
    unsafe {
        let h = CreateFileW(
            wide(path).as_ptr(),
            access,
            3,
            null(),
            OPEN_EXISTING,
            flags,
            null_mut(),
        );
        if h == INVALID_HANDLE_VALUE || h.is_null() {
            None
        } else {
            Some(Owned(h))
        }
    }
}
pub struct Lock(pub Owned);
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0 .0);
        }
    }
}
pub fn lock(name: &str, ms: u32) -> Option<Lock> {
    unsafe {
        let h = CreateMutexW(null(), 0, wide(name).as_ptr());
        if h.is_null() {
            return None;
        }
        let h = Owned(h);
        match WaitForSingleObject(h.0, ms) {
            0 | 128 => Some(Lock(h)),
            _ => None,
        }
    }
}
pub fn interfaces(id: GUID) -> Vec<String> {
    unsafe {
        let mut n = 0;
        if CM_Get_Device_Interface_List_SizeW(&mut n, &id, null(), 0) != 0
            || n == 0
            || n > 4_000_000
        {
            return vec![];
        }
        let mut buf = vec![0u16; n as usize];
        if CM_Get_Device_Interface_ListW(&id, null(), buf.as_mut_ptr(), n, 0) != 0 {
            return vec![];
        }
        buf.split(|&x| x == 0)
            .filter(|v| !v.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}
