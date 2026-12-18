//! Minimal native NT (`ntdll.dll`) declarations not covered by the enabled `windows` features.

use std::ffi::c_void;
use windows::Win32::Foundation::HANDLE;

pub(crate) type NtStatus = i32;

pub(crate) const STATUS_INFO_LENGTH_MISMATCH: NtStatus = 0xC000_0004_u32 as i32;
pub(crate) const STATUS_BUFFER_TOO_SMALL: NtStatus = 0xC000_0023_u32 as i32;
pub(crate) const STATUS_PRIVILEGE_NOT_HELD: NtStatus = 0xC000_0061_u32 as i32;
pub(crate) const STATUS_ACCESS_DENIED: NtStatus = 0xC000_0022_u32 as i32;

// SYSTEM_INFORMATION_CLASS
pub(crate) const SYSTEM_PROCESS_INFORMATION: u32 = 5;
pub(crate) const SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION: u32 = 8;
pub(crate) const SYSTEM_MEMORY_LIST_INFORMATION: u32 = 80;

// PROCESSINFOCLASS
pub(crate) const PROCESS_IO_PRIORITY: u32 = 33;

// SYSTEM_MEMORY_LIST_COMMAND
pub(crate) const MEMORY_PURGE_STANDBY_LIST: i32 = 4;
pub(crate) const MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST: i32 = 5;

#[link(name = "ntdll")]
extern "system" {
    pub(crate) fn NtQuerySystemInformation(class: u32, info: *mut c_void, len: u32, ret_len: *mut u32) -> NtStatus;
    pub(crate) fn NtSetSystemInformation(class: u32, info: *mut c_void, len: u32) -> NtStatus;
    pub(crate) fn NtQueryInformationProcess(
        process: HANDLE,
        class: u32,
        info: *mut c_void,
        len: u32,
        ret_len: *mut u32,
    ) -> NtStatus;
    pub(crate) fn NtSetInformationProcess(process: HANDLE, class: u32, info: *mut c_void, len: u32) -> NtStatus;
    pub(crate) fn NtQueryTimerResolution(min_res: *mut u32, max_res: *mut u32, cur_res: *mut u32) -> NtStatus;
}

/// Query Windows kernel timer resolution `(min_100ns, max_100ns, current_100ns)` via `NtQueryTimerResolution`.
pub(crate) fn query_timer_resolution() -> Option<(u32, u32, u32)> {
    let (mut min_r, mut max_r, mut cur_r) = (0u32, 0u32, 0u32);
    // SAFETY: valid out-pointers.
    let st = unsafe { NtQueryTimerResolution(&mut min_r, &mut max_r, &mut cur_r) };
    (st >= 0).then_some((min_r, max_r, cur_r))
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct UnicodeString {
    pub length: u16,
    pub maximum_length: u16,
    pub buffer: *const u16,
}

/// `SYSTEM_PROCESS_INFORMATION` (class 5), documented + well-known reserved fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SystemProcessInformation {
    pub next_entry_offset: u32,
    pub number_of_threads: u32,
    pub working_set_private_size: i64,
    pub hard_fault_count: u32,
    pub number_of_threads_high_watermark: u32,
    pub cycle_time: u64,
    pub create_time: i64,
    pub user_time: i64,
    pub kernel_time: i64,
    pub image_name: UnicodeString,
    pub base_priority: i32,
    pub unique_process_id: usize,
    pub inherited_from_unique_process_id: usize,
    pub handle_count: u32,
    pub session_id: u32,
    pub unique_process_key: usize,
    pub peak_virtual_size: usize,
    pub virtual_size: usize,
    pub page_fault_count: u32,
    pub peak_working_set_size: usize,
    pub working_set_size: usize,
    pub quota_peak_paged_pool_usage: usize,
    pub quota_paged_pool_usage: usize,
    pub quota_peak_non_paged_pool_usage: usize,
    pub quota_non_paged_pool_usage: usize,
    pub pagefile_usage: usize,
    pub peak_pagefile_usage: usize,
    pub private_page_count: usize,
    pub read_operation_count: i64,
    pub write_operation_count: i64,
    pub other_operation_count: i64,
    pub read_transfer_count: i64,
    pub write_transfer_count: i64,
    pub other_transfer_count: i64,
}

/// `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION` (class 8). Times in 100 ns; kernel includes idle.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct SystemProcessorPerformanceInformation {
    pub idle_time: i64,
    pub kernel_time: i64,
    pub user_time: i64,
    pub dpc_time: i64,
    pub interrupt_time: i64,
    pub interrupt_count: u32,
}

/// `SYSTEM_MEMORY_LIST_INFORMATION` (class 80). Values are page counts.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct SystemMemoryListInformation {
    pub zero_page_count: usize,
    pub free_page_count: usize,
    pub modified_page_count: usize,
    pub modified_no_write_page_count: usize,
    pub bad_page_count: usize,
    pub page_count_by_priority: [usize; 8],
    pub repurposed_pages_by_priority: [usize; 8],
    pub modified_page_count_page_file: usize,
}

/// 8-byte aligned growable buffer for variable-length NT queries.
pub(crate) struct AlignedBuf(Vec<u64>);

impl AlignedBuf {
    pub(crate) fn new() -> Self {
        Self(Vec::new())
    }
    pub(crate) fn bytes(&self) -> &[u8] {
        // SAFETY: u64 storage reinterpreted as bytes, same allocation and length*8.
        unsafe { std::slice::from_raw_parts(self.0.as_ptr().cast(), self.0.len() * 8) }
    }
}

/// `NtQuerySystemInformation` into a reusable buffer, growing as needed.
/// Returns the number of valid bytes on success.
pub(crate) fn query_system_info(class: u32, buf: &mut AlignedBuf) -> Result<usize, NtStatus> {
    if buf.0.is_empty() {
        buf.0.resize(64 * 1024, 0);
    }
    for _ in 0..8 {
        let mut ret = 0u32;
        let len = (buf.0.len() * 8) as u32;
        // SAFETY: buffer is valid for `len` bytes.
        let st = unsafe { NtQuerySystemInformation(class, buf.0.as_mut_ptr().cast(), len, &mut ret) };
        if st >= 0 {
            return Ok(ret as usize);
        }
        if st == STATUS_INFO_LENGTH_MISMATCH || st == STATUS_BUFFER_TOO_SMALL {
            let need = (ret as usize).max(buf.0.len() * 8 * 2) + 16 * 1024;
            buf.0.resize(need / 8 + 1, 0);
            continue;
        }
        return Err(st);
    }
    Err(STATUS_INFO_LENGTH_MISMATCH)
}

/// Fixed-size `NtQuerySystemInformation` into a POD struct.
pub(crate) fn query_system_struct<T: Copy + Default>(class: u32) -> Result<T, NtStatus> {
    let mut v = T::default();
    let mut ret = 0u32;
    // SAFETY: `v` is a valid, writable POD of size_of::<T>().
    let st = unsafe {
        NtQuerySystemInformation(class, (&mut v as *mut T).cast(), std::mem::size_of::<T>() as u32, &mut ret)
    };
    if st >= 0 {
        Ok(v)
    } else {
        Err(st)
    }
}

pub(crate) fn nt_msg(st: NtStatus) -> String {
    match st {
        STATUS_PRIVILEGE_NOT_HELD => "privilege not held (run Arbiter elevated)".into(),
        STATUS_ACCESS_DENIED => "access denied (run Arbiter elevated)".into(),
        _ => format!("NTSTATUS 0x{:08X}", st as u32),
    }
}
