//! Lightweight native Windows hardware telemetry for live OLED displays.
//!
//! Reads only the metrics requested in [`TelemetryRequest`], without any new
//! dependency or background service:
//! - CPU load (%) via `GetSystemTimes`
//! - CPU temperature (°C) via Windows PDH `Thermal Zone Information` counters
//!   when ACPI exposes a readable thermal zone, falling back to `HWiNFO` shared
//!   memory (`Global\HWiNFO_SENS_SM2`) when present (driverless, user-mode)
//! - RAM usage (%) via `GlobalMemoryStatusEx`
//! - Local clock (`HH:MM:SS`) via `GetLocalTime`
//! - NVIDIA GPU load (%) and temperature (°C) via dynamically loaded `nvml.dll`

use std::ffi::c_void;
use std::mem::{size_of, transmute_copy};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_MOD_NOT_FOUND, ERROR_SUCCESS, FILETIME, FreeLibrary, HMODULE,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Memory::{
    FILE_MAP_READ, MEM_COMMIT, MEMORY_BASIC_INFORMATION, MapViewOfFile, OpenFileMappingW,
    UnmapViewOfFile, VirtualQuery,
};
use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_LARGE,
    PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::Win32::System::SystemInformation::{
    GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{PCSTR, PCWSTR, s, w};

use crate::window::size_of_u32;

/// NVML temperature sensor index for the GPU die (`NVML_TEMPERATURE_GPU`).
const NVML_TEMPERATURE_GPU: u32 = 0;

/// NVML success return code (`NVML_SUCCESS`).
const NVML_SUCCESS: u32 = 0;

/// Plausible range for a reported CPU / ACPI thermal zone temperature (°C).
const MIN_VALID_CPU_TEMP_C: i16 = 1;
const MAX_VALID_CPU_TEMP_C: i16 = 130;

/// Active signature at the start of `Global\HWiNFO_SENS_SM2` (`"HWiS"`).
const HWINFO_ACTIVE_SIGNATURE: &[u8; 4] = b"HWiS";

/// Minimum header size of `HWiNFO_SENSORS_SHARED_MEM2` (through `dwNumReadingElements`).
const HWINFO_HEADER_MIN_LEN: usize = 44;

/// Minimum reading element size needed to read `tReading`, `szLabelOrig`,
/// `szUnit`, and `Value` (`f64` at bytes `284..292`).
const HWINFO_READING_MIN_LEN: usize = 292;

/// `SENSOR_TYPE_TEMP` in `HWiNFO`'s `SENSOR_READING_TYPE` enum.
const HWINFO_SENSOR_TYPE_TEMP: u32 = 1;

/// Upper bound on bytes copied from `Global\HWiNFO_SENS_SM2` to prevent
/// excessive allocations on malformed mappings (4 MiB).
const MAX_HWINFO_SHM_BYTES: usize = 4 * 1024 * 1024;

/// Which native metrics [`SystemTelemetry::sample`] should read.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag independently enables one telemetry metric"
)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TelemetryRequest {
    /// Read overall CPU load (%).
    pub cpu_load: bool,
    /// Read CPU / ACPI thermal zone temperature (°C), if available.
    pub cpu_temp: bool,
    /// Read RAM usage (%).
    pub ram_percent: bool,
    /// Read NVIDIA GPU utilization (%).
    ///
    /// Note: on laptops with both an integrated GPU and a discrete NVIDIA GPU,
    /// querying NVML may wake or keep the discrete GPU awake, increasing
    /// battery usage.
    pub gpu_load: bool,
    /// Read NVIDIA GPU temperature (°C).
    ///
    /// Note: on laptops with both an integrated GPU and a discrete NVIDIA GPU,
    /// querying NVML temperature may wake or keep the discrete GPU awake,
    /// increasing battery usage.
    pub gpu_temp: bool,
    /// Read local system clock (`HH:MM:SS`).
    pub clock: bool,
}

/// One sample returned by [`SystemTelemetry::sample`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TelemetrySample {
    /// NVIDIA GPU temperature in degrees Celsius, if available.
    pub gpu_temp_c: Option<i16>,
    /// NVIDIA GPU utilization in percent (`0..=100`), if available.
    pub gpu_load_percent: Option<u8>,
    /// Overall CPU utilization in percent (`0..=100`).
    pub cpu_load_percent: Option<u8>,
    /// CPU / ACPI thermal zone temperature in degrees Celsius, if available.
    pub cpu_temp_c: Option<i16>,
    /// Physical memory utilization in percent (`0..=100`).
    pub ram_percent: Option<u8>,
    /// Local wall-clock time as `(hour, minute, second)`.
    pub clock: Option<(u8, u8, u8)>,
}

/// Stateful Windows telemetry reader owned by the device worker while OLED is active.
#[derive(Debug, Default)]
pub struct SystemTelemetry {
    last_cpu_ticks: Option<CpuTicks>,
    cpu_thermal: CpuThermalState,
    nvml: NvmlState,
}

