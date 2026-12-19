// Imports
use super::chrono_comp::StrokeLayer;
use super::{StrokeKey, StrokeStore};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The id of a user layer. Strokes refer to it through [`StrokeLayer::UserLayer`].
pub type LayerId = u32;

/// A user layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename = "layer")]
pub struct Layer {
    #[serde(rename = "id")]
    id: LayerId,
    #[serde(rename = "name")]
    pub name: String,
    /// Strokes on hidden layers are not drawn, exported, selected or erased.
    #[serde(rename = "visible")]
    pub visible: bool,
    /// Strokes on locked layers are drawn, but can not be selected or erased.
    #[serde(rename = "locked")]
    pub locked: bool,
    /// The opacity of the layer as a whole, in the range [0.0, 1.0].
    #[serde(rename = "opacity", with = "rnote_compose::serialize::f64_dp3")]
    opacity: f64,
}

impl Default for Layer {
    fn default() -> Self {
        Self::new(0, Self::default_name(0))
    }
}

impl Layer {
    fn new(id: LayerId, name: String) -> Self {
        Self {
            id,
            name,
            visible: true,
            locked: false,
            opacity: 1.0,
        }
    }

    fn default_name(id: LayerId) -> String {
        format!("Layer {}", id + 1)
    }

    pub fn id(&self) -> LayerId {
        self.id
    }

    pub fn opacity(&self) -> f64 {
        self.opacity
    }

    /// Whether new strokes can be put on the layer.
    pub fn accepts_strokes(&self) -> bool {
        self.visible && !self.locked
    }
}

/// The user layers of a document, ordered from the bottom to the top.
///
/// There always is at least one layer, and the active layer always exists.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename = "layers")]
pub struct Layers {
    #[serde(rename = "layers")]
    layers: Vec<Layer>,
    #[serde(rename = "active")]
    active: LayerId,
    #[serde(rename = "next_id")]
    next_id: LayerId,
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            layers: vec![Layer::default()],
            active: 0,
            next_id: 1,
        }
    }
}

impl Layers {
    /// Restores the invariants after deserializing: at least one layer, unique ids, a valid active layer
    /// and opacities in range.
    pub(crate) fn sanitize(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.layers.retain(|l| seen.insert(l.id));
        if self.layers.is_empty() {
            self.layers.push(Layer::default());
        }
        for layer in self.layers.iter_mut() {
            layer.opacity = if layer.opacity.is_finite() {
                layer.opacity.clamp(0.0, 1.0)
            } else {
                1.0
            };
        }
        let max_id = self.layers.iter().map(|l| l.id).max().unwrap_or(0);
        self.next_id = self.next_id.max(max_id.saturating_add(1));
        if self.get(self.active).is_none() {
            self.active = self.layers.last().map(|l| l.id).unwrap_or(0);
        }
    }

