//! A polygon's name tag (material, part, material label) as a number.
//!
//! A polygon used to own a copy of each name: a heap block a name, a
//! million polygons a million blocks (huge-scene E4). A `Tag` is four
//! bytes and no block. It stands for one text in a program-wide table
//! that only grows, and reads as that text everywhere (`&*tag`,
//! `tag == "Steel"`, `{tag}`), so code that looks at a name does not
//! change.
//!
//! The number is private to one run of the program. It never reaches a
//! file, a script or a sort order: a tag saves as its text, and compares,
//! sorts and hashes as its text. Results therefore never depend on the
//! order in which names were first seen.
//!
//! The table never forgets a name. A session would need millions of
//! distinct names for that to matter.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Borrow;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::num::NonZeroU32;
use std::ops::Deref;
use std::sync::{Mutex, OnceLock};

/// Names in the first block of the table. Block `b` holds
/// `FIRST_BLOCK << b` names, so the blocks together hold every `u32`.
const FIRST_BLOCK: u32 = 64;
/// Blocks that cover every number a `Tag` can hold: 27 of them hold
/// 64 * (2^27 - 1) names, more than 2^32.
const BLOCKS: usize = 27;

/// The texts by number, readable without a lock: a block is made once and
/// a place in it is written once, before its number is handed out.
static TEXTS: [OnceLock<Box<[OnceLock<&'static str>]>>; BLOCKS] =
    [const { OnceLock::new() }; BLOCKS];
/// The numbers by text. Only giving a new text a number takes this lock
/// for long; looking one up holds it for one map read.
static NUMBERS: OnceLock<Mutex<HashMap<&'static str, NonZeroU32>>> = OnceLock::new();

/// The number of the empty text, set aside so `Tag::default()` and
/// `Tag::is_empty` never touch the table's lock.
const EMPTY: NonZeroU32 = NonZeroU32::MIN;

/// One text of the program-wide name table. `Copy`, four bytes, and
/// `Option<Tag>` is four bytes too.
#[derive(Clone, Copy)]
pub struct Tag(NonZeroU32);

/// Block and place in it of table index `index` (a tag's number less one).
fn place(index: u32) -> (usize, usize) {
    // Index 0..64 is block 0, 64..192 block 1, 192..448 block 2, ...
    // In 64 bits: the last blocks start past what a `u32` can count.
    let index = u64::from(index);
    let size = u64::from(FIRST_BLOCK);
    let block = (index / size + 1).ilog2();
    let first = (size << block) - size;
    (block as usize, (index - first) as usize)
}

fn block(b: usize) -> &'static [OnceLock<&'static str>] {
    TEXTS[b].get_or_init(|| {
        let size = (FIRST_BLOCK as usize) << b;
        (0..size).map(|_| OnceLock::new()).collect()
    })
}

fn numbers() -> &'static Mutex<HashMap<&'static str, NonZeroU32>> {
    NUMBERS.get_or_init(|| {
        let (b, at) = place(EMPTY.get() - 1);
        // The empty text takes the first place, before any other name.
        let _ = block(b)[at].set("");
        Mutex::new(HashMap::from([("", EMPTY)]))
    })
}

impl Tag {
    /// The tag of `text`, giving the text a number the first time it is
    /// seen.
    pub fn new(text: &str) -> Self {
        if text.is_empty() {
            return Self(EMPTY);
        }
        // A poisoned lock only means another thread panicked between two
        // whole steps below; the map itself is never left half-written.
        let mut numbers = numbers().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(&number) = numbers.get(text) {
            return Self(number);
        }
        let index = u32::try_from(numbers.len()).expect("fewer than 2^32 distinct names");
        let number = NonZeroU32::new(index + 1).expect("index + 1 is never zero");
        let kept: &'static str = Box::leak(text.to_owned().into_boxed_str());
        let (b, at) = place(index);
        // Written before the number can be seen by anyone else.
        let _ = block(b)[at].set(kept);
        numbers.insert(kept, number);
        Self(number)
    }

    /// The text. It lives as long as the program, so it can be kept
    /// without the tag.
    pub fn as_str(self) -> &'static str {
        if self.0 == EMPTY {
            return "";
        }
        let (b, at) = place(self.0.get() - 1);
        TEXTS[b]
            .get()
            .and_then(|block| block[at].get())
            .copied()
            .expect("a tag's text is stored before its number is handed out")
    }

    pub fn is_empty(self) -> bool {
        self.0 == EMPTY
    }
}

impl Default for Tag {
    /// The empty text.
    fn default() -> Self {
        Self(EMPTY)
    }
}

