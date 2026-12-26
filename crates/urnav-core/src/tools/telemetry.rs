//! Real cross-platform system telemetry with rolling ring buffers for Atoll's
//! circular gauges and dual timeline graphs (CPU, GPU, RAM, Disk R/W, Net Down/Up, Battery).

use std::collections::VecDeque;
use std::time::Instant;

pub const HISTORY_LEN: usize = 60;

#[derive(Debug, Clone)]
pub struct ProcEntry {
    pub name: String,
    pub cpu_pct: f32,
    pub ram_mb: f32,
}

#[derive(Debug, Clone)]
pub struct TelemetrySnapshot {
    pub cpu_percent: f32,
    pub cpu_freq_ghz: Option<f32>,
    pub gpu_percent: f32,
    pub gpu_temp_c: Option<f32>,
    pub ram_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub disk_read_kbs: f32,
    pub disk_write_kbs: f32,
    pub net_down_kbs: f32,
    pub net_up_kbs: f32,
    pub battery_percent: Option<f32>,
    pub charging: bool,
    pub cpu_temp_c: Option<f32>,
    pub top_procs: Vec<ProcEntry>,
    pub cpu_history: VecDeque<f32>,
    pub gpu_history: VecDeque<f32>,
    pub ram_history: VecDeque<f32>,
    pub disk_read_history: VecDeque<f32>,
    pub disk_write_history: VecDeque<f32>,
    pub net_down_history: VecDeque<f32>,
    pub net_up_history: VecDeque<f32>,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            cpu_percent: 0.0,
            cpu_freq_ghz: None,
            gpu_percent: 0.0,
            gpu_temp_c: None,
            ram_percent: 0.0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            disk_read_kbs: 0.0,
            disk_write_kbs: 0.0,
            net_down_kbs: 0.0,
            net_up_kbs: 0.0,
            battery_percent: None,
            charging: false,
            cpu_temp_c: None,
            top_procs: Vec::new(),
            cpu_history: VecDeque::from(vec![0.0; HISTORY_LEN]),
            gpu_history: VecDeque::from(vec![0.0; HISTORY_LEN]),
            ram_history: VecDeque::from(vec![0.0; HISTORY_LEN]),
            disk_read_history: VecDeque::from(vec![0.0; HISTORY_LEN]),
            disk_write_history: VecDeque::from(vec![0.0; HISTORY_LEN]),
            net_down_history: VecDeque::from(vec![0.0; HISTORY_LEN]),
            net_up_history: VecDeque::from(vec![0.0; HISTORY_LEN]),
        }
    }
}

fn push_ring(ring: &mut VecDeque<f32>, value: f32) {
    if ring.len() >= HISTORY_LEN {
        ring.pop_front();
    }
    ring.push_back(value);
}

pub struct TelemetryCollector {
    pub snapshot: TelemetrySnapshot,
    prev_cpu: Option<(u64, u64)>,
    prev_net: Option<(u64, u64)>,
    prev_disk: Option<(u64, u64)>,
    last_sample: Option<Instant>,
    #[cfg(target_os = "windows")]
    prev_proc_cpu: std::collections::HashMap<u32, u64>,
}

impl Default for TelemetryCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryCollector {
    pub fn new() -> Self {
        let mut c = Self {
            snapshot: TelemetrySnapshot::default(),
            prev_cpu: None,
            prev_net: None,
            prev_disk: None,
            last_sample: None,
            #[cfg(target_os = "windows")]
            prev_proc_cpu: std::collections::HashMap::new(),
        };
        c.sample();
        c
    }

    pub fn sample(&mut self) -> &TelemetrySnapshot {
        let now = Instant::now();
        let dt = self
            .last_sample
            .map(|t| now.duration_since(t).as_secs_f32().max(0.05))
            .unwrap_or(1.0);
        self.last_sample = Some(now);

        #[cfg(target_os = "linux")]
        self.sample_linux(dt);
        #[cfg(target_os = "windows")]
        self.sample_windows(dt);
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        {
            let _ = dt;
        }

        push_ring(&mut self.snapshot.cpu_history, self.snapshot.cpu_percent / 100.0);
        push_ring(&mut self.snapshot.gpu_history, self.snapshot.gpu_percent / 100.0);
        push_ring(&mut self.snapshot.ram_history, self.snapshot.ram_percent / 100.0);
        push_ring(
            &mut self.snapshot.disk_read_history,
            (self.snapshot.disk_read_kbs / 50_000.0).clamp(0.0, 1.0),
        );
        push_ring(
            &mut self.snapshot.disk_write_history,
            (self.snapshot.disk_write_kbs / 50_000.0).clamp(0.0, 1.0),
        );
        push_ring(
            &mut self.snapshot.net_down_history,
            (self.snapshot.net_down_kbs / 10_000.0).clamp(0.0, 1.0),
        );
        push_ring(
            &mut self.snapshot.net_up_history,
            (self.snapshot.net_up_kbs / 10_000.0).clamp(0.0, 1.0),
        );
        &self.snapshot
    }