impl SystemTelemetry {
    /// Creates a new telemetry reader; `nvml.dll` and PDH thermal queries are
    /// opened lazily on demand.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads only the metrics enabled in `request`.
    pub fn sample(&mut self, request: TelemetryRequest) -> TelemetrySample {
        let mut sample = TelemetrySample::default();
        if request.cpu_load {
            sample.cpu_load_percent = self.read_cpu_load();
        }
        if request.cpu_temp {
            sample.cpu_temp_c = self
                .cpu_thermal
                .read_cpu_temp()
                .or_else(read_hwinfo_cpu_temp_c);
        }
        if request.ram_percent {
            sample.ram_percent = read_ram_percent();
        }
        if request.clock {
            sample.clock = read_clock();
        }
        if request.gpu_load {
            sample.gpu_load_percent = self.nvml.read_gpu_load();
        }
        if request.gpu_temp {
            sample.gpu_temp_c = self.nvml.read_gpu_temp();
        }
        sample
    }

    /// Releases unused lazy resources while preserving permanent
    /// unavailability latches (`nvml.dll` not installed and absent ACPI
    /// thermal zones are not re-probed, whereas a transient NVML init failure
    /// is cleared so re-enabling GPU telemetry or unlocking the session
    /// retries once).
    pub fn release_unused(&mut self, keep_cpu: bool, keep_nvml: bool) {
        if !keep_cpu {
            self.last_cpu_ticks = None;
            if matches!(self.cpu_thermal, CpuThermalState::Ready(_)) {
                self.cpu_thermal = CpuThermalState::Unloaded;
            }
        }
        if !keep_nvml && matches!(self.nvml, NvmlState::Ready(_) | NvmlState::Failed) {
            self.nvml = NvmlState::Unloaded;
        }
    }

    /// Releases all active telemetry resources (CPU tick baseline, PDH thermal
    /// query and loaded `nvml.dll`) and resets transient NVML errors, while
    /// remembering permanent unavailability on this machine.
    pub fn pause(&mut self) {
        self.release_unused(false, false);
    }

    /// Reads overall CPU utilization using the delta from the previous sample.
    fn read_cpu_load(&mut self) -> Option<u8> {
        let current = read_cpu_ticks()?;
        let previous = self.last_cpu_ticks.replace(current)?;
        cpu_load_percent(previous, current)
    }
}

/// CPU ticks snapshot from `GetSystemTimes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CpuTicks {
    idle: u64,
    kernel: u64,
    user: u64,
}

/// Unit reported by a Windows `Thermal Zone Information` PDH counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThermalScale {
    /// Tenths of a Kelvin (`High Precision Temperature`).
    TenthsKelvin,
    /// Whole Kelvin (`Temperature`).
    Kelvin,
}

/// Lazy Windows PDH reader for ACPI thermal zone temperatures.
#[derive(Debug, Default)]
enum CpuThermalState {
    #[default]
    Unloaded,
    Ready(CpuThermal),
    /// No readable ACPI thermal zone is exposed on this machine: do not
    /// re-open PDH queries on every poll.
    Unavailable,
}

impl CpuThermalState {
    fn read_cpu_temp(&mut self) -> Option<i16> {
        if matches!(self, Self::Unloaded) {
            return if let Some((thermal, first)) = CpuThermal::open() {
                *self = Self::Ready(thermal);
                Some(first)
            } else {
                *self = Self::Unavailable;
                None
            };
        }
        match self {
            Self::Ready(thermal) => thermal.read_temp_c(),
            Self::Unloaded | Self::Unavailable => None,
        }
    }
}

/// Open Windows PDH query for `\Thermal Zone Information(*)`.
struct CpuThermal {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    scale: ThermalScale,
}

