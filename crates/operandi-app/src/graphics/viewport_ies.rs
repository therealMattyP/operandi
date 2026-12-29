//! Photometric light profiles for the Advanced viewport (LP-PH): the IES
//! file's light distribution, resampled to a fixed grid and divided by its
//! peak, so the shader dims the light by direction. Cycles reads the same
//! file; the viewport matches it on Intensity at the peak direction.
//!
//! The light table (`viewport_lighting.wgsl`) carries each distinct table
//! once, after the shadow projections, and a light's record points at it.
//! Angles follow Cycles: vertical 0° down the light's −Z, horizontal 0°
//! along its local −Y and 90° along −X (`light_tier2_ui::ies_direction`).
use super::viewport_lighting::Light;
use operandi_core::photometry::Photometry;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// Vertical samples, one per degree from straight down (0°) to straight up.
const VERTICAL_SAMPLES: usize = 181;
/// Horizontal samples for a file that isn't the same all round (5° apart).
const HORIZONTAL_SAMPLES: usize = 72;
/// The light record's row and column that hold the table's offset.
const OFFSET_ROW: usize = 4;
const OFFSET_COLUMN: usize = 3;

/// A profile packed for the light table: a header row (vertical count,
/// horizontal count), then candela ÷ peak, four per row, horizontal angle
/// major (`h * vertical + v`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct IesTable {
    pub rows: Vec<[f32; 4]>,
}

impl IesTable {
    /// Resample `file`; `None` for a file with no light.
    pub(crate) fn new(file: &Photometry) -> Option<IesTable> {
        let peak = file.peak_candela();
        if !(peak > 0.0 && peak.is_finite()) {
            return None;
        }
        // A file with one horizontal angle (or a last angle of 0°) is the
        // same all round: one column is exact.
        let round = file.horizontal.last().is_none_or(|h| *h <= 0.0);
        let horizontal = if round { 1 } else { HORIZONTAL_SAMPLES };
        let values: Vec<f32> = (0..horizontal)
            .flat_map(|h| {
                let h = h as f64 * 360.0 / horizontal as f64;
                (0..VERTICAL_SAMPLES).map(move |v| (file.sample(v as f64, h) / peak) as f32)
            })
            .collect();
        let mut rows = vec![[VERTICAL_SAMPLES as f32, horizontal as f32, 0.0, 0.0]];
        rows.extend(values.chunks(4).map(|c| {
            let mut row = [0.0; 4];
            row[..c.len()].copy_from_slice(c);
            row
        }));
        Some(IesTable { rows })
    }
}

/// A file's table, with the parse it came from.
type Built = (Rc<Photometry>, Option<Arc<IesTable>>);

thread_local! {
    /// Tables by file path: a file read again (Browse...) is a new parse
    /// and so builds a new table.
    static TABLES: RefCell<HashMap<String, Built>> = RefCell::new(HashMap::new());
}

/// The table for the photometry file at `path`, built once per read.
pub(crate) fn table(path: &str) -> Option<Arc<IesTable>> {
    let file = crate::light_tier2_ui::photometry(path)?;
    TABLES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((read, table)) = cache.get(path)
            && Rc::ptr_eq(read, &file)
        {
            return table.clone();
        }
        let table = IesTable::new(&file).map(Arc::new);
        cache.insert(path.to_string(), (file, table.clone()));
        table
    })
}

/// The rows the distinct tables of `lights` take.
pub(crate) fn rows_needed(lights: &[Light]) -> usize {
    distinct(lights).iter().map(|t| t.rows.len()).sum()
}

fn distinct(lights: &[Light]) -> Vec<&Arc<IesTable>> {
    let mut out: Vec<&Arc<IesTable>> = Vec::new();
    for table in lights.iter().filter_map(|l| l.profile.as_ref()) {
        if !out.iter().any(|t| Arc::ptr_eq(t, table)) {
            out.push(table);
        }
    }
    out
}

/// Append each distinct table of `lights` to `packet` once and point the
/// records (one header row, then six rows per light) at them.
pub(crate) fn append_tables(packet: &mut Vec<[f32; 4]>, lights: &[Light]) {
    let mut written: Vec<(&Arc<IesTable>, usize)> = Vec::new();
    for (j, light) in lights.iter().enumerate() {
        let Some(table) = &light.profile else {
            continue;
        };
        let at = match written.iter().find(|(t, _)| Arc::ptr_eq(t, table)) {
            Some((_, at)) => *at,
            None => {
                let at = packet.len();
                packet.extend_from_slice(&table.rows);
                written.push((table, at));
                at
            }
        };
        packet[1 + 6 * j + OFFSET_ROW][OFFSET_COLUMN] = at as f32;
    }
}
