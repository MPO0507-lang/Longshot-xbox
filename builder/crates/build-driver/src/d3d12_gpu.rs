//! Which GPU the Direct3D 12 back end takes in a game folder, and whether it can play on it, as
//! gpu/d3d12/d3d_device.cpp decides it: the launch, the shader preparation and the preparation's record all go by this one
//! answer. Windows is asked in a process of the builder's own ([`PROBE_ARG`]), as the Vulkan cache's probe is, so a driver
//! that fails or hangs does not take the builder with it.

use crate::shaders::gpu_settings;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The builder's private subcommand that lists the adapters ([`adapters`]), one line of JSON.
pub const PROBE_ARG: &str = "--probe-direct3d12-adapters";

/// A GPU that makes a Direct3D 12 device, in the order the back end looks at them (the high-performance one first).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Adapter {
    /// Its name, as Windows says it.
    pub name: String,
    /// Its maker's PCI id.
    pub vendor: u32,
    /// Its model's PCI id.
    pub device: u32,
    /// The card's PCI subsystem id.
    pub subsystem: u32,
    /// The chip's revision.
    pub revision: u32,
    /// Its driver's version, as DXGI says it.
    pub driver: String,
    /// What the back end needs that it has not (d3d_device.cpp `device_lacks`): the game starts Vulkan instead.
    pub lacks: Option<String>,
}

/// The adapter the back end takes (d3d_device.cpp `adapter_order`, gpu/vk/gpu_choice.h): the first whose name has `want`
/// (`RX_D3D12_ADAPTER`); else the GPU device row's, by its saved id, or its place when none was saved; else the first.
fn chosen<'a>(all: &'a [Adapter], want: Option<&str>, menu: usize, card: &str) -> Option<&'a Adapter> {
    if let Some(want) = want.filter(|w| !w.is_empty()) {
        return all.iter().find(|a| a.name.contains(want));
    }
    let card = card.split([' ', '\t', '\r', '\n']).next().unwrap_or("");
    let row = if card.is_empty() { menu.checked_sub(1).and_then(|i| all.get(i)) } else { of_card(all, card) };
    row.or_else(|| all.first())
}

/// The adapter a saved card id names, `<vendor>:<device>:<n>` in hex, hex and decimal: the same model's n-th, or its last
/// when there are fewer now.
fn of_card<'a>(all: &'a [Adapter], card: &str) -> Option<&'a Adapter> {
    let mut parts = card.split(':');
    let mut hex = || u32::from_str_radix(parts.next()?, 16).ok();
    let (vendor, device) = (hex()?, hex()?);
    let n: usize = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let same: Vec<&Adapter> = all.iter().filter(|a| a.vendor == vendor && a.device == device).collect();
    same.get(n).or(same.last()).copied()
}

/// What the back end does on this PC with the settings and switches of a start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    /// It plays on this GPU.
    On(Adapter),
    /// It does not start here, and the game starts Vulkan.
    Vulkan,
    /// Windows was not asked, or gave no answer.
    Unknown,
}

fn start_on(all: Option<&[Adapter]>, want: Option<&str>, row: impl FnOnce() -> (usize, String)) -> Start {
    let Some(all) = all else { return Start::Unknown };
    let (menu, card) = if want.is_some_and(|w| !w.is_empty()) { (0, String::new()) } else { row() };
    match chosen(all, want, menu, &card) {
        Some(a) if a.lacks.is_none() => Start::On(a.clone()),
        _ => Start::Vulkan,
    }
}

/// A switch as the game started in `folder` with `profile` has it: `get` (the environment and the builder's own), else the
/// file of switches, which a build's `get` does not read (the profile's `longshot_env.txt`, else the game folder's).
pub(crate) fn switch(
    folder: &Path,
    profile: Option<&Path>,
    get: &impl Fn(&str) -> Option<String>,
    name: &str,
) -> Option<String> {
    get(name).or_else(|| {
        let real = |k: &str| match k {
            "LONGSHOT_PROFILE" => profile.map(|p| folder.join(p).into_os_string()),
            _ => get(k).map(Into::into),
        };
        build_core::game_env::resolve(&real, folder, Some(folder)).get(name).map(str::to_owned)
    })
}

