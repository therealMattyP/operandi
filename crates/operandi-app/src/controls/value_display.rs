//! How colour components and 0–1 factors are shown and typed
//! (Preferences > Input > Distance Units: Color Unit System, Factor or
//! Range). The values themselves stay 0–1; only the fields change.
use eframe::egui::{Response, Ui};
use serde::{Deserialize, Serialize};
use std::cell::Cell;

/// Color Unit System: how colour components are shown and typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorUnits {
    /// 0–1, may exceed 1. Provisional default: the fields so far.
    #[default]
    FloatingPoint,
    Percentage,
    /// 0–255.
    Integer,
    /// 00–ff per channel.
    Hexadecimal,
}
impl ColorUnits {
    pub const ALL: [Self; 4] = [
        Self::FloatingPoint,
        Self::Percentage,
        Self::Integer,
        Self::Hexadecimal,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::FloatingPoint => "Floating Point",
            Self::Percentage => "Percentage",
            Self::Integer => "Integer (0–255)",
            Self::Hexadecimal => "Hexadecimal",
        }
    }
}

/// Factor or Range: 0–1 factors as percentages or plain numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FactorDisplay {
    /// Provisional default: the fields so far.
    #[default]
    Percentage,
    Float,
}

thread_local! {
    /// The next value field shows "(mixed)" (UIC-118).
    static MIXED_NEXT: Cell<bool> = const { Cell::new(false) };
    /// The next "(mixed)" field belongs to several Shader Tree layers
    /// (MLE): typed only, and a commit is reported (`note_mixed_commit`).
    static MIXED_LAYERS: Cell<bool> = const { Cell::new(false) };
    /// A "(mixed)" field was committed this frame (typed and accepted,
    /// picked, clicked), even to the value the first layer already had.
    static MIXED_COMMIT: Cell<bool> = const { Cell::new(false) };
    static CURRENT: Cell<(ColorUnits, FactorDisplay)> =
        const { Cell::new((ColorUnits::FloatingPoint, FactorDisplay::Percentage)) };
    /// "Display colour values in display space" (A7): colour numbers are
    /// shown and typed display-encoded; stored values stay linear.
    static DISPLAY_SPACE: Cell<bool> = const { Cell::new(true) };
    /// A Color Unit System chosen in the colour picker's Options, for the
    /// app to write into Preferences (it is the same preference).
    static PICKED_UNITS: Cell<Option<ColorUnits>> = const { Cell::new(None) };
}
/// The next value field (number box, checkbox, dropdown) shows "(mixed)"
/// because the selected items disagree (UIC-118). Editing it writes the new
/// value to every selected item.
pub(crate) fn mixed(mixed: bool) {
    MIXED_NEXT.with(|c| c.set(mixed));
}
/// Takes the pending "(mixed)" flag (value fields call this once).
pub(crate) fn take_mixed() -> bool {
    take_mixed_layers().0
}
/// The next value field is "(mixed)" over several Shader Tree layers
/// (MLE-04): a number field is typed only while it shows "(mixed)"
/// (MLE-Q2 not measured yet), and a commit is reported.
pub(crate) fn mixed_layers(mixed: bool) {
    MIXED_NEXT.with(|c| c.set(mixed));
    MIXED_LAYERS.with(|c| c.set(mixed));
}
/// Takes the pending flags: (mixed, over several Shader Tree layers).
pub(crate) fn take_mixed_layers() -> (bool, bool) {
    let layers = MIXED_LAYERS.with(|c| c.replace(false));
    (MIXED_NEXT.with(|c| c.replace(false)), layers)
}
/// A "(mixed)" field over several layers was committed (MLE-05..07).
pub(crate) fn note_mixed_commit() {
    MIXED_COMMIT.with(|c| c.set(true));
}
/// Takes the commit flag of `note_mixed_commit`.
pub(crate) fn take_mixed_commit() -> bool {
    MIXED_COMMIT.with(|c| c.replace(false))
}
/// Whether the next value field is "(mixed)", without taking the flag.
pub(crate) fn is_mixed() -> bool {
    MIXED_NEXT.with(Cell::get)
}
/// What a mixed field shows (UIC-118).
pub(crate) const MIXED: &str = "(mixed)";
pub fn set(color: ColorUnits, factor: FactorDisplay) {
    CURRENT.with(|c| c.set((color, factor)));
}
fn current() -> (ColorUnits, FactorDisplay) {
    CURRENT.with(Cell::get)
}
/// Factors show as percentages (else as plain 0–1 numbers).
pub fn factor_is_percent() -> bool {
    current().1 == FactorDisplay::Percentage
}
pub fn color_units() -> ColorUnits {
    current().0
}
/// The colour picker's Options changed the Color Unit System: show it at
/// once and let the app save it.
pub fn pick_color_units(units: ColorUnits) {
    CURRENT.with(|c| c.set((units, c.get().1)));
    PICKED_UNITS.with(|p| p.set(Some(units)));
}
/// A unit choice made in the picker since the last call.
pub fn take_picked_color_units() -> Option<ColorUnits> {
    PICKED_UNITS.with(Cell::take)
}
pub fn set_display_space(on: bool) {
    DISPLAY_SPACE.with(|c| c.set(on));
}
pub fn display_space() -> bool {
    DISPLAY_SPACE.with(Cell::get)
}

