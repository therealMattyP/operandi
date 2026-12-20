//! Fallback fonts for scripts egui's bundled font lacks (Chinese, Japanese,
//! Korean, Cyrillic, Greek, Thai, Hebrew, Arabic...). We load the operating
//! system's own fonts at start-up and append them to egui's font chains, so
//! nothing is bundled or redistributed. A missing font is simply skipped.
//! Issue #1100 (Chinese file and item names showed as empty boxes).
use eframe::egui::{FontData, FontDefinitions, FontFamily};
use std::path::Path;

/// One candidate: file path and the face number inside a .ttc collection.
type Candidate = (&'static str, u32);

/// A script group: the first candidate that exists is used, the rest skipped,
/// so start-up reads at most one file per group.
struct Group {
    name: &'static str,
    candidates: &'static [Candidate],
}

/// Order matters: it is the order egui tries them for a glyph. Simplified
/// Chinese comes first among the CJK groups, so shared Han characters use
/// Chinese shapes; kana and Hangul only exist in their own fonts.
const GROUPS: &[Group] = &[
    Group {
        name: "Chinese",
        candidates: &[
            ("C:\\Windows\\Fonts\\msyh.ttc", 0),
            ("C:\\Windows\\Fonts\\simsun.ttc", 0),
            ("/System/Library/Fonts/PingFang.ttc", 0),
            ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
            ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 2),
            ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 2),
            (
                "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
                2,
            ),
            ("/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc", 2),
            ("/usr/share/fonts/truetype/wqy/wqy-microhei.ttc", 0),
            (
                "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
                0,
            ),
        ],
    },
    Group {
        name: "Japanese",
        candidates: &[
            ("C:\\Windows\\Fonts\\YuGothR.ttc", 0),
            ("C:\\Windows\\Fonts\\meiryo.ttc", 0),
            ("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", 0),
            ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
            ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
            ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 0),
            (
                "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
                0,
            ),
        ],
    },
    Group {
        name: "Korean",
        candidates: &[
            ("C:\\Windows\\Fonts\\malgun.ttf", 0),
            ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0),
            ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 1),
            ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 1),
            (
                "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
                1,
            ),
        ],
    },
    Group {
        name: "Thai",
        candidates: &[
            ("C:\\Windows\\Fonts\\LeelawUI.ttf", 0),
            ("C:\\Windows\\Fonts\\tahoma.ttf", 0),
            ("/System/Library/Fonts/Supplemental/Thonburi.ttc", 0),
            ("/usr/share/fonts/truetype/noto/NotoSansThai-Regular.ttf", 0),
            ("/usr/share/fonts/truetype/tlwg/Loma.ttf", 0),
        ],
    },
    Group {
        name: "Hebrew, Arabic, Cyrillic, Greek",
        candidates: &[
            ("C:\\Windows\\Fonts\\segoeui.ttf", 0),
            ("C:\\Windows\\Fonts\\arial.ttf", 0),
            ("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", 0),
            ("/System/Library/Fonts/SFNS.ttf", 0),
            ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 0),
            ("/usr/share/fonts/dejavu/DejaVuSans.ttf", 0),
            ("/usr/share/fonts/TTF/DejaVuSans.ttf", 0),
            ("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", 0),
        ],
    },
];

/// Adds the system fallbacks after the fonts already in `fonts`.
pub(crate) fn add_system_fallbacks(fonts: &mut FontDefinitions) {
    for group in GROUPS {
        let Some((data, key)) = first_available(group) else {
            continue;
        };
        fonts.font_data.insert(key.clone(), data.into());
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(key.clone());
        }
    }
}

fn first_available(group: &Group) -> Option<(FontData, String)> {
    for (path, index) in group.candidates {
        if !Path::new(path).is_file() {
            continue;
        }
        match std::fs::read(path) {
            Ok(bytes) => {
                let mut data = FontData::from_owned(bytes);
                data.index = *index;
                return Some((
                    data,
                    format!("Operandi system fallback {} {path}", group.name),
                ));
            }
            Err(error) => {
                crate::log_ring::log_line!("Operandi fallback font {path} unreadable: {error}");
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fonts_leave_the_chains_untouched_or_longer() {
        let mut fonts = FontDefinitions::default();
        let before = fonts.families[&FontFamily::Proportional].len();
        add_system_fallbacks(&mut fonts);
        assert!(fonts.families[&FontFamily::Proportional].len() >= before);
    }
}