impl CpuThermal {
    /// Opens a PDH query for the first thermal zone counter that yields a valid
    /// temperature reading, returning both the open query and that first reading.
    fn open() -> Option<(Self, i16)> {
        let candidates = [
            (
                w!("\\Thermal Zone Information(*)\\High Precision Temperature"),
                ThermalScale::TenthsKelvin,
            ),
            (
                w!("\\Thermal Zone Information(*)\\Temperature"),
                ThermalScale::Kelvin,
            ),
        ];
        for (path, scale) in candidates {
            let mut query = PDH_HQUERY::default();
            // SAFETY: `query` is a live out-pointer and `PCWSTR::null()` opens a
            // real-time PDH query.
            if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &raw mut query) } != ERROR_SUCCESS.0 {
                return None;
            }
            let mut counter = PDH_HCOUNTER::default();
            // SAFETY: `query` is an open PDH query, `path` is a static UTF-16
            // counter path, and `counter` is a live out-pointer.
            let status = unsafe { PdhAddEnglishCounterW(query, path, 0, &raw mut counter) };
            let thermal = Self {
                query,
                counter,
                scale,
            };
            if status == ERROR_SUCCESS.0
                && let Some(first) = thermal.read_temp_c()
            {
                return Some((thermal, first));
            }
        }
        None
    }

    fn read_temp_c(&self) -> Option<i16> {
        // SAFETY: `self.query` is an open PDH query owned by `self`.
        if unsafe { PdhCollectQueryData(self.query) } != ERROR_SUCCESS.0 {
            return None;
        }
        let mut buffer_size = 0_u32;
        let mut item_count = 0_u32;
        // SAFETY: passing `None` queries the required buffer size for `self.counter`.
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_LARGE,
                &raw mut buffer_size,
                &raw mut item_count,
                None,
            )
        };
        if status != PDH_MORE_DATA || buffer_size == 0 {
            return None;
        }
        let elem_size = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        let slots = usize::try_from(buffer_size).ok()?.div_ceil(elem_size);
        let mut buffer = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); slots];
        let mut capacity_bytes = u32::try_from(slots.checked_mul(elem_size)?).ok()?;
        // SAFETY: `buffer` is properly aligned for `PDH_FMT_COUNTERVALUE_ITEM_W`
        // and has `capacity_bytes` bytes available (at least `buffer_size`).
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_LARGE,
                &raw mut capacity_bytes,
                &raw mut item_count,
                Some(buffer.as_mut_ptr()),
            )
        };
        if status != ERROR_SUCCESS.0 {
            return None;
        }
        let count = usize::try_from(item_count).ok()?.min(buffer.len());
        let mut zones = Vec::with_capacity(count);
        for item in &buffer[..count] {
            let valid = item.FmtValue.CStatus == PDH_CSTATUS_VALID_DATA
                || item.FmtValue.CStatus == PDH_CSTATUS_NEW_DATA;
            if !valid {
                continue;
            }
            // SAFETY: `PdhGetFormattedCounterArrayW` formatted `FmtValue` as
            // `PDH_FMT_LARGE`, so `largeValue` is the active union field.
            let raw = unsafe { item.FmtValue.Anonymous.largeValue };
            let Some(temp_c) = thermal_raw_to_celsius(raw, self.scale) else {
                continue;
            };
            // SAFETY: `szName` is a null-terminated UTF-16 string stored inside
            // `buffer` by `PdhGetFormattedCounterArrayW`.
            let name = unsafe { item.szName.to_string() }.unwrap_or_default();
            zones.push((name, temp_c));
        }
        select_cpu_thermal_zone(&zones)
    }
}

// SAFETY: `CpuThermal` owns its PDH query handle exclusively and is only
// accessed through `&mut self` on the worker thread; closing it from that
// thread is sound.
unsafe impl Send for CpuThermal {}

impl std::fmt::Debug for CpuThermal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CpuThermal")
            .field("scale", &self.scale)
            .finish_non_exhaustive()
    }
}

impl Drop for CpuThermal {
    fn drop(&mut self) {
        // SAFETY: `self.query` was opened in `CpuThermal::open` and is closed once.
        let _ = unsafe { PdhCloseQuery(self.query) };
    }
}

/// Why loading or initializing `nvml.dll` failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NvmlLoadError {
    /// `nvml.dll` is not present in `System32` (no NVIDIA driver installed).
    MissingLibrary,
    /// `nvml.dll` exists, but initialization failed (e.g. driver update in progress).
    Transient,
}

/// Lazy NVIDIA Management Library loader (`nvml.dll`).
#[derive(Debug, Default)]
enum NvmlState {
    #[default]
    Unloaded,
    Ready(Nvml),
    /// Transient init failure: avoid retrying on every poll, but retry after
    /// disabling/re-enabling GPU telemetry or unlocking the session.
    Failed,
    /// `nvml.dll` is missing from `System32`: do not re-probe.
    MissingLibrary,
}

impl NvmlState {
    fn ensure_loaded(&mut self) -> Option<&Nvml> {
        if matches!(self, Self::Unloaded) {
            *self = match Nvml::load() {
                Ok(nvml) => Self::Ready(nvml),
                Err(NvmlLoadError::MissingLibrary) => Self::MissingLibrary,
                Err(NvmlLoadError::Transient) => Self::Failed,
            };
        }
        match self {
            Self::Ready(nvml) => Some(nvml),
            Self::Unloaded | Self::Failed | Self::MissingLibrary => None,
        }
    }

    fn read_gpu_temp(&mut self) -> Option<i16> {
        self.ensure_loaded()?.gpu_temperature_c()
    }

    fn read_gpu_load(&mut self) -> Option<u8> {
        self.ensure_loaded()?.gpu_load_percent()
    }
}

/// Utilization percentages returned by `nvmlDeviceGetUtilizationRates`.
#[repr(C)]
struct NvmlUtilization {
    gpu: u32,
    memory: u32,
}

type NvmlInitFn = unsafe extern "C" fn() -> u32;
type NvmlShutdownFn = unsafe extern "C" fn() -> u32;
type NvmlDeviceByIndexFn = unsafe extern "C" fn(u32, *mut *mut c_void) -> u32;
type NvmlDeviceTempFn = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> u32;
type NvmlDeviceUtilizationFn = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> u32;

/// Loaded `nvml.dll` handle and resolved function pointers.
struct Nvml {
    module: HMODULE,
    shutdown: NvmlShutdownFn,
    device_temp: NvmlDeviceTempFn,
    device_utilization: Option<NvmlDeviceUtilizationFn>,
    device: *mut c_void,
}

