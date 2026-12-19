// Imports
use super::render_comp::RenderCompState;
use super::{StrokeKey, StrokeStore};
use crate::strokes::Stroke;
use crate::strokes::content::GeneratedContentImages;
use p2d::bounding_volume::{Aabb, BoundingVolume};
use p2d::math::Vector2;
use rnote_compose::shapes::Shapeable;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default, rename = "selection_component")]
pub struct SelectionComponent {
    #[serde(default, rename = "selected")]
    pub selected: bool,
}

impl Default for SelectionComponent {
    fn default() -> Self {
        Self { selected: false }
    }
}

/// Systems that are related to selecting.
impl StrokeStore {
    /// Rebuild the slotmap with empty selection components with the keys returned from the stroke components.
    pub(crate) fn rebuild_selection_components_slotmap(&mut self) {
        self.selection_components = Arc::new(slotmap::SecondaryMap::new());
        self.stroke_components.keys().for_each(|key| {
            Arc::make_mut(&mut self.selection_components)
                .insert(key, Arc::new(SelectionComponent::default()));
        });
    }

    /// Ability if selecting is supported.
    #[allow(unused)]
    pub(crate) fn can_select(&self, key: StrokeKey) -> bool {
        self.selection_components.get(key).is_some()
    }

    pub(crate) fn selected(&self, key: StrokeKey) -> Option<bool> {
        self.selection_components
            .get(key)
            .map(|selection_comp| selection_comp.selected)
    }

    /// Set if the stroke is currently selected.
    ///
    /// Strokes on locked or hidden layers can not be selected.
    ///
    /// Selecting a stroke that is in a group selects the whole group.
    pub(crate) fn set_selected(&mut self, key: StrokeKey, selected: bool) {
        self.set_selected_single(key, selected);
        if selected {
            let group = self.group_of(key);
            if group != 0 {
                for member in self.keys_in_groups(&[group]) {
                    self.set_selected_single(member, true);
                }
            }
        }
    }

    fn set_selected_single(&mut self, key: StrokeKey, selected: bool) {
        let locked_or_hidden = self.layer_locked(key) || self.layer_hidden(key);
        if let Some(selection_comp) = Arc::make_mut(&mut self.selection_components)
            .get_mut(key)
            .map(Arc::make_mut)
        {
            // Selecting does not change the stacking order. It is only changed explicitly,
            // see `StrokeStore::change_z_order()`.
            selection_comp.selected = selected && !locked_or_hidden;
        }
    }

    pub(crate) fn set_selected_keys(&mut self, keys: &[StrokeKey], selected: bool) {
        keys.iter().for_each(|&key| {
            self.set_selected_single(key, selected);
        });
        if selected {
            let mut groups: Vec<u32> = keys
                .iter()
                .map(|&key| self.group_of(key))
                .filter(|&group| group != 0)
                .collect();
            groups.sort_unstable();
            groups.dedup();
            if !groups.is_empty() {
                for member in self.keys_in_groups(&groups) {
                    self.set_selected_single(member, true);
                }
            }
        }
    }

    /// The group of the stroke, `0` when it is not in one.
    pub(crate) fn group_of(&self, key: StrokeKey) -> u32 {
        self.chrono_components.get(key).map_or(0, |c| c.group)
    }

    /// The strokes that are in one of the groups (which must be sorted), without the trashed ones.
    fn keys_in_groups(&self, groups: &[u32]) -> Vec<StrokeKey> {
        self.chrono_components
            .iter()
            .filter(|(key, chrono_comp)| {
                chrono_comp.group != 0
                    && groups.binary_search(&chrono_comp.group).is_ok()
                    && !self.trashed(*key).unwrap_or(false)
            })
            .map(|(key, _)| key)
            .collect()
    }

    fn set_group(&mut self, key: StrokeKey, group: u32) {
        if let Some(chrono_comp) = Arc::make_mut(&mut self.chrono_components)
            .get_mut(key)
            .map(Arc::make_mut)
        {
            chrono_comp.group = group;
        }
    }

    /// A group id that is not in use.
    fn unused_group(&self) -> u32 {
        self.chrono_components
            .values()
            .map(|c| c.group)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
    }

    /// Puts the strokes into one new group. Groups they were in before are dissolved into it.
    ///
    /// Returns whether anything changed: a group needs at least two strokes, and they must not already be exactly one group.
    pub(crate) fn group_strokes(&mut self, keys: &[StrokeKey]) -> bool {
        if keys.len() < 2 {
            return false;
        }
        let first = self.group_of(keys[0]);
        if first != 0
            && keys.iter().all(|&key| self.group_of(key) == first)
            && self.keys_in_groups(&[first]).len() == keys.len()
        {
            return false;
        }
        let group = self.unused_group();
        for &key in keys {
            self.set_group(key, group);
        }
        true
    }

    /// Takes the strokes out of their groups. Returns whether any of them was in one.
    pub(crate) fn ungroup_strokes(&mut self, keys: &[StrokeKey]) -> bool {
        let mut changed = false;
        for &key in keys {
            if self.group_of(key) != 0 {
                self.set_group(key, 0);
                changed = true;
            }
        }
        changed
    }