    /// The layers, from the bottom to the top.
    pub fn iter(&self) -> std::slice::Iter<'_, Layer> {
        self.layers.iter()
    }

    pub fn len(&self) -> usize {
        self.layers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    pub fn get(&self, id: LayerId) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }

    fn get_mut(&mut self, id: LayerId) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|l| l.id == id)
    }

    /// The position of the layer in the stack, 0 is the bottom.
    pub fn position(&self, id: LayerId) -> Option<usize> {
        self.layers.iter().position(|l| l.id == id)
    }

    pub fn active(&self) -> LayerId {
        self.active
    }

    pub fn active_layer(&self) -> &Layer {
        self.get(self.active)
            .expect("the active layer always exists")
    }

    /// The layer new strokes go to: the active one, or else the topmost layer that accepts strokes.
    pub fn target_for_new_strokes(&self) -> Option<LayerId> {
        if self.active_layer().accepts_strokes() {
            return Some(self.active);
        }
        self.layers
            .iter()
            .rev()
            .find(|l| l.accepts_strokes())
            .map(|l| l.id)
    }

    fn set_active(&mut self, id: LayerId) -> bool {
        if self.get(id).is_none() || self.active == id {
            return false;
        }
        self.active = id;
        true
    }

    /// Adds a new layer above the active one and makes it the active layer.
    fn add(&mut self, name: Option<String>) -> LayerId {
        let id = self.next_id;
        self.next_id += 1;
        let layer = Layer::new(id, name.unwrap_or_else(|| Layer::default_name(id)));
        let pos = self
            .position(self.active)
            .map_or(self.layers.len(), |p| p + 1);
        self.layers.insert(pos, layer);
        self.active = id;
        id
    }

    /// Removes a layer. The last layer can not be removed.
    fn remove(&mut self, id: LayerId) -> bool {
        let Some(pos) = self.position(id) else {
            return false;
        };
        if self.layers.len() <= 1 {
            return false;
        }
        self.layers.remove(pos);
        if self.active == id {
            // The layer below becomes active, or the new bottom layer.
            self.active = self.layers[pos.saturating_sub(1)].id;
        }
        true
    }

    /// Moves a layer to the given position in the stack, 0 is the bottom.
    fn move_to(&mut self, id: LayerId, new_pos: usize) -> bool {
        let Some(pos) = self.position(id) else {
            return false;
        };
        let new_pos = new_pos.min(self.layers.len() - 1);
        if pos == new_pos {
            return false;
        }
        let layer = self.layers.remove(pos);
        self.layers.insert(new_pos, layer);
        true
    }
}

/// Systems that are related to user layers.
impl StrokeStore {
    pub fn layers(&self) -> &Layers {
        &self.layers
    }

    /// The user layer of a stroke, if it is on one. Images, document content and highlighter strokes
    /// are stacked automatically and are not on a user layer.
    pub(crate) fn user_layer_of(&self, key: StrokeKey) -> Option<LayerId> {
        match self.chrono_components.get(key)?.layer {
            StrokeLayer::UserLayer(id) => Some(id),
            _ => None,
        }
    }

    /// Whether the stroke is on a hidden layer.
    pub(crate) fn layer_hidden(&self, key: StrokeKey) -> bool {
        self.user_layer_of(key)
            .and_then(|id| self.layers.get(id))
            .is_some_and(|l| !l.visible)
    }

    /// Whether the stroke is on a locked layer.
    pub(crate) fn layer_locked(&self, key: StrokeKey) -> bool {
        self.user_layer_of(key)
            .and_then(|id| self.layers.get(id))
            .is_some_and(|l| l.locked)
    }

    /// Whether the stroke is a mask, see [`crate::strokes::BrushStroke::mask`].
    pub(crate) fn is_mask(&self, key: StrokeKey) -> bool {
        self.stroke_components
            .get(key)
            .is_some_and(|stroke| stroke.is_mask())
    }

    /// Whether tools leave the stroke alone: it is on a locked layer, or it is a mask.
    ///
    /// Masks are not visible themselves. They are removed with [`Self::clear_masks`] or by undoing them.
    pub(crate) fn protected(&self, key: StrokeKey) -> bool {
        self.layer_locked(key) || self.is_mask(key)
    }

    /// The masks that are shown, in the order they were drawn.
    pub(crate) fn mask_keys(&self) -> Vec<StrokeKey> {
        self.stroke_keys_as_rendered()
            .into_iter()
            .filter(|&key| self.is_mask(key))
            .collect()
    }

    /// Removes the masks, which brings back the ink they hide. On locked layers they stay.
    ///
    /// Returns the keys of the removed masks.
    pub(crate) fn clear_masks(&mut self) -> Vec<StrokeKey> {
        let keys: Vec<StrokeKey> = self
            .mask_keys()
            .into_iter()
            .filter(|&key| !self.layer_locked(key))
            .collect();
        for &key in &keys {
            self.set_trashed(key, true);
        }
        keys
    }

