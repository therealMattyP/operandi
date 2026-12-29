//! Copy-backed transfer pages. Retained output can outlive a worker generation.

use operandi_kit_api::identity::KitGeneration;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Bounds the bookkeeping cost even for one-byte transfers.
const MAX_RETAINED_PAGES: usize = 1024;

/// A scoped byte range. Handles are meaningful only within their owning pool.
#[derive(Clone, Copy, Debug)]
pub struct PageRange {
    pub generation: KitGeneration,
    pub page: u64,
    pub offset: u64,
    pub length: u64,
}

/// Published bytes stay immutable and charged until the final reader drops them.
pub struct Pages {
    generation: KitGeneration,
    limit: usize,
    next: u64,
    active: bool,
    pages: BTreeMap<u64, Arc<[u8]>>,
    retired: Vec<(usize, std::sync::Weak<[u8]>)>,
    /// The pages that don't count towards `limit`.
    unmetered: BTreeSet<u64>,
}

impl Pages {
    pub fn new(generation: KitGeneration, max_bytes: usize) -> Self {
        Self {
            generation,
            limit: max_bytes,
            next: 0,
            active: true,
            pages: BTreeMap::new(),
            retired: Vec::new(),
            unmetered: BTreeSet::new(),
        }
    }

    pub fn publish(&mut self, source: &[u8]) -> Option<PageRange> {
        self.insert(source.len(), || Arc::from(source))
    }

    /// Publish immutable storage prepared off the caller's thread.
    pub fn publish_owned(&mut self, source: Arc<[u8]>) -> Option<PageRange> {
        self.insert(source.len(), || source)
    }

    /// [`Self::publish_owned`] for a whole mesh, which is as big as it is:
    /// it neither meets the limit nor uses any of it.
    pub fn publish_unmetered(&mut self, source: Arc<[u8]>) -> Option<PageRange> {
        if !self.active || source.is_empty() {
            return None;
        }
        let length = source.len();
        let id = self.next;
        self.next = self.next.checked_add(1)?;
        self.unmetered.insert(id);
        self.pages.insert(id, source);
        Some(PageRange {
            generation: self.generation,
            page: id,
            offset: 0,
            length: length as u64,
        })
    }

    fn insert(&mut self, length: usize, bytes: impl FnOnce() -> Arc<[u8]>) -> Option<PageRange> {
        self.retired.retain(|(_, page)| page.strong_count() != 0);
        let used: usize = self
            .pages
            .iter()
            .filter(|(id, _)| !self.unmetered.contains(id))
            .map(|(_, page)| page.len())
            .chain(self.retired.iter().map(|(bytes, _)| *bytes))
            .sum();
        if !self.active
            || length == 0
            || length > self.limit.saturating_sub(used)
            || self.pages.len() + self.retired.len() >= MAX_RETAINED_PAGES
        {
            return None;
        }
        let id = self.next;
        self.next = self.next.checked_add(1)?;
        self.pages.insert(id, bytes());
        Some(PageRange {
            generation: self.generation,
            page: id,
            offset: 0,
            length: length as u64,
        })
    }

    pub fn read(&self, range: PageRange) -> Option<PageRead> {
        if range.generation != self.generation {
            return None;
        }
        let page = self.pages.get(&range.page)?;
        let start = usize::try_from(range.offset).ok()?;
        let end = usize::try_from(range.offset.checked_add(range.length)?).ok()?;
        page.get(start..end)?;
        Some(PageRead {
            page: Arc::clone(page),
            start,
            end,
        })
    }

    pub fn release(&mut self, page: PageRange) {
        if page.generation == self.generation
            && let Some(bytes) = self.pages.remove(&page.page)
            && !self.unmetered.remove(&page.page)
        {
            self.retired.push((bytes.len(), Arc::downgrade(&bytes)));
        }
    }

    pub fn revoke(&mut self) {
        self.active = false;
        self.pages.clear();
        self.retired.clear();
        self.unmetered.clear();
    }
}

pub struct PageRead {
    page: Arc<[u8]>,
    start: usize,
    end: usize,
}

impl AsRef<[u8]> for PageRead {
    fn as_ref(&self) -> &[u8] {
        &self.page[self.start..self.end]
    }
}
