// Imports
use super::{StrokeKey, StrokeStore};
use p2d::bounding_volume::Aabb;
use rayon::slice::ParallelSliceMut;
use rnote_compose::shapes::Shapeable;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Eq)]
#[serde(rename = "stroke_layer")]
pub enum StrokeLayer {
    #[serde(rename = "user_layer", alias = "UserLayer")]
    UserLayer(u32),
    #[serde(rename = "highlighter", alias = "Highlighter")]
    Highlighter,
    #[serde(rename = "image", alias = "Image")]
    Image,
    #[serde(rename = "document", alias = "Document")]
    Document,
}

impl Default for StrokeLayer {
    fn default() -> Self {
        Self::UserLayer(0)
    }
}

impl PartialEq for StrokeLayer {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::UserLayer(l0), Self::UserLayer(r0)) => l0 == r0,
            _ => core::mem::discriminant(self) == core::mem::discriminant(other),
        }
    }
}

impl PartialOrd for StrokeLayer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for StrokeLayer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let key = |layer: &StrokeLayer| match layer {
            StrokeLayer::Document => (0_u8, 0_u32),
            StrokeLayer::Image => (1_u8, 0_u32),
            StrokeLayer::UserLayer(layer_no) => (2_u8, *layer_no),
            StrokeLayer::Highlighter => (3_u8, 0_u32),
        };

        key(self).cmp(&key(other))
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(default, rename = "chrono_component")]
pub struct ChronoComponent {
    #[serde(rename = "t")]
    t: u32,
    #[serde(rename = "layer")]
    pub layer: StrokeLayer,
    /// The group the stroke belongs to, `0` when it is not grouped.
    ///
    /// Grouped strokes are selected together.
    #[serde(rename = "group", skip_serializing_if = "is_zero")]
    pub group: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Default for ChronoComponent {
    fn default() -> Self {
        Self {
            t: 0,
            layer: StrokeLayer::default(),
            group: 0,
        }
    }
}

impl ChronoComponent {
    pub(crate) fn new(t: u32, layer: StrokeLayer) -> Self {
        Self { t, layer, group: 0 }
    }
}

/// A change of the stacking order of strokes within their layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZOrderChange {
    /// Above every other stroke of the layer.
    ToFront,
    /// One step up: above the next stroke that overlaps them (or the next stroke, when none overlaps).
    Forward,
    /// One step down: below the previous stroke that overlaps them (or the previous stroke, when none overlaps).
    Backward,
    /// Below every other stroke of the layer.
    ToBack,
}