    /// Whether the stroke is trashed or on a hidden layer: it then is not drawn and can not be interacted with.
    pub(crate) fn not_shown(&self, key: StrokeKey) -> bool {
        self.trashed(key).unwrap_or(false) || self.layer_hidden(key)
    }

    /// The opacity of the layer of the stroke.
    pub(crate) fn layer_opacity_of(&self, key: StrokeKey) -> f64 {
        self.user_layer_of(key)
            .and_then(|id| self.layers.get(id))
            .map_or(1.0, |l| l.opacity)
    }

    /// The keys of all strokes on the layer that are not trashed, in the order they are rendered.
    pub(crate) fn keys_on_layer(&self, id: LayerId) -> Vec<StrokeKey> {
        self.keys_sorted_chrono()
            .into_iter()
            .filter(|&key| {
                self.user_layer_of(key) == Some(id) && !self.trashed(key).unwrap_or(false)
            })
            .collect()
    }

    /// The user layer for a newly inserted stroke. Adds a layer if no existing one accepts strokes.
    pub(crate) fn layer_for_new_stroke(&mut self) -> LayerId {
        match self.layers.target_for_new_strokes() {
            Some(id) => id,
            None => Arc::make_mut(&mut self.layers).add(None),
        }
    }

    fn set_layer_of(&mut self, keys: &[StrokeKey], id: LayerId) {
        let chrono_components = Arc::make_mut(&mut self.chrono_components);
        for &key in keys {
            if let Some(chrono_comp) = chrono_components.get_mut(key) {
                Arc::make_mut(chrono_comp).layer = StrokeLayer::UserLayer(id);
            }
        }
    }

    /// Moves the strokes to the top of their layer, keeping their relative order.
    fn stack_on_top(&mut self, keys: &[StrokeKey]) {
        for &key in keys {
            self.update_chrono_to_last(key);
        }
    }

    pub(crate) fn set_active_layer(&mut self, id: LayerId) -> bool {
        // No copy of the layers when nothing changes.
        self.layers.get(id).is_some()
            && self.layers.active() != id
            && Arc::make_mut(&mut self.layers).set_active(id)
    }

    pub(crate) fn add_layer(&mut self, name: Option<String>) -> LayerId {
        Arc::make_mut(&mut self.layers).add(name)
    }

    pub(crate) fn rename_layer(&mut self, id: LayerId, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.layers.get(id).is_none_or(|l| l.name == name) {
            return false;
        }
        Arc::make_mut(&mut self.layers).get_mut(id).unwrap().name = name.to_string();
        true
    }

    pub(crate) fn set_layer_visible(&mut self, id: LayerId, visible: bool) -> bool {
        if self.layers.get(id).is_none_or(|l| l.visible == visible) {
            return false;
        }
        if !visible {
            // Hidden strokes can not stay selected.
            let keys = self.keys_on_layer(id);
            self.set_selected_keys(&keys, false);
        }
        Arc::make_mut(&mut self.layers).get_mut(id).unwrap().visible = visible;
        true
    }

    pub(crate) fn set_layer_locked(&mut self, id: LayerId, locked: bool) -> bool {
        if self.layers.get(id).is_none_or(|l| l.locked == locked) {
            return false;
        }
        if locked {
            let keys = self.keys_on_layer(id);
            self.set_selected_keys(&keys, false);
        }
        Arc::make_mut(&mut self.layers).get_mut(id).unwrap().locked = locked;
        true
    }

    pub(crate) fn set_layer_opacity(&mut self, id: LayerId, opacity: f64) -> bool {
        if !opacity.is_finite() {
            return false;
        }
        let opacity = opacity.clamp(0.0, 1.0);
        if self.layers.get(id).is_none_or(|l| l.opacity == opacity) {
            return false;
        }
        Arc::make_mut(&mut self.layers).get_mut(id).unwrap().opacity = opacity;
        true
    }

