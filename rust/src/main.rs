#![windows_subsystem = "windows"]
#[macro_use]
mod lazy;
mod app;
mod art;
mod devices;
mod draw;
mod history;
mod platform;
mod sensors;
mod view;

use std::io::Write;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |x: &str| args.iter().any(|s| s == x);
    if flag("--quit") {
        app::quit_tray();
        return;
    }
    if flag("--poll") {
        let bytes = serde_json::to_vec(&devices::poll(&platform::config())).unwrap();
        let _ = std::io::stdout().write_all(&bytes);
        return;
    }
    if flag("--once") || flag("--scan") || flag("--sensors") || flag("--debug-ui") {
        let mut report = String::new();
        if flag("--sensors") {
            let mut s = sensors::Sensors::new();
            std::thread::sleep(std::time::Duration::from_millis(1000));
            let sample = s.read(&platform::config(), flag("--nvidia"));
            report += &sample.info.join("\n");
            report += &format!("\n{} 项读数与估算\n", sample.rows.len());
            for r in sample.rows {
                report += &format!(
                    "{}\t{}\t{}\n",
                    sensors::GROUPS[r.group],
                    r.name,
                    r.format(r.value)
                );
            }
        } else {
            if !flag("--once") {
                report += &devices::scan();
                report += "\n"
            }
            let v = devices::poll(&platform::config());
            for (i, name) in devices::NAMES.iter().enumerate() {
                report += &format!(
                    "{}   {}   {}\n",
                    name,
                    devices::display(&v[i]),
                    v[i]["msg"].as_str().unwrap_or("")
                )
            }
        }
        if flag("--debug-ui") {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                    std::ptr::null_mut(),
                    platform::wide(&report).as_ptr(),
                    platform::wide("Rust 2.0 · 设备诊断").as_ptr(),
                    0,
                );
            }
            return;
        }
        unsafe {
            windows_sys::Win32::System::Console::AttachConsole(u32::MAX);
        }
        let _ = std::io::stdout().write_all(report.as_bytes());
        return;
    }
    if flag("--install") || flag("--uninstall") {
        platform::startup(Some(flag("--install")));
        return;
    }
    app::run(flag("--monitor"), flag("--panel") || flag("--settings"))
}
