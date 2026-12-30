use chrono::Local;
use std::fs;
use std::net::{Ipv6Addr, SocketAddr, UdpSocket};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct SystemStatus {
    pub ipv6: String,
    pub wireless: String,
    pub ethernet: String,
    pub battery: String,
    pub disk: String,
    pub load: String,
    pub memory_used: String,
    pub memory_available: String,
    pub time: String,
    pub ipv6_ok: bool,
    pub wireless_ok: bool,
    pub ethernet_ok: bool,
    pub load_value: f64,
    pub memory_available_gib: f64,
}

pub fn collect_system() -> SystemStatus {
    let (memory_used, memory_available, memory_available_gib) = memory_text();
    let ipv6 = ipv6_text();
    let wireless = wireless_text();
    let ethernet = ethernet_text();
    let (load, load_value) = load_text();
    SystemStatus {
        ipv6_ok: ipv6 != "no IPv6",
        wireless_ok: wireless != "W: down",
        ethernet_ok: ethernet != "E: down",
        ipv6,
        wireless,
        ethernet,
        battery: battery_text(),
        disk: disk_text("/"),
        load,
        memory_used,
        memory_available,
        time: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        load_value,
        memory_available_gib,
    }
}

fn ipv6_text() -> String {
    let Ok(socket) = UdpSocket::bind("[::]:0") else {
        return "no IPv6".into();
    };
    if socket.connect("[2001:4860:4860::8888]:80").is_err() {
        return "no IPv6".into();
    }
    match socket.local_addr() {
        Ok(SocketAddr::V6(addr)) if is_public_ipv6(*addr.ip()) => addr.ip().to_string(),
        _ => "no IPv6".into(),
    }
}

fn is_public_ipv6(addr: Ipv6Addr) -> bool {
    let octets = addr.octets();
    (octets[0] & 0xe0) == 0x20
}

fn wireless_text() -> String {
    let Some(iface) = first_iface(true) else {
        return "W: down".into();
    };
    let Some(ip) = iface_ip(&iface) else {
        return "W: down".into();
    };
    let quality = wireless_quality(&iface).unwrap_or_else(|| "?".into());
    let essid = wireless_essid(&iface).unwrap_or_else(|| "?".into());
    format!("W: ({quality} at {essid}) {ip}")
}

fn ethernet_text() -> String {
    let Some(iface) = first_iface(false) else {
        return "E: down".into();
    };
    let Some(ip) = iface_ip(&iface) else {
        return "E: down".into();
    };
    match iface_speed(&iface) {
        Some(speed) => format!("E: {ip} ({speed} Mbit/s)"),
        None => format!("E: {ip}"),
    }
}

fn first_iface(wireless: bool) -> Option<String> {
    let mut names = fs::read_dir("/sys/class/net")
        .ok()?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name != "lo")
        .filter(|name| is_wireless(name) == wireless)
        .collect::<Vec<_>>();
    names.sort();
    names.into_iter().find(|name| iface_up(name))
}

fn is_wireless(name: &str) -> bool {
    Path::new(&format!("/sys/class/net/{name}/wireless")).exists()
        || Path::new(&format!("/sys/class/net/{name}/phy80211")).exists()
}

fn iface_up(name: &str) -> bool {
    let state = fs::read_to_string(format!("/sys/class/net/{name}/operstate")).unwrap_or_default();
    matches!(state.trim(), "up" | "unknown") && iface_ip(name).is_some()
}

fn iface_ip(name: &str) -> Option<String> {
    ipv4_of(name).or_else(|| ipv6_of(name))
}

fn iface_speed(name: &str) -> Option<i64> {
    let text = fs::read_to_string(format!("/sys/class/net/{name}/speed")).ok()?;
    let speed = text.trim().parse::<i64>().ok()?;
    (speed > 0).then_some(speed)
}

fn ipv4_of(name: &str) -> Option<String> {
    unsafe {
        let mut addrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut addrs) != 0 {
            return None;
        }
        let mut current = addrs;
        let mut found = None;
        while !current.is_null() {
            let entry = &*current;
            if !entry.ifa_addr.is_null()
                && (*entry.ifa_addr).sa_family as i32 == libc::AF_INET
                && !entry.ifa_name.is_null()
            {
                let iface = std::ffi::CStr::from_ptr(entry.ifa_name).to_string_lossy();
                if iface == name {
                    let addr = &*(entry.ifa_addr as *const libc::sockaddr_in);
                    let ip = std::net::Ipv4Addr::from(u32::from_be(addr.sin_addr.s_addr));
                    found = Some(ip.to_string());
                    break;
                }
            }
            current = entry.ifa_next;
        }
        libc::freeifaddrs(addrs);
        found
    }
}

fn ipv6_of(name: &str) -> Option<String> {
    unsafe {
        let mut addrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut addrs) != 0 {
            return None;
        }
        let mut current = addrs;
        let mut fallback = None;
        let mut found = None;
        while !current.is_null() {
            let entry = &*current;
            if !entry.ifa_addr.is_null()
                && (*entry.ifa_addr).sa_family as i32 == libc::AF_INET6
                && !entry.ifa_name.is_null()
            {
                let iface = std::ffi::CStr::from_ptr(entry.ifa_name).to_string_lossy();
                if iface == name {
                    let addr = &*(entry.ifa_addr as *const libc::sockaddr_in6);
                    let ip = Ipv6Addr::from(addr.sin6_addr.s6_addr);
                    if is_public_ipv6(ip) {
                        found = Some(ip.to_string());
                        break;
                    }
                    if fallback.is_none() && !ip.is_unicast_link_local() && !ip.is_loopback() {
                        fallback = Some(ip.to_string());
                    }
                }
            }
            current = entry.ifa_next;
        }
        libc::freeifaddrs(addrs);
        found.or(fallback)
    }
}