    /// Moves a layer to the given position in the stack, 0 is the bottom.
    pub(crate) fn move_layer(&mut self, id: LayerId, new_pos: usize) -> bool {
        self.layers.position(id).is_some_and(|pos| {
            pos != new_pos.min(self.layers.len() - 1)
                && Arc::make_mut(&mut self.layers).move_to(id, new_pos)
        })
    }

    /// Removes a layer and trashes its strokes. The last layer can not be removed.
    pub(crate) fn remove_layer(&mut self, id: LayerId) -> bool {
        if self.layers.len() <= 1 || self.layers.get(id).is_none() {
            return false;
        }
        let keys = self.keys_on_layer(id);
        self.set_selected_keys(&keys, false);
        self.set_trashed_keys(&keys, true);
        Arc::make_mut(&mut self.layers).remove(id)
    }

    /// Merges a layer into the one below it. Its strokes end up on top of the strokes of the lower layer.
    ///
    /// Returns the id of the layer that was merged into.
    pub(crate) fn merge_layer_down(&mut self, id: LayerId) -> Option<LayerId> {
        let pos = self.layers.position(id)?;
        let below = self.layers.iter().nth(pos.checked_sub(1)?)?.id();
        let keys = self.keys_on_layer(id);
        self.set_layer_of(&keys, below);
        self.stack_on_top(&keys);
        let was_active = self.layers.active() == id;
        let layers = Arc::make_mut(&mut self.layers);
        layers.remove(id);
        if was_active {
            layers.set_active(below);
        }
        Some(below)
    }

    /// Duplicates a layer with its strokes. The copy is placed above it and becomes the active layer.
    ///
    /// Returns the id of the new layer and the keys of the new strokes, which need their rendering generated.
    pub(crate) fn duplicate_layer(&mut self, id: LayerId) -> Option<(LayerId, Vec<StrokeKey>)> {
        let source = self.layers.get(id)?.clone();
        let keys = self.keys_on_layer(id);

        let layers = Arc::make_mut(&mut self.layers);
        layers.set_active(id);
        let new_id = layers.add(Some(format!("{} copy", source.name)));
        {
            let new_layer = layers.get_mut(new_id).unwrap();
            new_layer.visible = source.visible;
            new_layer.locked = source.locked;
            new_layer.opacity = source.opacity;
        }

        let new_keys = keys
            .into_iter()
            .filter_map(|key| {
                let stroke = (**self.stroke_components.get(key)?).clone();
                Some(self.insert_stroke(stroke, Some(StrokeLayer::UserLayer(new_id))))
            })
            .collect();
        Some((new_id, new_keys))
    }

    /// Moves the strokes onto the layer, on top of its content. Strokes that are not on a user layer are skipped.
    ///
    /// Returns the keys of the moved strokes.
    pub(crate) fn move_strokes_to_layer(
        &mut self,
        keys: &[StrokeKey],
        id: LayerId,
    ) -> Vec<StrokeKey> {
        if self.layers.get(id).is_none() {
            return vec![];
        }
        let keys: Vec<StrokeKey> = keys
            .iter()
            .copied()
            .filter(|&key| self.user_layer_of(key).is_some_and(|l| l != id))
            .collect();
        self.set_layer_of(&keys, id);
        self.stack_on_top(&keys);
        keys
    }

    /// Puts strokes that refer to a layer that does not exist onto the bottom layer.
    pub(crate) fn repair_stroke_layers(&mut self) {
        let orphaned: Vec<StrokeKey> = self
            .chrono_components
            .iter()
            .filter_map(|(key, chrono_comp)| match chrono_comp.layer {
                StrokeLayer::UserLayer(id) if self.layers.get(id).is_none() => Some(key),
                _ => None,
            })
            .collect();
        let bottom = self.layers.iter().next().map(|l| l.id());
        if let Some(bottom) = bottom {
            self.set_layer_of(&orphaned, bottom);
        }
    }
}
