//! Which device Cycles renders on: the user's Preferences > Rendering >
//! Render Device choice. It belongs to the machine, not the scene, so it is
//! one process-wide setting that every render (final, Preview, material
//! thumbnails) reads when it hands its settings to the library. A render
//! whose own settings say `gpu: false` (tests, CPU-only jobs) stays on the
//! CPU whatever the choice.
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// The user's render device choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceChoice {
    /// The best graphics card, skipping cards built into the processor
    /// (often slower than the processor itself); the CPU when none is left.
    #[default]
    Auto,
    /// Always the processor.
    Cpu,
    /// The best graphics card, built-in ones included; the CPU when there
    /// is no graphics card at all.
    Gpu,
}

/// `OcSettings.use_gpu` values (OC_DEVICE_* in operandi_cycles.h).
const OC_DEVICE_CPU: u32 = 0;
const OC_DEVICE_AUTO: u32 = 1;
const OC_DEVICE_GPU: u32 = 2;

static CHOICE: AtomicU8 = AtomicU8::new(0);

/// Use Every Graphics Card: on (the default) lets every card of the best
/// card's kind share each picture; off keeps to the best card alone.
static COMBINE_CARDS: AtomicBool = AtomicBool::new(true);

impl DeviceChoice {
    const ALL: [DeviceChoice; 3] = [DeviceChoice::Auto, DeviceChoice::Cpu, DeviceChoice::Gpu];

    fn index(self) -> u8 {
        DeviceChoice::ALL
            .iter()
            .position(|&c| c == self)
            .unwrap_or(0) as u8
    }

    /// The library's device code for a render whose settings allow a
    /// graphics card when `gpu_allowed`.
    pub fn ffi_code(self, gpu_allowed: bool) -> u32 {
        match (gpu_allowed, self) {
            (false, _) | (true, DeviceChoice::Cpu) => OC_DEVICE_CPU,
            (true, DeviceChoice::Auto) => OC_DEVICE_AUTO,
            (true, DeviceChoice::Gpu) => OC_DEVICE_GPU,
        }
    }
}

/// Set the choice every later render uses (the app sets it from its
/// preferences).
pub fn set_device_choice(choice: DeviceChoice) {
    CHOICE.store(choice.index(), Ordering::Relaxed);
}

/// Set whether later renders combine graphics cards (the app sets it from
/// its preferences).
pub fn set_combine_cards(combine: bool) {
    COMBINE_CARDS.store(combine, Ordering::Relaxed);
}

/// Whether renders combine every matching graphics card now.
pub fn combine_cards() -> bool {
    COMBINE_CARDS.load(Ordering::Relaxed)
}

/// What the render window shows as a Cycles picture's device: the device
/// Cycles names, plus why it is the processor when the user's choice let it
/// use a graphics card. Without the note a build with no graphics card
/// support (or a card Cycles can't render on) quietly renders on the CPU
/// and the user can't tell why their choice did nothing.
pub fn device_label(
    device: &str,
    used_gpu: bool,
    gpu_allowed: bool,
    choice: DeviceChoice,
) -> String {
    let wanted_gpu = choice.ffi_code(gpu_allowed) != OC_DEVICE_CPU;
    if used_gpu || !wanted_gpu {
        return device.to_string();
    }
    let note = match choice {
        DeviceChoice::Gpu => NO_CARD_NOTE,
        _ => NO_SEPARATE_CARD_NOTE,
    };
    format!("{device} ({note})")
}

/// The fallback notes (`device_label`). Automatic skips cards built into
/// the processor, so it says "separate".
const NO_CARD_NOTE: &str = "no graphics card Cycles can render on";
const NO_SEPARATE_CARD_NOTE: &str = "no separate graphics card Cycles can render on";

/// The choice renders use now.
/// CP-42 Denoiser (Preferences > Rendering, per computer; Jason
/// 2026-12-20): Automatic is OptiX when this computer has an OptiX card,
/// otherwise Open Image Denoise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DenoiserChoice {
    #[default]
    Automatic,
    OpenImageDenoise,
    Optix,
}