// SAFETY: NVML handles and loaded DLL symbols are process-global and thread-safe
// according to NVIDIA's NVML specification.
unsafe impl Send for Nvml {}

impl std::fmt::Debug for Nvml {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Nvml").finish_non_exhaustive()
    }
}

impl Nvml {
    fn load() -> Result<Self, NvmlLoadError> {
        // SAFETY: `w!("nvml.dll")` is a static null-terminated UTF-16 string;
        // `LOAD_LIBRARY_SEARCH_SYSTEM32` restricts loading to System32.
        let module = unsafe { LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map_err(|err| {
                if err.code() == ERROR_MOD_NOT_FOUND.to_hresult() {
                    NvmlLoadError::MissingLibrary
                } else {
                    NvmlLoadError::Transient
                }
            })?;
        // SAFETY: `nvmlInit_v2` matches `NvmlInitFn` in NVIDIA's NVML C ABI.
        let Some(init) = (unsafe { load_symbol::<NvmlInitFn>(module, s!("nvmlInit_v2")) }) else {
            free_module(module);
            return Err(NvmlLoadError::Transient);
        };
        // SAFETY: `nvmlShutdown` matches `NvmlShutdownFn` in NVIDIA's NVML C ABI.
        let Some(shutdown) = (unsafe { load_symbol::<NvmlShutdownFn>(module, s!("nvmlShutdown")) })
        else {
            free_module(module);
            return Err(NvmlLoadError::Transient);
        };
        // SAFETY: `nvmlDeviceGetHandleByIndex_v2` matches `NvmlDeviceByIndexFn`.
        let Some(device_by_index) = (unsafe {
            load_symbol::<NvmlDeviceByIndexFn>(module, s!("nvmlDeviceGetHandleByIndex_v2"))
        }) else {
            free_module(module);
            return Err(NvmlLoadError::Transient);
        };
        // SAFETY: `nvmlDeviceGetTemperature` matches `NvmlDeviceTempFn`.
        let Some(device_temp) =
            (unsafe { load_symbol::<NvmlDeviceTempFn>(module, s!("nvmlDeviceGetTemperature")) })
        else {
            free_module(module);
            return Err(NvmlLoadError::Transient);
        };
        // SAFETY: `nvmlDeviceGetUtilizationRates` matches `NvmlDeviceUtilizationFn`.
        let device_utilization = unsafe {
            load_symbol::<NvmlDeviceUtilizationFn>(module, s!("nvmlDeviceGetUtilizationRates"))
        };
        // SAFETY: `init` was resolved from `nvml.dll` with the NVML C ABI.
        if unsafe { init() } != NVML_SUCCESS {
            free_module(module);
            return Err(NvmlLoadError::Transient);
        }
        let mut device: *mut c_void = std::ptr::null_mut();
        // SAFETY: NVML is initialized and `device` is a valid out-pointer.
        if unsafe { device_by_index(0, &raw mut device) } != NVML_SUCCESS || device.is_null() {
            // SAFETY: NVML was initialized above and is shut down once here.
            let _ = unsafe { shutdown() };
            free_module(module);
            return Err(NvmlLoadError::Transient);
        }
        Ok(Self {
            module,
            shutdown,
            device_temp,
            device_utilization,
            device,
        })
    }

    /// Reads the GPU die temperature in degrees Celsius via NVML.
    ///
    /// Note: on dual-GPU laptops, calling `nvmlDeviceGetTemperature` may wake
    /// or keep the discrete NVIDIA GPU awake.
    fn gpu_temperature_c(&self) -> Option<i16> {
        let mut temp_c = 0_u32;
        // SAFETY: NVML is initialized, `self.device` is valid, and `temp_c` is a live local.
        let status =
            unsafe { (self.device_temp)(self.device, NVML_TEMPERATURE_GPU, &raw mut temp_c) };
        if status != NVML_SUCCESS {
            return None;
        }
        i16::try_from(temp_c).ok()
    }

    /// Reads the GPU core utilization in percent (`0..=100`) via NVML.
    fn gpu_load_percent(&self) -> Option<u8> {
        let device_utilization = self.device_utilization?;
        let mut utilization = NvmlUtilization { gpu: 0, memory: 0 };
        // SAFETY: NVML is initialized, `self.device` is valid, and `utilization` is a live local.
        let status = unsafe { device_utilization(self.device, &raw mut utilization) };
        if status != NVML_SUCCESS {
            return None;
        }
        u8::try_from(utilization.gpu.min(100)).ok()
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        // SAFETY: NVML was initialized in `Nvml::load` and is shut down once.
        let _ = unsafe { (self.shutdown)() };
        free_module(self.module);
    }
}

/// Releases a loaded Win32 DLL handle.
fn free_module(module: HMODULE) {
    // SAFETY: `module` was returned by `LoadLibraryExW` and is freed once.
    let _ = unsafe { FreeLibrary(module) };
}

/// Resolves a function pointer `F` from `module`.
///
/// # Safety
///
/// `F` must be the exact `extern "C"` function pointer signature exported by
/// `module` under `name`, and the returned function pointer must not be called
/// after `module` is freed.
unsafe fn load_symbol<F: Copy>(module: HMODULE, name: PCSTR) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
    // SAFETY: `module` is an open HMODULE and `name` is a null-terminated ASCII string.
    let proc = unsafe { GetProcAddress(module, name) }?;
    // SAFETY: caller guarantees `F` matches the exported C function signature
    // and has the same size as a pointer.
    Some(unsafe { transmute_copy::<*const c_void, F>(&(proc as *const c_void)) })
}

