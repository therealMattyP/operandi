//! Match the render device to the physical viewport adapter.
use super::*;

impl ViewportGpu {
    pub(crate) fn matches_render_device(
        &self,
        card: &operandi_cycles::render_card::DeviceRequest,
    ) -> bool {
        let Some(name) = card.gpu.as_deref() else {
            return false;
        };
        let metal_id = card.metal_registry_id;
        if metal_id != 0 {
            #[cfg(target_os = "macos")]
            {
                // SAFETY: only reading the borrowed device's immutable registry id.
                return unsafe { self.state.device.as_hal::<wgpu::hal::api::Metal>() }
                    .is_some_and(|hal| hal.raw_device().lock().registry_id() == metal_id);
            }
            #[cfg(not(target_os = "macos"))]
            return false;
        }
        #[cfg(not(target_os = "macos"))]
        {
            let render = render_pcis(&card.device_id);
            if !render.is_empty()
                && let Some(view) = viewport_pci(&self.state)
            {
                return render.contains(&view);
            }
        }
        let info = self.state.adapter.get_info();
        // A model name is only an identity when unique on this backend.
        let matching = self
            .state
            .available_adapters
            .iter()
            .map(|a| a.get_info())
            .filter(|a| a.backend == info.backend && a.name.eq_ignore_ascii_case(name))
            .count();
        !name.is_empty() && info.name.eq_ignore_ascii_case(name) && matching == 1
    }
}

/// The PCI slots of the cards a render uses. Several cards sharing a
/// render arrive as their ids joined with "|" (the bridge's
/// `reported_device_ids`); the viewport shares the render's memory when its
/// card is any of them.
#[cfg(any(test, not(target_os = "macos")))]
fn render_pcis(ids: &str) -> Vec<[u32; 3]> {
    ids.split('|').filter_map(cycles_pci).collect()
}

/// CUDA, HIP and oneAPI append the PCI address to Cycles' persistent id.
/// OptiX uses its CUDA device's id with a backend suffix.
#[cfg(any(test, not(target_os = "macos")))]
fn cycles_pci(id: &str) -> Option<[u32; 3]> {
    let id = id
        .strip_prefix("CUDA_")
        .or_else(|| id.strip_prefix("HIP_"))
        .or_else(|| id.strip_prefix("ONEAPI_"))?;
    let id = id.strip_suffix("_OptiX").unwrap_or(id);
    let (_, address) = id.rsplit_once('_')?;
    let mut parts = address.strip_suffix(".0").unwrap_or(address).split(':');
    let mut part = || u32::from_str_radix(parts.next()?, 16).ok();
    let address = [part()?, part()?, part()?];
    (parts.next().is_none() && address[1] <= 255 && address[2] <= 31).then_some(address)
}

#[cfg(not(target_os = "macos"))]
fn viewport_pci(state: &egui_wgpu::RenderState) -> Option<[u32; 3]> {
    let slot = vulkan_pci(state);
    #[cfg(target_os = "windows")]
    let slot = slot.or_else(|| dx12_pci(state));
    slot
}

#[cfg(not(target_os = "macos"))]
fn vulkan_pci(state: &egui_wgpu::RenderState) -> Option<[u32; 3]> {
    use ash::vk;
    // SAFETY: read immutable properties of wgpu's physical device through
    // its owning instance, checking the driver's extensions before chaining.
    unsafe {
        let hal = state.device.as_hal::<wgpu::hal::api::Vulkan>()?;
        let instance = hal.shared_instance();
        let device = hal.raw_physical_device();
        let extensions = instance
            .raw_instance()
            .enumerate_device_extension_properties(device)
            .ok()?;
        if !extensions
            .iter()
            .any(|e| e.extension_name_as_c_str().ok() == Some(ash::ext::pci_bus_info::NAME))
            || !instance
                .extensions()
                .contains(&ash::khr::get_physical_device_properties2::NAME)
        {
            return None;
        }
        let query = ash::khr::get_physical_device_properties2::Instance::new(
            instance.entry(),
            instance.raw_instance(),
        );
        let mut pci = vk::PhysicalDevicePCIBusInfoPropertiesEXT::default();
        let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut pci);
        query.get_physical_device_properties2(device, &mut props);
        Some([pci.pci_domain, pci.pci_bus, pci.pci_device])
    }
}

#[cfg(target_os = "windows")]
fn dx12_pci(state: &egui_wgpu::RenderState) -> Option<[u32; 3]> {
    use windows::Wdk::Graphics::Direct3D::*;
    // SAFETY: borrow wgpu's adapter, open its LUID for this synchronous
    // query, give the driver a correctly sized stack output, and close it.
    unsafe {
        let hal = state.adapter.as_hal::<wgpu::hal::api::Dx12>()?;
        let mut open = D3DKMT_OPENADAPTERFROMLUID {
            AdapterLuid: hal.raw_adapter().GetDesc1().ok()?.AdapterLuid,
            ..Default::default()
        };
        D3DKMTOpenAdapterFromLuid(&mut open).ok().ok()?;
        let mut address = D3DKMT_ADAPTERADDRESS::default();
        let result = D3DKMTQueryAdapterInfo(&mut D3DKMT_QUERYADAPTERINFO {
            hAdapter: open.hAdapter,
            Type: KMTQAITYPE_ADAPTERADDRESS,
            pPrivateDriverData: (&raw mut address).cast(),
            PrivateDriverDataSize: std::mem::size_of_val(&address) as u32,
        });
        let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
            hAdapter: open.hAdapter,
        });
        result.ok().ok()?;
        Some([0, address.BusNumber, address.DeviceNumber])
    }
}

#[cfg(test)]
mod tests {
    use super::{cycles_pci, render_pcis};
    #[test]
    fn freeze_device_matches_the_physical_slot_for_identical_card_models() {
        assert_eq!(cycles_pci("CUDA_GPU_0000:af:01_OptiX"), Some([0, 175, 1]));
        assert_ne!(
            cycles_pci("HIP_GPU_0000:03:00"),
            cycles_pci("HIP_GPU_0000:04:00")
        );
        assert_eq!(
            cycles_pci("ONEAPI_Level-Zero_Intel Arc_0000:03:00.0"),
            Some([0, 3, 0])
        );
        assert_eq!(cycles_pci("CPU"), None);
        assert_eq!(cycles_pci("CUDA_no_pci_address"), None);
    }

    #[test]
    fn several_render_cards_each_count_for_the_viewport_match() {
        assert_eq!(
            render_pcis("CUDA_GPU_0000:01:00_OptiX|CUDA_GPU_0000:02:00_OptiX"),
            vec![[0, 1, 0], [0, 2, 0]]
        );
        assert_eq!(render_pcis("HIP_GPU_0000:03:00"), vec![[0, 3, 0]]);
        assert!(render_pcis("CPU").is_empty());
    }
}
