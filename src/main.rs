use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicI32, Ordering};

const SYSCTL_NAME: &[u8] = b"kern.unixnu_charger_diag\0";

pub const MODE_BATTERY: i32 = 0;
pub const MODE_BATTERY_LOW: i32 = 1;
pub const MODE_SLOW: i32 = 2;
pub const MODE_NORMAL_PD: i32 = 3;
pub const MODE_FAST_120: i32 = 4;

static LAST_LOGGED_MODE: AtomicI32 = AtomicI32::new(-1);

#[repr(C)]
pub struct ChargeSnapshot {
    pub pct: i32,
    pub mode: i32,
    pub charging: i32,
    pub status_line: [c_char; 256],
    pub battery_line: [c_char; 256],
    pub power_line: [c_char; 256],
    pub adapter_line: [c_char; 256],
    pub temp_line: [c_char; 256],
}

extern "C" {
    fn sysctlbyname(
        name: *const c_char,
        oldp: *mut c_void,
        oldlenp: *mut usize,
        newp: *const c_void,
        newlen: usize,
    ) -> c_int;

    fn cocoa_run_chargebar();
}

#[derive(Debug, Default)]
struct Diag {
    raw_ok: bool,
    mode: i32,
    pct: i32,
    bat_mv: f64,
    bat_ma: f64,
    bat_temp_c: f64,
    chg_on: bool,
    chg_mv: f64,
    chg_ma: f64,
    chg_w: f64,
    pd_watts: f64,
    pd_fast: i32,
    pumps_ok: bool,
    pumps_ok_str: String,
    bus_current_ma: Option<f64>,
    bus_voltage_mv: f64,
    therm_chg_c: Option<f64>,
    therm_usb_c: Option<f64>,
}

fn read_sysctl(buf: &mut [u8]) -> Option<usize> {
    let mut len = buf.len();
    let rc = unsafe {
        sysctlbyname(
            SYSCTL_NAME.as_ptr() as *const c_char,
            buf.as_mut_ptr() as *mut c_void,
            &mut len,
            std::ptr::null(),
            0,
        )
    };
    if rc != 0 || len == 0 {
        return None;
    }
    let mut end = len.min(buf.len());
    while end > 0 && buf[end - 1] == 0 {
        end -= 1;
    }
    Some(end)
}

fn parse_kv(s: &str) -> HashMap<&str, &str> {
    let mut map = HashMap::new();
    for tok in s.split_whitespace() {
        if let Some((k, v)) = tok.split_once('=') {
            map.insert(k, v);
        }
    }
    map
}

fn get_f64(map: &HashMap<&str, &str>, key: &str, default: f64) -> f64 {
    map.get(key)
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|n| n.is_finite())
        .unwrap_or(default)
}

fn get_i32(map: &HashMap<&str, &str>, key: &str, default: i32) -> i32 {
    map.get(key)
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(default)
}

fn parse_diag(raw: &str) -> Diag {
    let mut sections: HashMap<&str, HashMap<&str, &str>> = HashMap::new();
    for line in raw.lines() {
        if let Some((key, rest)) = line.split_once(':') {
            sections.insert(key.trim(), parse_kv(rest.trim()));
        }
    }

    let empty = HashMap::new();
    let bat = sections.get("battery").unwrap_or(&empty);
    let chg = sections.get("charger").unwrap_or(&empty);
    let pd = sections.get("charger-pd").unwrap_or(&empty);
    let pumps = sections.get("charger-pumps").unwrap_or(&empty);
    let therm = sections.get("charger-thermal").unwrap_or(&empty);

    if bat.is_empty() {
        return Diag::default();
    }

    let pct = get_f64(bat, "pct", 0.0).round().clamp(0.0, 100.0) as i32;
    let bat_mv = get_f64(bat, "mv", 0.0);
    let bat_ma = get_f64(bat, "ma", 0.0);
    let bat_temp_c = get_f64(bat, "temp", 0.0) / 100.0;

    let chg_on = get_i32(chg, "on", 0) == 1;
    let chg_mv = get_f64(chg, "mv", 0.0);
    let chg_ma = get_f64(chg, "ma", 0.0);
    let chg_w = get_f64(chg, "w", 0.0);
    let chg_real = get_i32(chg, "real", 0);

    let pd_watts = get_f64(pd, "watts", -1.0);
    let pd_apdo = get_f64(pd, "apdo", -1.0);
    let pd_fast = get_i32(pd, "fast", -1);

    let pumps_ok_str = pumps.get("ok").copied().unwrap_or("-1/-1").to_string();
    let pumps_ok = pumps_ok_str == "1/1";

    let bus_current_ma = pumps.get("bus_current").and_then(|s| {
        let (a, b) = s.split_once('/')?;
        let ia = a.parse::<f64>().ok()?;
        let ib = b.parse::<f64>().ok()?;
        if ia >= 0.0 && ib >= 0.0 {
            Some(ia + ib)
        } else {
            None
        }
    });
    let bus_voltage_mv = get_f64(pumps, "bus_voltage", -1.0);

    let therm_chg_c = therm
        .get("chg")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|&v| v > -100_000.0)
        .map(|v| v / 1000.0);
    let therm_usb_c = therm
        .get("usb")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|&v| v > -100_000.0)
        .map(|v| v / 1000.0);

    let mode = if chg_on {
        let is_fast_120 =
            pd_watts >= 100.0 || pd_apdo >= 100.0 || (chg_w >= 100.0 && (pd_fast == 1 || pumps_ok));
        let is_normal_pd = !is_fast_120
            && (pd_watts >= 18.0 || chg_mv >= 8000.0 || (6..=8).contains(&chg_real));
        if is_fast_120 {
            MODE_FAST_120
        } else if is_normal_pd {
            MODE_NORMAL_PD
        } else {
            MODE_SLOW
        }
    } else if pct <= 20 {
        MODE_BATTERY_LOW
    } else {
        MODE_BATTERY
    };

    Diag {
        raw_ok: true,
        mode,
        pct,
        bat_mv,
        bat_ma,
        bat_temp_c,
        chg_on,
        chg_mv,
        chg_ma,
        chg_w,
        pd_watts,
        pd_fast,
        pumps_ok,
        pumps_ok_str,
        bus_current_ma,
        bus_voltage_mv,
        therm_chg_c,
        therm_usb_c,
    }
}

