//! Welche Ausgabegeräte es gibt und welches davon der Standard ist.
//!
//! Zum Umstellen bietet Windows keine öffentliche Schnittstelle an. `IPolicyConfig` ist die, die auch die Einstellungen
//! von Windows benutzen, seit Windows 7 unverändert.
use crate::scene::Device;
use crate::text::tf;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, ERole, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCommunications, eConsole,
    eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, PCWSTR, Result, interface};

const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Nur `set_default_endpoint` wird gebraucht. Die anderen stehen hier, weil ihre Reihenfolge zählt.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn get_mix_format(&self) -> HRESULT;
    fn get_device_format(&self) -> HRESULT;
    fn reset_device_format(&self) -> HRESULT;
    fn set_device_format(&self) -> HRESULT;
    fn get_processing_period(&self) -> HRESULT;
    fn set_processing_period(&self) -> HRESULT;
    fn get_share_mode(&self) -> HRESULT;
    fn set_share_mode(&self) -> HRESULT;
    fn get_property_value(&self) -> HRESULT;
    fn set_property_value(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

/// Einmal in jedem Thread, der dieses Modul benutzt.
pub fn set_up_thread() {
    // SAFETY: ohne Zeiger; hat der Thread COM schon, ist nichts zu tun
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    // SAFETY: Klasse und Schnittstelle gehören zusammen
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn id(device: &IMMDevice) -> Result<String> {
    // SAFETY: GetId liefert einen Text mit 0 am Ende, der danach freizugeben ist
    unsafe {
        let id = device.GetId()?;
        let text = String::from_utf16_lossy(id.as_wide());
        CoTaskMemFree(Some(id.0.cast_const().cast()));
        Ok(text)
    }
}

fn name(device: &IMMDevice) -> Result<String> {
    // SAFETY: der Wert gibt seinen Speicher beim Verlassen selbst frei
    unsafe { Ok(device.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string()) }
}

pub fn devices() -> Result<Vec<Device>> {
    // SAFETY: nur Aufrufe an Objekte, die hier leben
    unsafe {
        let all = enumerator()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        // ein Gerät, das gerade verschwindet, fehlt einfach
        let read = |index| -> Result<Device> {
            let device = all.Item(index)?;
            Ok(Device { id: id(&device)?, name: name(&device)? })
        };
        Ok((0..all.GetCount()?).filter_map(|index| read(index).ok()).collect())
    }
}

fn standard(role: ERole) -> Option<String> {
    // SAFETY: wie oben; ohne Gerät kommt ein Fehler
    unsafe { enumerator().ok()?.GetDefaultAudioEndpoint(eRender, role).ok().and_then(|device| id(&device).ok()) }
}

/// Kennung der Standardausgabe.
pub fn current() -> Option<String> {
    standard(eConsole)
}

/// Macht das Gerät zur Standardausgabe. Wer für Anrufe bewusst ein anderes Gerät gewählt hat, behält es.
pub fn make_current(device: &Device) -> std::result::Result<(), String> {
    let calls_too = standard(eCommunications) == current();
    let id = HSTRING::from(&device.id);
    let set = || -> Result<()> {
        // SAFETY: die Schnittstelle ist oben beschrieben, `id` lebt länger als die Aufrufe
        unsafe {
            let config: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
            for role in [eConsole, eMultimedia] {
                config.set_default_endpoint(PCWSTR(id.as_ptr()), role).ok()?;
            }
            if calls_too {
                config.set_default_endpoint(PCWSTR(id.as_ptr()), eCommunications).ok()?;
            }
        }
        Ok(())
    };
    set().map_err(|error| {
        tf!(
            "„{}“ ließ sich nicht als Ausgabe einstellen. ({error})",
            "“{}” could not be set as the output. ({error})",
            device.name
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Liest nur. Auf Rechnern ohne Ton, wie in der CI, gibt es keine Geräte.
    #[test]
    fn the_standard_is_one_of_the_devices() {
        set_up_thread();
        let all = devices().unwrap_or_default();
        assert!(all.iter().all(|device| !device.id.is_empty() && !device.name.is_empty()), "{all:?}");
        if let Some(current) = current() {
            assert!(all.iter().any(|device| device.id == current), "{all:?}");
        }
    }
}
