use serde::Serialize;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::GetCurrentProcess;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStats {
    pub working_set_mb: f64,
    pub private_mb: f64,
}

pub fn current_memory_stats() -> MemoryStats {
    unsafe {
        let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
        let cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        counters.cb = cb;
        let ok = GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters as *mut _ as *mut _,
            cb,
        );
        if ok.is_ok() {
            const MB: f64 = 1024.0 * 1024.0;
            MemoryStats {
                working_set_mb: (counters.WorkingSetSize as f64 / MB * 10.0).round() / 10.0,
                private_mb: (counters.PrivateUsage as f64 / MB * 10.0).round() / 10.0,
            }
        } else {
            MemoryStats {
                working_set_mb: 0.0,
                private_mb: 0.0,
            }
        }
    }
}