fn mode_name(mode: i32) -> &'static str {
    match mode {
        MODE_FAST_120 => "fast120",
        MODE_NORMAL_PD => "normal_pd",
        MODE_SLOW => "slow",
        MODE_BATTERY_LOW => "battery_low",
        _ => "battery",
    }
}

fn write_c_str(dst: &mut [c_char], s: &str) {
    if dst.is_empty() {
        return;
    }
    let max_bytes = dst.len() - 1;
    let mut end = s.len().min(max_bytes);
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    let bytes = &s.as_bytes()[..end];
    for (i, &b) in bytes.iter().enumerate() {
        dst[i] = b as c_char;
    }
    dst[end] = 0;
}

fn fill_menu_lines(d: &Diag, out: &mut ChargeSnapshot) {
    let status = match d.mode {
        MODE_FAST_120 => "🟢 120W 小米快充 (MiPPS)".to_string(),
        MODE_SLOW => "🟠 慢充提醒（未触发快充）".to_string(),
        MODE_NORMAL_PD => {
            let w = if d.pd_watts > 0.0 {
                d.pd_watts.round() as i32
            } else {
                d.chg_w.round() as i32
            };
            if w > 0 {
                format!("⚡ PD 快充 ({w}W)")
            } else {
                "⚡ PD 快充".to_string()
            }
        }
        MODE_BATTERY_LOW => "🔴 电量偏低（电池供电）".to_string(),
        _ => "🔋 电池供电".to_string(),
    };
    write_c_str(&mut out.status_line, &status);

    let bat_v = d.bat_mv / 1000.0;
    write_c_str(
        &mut out.battery_line,
        &format!("电量：{}% · {:.2} V", d.pct, bat_v),
    );

    let bat_a = d.bat_ma / 1000.0;
    let net_w = bat_v * bat_a;
    let sign = if net_w >= 0.0 { "+" } else { "" };
    write_c_str(
        &mut out.power_line,
        &format!("电池净功率：{sign}{net_w:.1} W ({sign}{bat_a:.2} A)"),
    );

    let adapter = if d.chg_on {
        let adap_v = d.chg_mv / 1000.0;
        if d.mode == MODE_FAST_120 {
            let mut pump_info = if d.pumps_ok {
                "双电荷泵已开".to_string()
            } else {
                format!("电荷泵 {}", d.pumps_ok_str)
            };
            if let Some(bus_ma) = d.bus_current_ma {
                if d.bus_voltage_mv > 0.0 && bus_ma > 100.0 {
                    let input_w = (d.bus_voltage_mv / 1000.0) * (bus_ma / 1000.0);
                    pump_info.push_str(&format!(" · 输入约 {input_w:.1} W"));
                }
            }
            let w_label = if d.pd_watts > 0.0 {
                d.pd_watts.round() as i32
            } else {
                d.chg_w.round() as i32
            };
            format!("适配器：{w_label} W · {adap_v:.2} V · {pump_info}")
        } else {
            let adap_a = d.chg_ma / 1000.0;
            let in_w = adap_v * adap_a;
            let proto = if d.mode == MODE_SLOW {
                "5V 慢充"
            } else {
                "PD"
            };
            format!("适配器：{adap_v:.2} V × {adap_a:.2} A ≈ {in_w:.1} W ({proto})")
        }
    } else {
        "适配器：未连接".to_string()
    };
    write_c_str(&mut out.adapter_line, &adapter);

    let mut temp = format!("温度：电池 {:.1} °C", d.bat_temp_c);
    if let Some(c) = d.therm_chg_c {
        temp.push_str(&format!(" · 芯片 {c:.1} °C"));
    }
    if let Some(u) = d.therm_usb_c {
        temp.push_str(&format!(" · USB {u:.1} °C"));
    }
    write_c_str(&mut out.temp_line, &temp);
}