    /// The strokes split into units that belong together: every group is one unit, and so is every stroke without a group.
    pub(crate) fn group_units(&self, keys: &[StrokeKey]) -> Vec<Vec<StrokeKey>> {
        let mut units: Vec<(u32, Vec<StrokeKey>)> = vec![];
        for &key in keys {
            let group = self.group_of(key);
            match units.iter_mut().find(|(g, _)| group != 0 && *g == group) {
                Some((_, unit)) => unit.push(key),
                None => units.push((group, vec![key])),
            }
        }
        units.into_iter().map(|(_, unit)| unit).collect()
    }

    pub(crate) fn selection_keys_unordered(&self) -> Vec<StrokeKey> {
        self.stroke_components
            .keys()
            .filter(|&key| {
                !(self.trashed(key).unwrap_or(false)) && (self.selected(key).unwrap_or(false))
            })
            .collect()
    }

    /// Return the selection keys in the order that they should be rendered.
    ///
    /// Does not return the non-selected stroke keys.
    pub(crate) fn selection_keys_as_rendered(&self) -> Vec<StrokeKey> {
        let keys_sorted_chrono = self.keys_sorted_chrono();

        keys_sorted_chrono
            .into_iter()
            .filter(|&key| {
                !(self.trashed(key).unwrap_or(false)) && (self.selected(key).unwrap_or(false))
            })
            .collect::<Vec<StrokeKey>>()
    }

    /// Generate the bounds that include all selected strokes.
    ///
    /// None if no strokes are selected
    #[allow(unused)]
    pub(crate) fn selection_bounds(&self) -> Option<Aabb> {
        self.bounds_for_strokes(&self.selection_keys_unordered())
    }

    /// Duplicate the selected keys.
    ///
    /// The returned, duplicated strokes then need to update their geometry and rendering.
    pub(crate) fn duplicate_selection(&mut self) -> Vec<StrokeKey> {
        let old_selected = self.selection_keys_as_rendered();
        self.set_selected_keys(&old_selected, false);

        // The duplicates of a group form a group of their own.
        let mut new_groups: Vec<(u32, u32)> = vec![];
        let mut next_group = self.unused_group();

        let new_selected = old_selected
            .iter()
            .filter_map(|&old_key| {
                // The duplicate stays on the layer of the original.
                let layer = self.chrono_components.get(old_key).map(|c| c.layer);
                let new_key =
                    self.insert_stroke((**self.stroke_components.get(old_key)?).clone(), layer);
                let old_group = self.group_of(old_key);
                if old_group != 0 {
                    let new_group = match new_groups.iter().find(|(old, _)| *old == old_group) {
                        Some(&(_, new_group)) => new_group,
                        None => {
                            new_groups.push((old_group, next_group));
                            next_group = next_group.saturating_add(1);
                            next_group - 1
                        }
                    };
                    self.set_group(new_key, new_group);
                }
                self.set_selected_single(new_key, true);

                // duplicate and insert the render images of the old stroke to avoid flickering
                if let Some(render_comp) = self.render_components.get(old_key) {
                    let images = render_comp.images.clone();
                    if let RenderCompState::ForViewport(viewport) = render_comp.state {
                        self.replace_rendering_with_images(
                            new_key,
                            GeneratedContentImages::Partial { images, viewport },
                        );
                    } else if render_comp.state == RenderCompState::Complete {
                        self.replace_rendering_with_images(
                            new_key,
                            GeneratedContentImages::Full(images),
                        );
                    }
                }
                Some(new_key)
            })
            .collect::<Vec<StrokeKey>>();

        // Offsetting the new selected stroke to make the duplication apparent
        self.translate_strokes(&new_selected, Stroke::IMPORT_OFFSET_DEFAULT);
        self.translate_strokes_images(&new_selected, Stroke::IMPORT_OFFSET_DEFAULT);

        new_selected
    }

    /// Return the thumbnail keys in the order that they should be rendered.
    /// Keys that would be too small to be visible in the thumbnail are skipped to speed-up thumbnail generation
    pub(crate) fn thumbnail_keys_as_rendered(
        &self,
        size: Vector2,
    ) -> (Vec<StrokeKey>, Option<Aabb>) {
        const MIN_SIZE: f64 = 2.0;

        let keys: Vec<(StrokeKey, Aabb)> = self
            .key_tree
            .iter()
            .filter(|(key, _)| !(self.trashed(*key).unwrap_or(false)))
            .collect();
        if keys.is_empty() {
            return (Vec::new(), None);
        }
        let bounds = keys
            .iter()
            .fold(Aabb::new_invalid(), |acc, e| acc.merged(&e.1));
        let scale = size / bounds.extents();
        let mut keys = keys
            .into_iter()
            .filter_map(|(key, _)| {
                let stroke = self.stroke_components.get(key)?;
                let extents = stroke.bounds().extents();
                if extents[0] * scale[0] > MIN_SIZE || extents[1] * scale[1] > MIN_SIZE {
                    return Some(key);
                }
                None
            })
            .collect::<Vec<StrokeKey>>();
        self.sort_keys_chrono(&mut keys);
        (keys, Some(bounds))
    }
}