    #[cfg(target_os = "linux")]
    fn sample_linux(&mut self, dt: f32) {
        if let Ok(stat) = std::fs::read_to_string("/proc/stat")
            && let Some(line) = stat.lines().next()
        {
            let nums: Vec<u64> = line
                .split_whitespace()
                .skip(1)
                .filter_map(|s| s.parse().ok())
                .collect();
            if nums.len() >= 4 {
                let idle = nums[3].saturating_add(*nums.get(4).unwrap_or(&0));
                let total: u64 = nums.iter().sum();
                if let Some((prev_idle, prev_total)) = self.prev_cpu {
                    let d_total = total.saturating_sub(prev_total);
                    let d_idle = idle.saturating_sub(prev_idle);
                    if d_total > 0 {
                        self.snapshot.cpu_percent =
                            ((d_total.saturating_sub(d_idle)) as f32 / d_total as f32 * 100.0)
                                .clamp(0.0, 100.0);
                    }
                }
                self.prev_cpu = Some((idle, total));
            }
        }

        if let Ok(mem) = std::fs::read_to_string("/proc/meminfo") {
            let mut total_kb = 0u64;
            let mut avail_kb = 0u64;
            for line in mem.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    total_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0);
                } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                    avail_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok()).unwrap_or(0);
                }
            }
            if total_kb > 0 {
                let used_kb = total_kb.saturating_sub(avail_kb);
                self.snapshot.ram_total_gb = total_kb as f32 / (1024.0 * 1024.0);
                self.snapshot.ram_used_gb = used_kb as f32 / (1024.0 * 1024.0);
                self.snapshot.ram_percent = (used_kb as f32 / total_kb as f32 * 100.0).clamp(0.0, 100.0);
            }
        }

        if let Ok(net) = std::fs::read_to_string("/proc/net/dev") {
            let (mut rx_total, mut tx_total) = (0u64, 0u64);
            for line in net.lines().skip(2) {
                let Some((iface, rest)) = line.split_once(':') else {
                    continue;
                };
                if iface.trim() == "lo" {
                    continue;
                }
                let cols: Vec<u64> = rest.split_whitespace().filter_map(|s| s.parse().ok()).collect();
                if cols.len() >= 9 {
                    rx_total = rx_total.saturating_add(cols[0]);
                    tx_total = tx_total.saturating_add(cols[8]);
                }
            }
            if let Some((prev_rx, prev_tx)) = self.prev_net {
                self.snapshot.net_down_kbs =
                    rx_total.saturating_sub(prev_rx) as f32 / 1024.0 / dt;
                self.snapshot.net_up_kbs =
                    tx_total.saturating_sub(prev_tx) as f32 / 1024.0 / dt;
            }
            self.prev_net = Some((rx_total, tx_total));
        }

        if let Ok(disk) = std::fs::read_to_string("/proc/diskstats") {
            let (mut r_sec, mut w_sec) = (0u64, 0u64);
            for line in disk.lines() {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 10 {
                    let name = cols[2];
                    if name.starts_with("nvme") && name.contains('n') && !name.contains('p')
                        || name.starts_with("sd") && name.len() == 3
                    {
                        r_sec = r_sec.saturating_add(cols[5].parse::<u64>().unwrap_or(0));
                        w_sec = w_sec.saturating_add(cols[9].parse::<u64>().unwrap_or(0));
                    }
                }
            }
            if let Some((prev_r, prev_w)) = self.prev_disk {
                self.snapshot.disk_read_kbs =
                    r_sec.saturating_sub(prev_r) as f32 * 0.5 / dt;
                self.snapshot.disk_write_kbs =
                    w_sec.saturating_sub(prev_w) as f32 * 0.5 / dt;
            }
            self.prev_disk = Some((r_sec, w_sec));
        }

        // AMD/DRM GPU busy percent if exposed
        self.snapshot.gpu_percent = [
            "/sys/class/drm/card0/device/gpu_busy_percent",
            "/sys/class/drm/card1/device/gpu_busy_percent",
        ]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok()?.trim().parse::<f32>().ok())
        .unwrap_or(0.0);

        // Battery readout
        if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with("BAT") {
                    let p = e.path();
                    if let Ok(cap) = std::fs::read_to_string(p.join("capacity")) {
                        self.snapshot.battery_percent = cap.trim().parse::<f32>().ok();
                    }
                    if let Ok(status) = std::fs::read_to_string(p.join("status")) {
                        self.snapshot.charging = status.trim().eq_ignore_ascii_case("Charging");
                    }
                    break;
                }
            }
        }

        // CPU thermal sensor (first valid thermal zone)
        if let Ok(entries) = std::fs::read_dir("/sys/class/thermal") {
            for e in entries.flatten() {
                let p = e.path();
                if e.file_name().to_string_lossy().starts_with("thermal_zone")
                    && let Ok(t) = std::fs::read_to_string(p.join("temp"))
                    && let Ok(milli) = t.trim().parse::<f32>()
                    && (10_000.0..120_000.0).contains(&milli)
                {
                    self.snapshot.cpu_temp_c = Some(milli / 1000.0);
                    break;
                }
            }
        }

        // CPU current frequency (GHz)
        self.snapshot.cpu_freq_ghz = std::fs::read_to_string(
            "/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq",
        )
        .ok()
        .and_then(|s| s.trim().parse::<f32>().ok())
        .map(|khz| khz / 1_000_000.0);

        // AMD/DRM GPU hwmon temperature if exposed
        self.snapshot.gpu_temp_c = None;
        for card in ["card0", "card1"] {
            let hwmon_dir = format!("/sys/class/drm/{card}/device/hwmon");
            if let Ok(entries) = std::fs::read_dir(hwmon_dir) {
                for e in entries.flatten() {
                    if let Ok(raw) = std::fs::read_to_string(e.path().join("temp1_input"))
                        && let Ok(milli) = raw.trim().parse::<f32>()
                        && (10_000.0..120_000.0).contains(&milli)
                    {
                        self.snapshot.gpu_temp_c = Some(milli / 1000.0);
                        break;
                    }
                }
            }
            if self.snapshot.gpu_temp_c.is_some() {
                break;
            }
        }

        // Top 3 CPU/RAM processes
        if let Ok(out) = std::process::Command::new("ps")
            .args(["-eo", "comm,%cpu,rss", "--sort=-%cpu", "--no-headers"])
            .output()
            && out.status.success()
        {
            let mut procs = Vec::with_capacity(3);
            for line in String::from_utf8_lossy(&out.stdout).lines().take(3) {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 3 {
                    let cpu_pct = cols[1].parse::<f32>().unwrap_or(0.0);
                    let ram_mb = cols[2].parse::<f32>().unwrap_or(0.0) / 1024.0;
                    procs.push(ProcEntry {
                        name: cols[0].to_string(),
                        cpu_pct,
                        ram_mb,
                    });
                }
            }
            self.snapshot.top_procs = procs;
        }
    }

    #[cfg(target_os = "windows")]
    fn sample_windows(&mut self, dt: f32) {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::process::CommandExt;

        #[repr(C)]
        #[derive(Clone, Copy, Default)]
        struct FileTime {
            low: u32,
            high: u32,
        }
        impl FileTime {
            fn u64(self) -> u64 {
                ((self.high as u64) << 32) | (self.low as u64)
            }
        }

        #[repr(C)]
        struct MemoryStatusEx {
            dw_length: u32,
            dw_memory_load: u32,
            ull_total_phys: u64,
            ull_avail_phys: u64,
            ull_total_page_file: u64,
            ull_avail_page_file: u64,
            ull_total_virtual: u64,
            ull_avail_virtual: u64,
            ull_avail_extended_virtual: u64,
        }

        #[repr(C)]
        #[derive(Default)]
        struct SystemPowerStatus {
            ac_line_status: u8,
            battery_flag: u8,
            battery_life_percent: u8,
            system_status_flag: u8,
            battery_life_time: u32,
            battery_full_life_time: u32,
        }

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct DiskPerformance {
            bytes_read: i64,
            bytes_written: i64,
            read_time: i64,
            write_time: i64,
            idle_time: i64,
            read_count: u32,
            write_count: u32,
            queue_depth: u32,
            split_count: u32,
            query_time: i64,
            storage_device_number: u32,
            storage_manager_name: [u16; 8],
        }

        #[repr(C)]
        struct ProcessEntry32W {
            dw_size: u32,
            cnt_usage: u32,
            th32_process_id: u32,
            th32_default_heap_id: usize,
            th32_module_id: u32,
            cnt_threads: u32,
            th32_parent_process_id: u32,
            pc_pri_class_base: i32,
            dw_flags: u32,
            sz_exe_file: [u16; 260],
        }

        #[repr(C)]
        #[derive(Default)]
        struct ProcessMemoryCounters {
            cb: u32,
            page_fault_count: u32,
            peak_working_set_size: usize,
            working_set_size: usize,
            quota_peak_paged_pool_usage: usize,
            quota_paged_pool_usage: usize,
            quota_peak_non_paged_pool_usage: usize,
            quota_non_paged_pool_usage: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
        }

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct MibIfRow {
            wsz_name: [u16; 256],
            dw_index: u32,
            dw_type: u32,
            dw_mtu: u32,
            dw_speed: u32,
            dw_phys_addr_len: u32,
            b_phys_addr: [u8; 8],
            dw_admin_status: u32,
            dw_oper_status: u32,
            dw_last_change: u32,
            dw_in_octets: u32,
            dw_in_ucast_pkts: u32,
            dw_in_nucast_pkts: u32,
            dw_in_discards: u32,
            dw_in_errors: u32,
            dw_in_unknown_protos: u32,
            dw_out_octets: u32,
            dw_out_ucast_pkts: u32,
            dw_out_nucast_pkts: u32,
            dw_out_discards: u32,
            dw_out_errors: u32,
            dw_out_qlen: u32,
            dw_descr_len: u32,
            b_descr: [u8; 256],
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
            fn GlobalMemoryStatusEx(buf: *mut MemoryStatusEx) -> i32;
            fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
            fn CreateFileW(
                name: *const u16,
                access: u32,
                share: u32,
                sa: *const core::ffi::c_void,
                disp: u32,
                flags: u32,
                tmpl: isize,
            ) -> isize;
            fn DeviceIoControl(
                device: isize,
                code: u32,
                in_buf: *const core::ffi::c_void,
                in_sz: u32,
                out_buf: *mut core::ffi::c_void,
                out_sz: u32,
                bytes_ret: *mut u32,
                ovl: *mut core::ffi::c_void,
            ) -> i32;
            fn CloseHandle(h: isize) -> i32;
            fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
            fn Process32FirstW(snap: isize, pe: *mut ProcessEntry32W) -> i32;
            fn Process32NextW(snap: isize, pe: *mut ProcessEntry32W) -> i32;
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
            fn GetProcessTimes(
                h: isize,
                creation: *mut FileTime,
                exit: *mut FileTime,
                kernel: *mut FileTime,
                user: *mut FileTime,
            ) -> i32;
        }
        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn RegOpenKeyExW(
                hkey: isize,
                subkey: *const u16,
                opts: u32,
                sam: u32,
                out: *mut isize,
            ) -> i32;
            fn RegQueryValueExW(
                hkey: isize,
                name: *const u16,
                reserved: *mut u32,
                kind: *mut u32,
                data: *mut u8,
                cb: *mut u32,
            ) -> i32;
            fn RegCloseKey(hkey: isize) -> i32;
        }
        #[link(name = "iphlpapi")]
        unsafe extern "system" {
            fn GetIfTable(table: *mut u8, size: *mut u32, order: i32) -> u32;
        }
        #[link(name = "psapi")]
        unsafe extern "system" {
            fn GetProcessMemoryInfo(h: isize, ppsmem: *mut ProcessMemoryCounters, cb: u32) -> i32;
        }

        const INVALID_HANDLE: isize = -1;
        const FILE_SHARE_RW: u32 = 3;
        const OPEN_EXISTING: u32 = 3;
        const IOCTL_DISK_PERFORMANCE: u32 = 0x0007_0020;
        const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
        const KEY_READ: u32 = 0x20019;
        const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        // 1. CPU % (Windows kernel time includes idle time)
        let (mut idle, mut kernel, mut user) = (FileTime::default(), FileTime::default(), FileTime::default());
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0 {
            let idle_v = idle.u64();
            let total_v = kernel.u64().saturating_add(user.u64());
            if let Some((pi, pt)) = self.prev_cpu {
                let d_total = total_v.saturating_sub(pt);
                let d_idle = idle_v.saturating_sub(pi);
                if d_total > 0 {
                    self.snapshot.cpu_percent =
                        ((d_total.saturating_sub(d_idle)) as f32 / d_total as f32 * 100.0).clamp(0.0, 100.0);
                }
            }
            self.prev_cpu = Some((idle_v, total_v));
        }

        // 2. CPU base/current frequency from registry (~MHz)
        let subkey: Vec<u16> = OsStr::new("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let valname: Vec<u16> = OsStr::new("~MHz").encode_wide().chain(std::iter::once(0)).collect();
        let mut hkey: isize = 0;
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey) } == 0 && hkey != 0 {
            let mut mhz = 0u32;
            let mut cb = core::mem::size_of::<u32>() as u32;
            let mut kind = 0u32;
            if unsafe {
                RegQueryValueExW(
                    hkey,
                    valname.as_ptr(),
                    std::ptr::null_mut(),
                    &mut kind,
                    (&mut mhz as *mut u32).cast(),
                    &mut cb,
                )
            } == 0
                && mhz > 100
            {
                self.snapshot.cpu_freq_ghz = Some(mhz as f32 / 1000.0);
            }
            unsafe { RegCloseKey(hkey) };
        }

        // 3. RAM used / total
        let mut mem = MemoryStatusEx {
            dw_length: core::mem::size_of::<MemoryStatusEx>() as u32,
            dw_memory_load: 0,
            ull_total_phys: 0,
            ull_avail_phys: 0,
            ull_total_page_file: 0,
            ull_avail_page_file: 0,
            ull_total_virtual: 0,
            ull_avail_virtual: 0,
            ull_avail_extended_virtual: 0,
        };
        if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 && mem.ull_total_phys > 0 {
            let used = mem.ull_total_phys.saturating_sub(mem.ull_avail_phys);
            let denom = 1024.0 * 1024.0 * 1024.0;
            self.snapshot.ram_total_gb = (mem.ull_total_phys as f64 / denom) as f32;
            self.snapshot.ram_used_gb = (used as f64 / denom) as f32;
            self.snapshot.ram_percent = (used as f64 / mem.ull_total_phys as f64 * 100.0).clamp(0.0, 100.0) as f32;
        }

        // 4. Battery
        let mut pwr = SystemPowerStatus::default();
        if unsafe { GetSystemPowerStatus(&mut pwr) } != 0 && pwr.battery_life_percent != 255 {
            self.snapshot.battery_percent = Some(pwr.battery_life_percent.min(100) as f32);
            self.snapshot.charging = pwr.ac_line_status == 1 || (pwr.battery_flag & 8) != 0;
        }

        // 5. Network I/O via GetIfTable (non-loopback)
        let mut needed: u32 = 0;
        let _ = unsafe { GetIfTable(std::ptr::null_mut(), &mut needed, 0) };
        if needed > 4 && needed < 1_048_576 {
            let mut buf = vec![0u8; needed as usize];
            if unsafe { GetIfTable(buf.as_mut_ptr(), &mut needed, 0) } == 0 {
                let count = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
                let row_sz = core::mem::size_of::<MibIfRow>();
                let base_off = core::mem::align_of::<MibIfRow>().max(4);
                let (mut rx, mut tx) = (0u64, 0u64);
                for i in 0..count {
                    let off = base_off + i * row_sz;
                    if off + row_sz > buf.len() {
                        break;
                    }
                    let row = unsafe { std::ptr::read_unaligned(buf.as_ptr().add(off).cast::<MibIfRow>()) };
                    if row.dw_type != IF_TYPE_SOFTWARE_LOOPBACK {
                        rx = rx.saturating_add(row.dw_in_octets as u64);
                        tx = tx.saturating_add(row.dw_out_octets as u64);
                    }
                }
                if let Some((prx, ptx)) = self.prev_net {
                    self.snapshot.net_down_kbs = rx.saturating_sub(prx) as f32 / 1024.0 / dt;
                    self.snapshot.net_up_kbs = tx.saturating_sub(ptx) as f32 / 1024.0 / dt;
                }
                self.prev_net = Some((rx, tx));
            }
        }

        // 6. Disk I/O via IOCTL_DISK_PERFORMANCE on PhysicalDrive0 (fails gracefully without elevation)
        let drive_name: Vec<u16> = OsStr::new("\\\\.\\PhysicalDrive0")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let hdisk = unsafe { CreateFileW(drive_name.as_ptr(), 0, FILE_SHARE_RW, std::ptr::null(), OPEN_EXISTING, 0, 0) };
        if hdisk != INVALID_HANDLE && hdisk != 0 {
            let mut perf = unsafe { core::mem::zeroed::<DiskPerformance>() };
            let mut ret = 0u32;
            let ok = unsafe {
                DeviceIoControl(
                    hdisk,
                    IOCTL_DISK_PERFORMANCE,
                    std::ptr::null(),
                    0,
                    (&mut perf as *mut DiskPerformance).cast(),
                    core::mem::size_of::<DiskPerformance>() as u32,
                    &mut ret,
                    std::ptr::null_mut(),
                )
            };
            unsafe { CloseHandle(hdisk) };
            if ok != 0 {
                let r = perf.bytes_read.max(0) as u64;
                let w = perf.bytes_written.max(0) as u64;
                if let Some((pr, pw)) = self.prev_disk {
                    self.snapshot.disk_read_kbs = r.saturating_sub(pr) as f32 / 1024.0 / dt;
                    self.snapshot.disk_write_kbs = w.saturating_sub(pw) as f32 / 1024.0 / dt;
                }
                self.prev_disk = Some((r, w));
            }
        }

        // 7. GPU load & temp (best-effort NVIDIA query with CREATE_NO_WINDOW; zero panic otherwise)
        if let Ok(out) = std::process::Command::new("nvidia-smi")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["--query-gpu=utilization.gpu,temperature.gpu", "--format=csv,noheader,nounits"])
            .output()
            && out.status.success()
            && let Some(line) = String::from_utf8_lossy(&out.stdout).lines().next()
        {
            let mut cols = line.split(',').map(str::trim);
            if let Some(u) = cols.next().and_then(|s| s.parse::<f32>().ok()) {
                self.snapshot.gpu_percent = u.clamp(0.0, 100.0);
            }
            if let Some(t) = cols.next().and_then(|s| s.parse::<f32>().ok()) {
                self.snapshot.gpu_temp_c = Some(t);
            }
        }

        // 8. Top 3 processes via Toolhelp32 + GetProcessMemoryInfo + GetProcessTimes
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snap != INVALID_HANDLE && snap != 0 {
            let mut pe = unsafe { core::mem::zeroed::<ProcessEntry32W>() };
            pe.dw_size = core::mem::size_of::<ProcessEntry32W>() as u32;
            let mut next_cpu = std::collections::HashMap::new();
            let mut procs: Vec<ProcEntry> = Vec::new();
            let num_cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32;
            let mut ok = unsafe { Process32FirstW(snap, &mut pe) };
            while ok != 0 {
                let pid = pe.th32_process_id;
                if pid > 4 {
                    let len = pe.sz_exe_file.iter().position(|&c| c == 0).unwrap_or(pe.sz_exe_file.len());
                    let name = String::from_utf16_lossy(&pe.sz_exe_file[..len]);
                    let hp = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
                    if hp != 0 {
                        let mut mc = ProcessMemoryCounters {
                            cb: core::mem::size_of::<ProcessMemoryCounters>() as u32,
                            ..Default::default()
                        };
                        let ram_mb = if unsafe { GetProcessMemoryInfo(hp, &mut mc, mc.cb) } != 0 {
                            mc.working_set_size as f32 / (1024.0 * 1024.0)
                        } else {
                            0.0
                        };
                        let (mut ct, mut et, mut kt, mut ut) =
                            (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
                        let mut cpu_pct = 0.0f32;
                        if unsafe { GetProcessTimes(hp, &mut ct, &mut et, &mut kt, &mut ut) } != 0 {
                            let cur = kt.u64().saturating_add(ut.u64());
                            if let Some(&prev) = self.prev_proc_cpu.get(&pid) {
                                let delta_s = cur.saturating_sub(prev) as f32 / 10_000_000.0;
                                cpu_pct = (delta_s / (dt * num_cpus) * 100.0).clamp(0.0, 100.0);
                            }
                            next_cpu.insert(pid, cur);
                        }
                        unsafe { CloseHandle(hp) };
                        procs.push(ProcEntry { name, cpu_pct, ram_mb });
                    }
                }
                ok = unsafe { Process32NextW(snap, &mut pe) };
            }
            unsafe { CloseHandle(snap) };
            self.prev_proc_cpu = next_cpu;
            procs.sort_by(|a, b| {
                b.cpu_pct
                    .total_cmp(&a.cpu_pct)
                    .then_with(|| b.ram_mb.total_cmp(&a.ram_mb))
            });
            procs.truncate(3);
            self.snapshot.top_procs = procs;
        }
    }
}