/// Reads cumulative CPU idle, kernel, and user times from Windows.
fn read_cpu_ticks() -> Option<CpuTicks> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: `idle`, `kernel`, and `user` are live locals for `GetSystemTimes`.
    unsafe {
        GetSystemTimes(
            Some(&raw mut idle),
            Some(&raw mut kernel),
            Some(&raw mut user),
        )
    }
    .ok()?;
    Some(CpuTicks {
        idle: filetime_to_u64(idle),
        kernel: filetime_to_u64(kernel),
        user: filetime_to_u64(user),
    })
}

/// Converts a Win32 `FILETIME` into a 64-bit tick counter.
fn filetime_to_u64(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// Reads overall physical memory usage percentage from Windows.
fn read_ram_percent() -> Option<u8> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of_u32::<MEMORYSTATUSEX>(),
        ..MEMORYSTATUSEX::default()
    };
    // SAFETY: `status` is a live local with `dwLength` initialized.
    unsafe { GlobalMemoryStatusEx(&raw mut status) }.ok()?;
    u8::try_from(status.dwMemoryLoad.min(100)).ok()
}

/// Reads local wall-clock `(hour, minute, second)` from Windows.
fn read_clock() -> Option<(u8, u8, u8)> {
    // SAFETY: plain Win32 call returning local system time by value.
    let time = unsafe { GetLocalTime() };
    Some((
        u8::try_from(time.wHour).ok()?,
        u8::try_from(time.wMinute).ok()?,
        u8::try_from(time.wSecond).ok()?,
    ))
}

/// Computes overall CPU utilization percent from two `GetSystemTimes` snapshots.
fn cpu_load_percent(previous: CpuTicks, current: CpuTicks) -> Option<u8> {
    let idle = current.idle.checked_sub(previous.idle)?;
    let kernel = current.kernel.checked_sub(previous.kernel)?;
    let user = current.user.checked_sub(previous.user)?;
    // On Windows, `kernel` includes `idle`.
    let total = kernel.checked_add(user)?;
    if total == 0 {
        return None;
    }
    let busy = total.saturating_sub(idle);
    let rounded = (busy.saturating_mul(100).saturating_add(total / 2)) / total;
    u8::try_from(rounded.min(100)).ok()
}

/// Converts a raw Windows thermal zone counter value into degrees Celsius,
/// returning `None` for out-of-range or placeholder values.
fn thermal_raw_to_celsius(raw: i64, scale: ThermalScale) -> Option<i16> {
    let celsius = match scale {
        ThermalScale::TenthsKelvin => {
            let scaled = raw.checked_mul(10)?.checked_sub(27_315)?;
            scaled.checked_add(50)?.div_euclid(100)
        }
        ThermalScale::Kelvin => raw.checked_sub(273)?,
    };
    let celsius = i16::try_from(celsius).ok()?;
    (MIN_VALID_CPU_TEMP_C..=MAX_VALID_CPU_TEMP_C)
        .contains(&celsius)
        .then_some(celsius)
}

/// Selects the best CPU temperature reading from valid ACPI thermal zones,
/// preferring CPU-named zones when present and otherwise taking the hottest
/// valid zone.
fn select_cpu_thermal_zone(zones: &[(String, i16)]) -> Option<i16> {
    let is_cpu_zone = |name: &str| {
        let lower = name.to_ascii_lowercase();
        lower.contains("cpu") || lower.contains("proc") || lower.contains("pkg")
    };
    let cpu_max = zones
        .iter()
        .filter(|(name, _)| is_cpu_zone(name))
        .map(|&(_, temp)| temp)
        .max();
    cpu_max.or_else(|| zones.iter().map(|&(_, temp)| temp).max())
}