#[no_mangle]
pub extern "C" fn rust_poll_snapshot(out: *mut ChargeSnapshot, full_menu: bool) -> bool {
    if out.is_null() {
        return false;
    }
    let snap = unsafe { &mut *out };
    let mut buf = [0u8; 4096];
    let Some(n) = read_sysctl(&mut buf) else {
        if full_menu {
            write_c_str(&mut snap.status_line, "读取 kern.unixnu_charger_diag 失败");
        }
        return false;
    };
    let raw = std::str::from_utf8(&buf[..n]).unwrap_or("");
    let d = parse_diag(raw);
    if !d.raw_ok {
        if full_menu {
            write_c_str(&mut snap.status_line, "读取 kern.unixnu_charger_diag 失败");
        }
        return false;
    }

    snap.pct = d.pct;
    snap.mode = d.mode;
    snap.charging = if d.chg_on { 1 } else { 0 };

    if full_menu {
        fill_menu_lines(&d, snap);
    }

    let prev = LAST_LOGGED_MODE.swap(d.mode, Ordering::Relaxed);
    if prev != d.mode {
        eprintln!(
            "[chargebar] state={} pct={}% chgOn={} pdW={:.0} chgW={:.0} chgMv={:.0} chgMa={:.0} pumps={} fast={}",
            mode_name(d.mode),
            d.pct,
            snap.charging,
            d.pd_watts,
            d.chg_w,
            d.chg_mv,
            d.chg_ma,
            d.pumps_ok_str,
            d.pd_fast
        );
    }
    true
}

fn main() {
    unsafe {
        cocoa_run_chargebar();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_xiaomi_120w_fast_charge() {
        let sample = "\
battery: st=4 pct=68 mv=4293 ma=16204 temp=2560
charger: on=1 type=1 adap=8 real=8 icl=6000 max=6000 mv=17945 ma=69 w=120
charger-pd: svid=2717 apdo=120 watts=120 fast=1 fg_fast=1
charger-pumps: ok=1/1 bus_current=2570/2426 bus_voltage=18181 battery_voltage=4392
charger-thermal: chg=42474 usb=26810
";
        let d = parse_diag(sample);
        assert!(d.raw_ok);
        assert_eq!(d.mode, MODE_FAST_120);
        assert_eq!(d.pct, 68);
        assert!(d.chg_on);
        assert!(d.pumps_ok);
        assert_eq!(d.bus_current_ma, Some(4996.0));
    }

    #[test]
    fn detects_5v_slow_charge_fallback() {
        let sample = "\
battery: st=4 pct=44 mv=3875 ma=360 temp=2800
charger: on=1 type=1 adap=2 real=2 icl=1500 max=1500 mv=5066 ma=1394 w=33
charger-pd: svid=ffffffff apdo=-1 watts=-1 fast=-1
charger-pumps: ok=-1/-1 bus_current=-1/-1 bus_voltage=-1
charger-thermal: chg=38711 usb=25507
";
        let d = parse_diag(sample);
        assert!(d.raw_ok);
        assert_eq!(d.mode, MODE_SLOW);
        assert_eq!(d.pct, 44);
    }

    #[test]
    fn detects_normal_pd_charge() {
        let sample = "\
battery: st=4 pct=55 mv=4050 ma=4000 temp=2700
charger: on=1 type=1 adap=6 real=6 mv=9000 ma=2500 w=30
charger-pd: svid=2717 apdo=30 watts=30 fast=0
charger-pumps: ok=-1/-1 bus_current=-1/-1 bus_voltage=-1
";
        let d = parse_diag(sample);
        assert!(d.raw_ok);
        assert_eq!(d.mode, MODE_NORMAL_PD);
    }

    #[test]
    fn detects_battery_and_low_battery() {
        let ok = "\
battery: st=4 pct=35 mv=3751 ma=-1339 temp=2170
charger: on=0 type=0 adap=0 real=0 mv=6 ma=0 w=0
";
        assert_eq!(parse_diag(ok).mode, MODE_BATTERY);

        let low = "\
battery: st=4 pct=18 mv=3600 ma=-1200 temp=2200
charger: on=0 type=0 adap=0 real=0 mv=6 ma=0 w=0
";
        assert_eq!(parse_diag(low).mode, MODE_BATTERY_LOW);
    }

    #[test]
    fn write_c_str_respects_utf8_boundaries() {
        let mut buf = [0 as c_char; 8];
        write_c_str(&mut buf, "电量：100%");
        let nul = buf.iter().position(|&c| c == 0).unwrap();
        let bytes: Vec<u8> = buf[..nul].iter().map(|&c| c as u8).collect();
        assert_eq!(std::str::from_utf8(&bytes).unwrap(), "电量");
    }
}
