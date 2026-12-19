use crate::{app::*, devices::*, draw::*, sensors::*};

pub fn flyout(a: &App, c: &mut Canvas) {
    let t = c.theme;
    let w = c.w;
    c.text(18, 9, 220, 38, "无线设备电量", -18, t.text, 0);
    c.text(w - 182, 10, 82, 36, "Rust  2.0", 12, t.sub, RIGHT);
    c.text(w - 87, 10, 35, 36, "↻", 21, t.blue, CENTER);
    c.hit(w - 87, 10, 35, 36, 1);
    c.text(w - 47, 10, 35, 36, "×", 20, t.sub, CENTER);
    c.hit(w - 47, 10, 35, 36, 2);
    for i in 0..3 {
        let y = 54 + i as i32 * 87;
        let r = &a.devices[i];
        let v = level(r);
        let ch = r["charging"] == true;
        let col = if v.is_none() || r["cached"] == true {
            t.sub
        } else if ch {
            t.blue
        } else if v <= Some(20) {
            t.red
        } else if v <= Some(40) {
            t.amber
        } else {
            t.green
        };
        c.round(14, y, w - 28, 79, 10, t.card);
        c.round(24, y + 11, 44, 44, 8, t.bg);
        c.device(i, 26, y + 13, 40, col);
        c.text(80, y + 7, w - 183, 25, NAMES[i], -15, t.text, 0);
        let status = r["msg"].as_str().unwrap_or("正在检测…");
        c.text(
            80,
            y + 33,
            w - 165,
            21,
            &format!("{}{}", if ch { "充电中   ·   " } else { "" }, status),
            12,
            t.sub,
            0,
        );
        c.text(w - 111, y + 9, 81, 39, &display(r), -21, col, RIGHT);
        c.round(28, y + 63, w - 56, 5, 2, t.edge);
        if let Some(level) = v {
            if level > 0 {
                c.round(28, y + 63, (w - 56) * level as i32 / 100, 5, 2, col)
            }
        }
        c.hit(14, y, w - 28, 79, 20 + i as u32);
    }
    c.round(14, 316, w - 28, 56, 10, t.card);
    c.text(28, 324, 74, 39, "此电脑", -14, t.text, 0);
    c.text(
        90,
        324,
        w - 222,
        39,
        &format!(
            "{}   {}",
            a.pc.fmt("level"),
            match a.pc.get("battery") {
                Some(x) => format!("{x:+.1} W"),
                None => "".into(),
            }
        ),
        13,
        t.sub,
        0,
    );
    c.button(w - 121, 329, 94, "硬件监测  ›", 3, true);
    c.round(14, 382, w - 28, 166, 10, t.card);
    for (i, (label, values, current)) in [
        (
            "托盘显示",
            &["智能", "仅最低", "全部"][..],
            index(&MODES, a.cfg["tray_mode"].as_str()),
        ),
        (
            "图标样式",
            &["图标+%", "蓝牙条", "电池+%", "纯数字"][..],
            index(&STYLES, a.cfg["style"].as_str()),
        ),
    ]
    .iter()
    .enumerate()
    {
        let y = 388 + i as i32 * 40;
        c.text(27, y, 85, 30, label, 13, t.text, 0);
        let step = (w - 128) / values.len() as i32;
        for (j, v) in values.iter().enumerate() {
            let x = 104 + j as i32 * step;
            if j == *current {
                c.round(x, y, step - 2, 30, 6, t.tint)
            }
            c.text(
                x,
                y,
                step - 2,
                30,
                v,
                13,
                if j == *current { t.blue } else { t.sub },
                CENTER,
            );
            c.hit(x, y, step, 30, 30 + i as u32 * 10 + j as u32);
        }
        c.fill(28, y + 35, w - 56, 1, t.edge);
    }
    c.text(27, 468, 106, 30, "刷新间隔", 13, t.text, 0);
    c.text(
        w - 202,
        468,
        175,
        30,
        &format!("{} 秒    ▾", a.interval()),
        13,
        t.blue,
        RIGHT,
    );
    c.hit(22, 466, w - 44, 34, 5);
    c.fill(28, 503, w - 56, 1, t.edge);
    c.text(27, 508, 158, 32, "Rust 版开机自启", 13, t.text, 0);
    c.text(
        w - 127,
        508,
        47,
        32,
        if a.startup { "开" } else { "关" },
        13,
        t.sub,
        RIGHT,
    );
    c.round(
        w - 70,
        514,
        42,
        21,
        11,
        if a.startup { t.blue } else { t.edge },
    );
    c.round(w - if a.startup { 46 } else { 67 }, 517, 15, 15, 8, t.card);
    c.hit(24, 505, w - 50, 38, 6);
    c.button(14, 560, 87, "退出托盘", 7, false);
    c.button(109, 560, 86, "设备诊断", 8, false);
    c.button(
        w - 113,
        560,
        99,
        if a.pending {
            "刷新中…"
        } else {
            "立即刷新"
        },
        1,
        true,
    );
    c.text(20, 596, w - 40, 23, &a.status, 11, t.sub, 0)
}
fn index(values: &[&str], v: Option<&str>) -> usize {
    values.iter().position(|&s| Some(s) == v).unwrap_or(0)
}
pub fn visible(a: &App) -> Vec<usize> {
    let search = a.search.to_lowercase();
    a.ss.catalog
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            (a.group == 0 || a.group == r.group || a.group == 6 && r.unit == "°C")
                && (search.is_empty()
                    || format!("{}{}{}{}", r.key, r.name, GROUPS[r.group], r.unit)
                        .to_lowercase()
                        .contains(&search))
        })
        .map(|(i, _)| i)
        .collect()
}
fn source(r: &Row) -> &'static str {
    match r.key.as_str() {
        "health" => "满充容量 ÷ 设计容量",
        "battery" => "电池驱动   ·   正值充电，负值放电",
        "current" => "电池功率 ÷ 电池电压",
        "remaining" => "按当前放电功率估算",
        "package" => "Windows RAPL   ·   包含核心功耗",
        "effective" => "系统报告频率 × 处理器性能百分比",
        "speed" => "Windows 报告值，可能保持基准频率",
        "gpu" => "所有显卡中最繁忙的引擎",
        k if k.starts_with("nv_") => "NVIDIA NVML   ·   第一块独显",
        k if k.starts_with("ssd") => "存储温度传感器   ·   每 10 秒更新",
        _ => match r.group {
            1 => "Windows 电池驱动",
            2 => "模型估算   ·   无法判断 PD 档位",
            6 => "固件热区   ·   未标明对应部件",
            8 => "所有网卡合计",
            _ => "Windows 系统计数器",
        },
    }
}
pub fn monitor(a: &App, c: &mut Canvas) {
    let t = c.theme;
    let (w, h) = (c.w, c.h);
    let s = &a.ss.sample;
    if a.compact {
        if let Some(r) = a.ss.catalog.iter().find(|r| r.key == a.key) {
            c.text(14, 6, w - 104, 24, &r.name, -13, t.sub, 0);
            c.text(
                13,
                27,
                w - 92,
                40,
                &s.fmt(&r.key),
                -25,
                if a.ss.stats[&r.key].alarming {
                    t.red
                } else {
                    t.blue
                },
                0,
            );
        }
        c.button(w - 80, 20, 68, "展开", 109, false);
        return;
    }
    c.text(20, 11, 128, 40, "硬件监测", -22, t.text, 0);
    c.text(
        148,
        14,
        w - 638,
        34,
        s.info
            .first()
            .and_then(|m| m.split('_').next())
            .unwrap_or("正在读取硬件…"),
        13,
        t.sub,
        0,
    );
    let mut x = w - 18;
    for (id, label, b) in [
        (
            100,
            if a.ss.log.is_some() {
                "停止记录"
            } else {
                "记录 CSV"
            },
            94,
        ),
        (101, "导出统计", 86),
        (102, "重置", 62),
        (103, if a.paused { "继续" } else { "暂停" }, 62),
        (104, "硬件概览", 88),
    ] {
        x -= b;
        c.button(x, 16, b, label, id, id == 100);
        x -= 7;
    }
    let cell = (w - 30) / 4;
    for (i, (name, k, color)) in [
        ("电池充放电", "battery", t.blue),
        ("CPU 封装", "package", t.green),
        ("GPU 引擎", "gpu", t.purple),
        ("输入功率 · 估算   ›", "low", t.amber),
    ]
    .iter()
    .enumerate()
    {
        let x = 18 + cell * i as i32;
        c.round(x, 60, cell - 8, 92, 9, t.card);
        c.text(x + 14, 67, cell - 33, 24, name, -13, *color, 0);
        let val = match *k {
            "low" => match (s.get("low"), s.get("high")) {
                (Some(l), Some(h)) => format!("{l:.0}–{h:.0} W"),
                _ => "—".into(),
            },
            "battery" => s.get(k).map(|v| format!("{v:+.2} W")).unwrap_or("—".into()),
            _ => s.fmt(k),
        };
        c.text(x + 13, 90, cell - 26, 32, &val, -22, t.text, 0);
        let desc = match *k {
            "battery" => format!(
                "{}   ·   {}",
                match s.ac {
                    Some(true) => "已接电",
                    Some(false) => "电池供电",
                    None => "未检测",
                },
                s.fmt("level")
            ),
            "package" => format!("使用率   {}", s.fmt("cpu")),
            "gpu" => {
                if a.nv {
                    format!("独显   {}", s.fmt("nv_w"))
                } else {
                    format!("专用   {}", s.fmt("dedicated"))
                }
            }
            _ => match (
                a.ss.stats.get("low").and_then(|s| s.recent()),
                a.ss.stats.get("high").and_then(|s| s.recent()),
            ) {
                (Some((l, n)), Some((h, _))) if n > 0 => format!("近 {n} 秒均值  {l:.0}–{h:.0} W"),
                _ => "查看假设与限制".into(),
            },
        };
        c.text(x + 14, 122, cell - 32, 23, &desc, 12, t.sub, 0);
        c.hit(x, 60, cell - 8, 92, 120 + i as u32);
    }
    let mut x = 18;
    for (i, group) in GROUPS.iter().enumerate() {
        let b = if i == 2 { 83 } else { 55 };
        if a.group == i {
            c.round(x, 162, b, 30, 6, t.tint)
        }
        c.text(
            x,
            162,
            b,
            30,
            group,
            13,
            if a.group == i { t.blue } else { t.sub },
            CENTER,
        );
        c.hit(x, 162, b, 30, 140 + i as u32);
        x += 3 + b;
    }
    c.round(
        w - 202,
        162,
        182,
        30,
        5,
        if a.typing { t.tint } else { t.card },
    );
    c.text(
        w - 192,
        162,
        151,
        30,
        if a.search.is_empty() {
            if a.typing {
                "输入名称…"
            } else {
                "搜索    Ctrl + F"
            }
        } else {
            &a.search
        },
        13,
        t.sub,
        0,
    );
    c.hit(w - 202, 162, 151, 30, 110);
    c.text(w - 50, 162, 30, 30, "×", 16, t.sub, CENTER);
    c.hit(w - 50, 162, 30, 30, 111);
    let bottom = h - 212;
    let step = (w - 340) / 4;
    c.round(18, 201, w - 36, bottom - 201, 9, t.card);
    c.text(35, 202, 230, 34, "传感器", -13, t.sub, 0);
    for (i, label) in ["当前", "最低", "最高", "平均"].iter().enumerate() {
        c.text(
            306 + i as i32 * step,
            202,
            step,
            34,
            label,
            -13,
            t.sub,
            CENTER,
        )
    }
    c.fill(26, 235, w - 52, 1, t.edge);
    let keys = visible(a);
    let n = capacity(h);
    let top = a.scroll.min(keys.len().saturating_sub(n));
    if keys.is_empty() {
        c.text(
            28,
            240,
            w - 56,
            bottom - 240,
            if a.ss.samples == 0 {
                "正在读取传感器…"
            } else {
                "没有匹配的传感器"
            },
            14,
            t.sub,
            CENTER,
        )
    }
    for (j, &i) in keys.iter().skip(top).take(n).enumerate() {
        let y = 237 + j as i32 * 29;
        let r = &a.ss.catalog[i];
        let st = &a.ss.stats[&r.key];
        let sel = r.key == a.key;
        if sel {
            c.round(25, y, w - 56, 29, 4, t.tint)
        } else if j % 2 == 1 {
            c.fill(25, y, w - 56, 29, if a.light { 0xf8fafc } else { 0x272c34 })
        }
        let color = if st.alarming {
            t.amber
        } else if sel {
            t.blue
        } else {
            t.text
        };
        c.text(
            35,
            y,
            72,
            29,
            GROUPS[r.group],
            12,
            if sel { t.blue } else { t.sub },
            0,
        );
        c.text(
            110,
            y,
            195,
            29,
            &format!("{}{}", if st.limit.is_some() { "●  " } else { "" }, r.name),
            13,
            color,
            0,
        );
        for (q, v) in [s.get(&r.key), Some(st.min), Some(st.max), Some(st.avg)]
            .iter()
            .enumerate()
        {
            let label = if st.n == 0 {
                "—".into()
            } else {
                v.map(|v| r.format(v)).unwrap_or("—".into())
            };
            c.text(
                306 + q as i32 * step,
                y,
                step,
                29,
                &label,
                if q == 0 { -13 } else { 13 },
                color,
                CENTER,
            );
        }
        c.hit(26, y, w - 60, 29, 1000 + i as u32)
    }
    if keys.len() > n {
        let track = bottom - 244;
        let z = (track * n as i32 / keys.len() as i32).max(14);
        let y = 239 + (track - z) * top as i32 / (keys.len() - n) as i32;
        c.round(w - 27, y, 5, z, 2, t.sub);
        c.hit(w - 35, 237, 17, y - 237, 115);
        c.hit(w - 35, y + z, 17, bottom - y - z, 116)
    }
    let y = bottom + 9;
    c.round(18, y, w - 36, 151, 9, t.card);
    if let Some(r) = a.ss.catalog.iter().find(|r| r.key == a.key) {
        c.text(
            33,
            y + 4,
            213,
            34,
            &format!("{}   /   {}", r.name, r.unit),
            -14,
            t.text,
            0,
        );
        c.text(248, y + 4, w - 620, 34, source(r), 12, t.sub, 0);
        graph(a, c, r, y + 43);
    }
    c.button(
        w - 362,
        y + 6,
        72,
        "提醒",
        107,
        a.ss.stats.get(&a.key).is_some_and(|s| s.limit.is_some()),
    );
    c.button(w - 286, y + 6, 84, "置顶小窗", 109, false);
    c.button(w - 198, y + 6, 78, "托盘值", 108, a.sensor_icon);
    c.button(
        w - 116,
        y + 6,
        84,
        &format!("{} 分钟 ▾", a.span / 60),
        106,
        false,
    );
    let note = if !a.status.is_empty() {
        a.status.clone()
    } else {
        format!(
            "{}   {}   ·   {} 次采样   {}",
            if a.paused { "暂停中" } else { "监测中" },
            a.ss.stamp.get(11..).unwrap_or(""),
            a.ss.samples,
            if s.nv_failed {
                "独显功耗不可用"
            } else if a.ss.log.is_some() {
                "●  正在记录 CSV"
            } else {
                ""
            }
        )
    };
    c.text(
        21,
        h - 44,
        w - 427,
        35,
        &note,
        12,
        if a.status.is_empty() { t.sub } else { t.amber },
        0,
    );
    c.button(
        w - 402,
        h - 41,
        213,
        if a.nv {
            "✓  NVIDIA 详情已开启"
        } else {
            "NVIDIA 详情 · 可能唤醒独显"
        },
        105,
        a.nv,
    );
    c.button(
        w - 181,
        h - 41,
        161,
        &format!("采样间隔  {} 秒  ▾", a.seconds),
        112,
        false,
    );
    if a.overlay != 0 {
        dialog(a, c)
    }
}
pub fn capacity(height: i32) -> usize {
    ((height - 453) / 29).max(1) as usize
}
fn graph(a: &App, c: &Canvas, r: &Row, y: i32) {
    let t = c.theme;
    let st = &a.ss.stats[&r.key];
    let Some(&(end, _)) = st.history.back() else {
        return;
    };
    let w = c.w;
    let mut points = Vec::new();
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    for &(ts, v) in st.history.iter().rev() {
        let sec = end.duration_since(ts).as_secs_f64();
        if sec > a.span as f64 {
            break;
        }
        if let Some(z) = v {
            min = min.min(z);
            max = max.max(z)
        }
        points.push((sec, v))
    }
    if !min.is_finite() {
        return;
    }
    let pad = ((max - min) * 0.14).max(0.05);
    min -= pad;
    max += pad;
    for i in 0..3 {
        let yy = y + i * 37;
        c.line(98, yy, w - 38, yy, 1, t.edge);
        c.text(
            23,
            yy - 10,
            68,
            20,
            &format!("{:.2}", max - (max - min) * i as f64 / 2.),
            11,
            t.sub,
            RIGHT,
        )
    }
    let mut prev: Option<(i32, i32, f64)> = None;
    let mut best = None;
    let mut distance = 35;
    for (sec, v) in points {
        let Some(z) = v else {
            prev = None;
            continue;
        };
        let x = w - 38 - ((w - 136) as f64 * sec / a.span as f64) as i32;
        let yy = y + ((max - z) * 74. / (max - min)) as i32;
        if let Some((px, py, last)) = prev {
            if sec - last <= a.seconds as f64 * 2.6 {
                c.line(px, py, x, yy, 2, t.blue)
            }
        }
        if sec == 0. {
            c.round(x - 3, yy - 3, 6, 6, 3, t.blue)
        }
        if let Some(mx) = a.hover {
            if (mx - x).abs() < distance {
                distance = (mx - x).abs();
                best = Some((x, yy, sec, z))
            }
        }
        prev = Some((x, yy, sec))
    }
    if let Some((x, yy, sec, z)) = best {
        let left = (x + 9).min(w - 220);
        c.line(x, y, x, y + 74, 1, t.blue);
        c.round(x - 4, yy - 4, 8, 8, 4, t.blue);
        c.round(left, y + 2, 173, 27, 5, t.tint);
        c.text(
            left,
            y + 2,
            173,
            27,
            &format!("{sec:.0} 秒前   {}", r.format(z)),
            12,
            t.blue,
            CENTER,
        )
    }
    for i in 0..5 {
        let x = 98 + (w - 136) * i / 4;
        let left = (4 - i) * a.span / 4;
        let txt = if left == 0 {
            "现在".into()
        } else {
            format!("−{}:{:02}", left / 60, left % 60)
        };
        c.text(x - 26, y + 80, 52, 20, &txt, 11, t.sub, CENTER)
    }
}
fn dialog(a: &App, c: &mut Canvas) {
    let t = c.theme;
    let x = (c.w - 550) / 2;
    let y = (c.h - 364) / 2;
    c.round(x - 2, y - 2, 554, 368, 13, t.blue);
    c.round(x, y, 550, 364, 12, t.card);
    c.hits.clear();
    c.text(
        x + 25,
        y + 16,
        453,
        36,
        match a.overlay {
            1 => "硬件概览",
            2 => "输入功率估算",
            _ => "传感器提醒",
        },
        -20,
        t.text,
        0,
    );
    c.text(x + 496, y + 15, 40, 36, "×", 21, t.sub, CENTER);
    c.hit(x + 496, y + 15, 40, 36, 200);
    if a.overlay == 1 {
        for (i, line) in a.ss.sample.info.iter().take(9).enumerate() {
            c.text(x + 25, y + 58 + i as i32 * 27, 501, 27, line, 14, t.text, 0)
        }
        c.text(
            x + 25,
            y + 309,
            500,
            32,
            &format!(
                "Rust 2.0    ·    {} 项读数与估算    ·    可用总内存 {}",
                a.ss.catalog.len(),
                a.ss.sample.fmt("physical")
            ),
            13,
            t.blue,
            0,
        );
        return;
    }
    if a.overlay == 2 {
        for (i, line) in [
            "（CPU 封装 + 电池充电 + 单独读取的独显功耗 + 其他负载）÷ 效率",
            if a.nv {
                "独显单独计入。其他负载含屏幕、内存、硬盘、风扇等。"
            } else {
                "独显未单测，计入其他负载。高负载下可能明显低估。"
            },
            "仅在接电且未放电时估算。读数不同步可能导致结果超过额定值。",
            "这是模型估算，无法实测 USB-C 输入功率或判断 PD 档位。",
        ]
        .iter()
        .enumerate()
        {
            c.text(
                x + 24,
                y + 56 + i as i32 * 25,
                504,
                25,
                line,
                13,
                if i == 3 { t.amber } else { t.sub },
                0,
            )
        }
        for (i, label) in ["其他负载区间  (W)", "转换效率区间  (%)"]
            .iter()
            .enumerate()
        {
            let yy = y + 170 + i as i32 * 52;
            c.text(x + 25, yy, 181, 36, label, 14, t.text, 0);
            c.text(x + 323, yy, 44, 36, "至", 13, t.sub, CENTER);
            for j in 0..2 {
                let k = i * 2 + j;
                let xx = x + 209 + j as i32 * 160;
                c.round(xx, yy, 111, 36, 5, if k == a.field { t.tint } else { t.bg });
                c.text(xx, yy, 111, 36, &a.inputs[k], 15, t.text, CENTER);
                c.hit(xx, yy, 111, 36, 210 + k as u32)
            }
        }
        c.button(x + 25, y + 310, 95, "恢复默认", 201, false);
    } else {
        if let Some(r) = a.ss.catalog.iter().find(|r| r.key == a.key) {
            c.text(
                x + 25,
                y + 72,
                490,
                31,
                &format!("{}   ·   当前 {}", r.name, a.ss.sample.fmt(&a.key)),
                16,
                t.blue,
                0,
            )
        }
        c.button(
            x + 25,
            y + 127,
            142,
            if a.above {
                "达到或高于  ▾"
            } else {
                "达到或低于  ▾"
            },
            202,
            false,
        );
        c.round(x + 185, y + 127, 150, 32, 6, t.tint);
        c.text(x + 185, y + 127, 150, 32, &a.inputs[0], 16, t.text, CENTER);
        c.hit(x + 185, y + 127, 150, 32, 210);
        c.text(
            x + 25,
            y + 194,
            500,
            34,
            "首次进入提醒区间时响铃并高亮，恢复后可再次触发。",
            14,
            t.sub,
            0,
        );
        c.button(x + 25, y + 310, 95, "移除提醒", 203, false);
    }
    c.text(
        x + 25,
        y + 270,
        501,
        28,
        if a.invalid {
            "参数无效，请检查范围和上下限。"
        } else {
            "点击数值后直接输入，按 Tab 切换，Enter 确认，Esc 取消。"
        },
        12,
        if a.invalid { t.red } else { t.sub },
        0,
    );
    c.button(x + 410, y + 310, 115, "应用", 204, true);
}
