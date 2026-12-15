//! Direct Win32 calls that replace the Node server's `netstat` / `tasklist` / `os` use.
//! One scan costs well under a millisecond, so there is no cache: every request sees the live state.

use std::collections::{HashMap, HashSet};
use std::mem::{size_of, zeroed};

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6TABLE_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::SystemInformation::{
    ComputerNameDnsHostname, GetComputerNameExW, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetProcessTimes, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

#[derive(Clone, Debug)]
pub struct Listener {
    pub pid: u32,
    pub image: String,
}

pub struct Snapshot {
    pub by_port: HashMap<u16, Vec<Listener>>,
    /// Lower-cased image names of every running process.
    pub images: HashSet<String>,
}

/// Every listening TCP port (v4 and v6) with its owning process, plus the set of running image names.
pub fn scan() -> Snapshot {
    let by_pid = processes();
    let mut by_port: HashMap<u16, Vec<Listener>> = HashMap::new();
    for (port, pid) in listeners() {
        let list = by_port.entry(port).or_default();
        if !list.iter().any(|l| l.pid == pid) {
            let image = by_pid.get(&pid).cloned().unwrap_or_else(|| "?".into());
            list.push(Listener { pid, image });
        }
    }
    let images = by_pid.values().map(|s| s.to_lowercase()).collect();
    Snapshot { by_port, images }
}

/// The table APIs want a buffer sized by a first call; retry because the table can grow in between.
fn tcp_table(family: u16) -> Vec<u8> {
    let mut size = 0u32;
    let mut buf: Vec<u8> = Vec::new();
    for _ in 0..4 {
        let rc = unsafe {
            GetExtendedTcpTable(buf.as_mut_ptr().cast(), &mut size, 0, family as u32, TCP_TABLE_OWNER_PID_LISTENER, 0)
        };
        if rc == NO_ERROR {
            buf.truncate(size as usize);
            return buf;
        }
        // ERROR_INSUFFICIENT_BUFFER: size now holds what is needed (plus slack for new rows).
        buf = vec![0u8; size as usize + 1024];
        size = buf.len() as u32;
    }
    Vec::new()
}

fn listeners() -> Vec<(u16, u32)> {
    let mut out = Vec::new();
    // The port is in network byte order in the low 16 bits of dwLocalPort.
    let port = |dw: u32| u16::from_be(dw as u16);

    let v4 = tcp_table(AF_INET);
    if v4.len() >= size_of::<u32>() {
        let table = v4.as_ptr() as *const MIB_TCPTABLE_OWNER_PID;
        let n = unsafe { (*table).dwNumEntries } as usize;
        let rows = unsafe { std::slice::from_raw_parts((*table).table.as_ptr(), n) };
        out.extend(rows.iter().map(|r| (port(r.dwLocalPort), r.dwOwningPid)));
    }
    let v6 = tcp_table(AF_INET6);
    if v6.len() >= size_of::<u32>() {
        let table = v6.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID;
        let n = unsafe { (*table).dwNumEntries } as usize;
        let rows = unsafe { std::slice::from_raw_parts((*table).table.as_ptr(), n) };
        out.extend(rows.iter().map(|r| (port(r.dwLocalPort), r.dwOwningPid)));
    }
    out
}

/// pid -> image name (e.g. "node.exe"), the same names tasklist shows.
fn processes() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return map;
        }
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e);
        while ok != 0 {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            map.insert(e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..len]));
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    map
}

// ---------- system stats ----------

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

/// (idle, kernel + user) in 100 ns units, summed over all CPUs. Kernel time includes idle time.
pub fn cpu_times() -> (u64, u64) {
    let (mut idle, mut kernel, mut user): (FILETIME, FILETIME, FILETIME) = unsafe { (zeroed(), zeroed(), zeroed()) };
    unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    (ft(idle), ft(kernel) + ft(user))
}

/// (used, total) physical memory in bytes.
pub fn memory() -> (u64, u64) {
    let mut m: MEMORYSTATUSEX = unsafe { zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    unsafe { GlobalMemoryStatusEx(&mut m) };
    (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys)
}

pub fn uptime_sec() -> u64 {
    (unsafe { GetTickCount64() } + 500) / 1000
}

/// The DNS host name with its real case ("MyDesktop"), like Node's os.hostname().
pub fn hostname() -> String {
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    if unsafe { GetComputerNameExW(ComputerNameDnsHostname, buf.as_mut_ptr(), &mut len) } != 0 {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        std::env::var("COMPUTERNAME").unwrap_or_default()
    }
}

// ---------- per-process usage (the Processes view) ----------

pub struct Proc {
    pub pid: u32,
    pub image: String,
    /// Terminal-services session; 0 = services, the logged-on user is usually 1.
    pub session: Option<u32>,
    /// Private working set in bytes: what Task Manager's Memory column shows. None if access is denied.
    pub mem: Option<u64>,
    /// Kernel + user CPU time so far, 100 ns units.
    pub cpu: Option<u64>,
}

pub fn own_session() -> Option<u32> {
    session_of(unsafe { GetCurrentProcessId() })
}

fn session_of(pid: u32) -> Option<u32> {
    let mut s = 0u32;
    (unsafe { ProcessIdToSessionId(pid, &mut s) } != 0).then_some(s)
}

/// Every process with its memory and CPU time. PROCESS_QUERY_LIMITED_INFORMATION works on most processes
/// without elevation; protected ones (and some SYSTEM ones) come back with mem/cpu None.
pub fn process_usage() -> Vec<Proc> {
    processes().into_iter().filter(|(pid, _)| *pid != 0).map(|(pid, image)| {
        let (mut mem, mut cpu) = (None, None);
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !h.is_null() {
                let mut m: PROCESS_MEMORY_COUNTERS_EX2 = zeroed();
                m.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
                if K32GetProcessMemoryInfo(h, (&mut m as *mut PROCESS_MEMORY_COUNTERS_EX2).cast::<PROCESS_MEMORY_COUNTERS>(), m.cb) != 0 {
                    mem = Some(m.PrivateWorkingSetSize as u64);
                }
                let (mut c, mut e, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) = (zeroed(), zeroed(), zeroed(), zeroed());
                if GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) != 0 {
                    cpu = Some(ft(k) + ft(u));
                }
                CloseHandle(h);
            }
        }
        Proc { pid, image, session: session_of(pid), mem, cpu }
    }).collect()
}