impl Deref for Tag {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}
impl AsRef<str> for Tag {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}
/// Sound because `Eq`, `Ord` and `Hash` below are the text's own.
impl Borrow<str> for Tag {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl From<&str> for Tag {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}
impl From<&String> for Tag {
    fn from(text: &String) -> Self {
        Self::new(text)
    }
}
impl From<String> for Tag {
    fn from(text: String) -> Self {
        Self::new(&text)
    }
}
impl From<Tag> for String {
    fn from(tag: Tag) -> Self {
        tag.as_str().to_owned()
    }
}

/// Equal texts have equal numbers (one number a text), so this is the
/// text comparison at the cost of comparing two numbers.
impl PartialEq for Tag {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl Eq for Tag {}
impl PartialEq<str> for Tag {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}
impl PartialEq<&str> for Tag {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}
impl PartialEq<String> for Tag {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == other
    }
}
impl PartialEq<Tag> for str {
    fn eq(&self, other: &Tag) -> bool {
        self == other.as_str()
    }
}
impl PartialEq<Tag> for &str {
    fn eq(&self, other: &Tag) -> bool {
        *self == other.as_str()
    }
}
impl PartialEq<Tag> for String {
    fn eq(&self, other: &Tag) -> bool {
        self == other.as_str()
    }
}

/// By text, never by number: a sorted list of tags is the same whatever
/// order the names were first seen in.
impl Ord for Tag {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.0 == other.0 {
            Ordering::Equal
        } else {
            self.as_str().cmp(other.as_str())
        }
    }
}
impl PartialOrd for Tag {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
/// As the text hashes, so a map keyed by tags can be asked with a `&str`
/// and its layout does not depend on the numbers.
impl Hash for Tag {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl fmt::Debug for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}
impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.as_str(), f)
    }
}

/// Saved as the text, exactly as a `String` field saves.
impl Serialize for Tag {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}
impl<'de> Deserialize<'de> for Tag {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Text;
        impl serde::de::Visitor<'_> for Text {
            type Value = Tag;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a string")
            }
            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Tag, E> {
                Ok(Tag::new(text))
            }
        }
        deserializer.deserialize_str(Text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};

    #[test]
    fn a_tag_reads_as_its_text() {
        let steel = Tag::new("Steel");
        assert_eq!(&*steel, "Steel");
        assert_eq!(steel, "Steel");
        assert_eq!("Steel", steel);
        assert_eq!(steel, String::from("Steel"));
        assert_eq!(format!("{steel}"), "Steel");
        assert_eq!(format!("{steel:?}"), "\"Steel\"");
        assert_eq!(steel.len(), 5);
        assert!(steel.starts_with("St"));
        assert_eq!(String::from(steel), "Steel");
    }

    #[test]
    fn the_same_text_is_the_same_tag() {
        let a = Tag::new("tag-test same");
        let b = Tag::from(String::from("tag-test same"));
        assert_eq!(a, b);
        assert_eq!(a.0, b.0);
        assert_ne!(a, Tag::new("tag-test other"));
        // The text is kept once: both read the same stored bytes.
        assert!(std::ptr::eq(a.as_str(), b.as_str()));
    }

    #[test]
    fn the_empty_tag_is_the_default() {
        assert_eq!(Tag::default(), Tag::new(""));
        assert!(Tag::default().is_empty());
        assert_eq!(Tag::default().as_str(), "");
        assert!(!Tag::new("x").is_empty());
    }

    #[test]
    fn tags_are_four_bytes_with_room_for_none() {
        assert_eq!(std::mem::size_of::<Tag>(), 4);
        assert_eq!(std::mem::size_of::<Option<Tag>>(), 4);
    }

    #[test]
    fn tags_sort_by_text_not_by_first_seen() {
        // Seen in reverse alphabetical order, so the numbers run the other
        // way from the texts.
        let late = Tag::new("tag-test sort z");
        let early = Tag::new("tag-test sort a");
        assert!(late.0 < early.0);
        assert!(early < late);
        let sorted: Vec<&str> = BTreeSet::from([late, early])
            .into_iter()
            .map(Tag::as_str)
            .collect();
        assert_eq!(sorted, ["tag-test sort a", "tag-test sort z"]);
    }

    #[test]
    fn a_set_of_tags_answers_to_text() {
        let set = HashSet::from([Tag::new("tag-test in a set")]);
        assert!(set.contains("tag-test in a set"));
        assert!(!set.contains("tag-test not in it"));
        let sorted = BTreeSet::from([Tag::new("tag-test in a set")]);
        assert!(sorted.contains("tag-test in a set"));
    }

    #[test]
    fn a_tag_saves_as_plain_text() {
        let tag = Tag::new("Brushed \"Steel\"");
        let json = serde_json::to_string(&tag).unwrap();
        assert_eq!(
            json,
            serde_json::to_string("Brushed \"Steel\"").unwrap(),
            "byte for byte what a String field writes"
        );
        assert_eq!(serde_json::from_str::<Tag>(&json).unwrap(), tag);
        let none: Option<Tag> = serde_json::from_str("null").unwrap();
        assert_eq!(none, None);
        assert!(serde_json::from_str::<Tag>("7").is_err());
    }

    #[test]
    fn places_fill_each_block_in_turn() {
        assert_eq!(place(0), (0, 0));
        assert_eq!(place(63), (0, 63));
        assert_eq!(place(64), (1, 0));
        assert_eq!(place(191), (1, 127));
        assert_eq!(place(192), (2, 0));
        // The last number a tag can hold still has a place.
        let (block, at) = place(u32::MAX - 1);
        assert!(block < BLOCKS);
        assert!(at < (FIRST_BLOCK as usize) << block);
    }

    #[test]
    fn many_threads_agree_on_every_name() {
        // More names than the first few blocks hold, asked for from every
        // thread at once: each text must get exactly one number.
        let names: Vec<String> = (0..2_000).map(|i| format!("tag-test thread {i}")).collect();
        let per_thread: Vec<Vec<Tag>> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| names.iter().map(|n| Tag::new(n)).collect::<Vec<_>>()))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for tags in &per_thread {
            assert_eq!(tags, &per_thread[0]);
            for (tag, name) in tags.iter().zip(&names) {
                assert_eq!(tag.as_str(), name);
            }
        }
    }
}