/// A stored (linear) component as the number the fields show.
pub fn to_shown(value: f64) -> f64 {
    if display_space() {
        operandi_core::colour_math::linear_to_srgb(value.max(0.))
    } else {
        value
    }
}
/// A shown number back to the stored (linear) component.
pub fn from_shown(value: f64) -> f64 {
    if display_space() {
        operandi_core::colour_math::srgb_to_linear(value.max(0.))
    } else {
        value
    }
}

/// One colour component as text in `units` (the swatch numbers, A1/A6).
/// Hexadecimal clips to ff; the others show HDR values above the top.
pub fn format_color(value: f64, units: ColorUnits) -> String {
    format_color_raw(to_shown(value), units)
}

/// `format_color` without the display-space conversion (values that are
/// already display-encoded, such as theme colours).
pub fn format_color_raw(v: f64, units: ColorUnits) -> String {
    match units {
        ColorUnits::FloatingPoint => format!("{v:.2}"),
        ColorUnits::Percentage => format!("{:.1}%", v * 100.),
        ColorUnits::Integer => format!("{}", (v * 255.).round().max(0.) as u64),
        ColorUnits::Hexadecimal => format!("{:02x}", (v.clamp(0., 1.) * 255.).round() as u64),
    }
}

/// A colour component field over `value` (0–1, up to `max`).
pub fn color_component(ui: &mut Ui, value: &mut f64, max: f64) -> Response {
    match current().0 {
        ColorUnits::FloatingPoint => ui.add(
            crate::numeric_tab::DragValue::new(value)
                .range(0.0..=max)
                .speed(0.005)
                .max_decimals(2),
        ),
        ColorUnits::Percentage => scaled(ui, value, max, 100., "%", 1),
        ColorUnits::Integer => scaled(ui, value, max, 255., "", 0),
        ColorUnits::Hexadecimal => {
            let mut shown = (*value * 255.).round();
            let response = ui.add(
                crate::numeric_tab::DragValue::new(&mut shown)
                    .range(0.0..=(max * 255.).round())
                    .speed(1.)
                    .custom_formatter(|v, _| format!("{:02x}", v.round().max(0.) as u64))
                    .custom_parser(parse_hex),
            );
            if response.changed() {
                *value = shown / 255.;
            }
            response
        }
    }
}

/// A 0–1 factor field (`lo`..=`hi` in factor terms).
pub fn factor(ui: &mut Ui, value: &mut f64, lo: f64, hi: f64) -> Response {
    match current().1 {
        FactorDisplay::Percentage => {
            let mut shown = *value * 100.;
            let response = ui.add(
                crate::numeric_tab::DragValue::new(&mut shown)
                    .range(lo * 100.0..=hi * 100.0)
                    .speed(0.5)
                    .max_decimals(1)
                    .suffix("%"),
            );
            if response.changed() {
                *value = (shown / 100.).clamp(lo, hi);
            }
            response
        }
        FactorDisplay::Float => ui.add(
            crate::numeric_tab::DragValue::new(value)
                .range(lo..=hi)
                .speed(0.005)
                .max_decimals(2),
        ),
    }
}

/// Typed hexadecimal (`80`, `#ff`) as 0–255.
fn parse_hex(text: &str) -> Option<f64> {
    u64::from_str_radix(text.trim().trim_start_matches('#'), 16)
        .ok()
        .map(|v| v as f64)
}

fn scaled(
    ui: &mut Ui,
    value: &mut f64,
    max: f64,
    scale: f64,
    suffix: &str,
    decimals: usize,
) -> Response {
    let mut shown = *value * scale;
    let response = ui.add(
        crate::numeric_tab::DragValue::new(&mut shown)
            .range(0.0..=max * scale)
            .speed(if decimals == 0 { 1. } else { 0.5 })
            .max_decimals(decimals)
            .suffix(suffix),
    );
    if response.changed() {
        *value = shown / scale;
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Context};

    #[test]
    fn every_unit_choice_draws_without_changing_the_value() {
        let ctx = Context::default();
        for colour in ColorUnits::ALL {
            for f in [FactorDisplay::Percentage, FactorDisplay::Float] {
                set(colour, f);
                let (mut c, mut k) = (0.5, 0.25);
                let _ = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        color_component(ui, &mut c, 1.);
                        factor(ui, &mut k, 0., 1.);
                    });
                });
                assert_eq!((c, k), (0.5, 0.25), "{colour:?} {f:?}");
            }
        }
        set(ColorUnits::FloatingPoint, FactorDisplay::Percentage);
        assert_eq!(parse_hex("ff"), Some(255.));
        assert_eq!(parse_hex(" #80"), Some(128.));
        assert_eq!(parse_hex("zz"), None);
    }

    /// CN-06: each Color Unit System shows the same value.
    #[test]
    fn cn06_units_format_and_parse() {
        // Stored values shown as they are (display space off).
        set_display_space(false);
        let shown: Vec<String> = ColorUnits::ALL
            .iter()
            .map(|&u| format_color(0.5, u))
            .collect();
        assert_eq!(shown, ["0.50", "50.0%", "128", "80"]);
        // HDR shows above the top except in hex, which clips.
        assert_eq!(format_color(2., ColorUnits::Integer), "510");
        assert_eq!(format_color(2., ColorUnits::Hexadecimal), "ff");
        // Display space: numbers are encoded, storage stays linear.
        set_display_space(true);
        assert_eq!(format_color(0.214_041, ColorUnits::FloatingPoint), "0.50");
        assert!((from_shown(0.5) - 0.214_041).abs() < 1e-5);
    }
}
