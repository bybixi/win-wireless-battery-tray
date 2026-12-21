use crate::platform::*;
use serde_json::{json, Value};
use std::{
    mem::*,
    ptr::*,
    thread::sleep,
    time::{Duration, Instant},
};
use windows_sys::{
    core::GUID,
    Win32::{
        Devices::{
            Bluetooth::*, DeviceAndDriverInstallation::*, HumanInterfaceDevice::*,
            Properties::DEVPROPKEY,
        },
        Foundation::*,
        Storage::FileSystem::*,
        System::{Threading::*, IO::*},
        UI::Input::XboxController::*,
    },
};
pub const NAMES: [&str; 3] = ["雷蛇毒蝰 V2 Pro", "漫步者 G3 无线耳机", "Xbox Elite 2 手柄"];
pub const IDS: [&str; 3] = ["mouse", "headset", "gamepad"];
delayed!("xinput1_4.dll",XInputGetBatteryInformation,(index:u32,kind:u8,data:*mut XINPUT_BATTERY_INFORMATION)->u32,1167);
delayed!("bluetoothapis.dll",BluetoothGATTGetCharacteristics,(h:HANDLE,s:*const BTH_LE_GATT_SERVICE,n:u16,a:*mut BTH_LE_GATT_CHARACTERISTIC,count:*mut u16,f:u32)->i32,-1);
delayed!("bluetoothapis.dll",BluetoothGATTGetCharacteristicValue,(h:HANDLE,s:*const BTH_LE_GATT_CHARACTERISTIC,n:u32,a:*mut BTH_LE_GATT_CHARACTERISTIC_VALUE,count:*mut u16,f:u32)->i32,-1);
pub fn enabled(c: &Value, i: usize) -> bool {
    c["enabled"][IDS[i]].as_bool() != Some(false)
}
pub fn level(v: &Value) -> Option<u64> {
    v["level"].as_u64().filter(|&x| x <= 100)
}
pub fn display(v: &Value) -> String {
    level(v)
        .map(|l| format!("{}{}%", if v["approx"] == true { "≈" } else { "" }, l))
        .unwrap_or_else(|| "—".into())
}
pub fn pick(c: &Value, dev: &Value) -> usize {
    (0..3)
        .filter(|&i| enabled(c, i))
        .min_by_key(|&i| {
            let v = &dev[i];
            let l = level(v).unwrap_or(101);
            let charging = v["charging"] == true;
            (
                l > 100,
                v["cached"] == true,
                !(c["tray_mode"] == "smart" && charging && l <= 80),
                l,
                charging,
                i,
            )
        })
        .unwrap_or(0)
}
fn reading(l: u8, ch: bool, msg: &str) -> Value {
    json!({"level":l,"charging":ch,"msg":msg})
}
fn state(msg: &str) -> Value {
    json!({"msg":msg})
}
fn num(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| u64::from_str_radix(v.as_str()?.trim_start_matches("0x"), 16).ok())
}
fn hex(c: &Value, k: &str, default: &[u8]) -> Vec<u8> {
    let v: Vec<u8> = c[k]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| u8::try_from(num(v)?).ok())
        .collect();
    if v.is_empty() || (k != "transaction_ids" && v.len() != 3) {
        default.into()
    } else {
        v
    }
}
struct Hid {
    path: String,
    pid: u16,
    cap: HIDP_CAPS,
}
fn hid_list() -> Vec<Hid> {
    unsafe {
        let mut id = zeroed();
        HidD_GetHidGuid(&mut id);
        let mut result = vec![];
        for p in interfaces(id) {
            let low = p.to_ascii_lowercase();
            if !low.contains("vid_1532") && !low.contains("vid_35bb") {
                continue;
            }
            let Some(f) = file(&p, 0, 0) else { continue };
            let mut attr: HIDD_ATTRIBUTES = zeroed();
            attr.Size = size_of_val(&attr) as _;
            if HidD_GetAttributes(f.0, &mut attr) == 0 || !matches!(attr.VendorID, 0x1532 | 0x35bb)
            {
                continue;
            }
            let mut pre = 0;
            let mut cap = zeroed();
            if HidD_GetPreparsedData(f.0, &mut pre) == 0 {
                continue;
            }
            let ok = HidP_GetCaps(pre, &mut cap) >= 0;
            HidD_FreePreparsedData(pre);
            if ok {
                result.push(Hid {
                    path: low,
                    pid: attr.ProductID,
                    cap,
                })
            }
        }
        result.sort_by_key(|h| (!matches!(h.pid, 0xa5 | 0xa21f), h.path.clone()));
        result
    }
}
fn packet(tid: u8, cmd: &[u8]) -> [u8; 91] {
    let mut r = [0; 91];
    r[2] = tid;
    r[6] = cmd[2];
    r[7] = cmd[0];
    r[8] = cmd[1];
    r[89] = r[3..89].iter().fold(0, |a, b| a ^ b);
    r
}
fn transact(h: HANDLE, tid: u8, cmd: &[u8]) -> Option<[u8; 91]> {
    unsafe {
        let mut out = packet(tid, cmd);
        if HidD_SetFeature(h, out.as_mut_ptr().cast(), 91) == 0 {
            return None;
        }
        for i in 0..12 {
            sleep(Duration::from_millis(if i == 0 { 25 } else { 40 }));
            let mut rb = [0u8; 91];
            if HidD_GetFeature(h, rb.as_mut_ptr().cast(), 91) == 0 {
                return None;
            }
            match rb[1] {
                0 | 1 => {}
                2 if rb[7..9] == cmd[..2] => return Some(rb),
                2 => {}
                _ => break,
            }
        }
        None
    }
}
fn mouse(c: &Value, devices: &[Hid]) -> Value {
    let tids = hex(c, "transaction_ids", &[31, 63, 255, 159]);
    let bat = hex(c, "battery_cmd", &[7, 128, 2]);
    let ch = hex(c, "charge_cmd", &[7, 132, 2]);
    let i = c["value_index"].as_u64().unwrap_or(9).min(89) as usize + 1;
    let scale = c["value_scale"].as_f64().unwrap_or(255.).max(1.);
    let Some(_guard) = lock(r"Local\RazerViperBatteryHID", 2400) else {
        return state("设备正忙");
    };
    let mut found = false;
    for d in devices.iter().filter(|d| {
        d.path.contains("vid_1532")
            && d.cap.FeatureReportByteLength >= 91
            && (matches!(d.pid, 0xa5 | 0xa6)
                || c["extra_pids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|v| num(v) == Some(d.pid as u64)))
    }) {
        found = true;
        let Some(h) =
            file(&d.path, GENERIC_READ | GENERIC_WRITE, 0).or_else(|| file(&d.path, 0, 0))
        else {
            continue;
        };
        for &tid in tids.iter().take(12) {
            if let Some(mut r) = transact(h.0, tid, &bat) {
                if r[i] == 0 {
                    sleep(Duration::from_millis(150));
                    r = transact(h.0, tid, &bat).unwrap_or(r)
                }
                let pct = (100. * r[i] as f64 / scale).round_ties_even().min(100.) as u8;
                let charge = transact(h.0, tid, &ch).is_some_and(|a| a[i] == 1);
                return reading(
                    pct,
                    charge,
                    if d.pid == 0xa5 {
                        "USB 有线"
                    } else {
                        "2.4G 接收器"
                    },
                );
            }
        }
    }
    if found {
        json!({"msg":"休眠或无响应","sleep":true})
    } else {
        state("未检测到接收器或数据线")
    }
}
fn parse_g3(b: &[u8], wired: bool) -> Option<Value> {
    if b.len() < 8 || b[1..3] != [0x35, 0xbb] || b[4] != 0 || b[3] < 4 {
        return None;
    }
    if !wired && b[5] != 1 {
        return Some(state("耳机未开机"));
    }
    let mut r = reading(
        b[6] % 101,
        b[7] % 3 == 1,
        if wired {
            "USB 有线"
        } else {
            "2.4G 接收器"
        },
    );
    if b.len() >= 11 && b[3] >= 7 {
        r["firmware"] = json!(format!("{}.{}.{}", b[8], b[9], b[10]))
    }
    Some(r)
}
// Each OVERLAPPED, buffer and handle stays live until completion, including cancellation.
unsafe fn finish(h: HANDLE, o: &OVERLAPPED, ms: u32) -> Option<usize> {
    let mut n = 0;
    if WaitForSingleObject(o.hEvent, ms) != 0 {
        CancelIoEx(h, o);
        GetOverlappedResult(h, o, &mut n, 1);
        return None;
    }
    if GetOverlappedResult(h, o, &mut n, 1) != 0 {
        Some(n as usize)
    } else {
        None
    }
}
fn g3(d: &Hid, wired: bool) -> Option<Value> {
    unsafe {
        let r = file(&d.path, GENERIC_READ, FILE_FLAG_OVERLAPPED)?;
        let w = file(&d.path, GENERIC_WRITE, FILE_FLAG_OVERLAPPED)?;
        let ev = Owned(CreateEventW(null(), 1, 0, null()));
        let ew = Owned(CreateEventW(null(), 1, 0, null()));
        if ev.0.is_null() || ew.0.is_null() {
            return None;
        }
        let mut buf = vec![0u8; d.cap.InputReportByteLength as usize];
        let mut cmd = vec![0u8; d.cap.OutputReportByteLength as usize];
        cmd[..4].copy_from_slice(&[if wired { 0xe0 } else { 0xd0 }, 0x35, 0xbb, 1]);
        let start = Instant::now();
        let mut sent = false;
        while start.elapsed().as_millis() < 1100 {
            let mut ro: OVERLAPPED = zeroed();
            ro.hEvent = ev.0;
            ResetEvent(ev.0);
            let mut n = 0;
            let pending = ReadFile(r.0, buf.as_mut_ptr(), buf.len() as u32, &mut n, &mut ro) == 0;
            if pending && GetLastError() != ERROR_IO_PENDING {
                return None;
            }
            if !sent {
                let mut wo: OVERLAPPED = zeroed();
                wo.hEvent = ew.0;
                let mut len = 0;
                if WriteFile(w.0, cmd.as_ptr(), cmd.len() as u32, &mut len, &mut wo) == 0
                    && GetLastError() == ERROR_IO_PENDING
                {
                    finish(w.0, &wo, 500);
                }
                sent = true;
            }
            let got = if pending {
                finish(r.0, &ro, 650)?
            } else {
                n as usize
            };
            if let Some(v) = parse_g3(buf.get(..got)?, wired) {
                return Some(v);
            }
        }
        None
    }
}
fn headset(devices: &[Hid]) -> Value {
    let Some(_guard) = lock(r"Local\HecateG3BatteryHID", 2400) else {
        return state("设备正忙");
    };
    let mut found = false;
    for d in devices {
        let wired = d.pid == 0xa21f && d.path.contains("mi_03&col02");
        if !d.path.contains("vid_35bb")
            || !(wired || d.pid == 0xa220 && d.path.contains("mi_03&col03"))
            || d.cap.InputReportByteLength < 64
            || d.cap.OutputReportByteLength < 64
        {
            continue;
        }
        found = true;
        if let Some(v) = g3(d, wired) {
            return v;
        }
    }
    state(if found {
        "耳机未连接或无响应"
    } else {
        "未检测到耳机接收器或数据线"
    })
}
fn prop(dev: u32, g: u128, pid: u32) -> Option<Vec<u8>> {
    unsafe {
        let key = DEVPROPKEY {
            fmtid: GUID::from_u128(g),
            pid,
        };
        let mut ty = 0;
        let mut n = 1024;
        let mut b = vec![0; 1024];
        if CM_Get_DevNode_PropertyW(dev, &key, &mut ty, b.as_mut_ptr(), &mut n, 0) != 0 {
            return None;
        }
        b.truncate(n as usize);
        Some(b)
    }
}
fn gatt(mac: &str) -> Option<u8> {
    unsafe {
        if mac.len() != 12 || !mac.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        for p in interfaces(GUID::from_u128(0x0000180f_0000_1000_8000_00805f9b34fb)) {
            if !p.to_ascii_lowercase().contains(mac) {
                continue;
            }
            let Some(h) = file(&p, GENERIC_READ, 0) else {
                continue;
            };
            let mut n = 0;
            BluetoothGATTGetCharacteristics(h.0, null(), 0, null_mut(), &mut n, 0);
            if n == 0 || n > 512 {
                continue;
            }
            let mut chars: Vec<BTH_LE_GATT_CHARACTERISTIC> = vec![zeroed(); n as usize];
            if BluetoothGATTGetCharacteristics(h.0, null(), n, chars.as_mut_ptr(), &mut n, 0) != 0 {
                continue;
            }
            for ch in chars.iter().take(n as usize) {
                if ch.CharacteristicUuid.IsShortUuid == 0
                    || ch.CharacteristicUuid.Value.ShortUuid != 0x2a19
                {
                    continue;
                }
                let mut size = 0;
                let mut buf = [0u32; 128];
                if BluetoothGATTGetCharacteristicValue(
                    h.0,
                    ch,
                    512,
                    buf.as_mut_ptr().cast(),
                    &mut size,
                    4,
                ) == 0
                    && buf[0] >= 1
                {
                    let v = buf[1] as u8;
                    if v <= 100 {
                        return Some(v);
                    }
                }
            }
        }
        None
    }
}
fn ble() -> Option<Value> {
    unsafe {
        let filter = wide("BTHLE");
        let mut n = 0;
        let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
        if CM_Get_Device_ID_List_SizeW(&mut n, filter.as_ptr(), flags) != 0 || n > 1_000_000 {
            return None;
        }
        let mut ids = vec![0; n as usize];
        if CM_Get_Device_ID_ListW(filter.as_ptr(), ids.as_mut_ptr(), n, flags) != 0 {
            return None;
        }
        for raw in ids.split(|v| *v == 0).filter(|v| !v.is_empty()) {
            let id = decode(raw).to_ascii_lowercase();
            let mut dev = 0;
            if CM_Locate_DevNodeW(&mut dev, wide(&id).as_ptr(), 0) != 0 {
                continue;
            }
            let Some(name) = prop(dev, 0xa45c254e_df1c_4efd_8020_67d146a850e0, 14)
                .or_else(|| prop(dev, 0xb725f130_47ef_101a_a5f1_02608c9eebac, 10))
            else {
                continue;
            };
            let name = decode(
                &name
                    .chunks_exact(2)
                    .map(|x| u16::from_le_bytes([x[0], x[1]]))
                    .collect::<Vec<_>>(),
            )
            .to_ascii_lowercase();
            if !name.contains("xbox") && !name.contains("elite") {
                continue;
            }
            if !prop(dev, 0x83da6326_97a6_4088_9453_a1923f573b29, 15)
                .is_some_and(|b| b.first().is_some_and(|v| *v != 0))
            {
                continue;
            }
            if let Some(v) = id
                .split("dev_")
                .nth(1)
                .and_then(|s| s.get(..12))
                .and_then(gatt)
            {
                return Some(reading(v, false, "蓝牙 LE · 实时"));
            }
            if let Some(v) = prop(dev, 0x104ea319_6ee2_4701_bd47_8ddbf425bbe5, 2)
                .and_then(|v| v.first().copied())
                .filter(|x| *x <= 100)
            {
                return Some(reading(v, false, "蓝牙 LE · 缓存"));
            }
        }
        None
    }
}
fn xbox() -> Value {
    unsafe {
        let mut rf = None;
        let mut unknown = false;
        for attempt in 0..2 {
            unknown = false;
            for i in 0..4 {
                let mut b = zeroed();
                if XInputGetBatteryInformation(i, 0, &mut b) != 0 {
                    continue;
                }
                match b.BatteryType {
                    1 => return state("USB 有线 · 电量未知"),
                    2 | 3 => {
                        if let Some(&pct) = [10, 25, 70, 100].get(b.BatteryLevel as usize) {
                            let mut v = reading(pct, false, "Xbox 适配器 · 四档估算");
                            v["approx"] = json!(true);
                            rf = Some(v)
                        }
                    }
                    _ => unknown = true,
                }
            }
            if attempt == 0 {
                if let Some(v) = ble() {
                    return v;
                }
            }
            if let Some(v) = rf {
                return v;
            }
            if !unknown {
                break;
            }
            sleep(Duration::from_millis(120))
        }
        state(if unknown {
            "连接中 · 电量未知"
        } else {
            "手柄未开机或未连接"
        })
    }
}
pub fn poll(c: &Value) -> Value {
    let list = hid_list();
    std::thread::scope(|s| {
        let a = s.spawn(|| {
            if enabled(c, 0) {
                mouse(c, &list)
            } else {
                Value::Null
            }
        });
        let b = s.spawn(|| {
            if enabled(c, 1) {
                headset(&list)
            } else {
                Value::Null
            }
        });
        let g = if enabled(c, 2) { xbox() } else { Value::Null };
        let mut v = json!([
            a.join().unwrap_or_default(),
            b.join().unwrap_or_default(),
            g
        ]);
        for i in 0..3 {
            if !enabled(c, i) {
                v[i] = state("已停用")
            }
        }
        v
    })
}
pub fn scan() -> String {
    hid_list()
        .iter()
        .map(|d| {
            format!(
                "PID {:04X}    IN {}    OUT {}    FEATURE {}",
                d.pid,
                d.cap.InputReportByteLength,
                d.cap.OutputReportByteLength,
                d.cap.FeatureReportByteLength
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn razer() {
        let b = packet(31, &[7, 128, 2]);
        assert_eq!(&b[..9], &[0, 0, 31, 0, 0, 0, 2, 7, 128]);
        assert_eq!(b[89], 133)
    }
    #[test]
    fn hecate() {
        let a = parse_g3(&[208, 53, 187, 4, 0, 1, 75, 1], false).unwrap();
        assert_eq!(level(&a), Some(75));
        assert_eq!(a["charging"], true);
        assert!(parse_g3(&[0; 8], true).is_none());
    }
    #[test]

    fn reconnect_priority() {
        let cfg = json!({"tray_mode":"smart"});
        let mut devices = json!([{"cached":true,"level":70},{},{}]);
        assert_eq!(pick(&cfg, &devices), 0);
        devices[1] = reading(77, false, "");
        assert_eq!(pick(&cfg, &devices), 1);
        devices[0] = reading(70, false, "");
        assert_eq!(pick(&cfg, &devices), 0);
    }
    #[test]
    fn offline_headset_does_not_report_stale_level() {
        let b = [208, 53, 187, 10, 0, 0, 77, 0];
        assert_eq!(level(&parse_g3(&b, false).unwrap()), None);
        assert_eq!(level(&parse_g3(&b, true).unwrap()), Some(77));
    }
    #[test]
    fn smart() {
        let mut c = json!({"tray_mode":"smart"});
        for n in [79, 80, 81] {
            let v = json!([reading(n, true, ""), reading(20, false, ""), null]);
            assert_eq!(pick(&c, &v), usize::from(n > 80));
        }
        c["tray_mode"] = json!("lowest");
        assert_eq!(
            pick(
                &c,
                &json!([reading(40, true, ""), reading(20, false, ""), null])
            ),
            1
        );
    }
}