fn wireless_quality(name: &str) -> Option<String> {
    let text = fs::read_to_string("/proc/net/wireless").ok()?;
    for line in text.lines().skip(2) {
        let mut parts = line.split_whitespace();
        let iface = parts.next()?.trim_end_matches(':');
        if iface != name {
            continue;
        }
        let _status = parts.next()?;
        let quality = parts.next()?.trim_end_matches('.').parse::<f64>().ok()?;
        let percent = ((quality / 70.0) * 100.0).round().clamp(0.0, 100.0) as u32;
        return Some(format!("{percent:03}%"));
    }
    None
}

fn wireless_essid(name: &str) -> Option<String> {
    let output = std::process::Command::new("iwgetid")
        .args(["-r", name])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let essid = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!essid.is_empty()).then_some(essid)
}

fn battery_text() -> String {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return "No battery".into();
    };
    let mut batteries = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let kind = fs::read_to_string(path.join("type")).unwrap_or_default();
        if kind.trim() != "Battery" {
            continue;
        }
        batteries.push(path);
    }
    if batteries.is_empty() {
        return "No battery".into();
    }
    batteries.sort();
    let path = &batteries[0];
    let status = fs::read_to_string(path.join("status")).unwrap_or_default();
    let percent = fs::read_to_string(path.join("capacity"))
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
        .unwrap_or(0);
    let label = match status.trim() {
        "Charging" => "CHR",
        "Discharging" => "BAT",
        "Full" => "FULL",
        "Not charging" | "Unknown" => "UNK",
        other if !other.is_empty() => other,
        _ => "BAT",
    };
    match battery_remaining(path, status.trim()) {
        Some(remaining) => format!("{label} {percent}% {remaining}"),
        None => format!("{label} {percent}%"),
    }
}

fn battery_remaining(path: &Path, status: &str) -> Option<String> {
    let seconds = match status {
        "Charging" => battery_seconds(path, true),
        "Discharging" => battery_seconds(path, false),
        _ => None,
    }?;
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    Some(format!("{hours:02}:{minutes:02}"))
}

fn battery_seconds(path: &Path, charging: bool) -> Option<u64> {
    let timed = if charging {
        read_u64(&path.join("time_to_full_now"))
    } else {
        read_u64(&path.join("time_to_empty_now"))
    };
    if let Some(seconds) = timed.filter(|seconds| *seconds > 0) {
        return Some(seconds);
    }
    let energy_now = read_u64(&path.join("energy_now")).or_else(|| read_u64(&path.join("charge_now")))?;
    let energy_full = read_u64(&path.join("energy_full")).or_else(|| read_u64(&path.join("charge_full")));
    let power_now = read_u64(&path.join("power_now")).or_else(|| read_u64(&path.join("current_now")))?;
    if power_now == 0 {
        return None;
    }
    let amount = if charging {
        energy_full?.saturating_sub(energy_now)
    } else {
        energy_now
    };
    Some(amount.saturating_mul(3600) / power_now)
}

fn read_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn disk_text(path: &str) -> String {
    let c_path = std::ffi::CString::new(path).unwrap_or_default();
    unsafe {
        let mut stat = std::mem::zeroed::<libc::statvfs>();
        if libc::statvfs(c_path.as_ptr(), &mut stat) != 0 {
            return "disk unknown".into();
        }
        let bytes = stat.f_bavail as u128 * stat.f_frsize as u128;
        format_gib(bytes)
    }
}

fn load_text() -> (String, f64) {
    let text = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let load = text
        .split_whitespace()
        .next()
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0);
    (format!("{load:.2}"), load)
}

fn memory_text() -> (String, String, f64) {
    let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mut total = 0_u64;
    let mut free = 0_u64;
    let mut buffers = 0_u64;
    let mut cached = 0_u64;
    let mut available = 0_u64;
    for line in text.lines() {
        if let Some(value) = meminfo_kib(line, "MemTotal:") {
            total = value;
        } else if let Some(value) = meminfo_kib(line, "MemFree:") {
            free = value;
        } else if let Some(value) = meminfo_kib(line, "Buffers:") {
            buffers = value;
        } else if let Some(value) = meminfo_kib(line, "Cached:") {
            cached = value;
        } else if let Some(value) = meminfo_kib(line, "MemAvailable:") {
            available = value;
        }
    }
    // i3status 2.15 defaults to the classical used method:
    // MemTotal - MemFree - Buffers - Cached.
    let used = total
        .saturating_sub(free)
        .saturating_sub(buffers)
        .saturating_sub(cached);
    let available_gib = (available as f64 * 1024.0) / 1024.0 / 1024.0 / 1024.0;
    (
        format_gib(used as u128 * 1024),
        format_gib(available as u128 * 1024),
        available_gib,
    )
}

fn meminfo_kib(line: &str, key: &str) -> Option<u64> {
    let rest = line.strip_prefix(key)?;
    rest.split_whitespace().next()?.parse().ok()
}

pub fn format_gib(bytes: u128) -> String {
    let gib = bytes as f64 / 1024.0 / 1024.0 / 1024.0;
    format!("{gib:.1} GiB")
}

#[cfg(test)]
mod tests {
    use super::format_gib;

    #[test]
    fn formats_gib_with_one_decimal() {
        assert_eq!(format_gib(6_442_450_944), "6.0 GiB");
        assert_eq!(format_gib(1024 * 1024 * 1024), "1.0 GiB");
    }
}