/// Reads CPU temperature in degrees Celsius from the `Global\HWiNFO_SENS_SM2`
/// shared memory block when present and active.
///
/// Copies the needed prefix with volatile reads so concurrent updates by the
/// writer never create Rust aliasing UB, and returns `None` cleanly if the
/// mapping is absent, inactive, or contains no recognized CPU temperature.
fn read_hwinfo_cpu_temp_c() -> Option<i16> {
    // SAFETY: `w!("Global\\HWiNFO_SENS_SM2")` is a static UTF-16 string and
    // `FILE_MAP_READ` requests read-only access.
    let mapping =
        unsafe { OpenFileMappingW(FILE_MAP_READ.0, false, w!("Global\\HWiNFO_SENS_SM2")) }.ok()?;
    // SAFETY: `mapping` is a valid file-mapping handle opened with `FILE_MAP_READ`.
    let view = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0) };
    if view.Value.is_null() {
        // SAFETY: `mapping` was opened above and is closed once here.
        let _ = unsafe { CloseHandle(mapping) };
        return None;
    }
    let mut mem_info = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: `view.Value` is a mapped base address and `mem_info` is a live local.
    let queried = unsafe {
        VirtualQuery(
            Some(view.Value.cast_const()),
            &raw mut mem_info,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    let result = if queried != 0 && mem_info.State == MEM_COMMIT {
        let region_size = mem_info.RegionSize.min(MAX_HWINFO_SHM_BYTES);
        // SAFETY: `view.Value` is a committed read-only view of at least
        // `region_size` bytes, valid until `UnmapViewOfFile` below.
        let bytes =
            unsafe { copy_hwinfo_needed_bytes(view.Value.cast::<u8>().cast_const(), region_size) };
        bytes.and_then(|bytes| parse_hwinfo_cpu_temp_c(&bytes))
    } else {
        None
    };
    // SAFETY: `view` was returned by `MapViewOfFile` and is unmapped once here.
    let _ = unsafe { UnmapViewOfFile(view) };
    // SAFETY: `mapping` was opened above and is closed once here.
    let _ = unsafe { CloseHandle(mapping) };
    result
}

/// Copies the active header and reading section from a mapped `HWiNFO` shared
/// memory view using volatile byte reads.
///
/// # Safety
///
/// `base` must point to a committed, readable memory region of at least
/// `region_size` bytes for the duration of this call.
unsafe fn copy_hwinfo_needed_bytes(base: *const u8, region_size: usize) -> Option<Vec<u8>> {
    if region_size < HWINFO_HEADER_MIN_LEN {
        return None;
    }
    let mut header = [0_u8; HWINFO_HEADER_MIN_LEN];
    for (offset, slot) in header.iter_mut().enumerate() {
        let ptr = base.wrapping_add(offset);
        // SAFETY: `offset < HWINFO_HEADER_MIN_LEN <= region_size`, so `ptr`
        // lies within the mapped view.
        *slot = unsafe { ptr.read_volatile() };
    }
    if &header[0..4] != HWINFO_ACTIVE_SIGNATURE {
        return None;
    }
    let reading_offset = usize::try_from(read_u32_le(&header, 32)?).ok()?;
    let reading_size = usize::try_from(read_u32_le(&header, 36)?).ok()?;
    let reading_count = usize::try_from(read_u32_le(&header, 40)?).ok()?;
    if reading_offset < HWINFO_HEADER_MIN_LEN
        || reading_size < HWINFO_READING_MIN_LEN
        || reading_count == 0
    {
        return None;
    }
    let total_needed = reading_offset.checked_add(reading_size.checked_mul(reading_count)?)?;
    if total_needed > region_size {
        return None;
    }
    let mut bytes = vec![0_u8; total_needed];
    bytes[..HWINFO_HEADER_MIN_LEN].copy_from_slice(&header);
    for (offset, slot) in bytes.iter_mut().enumerate().skip(HWINFO_HEADER_MIN_LEN) {
        let ptr = base.wrapping_add(offset);
        // SAFETY: `offset < total_needed <= region_size`, so `ptr` lies within
        // the mapped view.
        *slot = unsafe { ptr.read_volatile() };
    }
    Some(bytes)
}

/// Parses a `Global\HWiNFO_SENS_SM2` byte buffer and returns the best CPU
/// temperature reading in degrees Celsius, if present.
// [0..4] signature "HWiS"  [32..36] reading offset (LE u32)
// [36..40] reading element size (LE u32)  [40..44] reading count (LE u32)
// Each reading element:
// [0..4] type (1 = temp)  [12..140] szLabelOrig  [268..284] szUnit  [284..292] Value (LE f64)
fn parse_hwinfo_cpu_temp_c(bytes: &[u8]) -> Option<i16> {
    if bytes.len() < HWINFO_HEADER_MIN_LEN || &bytes[0..4] != HWINFO_ACTIVE_SIGNATURE {
        return None;
    }
    let reading_offset = usize::try_from(read_u32_le(bytes, 32)?).ok()?;
    let reading_size = usize::try_from(read_u32_le(bytes, 36)?).ok()?;
    let reading_count = usize::try_from(read_u32_le(bytes, 40)?).ok()?;
    if reading_offset < HWINFO_HEADER_MIN_LEN
        || reading_size < HWINFO_READING_MIN_LEN
        || reading_count == 0
    {
        return None;
    }
    let reading_end = reading_offset.checked_add(reading_size.checked_mul(reading_count)?)?;
    if reading_end > bytes.len() {
        return None;
    }
    let mut best: Option<(u8, i16)> = None;
    for index in 0..reading_count {
        let start = reading_offset + index * reading_size;
        let elem = &bytes[start..start + reading_size];
        if read_u32_le(elem, 0) != Some(HWINFO_SENSOR_TYPE_TEMP) {
            continue;
        }
        let label = cstr_lossy(&elem[12..140]);
        let Some(priority) = hwinfo_cpu_temp_priority(&label) else {
            continue;
        };
        let unit = cstr_lossy(&elem[268..284]);
        let raw_value = read_f64_le(elem, 284)?;
        let Some(temp_c) = hwinfo_temp_to_celsius(raw_value, &unit) else {
            continue;
        };
        if best.is_none_or(|(best_prio, _)| priority < best_prio) {
            best = Some((priority, temp_c));
        }
    }
    best.map(|(_, temp_c)| temp_c)
}

/// Returns the selection priority (lower is better) for an `HWiNFO` English
/// temperature reading label, or `None` if it is not a CPU temperature.
fn hwinfo_cpu_temp_priority(label: &str) -> Option<u8> {
    let lower = label.trim().to_ascii_lowercase();
    match lower.as_str() {
        "cpu (tctl/tdie)" | "cpu package" => Some(0),
        "cpu die (average)" | "core max" | "cpu tdie" | "cpu tctl" | "cpu (tdie)" => Some(1),
        "cpu" => Some(2),
        _ if lower.starts_with("cpu ")
            && !lower.contains("vrm")
            && !lower.contains("vr ")
            && !lower.contains("soc")
            && !lower.contains("fan")
            && !lower.contains("distance")
            && !lower.contains("tjmax")
            && !lower.contains("margin") =>
        {
            Some(3)
        }
        _ => None,
    }
}

/// Converts a floating-point `HWiNFO` temperature reading (Celsius or Fahrenheit)
/// into a validated whole-degree Celsius value.
fn hwinfo_temp_to_celsius(value: f64, unit: &str) -> Option<i16> {
    if !value.is_finite() {
        return None;
    }
    let celsius = if unit.trim().ends_with(['F', 'f']) {
        (value - 32.0) * (5.0 / 9.0)
    } else {
        value
    };
    let rounded = celsius.round();
    if !(f64::from(MIN_VALID_CPU_TEMP_C)..=f64::from(MAX_VALID_CPU_TEMP_C)).contains(&rounded) {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "rounded is finite and range-checked within 1..=130"
    )]
    Some(rounded as i16)
}

