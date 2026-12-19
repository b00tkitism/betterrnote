// Imports
use super::chrono_comp::StrokeLayer;
use super::{StrokeKey, StrokeStore};
use crate::WidgetFlags;
use crate::strokes::Stroke;
use p2d::bounding_volume::{Aabb, BoundingVolume};
use p2d::math::Vector2;
use rnote_compose::shapes::Shapeable;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default, rename = "trash_component")]
pub struct TrashComponent {
    #[serde(rename = "trashed")]
    pub trashed: bool,
}

impl Default for TrashComponent {
    fn default() -> Self {
        Self { trashed: false }
    }
}

/// Systems that are related to trashing.
impl StrokeStore {
    /// Rebuild the slotmap with empty trash components with the keys returned from the stroke components.
    pub(crate) fn rebuild_trash_components_slotmap(&mut self) {
        self.trash_components = Arc::new(slotmap::SecondaryMap::new());
        self.stroke_components.keys().for_each(|key| {
            Arc::make_mut(&mut self.trash_components)
                .insert(key, Arc::new(TrashComponent::default()));
        });
    }

    /// Ability if trashing is supported.
    #[allow(unused)]
    pub(crate) fn can_trash(&self, key: StrokeKey) -> bool {
        self.trash_components.get(key).is_some()
    }

    pub(crate) fn trashed(&self, key: StrokeKey) -> Option<bool> {
        self.trash_components.get(key).map(|t| t.trashed)
    }

    pub(crate) fn set_trashed(&mut self, key: StrokeKey, trash: bool) {
        if let Some(trash_comp) = Arc::make_mut(&mut self.trash_components)
            .get_mut(key)
            .map(Arc::make_mut)
        {
            trash_comp.trashed = trash;
            self.update_chrono_to_last(key);
        }
    }

    pub(crate) fn set_trashed_keys(&mut self, keys: &[StrokeKey], trash: bool) {
        keys.iter().for_each(|&key| {
            self.set_selected(key, false);
            self.set_trashed(key, trash);
            self.update_chrono_to_last(key);
        });
    }

    pub(crate) fn trashed_keys_unordered(&self) -> Vec<StrokeKey> {
        self.stroke_components
            .keys()
            .filter(|&key| self.trashed(key).unwrap_or(false))
            .collect()
    }

    /// Removes all trashed strokes permanently from the store.
    #[allow(unused)]
    pub(crate) fn remove_trashed_strokes(&mut self) -> Vec<Stroke> {
        self.trashed_keys_unordered()
            .into_iter()
            .filter_map(|k| self.remove_stroke(k))
            .collect()
    }

    /// Trash strokes that collide with the given bounds.
    pub(crate) fn trash_colliding_strokes(
        &mut self,
        eraser_bounds: Aabb,
        viewport: Aabb,
    ) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();

        self.stroke_keys_as_rendered_intersecting_bounds(viewport)
            .into_iter()
            .filter(|&key| !self.layer_locked(key))
            .collect::<Vec<StrokeKey>>()
            .into_iter()
            .for_each(|key| {
                let mut trash_current_stroke = false;

                if let Some(stroke) = self.stroke_components.get(key) {
                    match stroke.as_ref() {
                        Stroke::BrushStroke(_) | Stroke::ShapeStroke(_) => {
                            // First check if eraser even intersects stroke bounds, avoiding unnecessary work
                            if eraser_bounds.intersects(&stroke.bounds()) {
                                for hitbox in stroke.hitboxes().into_iter() {
                                    if eraser_bounds.intersects(&hitbox) {
                                        trash_current_stroke = true;

                                        break;
                                    }
                                }
                            }
                        }
                        // Ignore other strokes when trashing with the Eraser
                        Stroke::TextStroke(_) | Stroke::VectorImage(_) | Stroke::BitmapImage(_) => {
                        }
                    }
                }

                if trash_current_stroke {
                    self.set_trashed(key, true);
                    widget_flags.store_modified = true;
                    widget_flags.resize = true;
                }
            });

