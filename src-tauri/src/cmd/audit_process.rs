use std::collections::HashMap;
use std::net::IpAddr;
use tauri_plugin_mihomo::models::{Connection, ConnectionType};

pub(super) struct ResolvedProcess {
    pub name: String,
    pub path: String,
    pub source: &'static str,
}

#[derive(Default)]
pub(super) struct OsSocketProcessIndex {
    #[cfg(windows)]
    by_endpoint: HashMap<(&'static str, IpAddr, u16), u32>,
    #[cfg(windows)]
    by_port: HashMap<(&'static str, u16), u32>,
    #[cfg(windows)]
    pid_names: HashMap<u32, String>,
}

fn basename_from_path(raw: &str) -> String {
    raw.trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

pub(super) fn resolve_connection_process(
    conn: &Connection,
    index: &mut Option<OsSocketProcessIndex>,
) -> ResolvedProcess {
    let in_name = conn.metadata.inbound_name.as_str();
    if in_name == "_co_probe_in" || in_name.starts_with("_co_probe_in_") {
        return ResolvedProcess {
            name: String::new(),
            path: String::new(),
            source: "chain_probe",
        };
    }

    let source_ip = conn.metadata.source_ip.trim();
    if conn.metadata.connection_type == ConnectionType::INNER || source_ip.is_empty() {
        return ResolvedProcess {
            name: String::new(),
            path: String::new(),
            source: "core_inner",
        };
    }

    let path = conn.metadata.process_path.trim().to_owned();
    let mut name = conn.metadata.process.trim().to_owned();
    if name.is_empty() && !path.is_empty() {
        name = basename_from_path(&path);
    }
    if !name.is_empty() {
        return ResolvedProcess {
            name,
            path,
            source: "mihomo",
        };
    }

    let idx = index.get_or_insert_with(OsSocketProcessIndex::capture);
    if let Some((os_name, os_path)) = idx.lookup(
        conn.metadata.network.as_str(),
        source_ip,
        conn.metadata.source_port.trim(),
    ) {
        return ResolvedProcess {
            name: os_name,
            path: os_path,
            source: "os_socket",
        };
    }

    ResolvedProcess {
        name: String::new(),
        path: String::new(),
        source: "unknown",
    }
}

impl OsSocketProcessIndex {
    fn capture() -> Self {
        #[cfg(windows)]
        {
            Self::capture_windows()
        }
        #[cfg(not(windows))]
        {
            Self::default()
        }
    }

    #[cfg_attr(not(windows), allow(clippy::unused_self))]
    fn lookup(&self, network: &str, source_ip: &str, source_port: &str) -> Option<(String, String)> {
        #[cfg(windows)]
        {
            self.lookup_windows(network, source_ip, source_port)
        }
        #[cfg(not(windows))]
        {
            let _ = (network, source_ip, source_port);
            None
        }
    }
}

#[cfg(windows)]
impl OsSocketProcessIndex {
    fn capture_windows() -> Self {
        use windows_sys::Win32::{
            NetworkManagement::IpHelper::{
                GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
                MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
            },
            Networking::WinSock::{AF_INET, AF_INET6},
        };

        let mut index = Self {
            pid_names: snapshot_process_names(),
            ..Self::default()
        };
        let tcp4 = fetch_iphelper_table(|buf, sz| unsafe {
            GetExtendedTcpTable(buf, sz, 0, u32::from(AF_INET), TCP_TABLE_OWNER_PID_ALL, 0)
        });
        for r in parse_table_rows::<MIB_TCPROW_OWNER_PID>(&tcp4) {
            index.insert_v4("tcp", r.dwLocalAddr, r.dwLocalPort, r.dwOwningPid);
        }
        let tcp6 = fetch_iphelper_table(|buf, sz| unsafe {
            GetExtendedTcpTable(buf, sz, 0, u32::from(AF_INET6), TCP_TABLE_OWNER_PID_ALL, 0)
        });
        for r in parse_table_rows::<MIB_TCP6ROW_OWNER_PID>(&tcp6) {
            index.insert_v6("tcp", r.ucLocalAddr, r.dwLocalPort, r.dwOwningPid);
        }
        let udp4 = fetch_iphelper_table(|buf, sz| unsafe {
            GetExtendedUdpTable(buf, sz, 0, u32::from(AF_INET), UDP_TABLE_OWNER_PID, 0)
        });
        for r in parse_table_rows::<MIB_UDPROW_OWNER_PID>(&udp4) {
            index.insert_v4("udp", r.dwLocalAddr, r.dwLocalPort, r.dwOwningPid);
        }
        let udp6 = fetch_iphelper_table(|buf, sz| unsafe {
            GetExtendedUdpTable(buf, sz, 0, u32::from(AF_INET6), UDP_TABLE_OWNER_PID, 0)
        });
        for r in parse_table_rows::<MIB_UDP6ROW_OWNER_PID>(&udp6) {
            index.insert_v6("udp", r.ucLocalAddr, r.dwLocalPort, r.dwOwningPid);
        }
        index
    }

    fn insert_v4(&mut self, proto: &'static str, addr: u32, raw_port: u32, pid: u32) {
        self.insert(proto, IpAddr::V4(addr.to_ne_bytes().into()), be_port(raw_port), pid);
    }

    fn insert_v6(&mut self, proto: &'static str, addr: [u8; 16], raw_port: u32, pid: u32) {
        self.insert(proto, IpAddr::V6(addr.into()), be_port(raw_port), pid);
    }

    fn insert(&mut self, proto: &'static str, ip: IpAddr, port: u16, pid: u32) {
        if port == 0 || pid == 0 {
            return;
        }
        self.by_endpoint.entry((proto, canonical_ip(ip), port)).or_insert(pid);
        self.by_port.entry((proto, port)).or_insert(pid);
    }

    fn lookup_windows(&self, network: &str, source_ip: &str, source_port: &str) -> Option<(String, String)> {
        let port: u16 = source_port.parse().ok()?;
        let proto = if network.eq_ignore_ascii_case("udp") {
            "udp"
        } else {
            "tcp"
        };
        let pid = source_ip
            .parse::<IpAddr>()
            .ok()
            .and_then(|ip| self.by_endpoint.get(&(proto, canonical_ip(ip), port)).copied())
            .or_else(|| self.by_port.get(&(proto, port)).copied())?;
        let full_path = query_process_image_path(pid);
        let name = if !full_path.is_empty() {
            basename_from_path(&full_path)
        } else {
            self.pid_names.get(&pid).cloned().unwrap_or_default()
        };
        (!name.is_empty()).then_some((name, full_path))
    }
}

#[cfg(windows)]
fn canonical_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        IpAddr::V4(_) => ip,
    }
}

#[cfg(windows)]
const fn be_port(raw_port: u32) -> u16 {
    u16::from_be(raw_port as u16)
}

#[cfg(windows)]
fn fetch_iphelper_table(mut call: impl FnMut(*mut std::ffi::c_void, *mut u32) -> u32) -> Vec<u32> {
    use std::{mem::size_of, ptr::null_mut};
    use windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;

    let mut byte_count = 0u32;
    if call(null_mut(), &raw mut byte_count) != ERROR_INSUFFICIENT_BUFFER {
        return Vec::new();
    }
    for _ in 0..4 {
        let mut table = vec![0u32; (byte_count as usize).div_ceil(size_of::<u32>())];
        let status = call(table.as_mut_ptr().cast(), &raw mut byte_count);
        if status == 0 {
            return table;
        }
        if status != ERROR_INSUFFICIENT_BUFFER {
            break;
        }
    }
    Vec::new()
}

#[cfg(windows)]
fn parse_table_rows<Row>(table: &[u32]) -> &[Row] {
    use std::mem::{align_of, size_of, size_of_val};

    let Some((&count, _)) = table.split_first() else {
        return &[];
    };
    let count = count as usize;
    let Some(bytes) = count
        .checked_mul(size_of::<Row>())
        .and_then(|rows| size_of::<u32>().checked_add(rows))
    else {
        return &[];
    };
    if bytes > size_of_val(table) || align_of::<Row>() > align_of::<u32>() {
        return &[];
    }
    // SAFETY: byte length and alignment covering `count` `Row` items immediately after the count header are verified.
    unsafe { std::slice::from_raw_parts(table.as_ptr().add(1).cast(), count) }
}

#[cfg(windows)]
pub(super) fn snapshot_process_names() -> HashMap<u32, String> {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };

