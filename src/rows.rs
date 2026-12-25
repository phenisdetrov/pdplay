//! The items of a folder that the filter lets through, and which one of them is selected while they change.

use crate::{folder::Item, watch::Renaming};
use std::{ffi::OsStr, mem, sync::Arc};

#[derive(Default)]
pub struct Rows {
    pub items: Vec<Arc<Item>>,
    /// The item to select, which may be not there.
    wanted: Option<Arc<Item>>,
    /// Whether the one that takes its place is selected when it is not there, and not the first one. So it is until
    /// everything is found.
    has_place: bool,
    /// Whether everything that was in the folder from the start is found.
    is_whole: bool,
}

impl Rows {
    pub fn new(wanted: Option<Arc<Item>>) -> Self {
        Self { wanted, ..Self::default() }
    }

    fn position(&self, name: &OsStr) -> Option<usize> {
        self.items.iter().position(|item| item.name == name)
    }

    pub fn wanted_index(&self) -> Option<usize> {
        self.position(&self.wanted.as_ref()?.name)
    }

    /// When the item to select is not there, another one is selected.
    pub fn selected_index(&self) -> usize {
        let other = || self.wanted.as_ref().filter(|_| self.has_place).map_or(0, |wanted| self.place_of(wanted));
        self.wanted_index().unwrap_or_else(other)
    }

    /// Where the item is or would be, no further than the last one.
    fn place_of(&self, wanted: &Item) -> usize {
        let before = self.items.partition_point(|item| item.compare(wanted).is_lt());
        before.min(self.items.len().saturating_sub(1))
    }

    pub fn selected(&self) -> Option<&Arc<Item>> {
        self.items.get(self.selected_index())
    }

    /// Does nothing when there is no such item.
    pub fn select(&mut self, index: usize) {
        if let Some(item) = self.items.get(index) {
            self.wanted = Some(item.clone());
        }
    }

    /// Whatever else is found, the selected item stays selected.
    pub fn hold(&mut self) {
        self.select(self.selected_index());
    }

    /// Forgets everything but the selection, before the same folder is read in another way.
    pub fn start_anew(&mut self) {
        // Before everything is found, another item may only stand in for the one to select.
        if self.is_whole {
            self.hold();
        }
        *self = Self { wanted: self.wanted.take(), has_place: true, ..Self::default() };
    }

    pub fn sift(&mut self, items: &[Arc<Item>], filter: &str) {
        self.items = items.iter().filter(|item| item.matches(filter)).cloned().collect();
    }

    /// Takes what is in the folder now. The selection stays on its item or goes to the one that takes its place.
    pub fn follow(&mut self, items: &[Arc<Item>], is_whole: bool, renamed: &[Renaming], filter: &str) {
        let (selected, was_there) = (self.selected().cloned(), self.wanted_index().is_some());
        self.sift(items, filter);
        if is_whole && self.has_place {
            self.hold();
            self.has_place = false;
        }
        // Until everything is found, the first item only stands in for the one to select.
        if !mem::replace(&mut self.is_whole, is_whole) && !was_there {
            return;
        }
        let Some(selected) = selected else { return };
        let name = follow_name(&selected.name, renamed);
        let index = self.position(name).unwrap_or_else(|| self.place_of(&selected));
        // What the filter hides stays the item to select for as long as nothing happens to the first one.
        if index != self.selected_index() || !renamed.is_empty() {
            self.select(index);
        }
    }
}

pub fn follow_name<'a>(name: &'a OsStr, renamed: &'a [Renaming]) -> &'a OsStr {
    renamed.iter().fold(name, |name, (old, new)| if name == old { new } else { name })
}
