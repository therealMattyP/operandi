//! How wide a node's title reads, in page units, without a GUI (NG-75a:
//! a compact node fits its whole name). Arrange runs headless and must
//! give the same answer every time, so it can't ask the app's font;
//! instead each printable ASCII character has the width it takes in the
//! wider of the app's two UI fonts at the title size (Lucida Grande on
//! macOS, egui's Ubuntu-Light elsewhere), rounded up to a quarter point.
//! The app's `rigging/compact_name_tests.rs` checks the table against both fonts,
//! so a title laid out with it is never cut.

/// The size node titles are drawn at, in page units (the Schematic's
/// `TITLE`).
pub const TITLE_SIZE: f32 = 13.;

/// Characters outside the table: a little over one em, wider than a CJK
/// ideograph (a fallback font's) and than the accented Latin letters.
const OTHER_W: f32 = TITLE_SIZE + 1.;

/// The width of `' '` to `'~'` at [`TITLE_SIZE`], in page units.
const ASCII_W: [f32; 95] = [
    4.25, 4.25, 5.25, 8.5, 8.25, 11.0, 9.25, 3.25, // space ! " # $ % & '
    4.25, 4.25, 6.25, 10.5, 4.25, 7.75, 4.25, 7.0, // ( ) * + , - . /
    8.25, 8.25, 8.25, 8.25, 8.25, 8.25, 8.25, 8.25, // 0..7
    8.25, 8.25, 4.25, 4.25, 10.5, 10.5, 10.5, 5.5, // 8 9 : ; < = > ?
    12.25, 9.0, 8.25, 9.0, 9.75, 7.25, 7.0, 9.5, // @ A..G
    9.75, 3.75, 6.5, 8.5, 7.0, 11.25, 9.75, 10.25, // H..O
    7.75, 10.25, 8.25, 7.0, 8.25, 9.0, 8.5, 12.0, // P..W
    8.25, 8.25, 8.0, 4.25, 7.0, 4.25, 8.25, 6.5, // X Y Z [ \ ] ^ _
    8.0, 7.25, 8.25, 6.75, 8.25, 7.25, 5.0, 8.25, // ` a..g
    8.25, 3.75, 4.0, 7.75, 3.75, 12.25, 8.25, 8.0, // h..o
    8.25, 8.25, 5.5, 6.75, 5.25, 8.25, 6.75, 10.25, // p..w
    8.0, 7.0, 7.5, 4.25, 5.0, 4.25, 8.25, // x y z { | } ~
];

/// How wide `text` reads as a node title, in page units: never less than
/// either UI font draws it.
pub fn title_width(text: &str) -> f32 {
    text.chars().map(char_width).sum()
}

fn char_width(c: char) -> f32 {
    match c {
        ' '..='~' => ASCII_W[c as usize - ' ' as usize],
        _ => OTHER_W,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ng75a_widths_add_up_per_character() {
        assert_eq!(title_width(""), 0.);
        assert_eq!(title_width("ii"), 7.5);
        assert_eq!(title_width("WW"), 24.);
        assert_eq!(title_width("日本"), 28.);
    }
}