/// Systems that are related to their chronological ordering.
impl StrokeStore {
    /// Changes the stacking order of the given strokes within their layers. Their relative order is kept.
    ///
    /// Returns true if the order changed. The rendering order is derived from it, no geometry changes.
    pub(crate) fn change_z_order(&mut self, keys: &[StrokeKey], change: ZOrderChange) -> bool {
        use p2d::bounding_volume::BoundingVolume;
        use std::collections::HashSet;

        let moving: HashSet<StrokeKey> = keys.iter().copied().collect();
        let old_order = self.keys_sorted_chrono();
        let mut new_order = Vec::with_capacity(old_order.len());

        // The order is sorted by layer first, so every layer is a consecutive run.
        let layer_of =
            |store: &Self, key: StrokeKey| store.chrono_components.get(key).map(|c| c.layer);
        let mut start = 0;
        while start < old_order.len() {
            let layer = layer_of(self, old_order[start]);
            let end = start
                + old_order[start..]
                    .iter()
                    .take_while(|&&k| layer_of(self, k) == layer)
                    .count();
            let group = &old_order[start..end];
            start = end;

            let (moved, others): (Vec<StrokeKey>, Vec<StrokeKey>) =
                group.iter().partition(|k| moving.contains(k));
            if moved.is_empty() || others.is_empty() {
                new_order.extend_from_slice(group);
                continue;
            }
            // Strokes that are not visible are no obstacle to step over.
            let moved_bounds = moved
                .iter()
                .filter_map(|&k| self.stroke_components.get(k).map(|s| s.bounds()))
                .reduce(|a, b| a.merged(&b));
            let overlaps = |key: StrokeKey| -> bool {
                !self.trashed(key).unwrap_or(false)
                    && moved_bounds.is_some_and(|bounds| {
                        self.stroke_components
                            .get(key)
                            .is_some_and(|s| s.bounds().intersects(&bounds))
                    })
            };
            let position = |key: StrokeKey| group.iter().position(|&k| k == key).unwrap();

            // The number of other strokes that end up below the moved ones.
            let n_below = match change {
                ZOrderChange::ToFront => others.len(),
                ZOrderChange::ToBack => 0,
                ZOrderChange::Forward => {
                    let highest = moved.iter().map(|&k| position(k)).max().unwrap();
                    let above = others.iter().filter(|&&k| position(k) > highest);
                    let target = above
                        .clone()
                        .find(|&&k| overlaps(k))
                        .or_else(|| above.clone().next());
                    match target {
                        Some(&target) => others.iter().position(|&k| k == target).unwrap() + 1,
                        // Already on top: only gather them there.
                        None => others.len(),
                    }
                }
                ZOrderChange::Backward => {
                    let lowest = moved.iter().map(|&k| position(k)).min().unwrap();
                    let below = others.iter().rev().filter(|&&k| position(k) < lowest);
                    let target = below
                        .clone()
                        .find(|&&k| overlaps(k))
                        .or_else(|| below.clone().next());
                    match target {
                        Some(&target) => others.iter().position(|&k| k == target).unwrap(),
                        None => 0,
                    }
                }
            };
            new_order.extend_from_slice(&others[..n_below]);
            new_order.extend_from_slice(&moved);
            new_order.extend_from_slice(&others[n_below..]);
        }

        if new_order == old_order {
            return false;
        }
        let chrono_components = Arc::make_mut(&mut self.chrono_components);
        for (i, &key) in new_order.iter().enumerate() {
            let t = i as u32 + 1;
            if let Some(chrono_comp) = chrono_components.get_mut(key)
                && chrono_comp.t != t
            {
                Arc::make_mut(chrono_comp).t = t;
            }
        }
        self.chrono_counter = new_order.len() as u32;
        true
    }

    pub(crate) fn update_chrono_to_last(&mut self, key: StrokeKey) {
        if let Some(chrono_comp) = Arc::make_mut(&mut self.chrono_components).get_mut(key) {
            self.chrono_counter += 1;
            Arc::make_mut(chrono_comp).t = self.chrono_counter;
        }
    }

    /// Returns the keys in chronological order, as in first: gets drawn first, last: gets drawn last.
    pub(crate) fn keys_sorted_chrono(&self) -> Vec<StrokeKey> {
        let mut keys = self.stroke_components.keys().collect::<Vec<StrokeKey>>();
        self.sort_keys_chrono(&mut keys);
        keys
    }

    pub(crate) fn keys_sorted_chrono_intersecting_bounds(&self, bounds: Aabb) -> Vec<StrokeKey> {
        let mut keys = self.key_tree.keys_intersecting_bounds(bounds);
        self.sort_keys_chrono(&mut keys);
        keys
    }

    pub(crate) fn keys_sorted_chrono_in_bounds(&self, bounds: Aabb) -> Vec<StrokeKey> {
        let mut keys = self.key_tree.keys_in_bounds(bounds);
        self.sort_keys_chrono(&mut keys);
        keys
    }

    pub(super) fn sort_keys_chrono(&self, keys: &mut [StrokeKey]) {
        let chrono_components = &self.chrono_components;
        let layers = &self.layers;
        // User layers are stacked by their position in the layer list, not by their id.
        let stack_order = |layer: StrokeLayer| match layer {
            StrokeLayer::UserLayer(id) => {
                StrokeLayer::UserLayer(layers.position(id).map_or(u32::MAX, |p| p as u32))
            }
            other => other,
        };
        keys.par_sort_unstable_by(|&first, &second| {
            if let Some(first_chrono) = chrono_components.get(first)
                && let Some(second_chrono) = chrono_components.get(second)
            {
                let layer_order =
                    stack_order(first_chrono.layer).cmp(&stack_order(second_chrono.layer));

                if layer_order != std::cmp::Ordering::Equal {
                    layer_order
                } else {
                    first_chrono.t.cmp(&second_chrono.t)
                }
            } else {
                std::cmp::Ordering::Equal
            }
        });
    }
}