    let mut map = HashMap::new();
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap.is_null() {
        return map;
    }
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..PROCESSENTRY32W::default()
    };
    let mut ok = unsafe { Process32FirstW(snap, &raw mut entry) };
    while ok != 0 {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
        if entry.th32ProcessID != 0 && !name.is_empty() {
            map.insert(entry.th32ProcessID, name);
        }
        ok = unsafe { Process32NextW(snap, &raw mut entry) };
    }
    unsafe { CloseHandle(snap) };
    map
}

#[cfg(windows)]
pub(super) fn query_process_image_path(pid: u32) -> String {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return String::new();
    }
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &raw mut len) };
    unsafe { CloseHandle(handle) };
    if ok == 0 || len == 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

#[cfg(test)]
mod tests {
    use super::{basename_from_path, resolve_connection_process};
    use tauri_plugin_mihomo::models::{Connection, ConnectionMetaData, ConnectionType};

    #[test]
    fn resolves_probe_inner_mihomo_and_unknown_sources() {
        assert_eq!(basename_from_path(r"C:\Program Files\App\chrome.exe"), "chrome.exe");
        assert_eq!(basename_from_path("/usr/bin/curl"), "curl");

        let mut probe_conn = Connection::default();
        probe_conn.metadata.inbound_name = "_co_probe_in".to_owned();
        let mut idx = None;
        assert_eq!(resolve_connection_process(&probe_conn, &mut idx).source, "chain_probe");

        let mut probe_slot_conn = Connection::default();
        probe_slot_conn.metadata.inbound_name = "_co_probe_in_2".to_owned();
        assert_eq!(
            resolve_connection_process(&probe_slot_conn, &mut idx).source,
            "chain_probe"
        );

        let inner_conn = Connection {
            metadata: ConnectionMetaData {
                connection_type: ConnectionType::INNER,
                ..ConnectionMetaData::default()
            },
            ..Connection::default()
        };
        assert_eq!(resolve_connection_process(&inner_conn, &mut idx).source, "core_inner");

        let mut path_only = Connection::default();
        path_only.metadata.connection_type = ConnectionType::HTTP;
        path_only.metadata.source_ip = "127.0.0.1".to_owned();
        path_only.metadata.process_path = r"C:\Apps\Code.exe".to_owned();
        let resolved = resolve_connection_process(&path_only, &mut idx);
        assert_eq!(resolved.source, "mihomo");
        assert_eq!(resolved.name, "Code.exe");

        let mut unresolved = Connection::default();
        unresolved.metadata.connection_type = ConnectionType::TUN;
        unresolved.metadata.source_ip = "198.18.0.1".to_owned();
        unresolved.metadata.source_port = "65000".to_owned();
        assert_eq!(resolve_connection_process(&unresolved, &mut idx).source, "unknown");
    }
}