impl DenoiserChoice {
    pub const ALL: [DenoiserChoice; 3] = [
        DenoiserChoice::Automatic,
        DenoiserChoice::OpenImageDenoise,
        DenoiserChoice::Optix,
    ];

    /// `OcSettings.denoiser` (OC_DENOISER_* in operandi_cycles.h).
    pub fn ffi_code(self) -> u32 {
        match self {
            DenoiserChoice::Automatic => 0,
            DenoiserChoice::OpenImageDenoise => 1,
            DenoiserChoice::Optix => 2,
        }
    }

    fn from_code(code: u8) -> Self {
        DenoiserChoice::ALL
            .get(code as usize)
            .copied()
            .unwrap_or_default()
    }
}

static DENOISER: AtomicU8 = AtomicU8::new(0);
/// CP-43 Denoise on Graphics Card: on (the default) denoises on the
/// render's graphics card when it can; off always denoises on the CPU.
static DENOISE_ON_GPU: AtomicBool = AtomicBool::new(true);

/// Set the denoiser and whether it may use the graphics card, for every
/// later render (the app sets them from its preferences).
pub fn set_denoiser(choice: DenoiserChoice, on_gpu: bool) {
    DENOISER.store(choice.ffi_code() as u8, Ordering::Relaxed);
    DENOISE_ON_GPU.store(on_gpu, Ordering::Relaxed);
}

pub fn denoiser() -> DenoiserChoice {
    DenoiserChoice::from_code(DENOISER.load(Ordering::Relaxed))
}

pub fn denoise_on_gpu() -> bool {
    DENOISE_ON_GPU.load(Ordering::Relaxed)
}

pub fn device_choice() -> DeviceChoice {
    let i = CHOICE.load(Ordering::Relaxed) as usize;
    DeviceChoice::ALL.get(i).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denoiser_choice_round_trips() {
        for c in DenoiserChoice::ALL {
            assert_eq!(DenoiserChoice::from_code(c.ffi_code() as u8), c);
        }
        assert_eq!(DenoiserChoice::from_code(9), DenoiserChoice::Automatic);
    }

    #[test]
    fn codes_match_the_library() {
        assert_eq!(DeviceChoice::Auto.ffi_code(true), OC_DEVICE_AUTO);
        assert_eq!(DeviceChoice::Gpu.ffi_code(true), OC_DEVICE_GPU);
        assert_eq!(DeviceChoice::Cpu.ffi_code(true), OC_DEVICE_CPU);
        for c in DeviceChoice::ALL {
            assert_eq!(
                c.ffi_code(false),
                OC_DEVICE_CPU,
                "gpu: false always means the CPU"
            );
        }
    }

    #[test]
    fn cpu_fallback_says_why() {
        let cpu = "AMD Ryzen 9 7950X";
        assert_eq!(
            device_label(cpu, false, true, DeviceChoice::Gpu),
            format!("{cpu} ({NO_CARD_NOTE})")
        );
        assert_eq!(
            device_label(cpu, false, true, DeviceChoice::Auto),
            format!("{cpu} ({NO_SEPARATE_CARD_NOTE})")
        );
        // The CPU was what was asked for: nothing to explain.
        assert_eq!(device_label(cpu, false, true, DeviceChoice::Cpu), cpu);
        assert_eq!(device_label(cpu, false, false, DeviceChoice::Gpu), cpu);
        // A graphics card rendered it.
        let card = "NVIDIA GeForce RTX 5070 (OptiX)";
        assert_eq!(device_label(card, true, true, DeviceChoice::Gpu), card);
    }

    #[test]
    fn index_round_trips() {
        for c in DeviceChoice::ALL {
            assert_eq!(DeviceChoice::ALL[c.index() as usize], c);
        }
    }
}