/// [`Start`] for the game in `folder` with `profile`.
pub(crate) fn start(folder: &Path, profile: Option<&Path>, get: &impl Fn(&str) -> Option<String>) -> Start {
    let want = switch(folder, profile, get, "RX_D3D12_ADAPTER");
    start_on(listed().as_deref(), want.as_deref(), || {
        let (mut menu, mut card) = gpu_settings(folder, profile.map(|p| folder.join(p)).as_deref());
        // (--set's row for one start wins over the saved one, its card's id with it)
        if let Some(set) = switch(folder, profile, get, "LONGSHOT_SET") {
            let (entries, _) = api::settings::run_entries::parse(&set);
            if let Some(v) = entries.get(&("system/graphics".to_owned(), "gpu_device".to_owned()))
                && let Ok(n) = v.trim().trim_matches('"').parse::<usize>()
            {
                (menu, card) = (n, String::new());
            }
        }
        (menu, card)
    })
}

/// The adapters, asked again once the answer is a minute old (a build asks several times; a driver may be updated).
#[cfg(windows)]
fn listed() -> Option<Vec<Adapter>> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    type Answer = Option<Vec<Adapter>>;
    static LAST: Mutex<Option<(Instant, Answer)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((at, answer)) = &*last
        && at.elapsed() < Duration::from_secs(60)
    {
        return answer.clone();
    }
    let answer = crate::shaders::own_probe(&[PROBE_ARG]).and_then(|line| serde_json::from_str(&line).ok());
    *last = Some((Instant::now(), answer.clone()));
    answer
}
#[cfg(not(windows))]
fn listed() -> Option<Vec<Adapter>> {
    None
}

/// The adapters as Windows lists them, asked here ([`PROBE_ARG`]'s process).
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn adapters() -> Option<Vec<Adapter>> {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::Graphics::Direct3D12::{D3D12CreateDevice, ID3D12Device};
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory2, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_CREATE_FACTORY_FLAGS,
        DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, IDXGIAdapter1, IDXGIDevice, IDXGIFactory6,
    };
    use windows::core::Interface;
    // SAFETY: plain calls of DXGI and Direct3D 12 through their bindings, each result checked before it is used.
    let factory: IDXGIFactory6 = unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }.ok()?;
    let mut all = Vec::new();
    for i in 0.. {
        // SAFETY: as above.
        let Ok(a) =
            (unsafe { factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(i, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE) })
        else {
            break;
        };
        // SAFETY: as above.
        let Ok(desc) = (unsafe { a.GetDesc1() }) else { continue };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: as above; `device` outlives the call.
        if unsafe { D3D12CreateDevice(&a, D3D_FEATURE_LEVEL_12_0, &mut device) }.is_err() {
            continue;
        }
        let Some(device) = device else { continue };
        // SAFETY: as above.
        let driver = unsafe { a.CheckInterfaceSupport(&IDXGIDevice::IID) }.unwrap_or(0) as u64;
        let end = desc.Description.iter().position(|c| *c == 0).unwrap_or(desc.Description.len());
        all.push(Adapter {
            name: String::from_utf16_lossy(&desc.Description[..end]),
            vendor: desc.VendorId,
            device: desc.DeviceId,
            subsystem: desc.SubSysId,
            revision: desc.Revision,
            driver: format!(
                "{}.{}.{}.{}",
                driver >> 48,
                (driver >> 32) & 0xffff,
                (driver >> 16) & 0xffff,
                driver & 0xffff
            ),
            lacks: lacks(&device).map(str::to_owned),
        });
    }
    Some(all)
}