/// Reads a null-terminated ANSI/ASCII string from a fixed-size C byte buffer.
fn cstr_lossy(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

/// Reads a little-endian `u32` at `offset` in `bytes`.
fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice: [u8; 4] = bytes.get(offset..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(slice))
}

/// Reads a little-endian `f64` at `offset` in `bytes`.
fn read_f64_le(bytes: &[u8], offset: usize) -> Option<f64> {
    let end = offset.checked_add(8)?;
    let slice: [u8; 8] = bytes.get(offset..end)?.try_into().ok()?;
    Some(f64::from_le_bytes(slice))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_load_percent_from_tick_deltas_computes_rounded_percentage() {
        let before = CpuTicks {
            idle: 1000,
            kernel: 2000,
            user: 500,
        };
        let after = CpuTicks {
            idle: 1250,
            kernel: 2750,
            user: 750,
        };

        // total delta = (750 + 250) = 1000; idle delta = 250; busy = 750 -> 75%.
        assert_eq!(cpu_load_percent(before, after), Some(75));
        assert_eq!(cpu_load_percent(before, before), None);
    }

    #[test]
    fn system_telemetry_reads_ram_and_clock_natively() {
        let mut telemetry = SystemTelemetry::new();
        let sample = telemetry.sample(TelemetryRequest {
            ram_percent: true,
            clock: true,
            ..TelemetryRequest::default()
        });

        assert!(sample.ram_percent.is_some_and(|pct| pct <= 100));
        assert!(
            sample
                .clock
                .is_some_and(|(h, m, s)| h < 24 && m < 60 && s <= 60)
        );
    }

    #[test]
    fn thermal_raw_to_celsius_converts_kelvin_scales_and_rejects_bogus_values() {
        assert_eq!(
            thermal_raw_to_celsius(3200, ThermalScale::TenthsKelvin),
            Some(47)
        );
        assert_eq!(thermal_raw_to_celsius(320, ThermalScale::Kelvin), Some(47));
        assert_eq!(thermal_raw_to_celsius(0, ThermalScale::TenthsKelvin), None);
        assert_eq!(
            thermal_raw_to_celsius(2730, ThermalScale::TenthsKelvin),
            None
        );
        assert_eq!(thermal_raw_to_celsius(273, ThermalScale::Kelvin), None);
        assert_eq!(
            thermal_raw_to_celsius(5000, ThermalScale::TenthsKelvin),
            None
        );
    }

    #[test]
    fn select_cpu_thermal_zone_prefers_cpu_named_zones_and_takes_hottest() {
        let zones = vec![
            (r"\_TZ.THRM".to_owned(), 42),
            (r"\_TZ.CPUZ".to_owned(), 58),
            (r"\_TZ.PKG0".to_owned(), 61),
            (r"\_TZ.BAT0".to_owned(), 70),
        ];
        assert_eq!(select_cpu_thermal_zone(&zones), Some(61));

        let generic = vec![(r"\_TZ.TZ00".to_owned(), 45), (r"\_TZ.TZ01".to_owned(), 53)];
        assert_eq!(select_cpu_thermal_zone(&generic), Some(53));
        assert_eq!(select_cpu_thermal_zone(&[]), None);
    }

    #[test]
    fn nvml_transient_failure_resets_on_pause_while_permanent_latches_stay() {
        let mut transient = SystemTelemetry {
            last_cpu_ticks: None,
            cpu_thermal: CpuThermalState::Unavailable,
            nvml: NvmlState::Failed,
        };
        transient.pause();
        assert!(matches!(transient.nvml, NvmlState::Unloaded));
        assert!(matches!(
            transient.cpu_thermal,
            CpuThermalState::Unavailable
        ));

        let mut missing = SystemTelemetry {
            last_cpu_ticks: None,
            cpu_thermal: CpuThermalState::Unloaded,
            nvml: NvmlState::MissingLibrary,
        };
        missing.pause();
        assert!(matches!(missing.nvml, NvmlState::MissingLibrary));
    }

    fn build_hwinfo_shm(signature: [u8; 4], readings: &[(u32, &str, &[u8], f64)]) -> Vec<u8> {
        let reading_offset = 64_u32;
        let reading_size = 316_u32;
        let mut buf = vec![0_u8; reading_offset as usize + reading_size as usize * readings.len()];
        buf[0..4].copy_from_slice(&signature);
        buf[32..36].copy_from_slice(&reading_offset.to_le_bytes());
        buf[36..40].copy_from_slice(&reading_size.to_le_bytes());
        let count = u32::try_from(readings.len()).unwrap();
        buf[40..44].copy_from_slice(&count.to_le_bytes());
        for (idx, &(kind, label, unit, value)) in readings.iter().enumerate() {
            let start = reading_offset as usize + idx * reading_size as usize;
            let elem = &mut buf[start..start + reading_size as usize];
            elem[0..4].copy_from_slice(&kind.to_le_bytes());
            let label_bytes = label.as_bytes();
            elem[12..12 + label_bytes.len()].copy_from_slice(label_bytes);
            elem[268..268 + unit.len()].copy_from_slice(unit);
            elem[284..292].copy_from_slice(&value.to_le_bytes());
        }
        buf
    }

    #[test]
    fn parse_hwinfo_cpu_temp_prefers_tctl_tdie_and_converts_fahrenheit() {
        let shm = build_hwinfo_shm(
            *b"HWiS",
            &[
                (HWINFO_SENSOR_TYPE_TEMP, "GPU Temperature", b"\xb0C", 61.0),
                (HWINFO_SENSOR_TYPE_TEMP, "CPU VRM", b"\xb0C", 75.0),
                (
                    HWINFO_SENSOR_TYPE_TEMP,
                    "CPU Distance to TjMAX",
                    b"\xb0C",
                    35.0,
                ),
                (HWINFO_SENSOR_TYPE_TEMP, "Core Max", b"\xb0C", 54.0),
                (HWINFO_SENSOR_TYPE_TEMP, "CPU (Tctl/Tdie)", b"\xb0C", 57.6),
                (2, "CPU (Tctl/Tdie)", b"V", 1.25),
            ],
        );
        let fahrenheit = build_hwinfo_shm(
            *b"HWiS",
            &[(HWINFO_SENSOR_TYPE_TEMP, "CPU Package", b"\xb0F", 140.0)],
        );

        assert_eq!(parse_hwinfo_cpu_temp_c(&shm), Some(58));
        assert_eq!(parse_hwinfo_cpu_temp_c(&fahrenheit), Some(60));
    }

    #[test]
    fn parse_hwinfo_cpu_temp_rejects_inactive_malformed_and_invalid_values() {
        let inactive = build_hwinfo_shm(
            *b"DEAD",
            &[(HWINFO_SENSOR_TYPE_TEMP, "CPU (Tctl/Tdie)", b"C", 58.0)],
        );
        let valid = build_hwinfo_shm(
            *b"HWiS",
            &[(HWINFO_SENSOR_TYPE_TEMP, "CPU (Tctl/Tdie)", b"C", 58.0)],
        );
        let invalid_values = build_hwinfo_shm(
            *b"HWiS",
            &[
                (HWINFO_SENSOR_TYPE_TEMP, "CPU Package", b"C", f64::NAN),
                (HWINFO_SENSOR_TYPE_TEMP, "Core Max", b"C", f64::INFINITY),
                (HWINFO_SENSOR_TYPE_TEMP, "CPU", b"C", 0.0),
                (HWINFO_SENSOR_TYPE_TEMP, "CPU Tdie", b"C", 200.0),
            ],
        );
        let mut small_elem = valid.clone();
        small_elem[36..40].copy_from_slice(&100_u32.to_le_bytes());
        let mut bad_offset = valid.clone();
        bad_offset[32..36].copy_from_slice(&16_u32.to_le_bytes());

        assert_eq!(parse_hwinfo_cpu_temp_c(&inactive), None);
        assert_eq!(parse_hwinfo_cpu_temp_c(&valid[..20]), None);
        assert_eq!(parse_hwinfo_cpu_temp_c(&valid[..valid.len() - 4]), None);
        assert_eq!(parse_hwinfo_cpu_temp_c(&invalid_values), None);
        assert_eq!(parse_hwinfo_cpu_temp_c(&small_elem), None);
        assert_eq!(parse_hwinfo_cpu_temp_c(&bad_offset), None);
    }
}