        widget_flags
    }

    /// Cuts the brush strokes along the line from `a` to `b`: what is nearer to it than `radius` is removed,
    /// and a stroke that is crossed is replaced by the pieces that remain.
    ///
    /// The pieces stay on the layer and at the place in the stacking order of the stroke they come from.
    /// Strokes on locked or hidden layers and strokes that are not brush strokes are left alone.
    ///
    /// Returns the keys of the changed and the new strokes, which need their rendering regenerated.
    pub(crate) fn slice_strokes(&mut self, a: Vector2, b: Vector2, radius: f64) -> Vec<StrokeKey> {
        let bounds = Aabb::new(a.min(b), a.max(b)).loosened(radius);
        let mut changed = vec![];

        for key in self.stroke_keys_as_rendered_intersecting_bounds(bounds) {
            if self.layer_locked(key) {
                continue;
            }
            let Some(Stroke::BrushStroke(brushstroke)) =
                self.stroke_components.get(key).map(|s| &**s)
            else {
                continue;
            };
            let Some(pieces) = brushstroke.slice(a, b, radius) else {
                continue;
            };
            let Some(chrono_comp) = self.chrono_components.get(key).map(|c| **c) else {
                continue;
            };
            let mut pieces = pieces.into_iter();
            match pieces.next() {
                None => {
                    self.set_selected(key, false);
                    self.set_trashed(key, true);
                }
                Some(first) => {
                    // The first piece takes the place of the stroke.
                    if let Some(stroke) = self.get_stroke_mut(key) {
                        *stroke = Stroke::BrushStroke(first);
                    }
                    self.update_geometry_for_stroke(key);
                    changed.push(key);
                }
            }
            for piece in pieces {
                let new_key =
                    self.insert_stroke(Stroke::BrushStroke(piece), Some(chrono_comp.layer));
                // Same place in the stacking order as the stroke it was cut from.
                if let Some(new_chrono) =
                    Arc::make_mut(&mut self.chrono_components).get_mut(new_key)
                {
                    *new_chrono = Arc::new(chrono_comp);
                }
                changed.push(new_key);
            }
        }
        changed
    }

    /// Remove colliding stroke segments with the given bounds.
    /// The stroke is then split. Strokes that don't have segments are trashed completely.
    ///
    /// Returns the keys of all created or modified strokes.
    ///
    /// The returned strokes need to update their rendering.
    pub(crate) fn split_colliding_strokes(
        &mut self,
        eraser_bounds: Aabb,
        viewport: Aabb,
    ) -> (Vec<StrokeKey>, WidgetFlags) {
        let mut widget_flags = WidgetFlags::default();
        let mut modified_keys = vec![];

        let new_strokes = self
            .stroke_keys_as_rendered_intersecting_bounds(viewport)
            .into_iter()
            .filter(|&key| !self.layer_locked(key))
            .collect::<Vec<StrokeKey>>()
            .into_iter()
            .flat_map(|key| {
                let Some(stroke) = Arc::make_mut(&mut self.stroke_components)
                    .get_mut(key)
                    .map(Arc::make_mut)
                else {
                    return vec![];
                };

                let Some(chrono_comp) = self.chrono_components.get(key) else {
                    return vec![];
                };

                let mut new_strokes = vec![];
                let mut trash_current_stroke = false;
                let stroke_bounds = stroke.bounds();

                match stroke {
                    Stroke::BrushStroke(brushstroke) => {
                        if eraser_bounds.intersects(&stroke_bounds) {
                            let mut split = Vec::new();

                            let mut hits = brushstroke
                                .path
                                .hittest(&eraser_bounds, brushstroke.style.stroke_width() * 0.5)
                                .into_iter();

                            if let Some(first_hit) = hits.next() {
                                // Ranges of path element indices to split off.
                                // Path element 0 is the start, element `i` is the end of segment `i - 1`.
                                // A split starting after segment `prev` begins at the end of that segment,
                                // ranges with less than two elements are skipped.
                                let n_elements = brushstroke.n_path_elements();
                                let mut prev = first_hit;
                                for hit in hits {
                                    split.push(prev + 1..hit + 1);
                                    prev = hit;
                                }
                                // Catch the last
                                split.push(prev + 1..n_elements);

                                for range in split {
                                    if let Some(sub) = brushstroke.sub_stroke(range) {
                                        new_strokes
                                            .push((Stroke::BrushStroke(sub), chrono_comp.layer));
                                    }
                                }

                                // Modify the original stroke at the end.
                                // We keep the start, so we only need at least one segment
                                match brushstroke.sub_stroke(0..first_hit + 1) {
                                    Some(first) => *brushstroke = first,
                                    None => trash_current_stroke = true,
                                }

                                modified_keys.push(key);
                            }
                        }
                    }
                    Stroke::ShapeStroke(_) => {
                        if eraser_bounds.intersects(&stroke_bounds) {
                            for hitbox_elem in stroke.hitboxes().iter() {
                                if eraser_bounds.intersects(hitbox_elem) {
                                    trash_current_stroke = true;
                                    modified_keys.push(key);
                                }
                            }
                        }
                    }
                    // Ignore other strokes when trashing with the Eraser
                    Stroke::TextStroke(_) | Stroke::VectorImage(_) | Stroke::BitmapImage(_) => {}
                }

                if trash_current_stroke {
                    self.set_trashed(key, true);
                    widget_flags.store_modified = true;
                    widget_flags.resize = true;
                }

                new_strokes
            })
            .collect::<Vec<(Stroke, StrokeLayer)>>();

        modified_keys.append(
            &mut new_strokes
                .into_iter()
                .map(|(new_stroke, layer)| self.insert_stroke(new_stroke, Some(layer)))
                .collect(),
        );

        if !modified_keys.is_empty() {
            widget_flags.store_modified = true;
            widget_flags.resize = true;
        }

        (modified_keys, widget_flags)
    }
}