/// d3d_device.cpp `device_lacks`.
#[cfg(windows)]
#[allow(unsafe_code)]
fn lacks(device: &windows::Win32::Graphics::Direct3D12::ID3D12Device) -> Option<&'static str> {
    use windows::Win32::Graphics::Direct3D12::{
        D3D_SHADER_MODEL, D3D12_FEATURE, D3D12_FEATURE_D3D12_OPTIONS, D3D12_FEATURE_D3D12_OPTIONS16,
        D3D12_FEATURE_DATA_D3D12_OPTIONS, D3D12_FEATURE_DATA_D3D12_OPTIONS16, D3D12_FEATURE_DATA_SHADER_MODEL,
        D3D12_FEATURE_SHADER_MODEL,
    };
    fn ask<T>(device: &windows::Win32::Graphics::Direct3D12::ID3D12Device, what: D3D12_FEATURE, data: &mut T) -> bool {
        // SAFETY: `data` is the structure `what` is answered in, its size given with it.
        unsafe { device.CheckFeatureSupport(what, (&raw mut *data).cast(), size_of::<T>() as u32) }.is_ok()
    }
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    if !ask(device, D3D12_FEATURE_D3D12_OPTIONS, &mut options) || options.ResourceBindingTier.0 < 3 {
        return Some("resource binding tier 3");
    }
    // (6.6 asked for: a runtime or a driver with less answers with its own, or not at all)
    let mut model = D3D12_FEATURE_DATA_SHADER_MODEL { HighestShaderModel: D3D_SHADER_MODEL(0x66) };
    if !ask(device, D3D12_FEATURE_SHADER_MODEL, &mut model) || model.HighestShaderModel.0 < 0x66 {
        return Some("shader model 6.6");
    }
    let mut heaps = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
    if !ask(device, D3D12_FEATURE_D3D12_OPTIONS16, &mut heaps) || !heaps.GPUUploadHeapSupported.as_bool() {
        return Some("GPU upload heaps (resizable BAR turned on, and Windows 11)");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, vendor: u32, device: u32) -> Adapter {
        Adapter { name: name.into(), vendor, device, driver: "32.0.1.2".into(), ..Adapter::default() }
    }

    #[test]
    fn the_gpu_is_the_one_the_back_end_takes() {
        let all = [
            card("NVIDIA GeForce RTX 4070", 0x10de, 0x2786),
            card("Intel(R) Arc(TM) A750 Graphics", 0x8086, 0x56a1),
            card("Intel(R) Arc(TM) A750 Graphics", 0x8086, 0x56a1),
        ];
        let is = |want: Option<&str>, menu, id: &str| {
            chosen(&all, want, menu, id).map(|a| all.iter().position(|b| std::ptr::eq(a, b)).unwrap())
        };
        assert_eq!(is(None, 0, ""), Some(0), "Auto: the high-performance one");
        assert_eq!(is(None, 2, ""), Some(1), "a place, with no card saved");
        assert_eq!(is(None, 9, ""), Some(0), "a place past them: Auto");
        assert_eq!(is(None, 1, "8086:56a1:1"), Some(2), "the saved card wins over its place");
        assert_eq!(is(None, 1, "8086:56a1:5"), Some(2), "the same model's last");
        assert_eq!(is(None, 2, "1002:7480:0"), Some(0), "a card taken out: Auto");
        assert_eq!(is(Some("Arc"), 1, "10de:2786:0"), Some(1), "RX_D3D12_ADAPTER wins over the row");
        assert_eq!(is(Some("Radeon"), 0, ""), None, "and takes no other");
    }

    #[test]
    fn a_gpu_the_back_end_cannot_start_on_plays_vulkan() {
        let mut all = [card("A", 1, 1), card("B", 2, 2)];
        let row = |n| move || (n, String::new());
        assert_eq!(start_on(Some(&all), None, row(0)), Start::On(all[0].clone()));
        all[0].lacks = Some("shader model 6.6".into());
        assert_eq!(start_on(Some(&all), None, row(0)), Start::Vulkan, "the game does not go on to the next one");
        assert_eq!(start_on(Some(&all), None, row(2)), Start::On(all[1].clone()));
        assert_eq!(start_on(Some(&all), Some("C"), row(2)), Start::Vulkan, "none of that name");
        assert_eq!(start_on(Some(&[]), None, row(0)), Start::Vulkan);
        assert_eq!(start_on(None, None, row(0)), Start::Unknown);
    }

    #[test]
    fn a_build_reads_the_switches_the_game_starts_with() {
        let d = crate::scratch("d3d12-switches");
        let profile = d.join("profile");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(profile.join("longshot_env.txt"), "RX_D3D12=0\n").unwrap();
        let none = |_: &str| None;
        assert_eq!(switch(&d, Some(&profile), &none, "RX_D3D12").as_deref(), Some("0"));
        assert_eq!(switch(&d, None, &none, "RX_D3D12"), None);
        let set = |k: &str| (k == "RX_D3D12").then(|| "1".to_string());
        assert_eq!(switch(&d, Some(&profile), &set, "RX_D3D12").as_deref(), Some("1"), "the environment first");
    }
}
