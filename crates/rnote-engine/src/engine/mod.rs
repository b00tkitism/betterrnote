// Modules
pub mod animation;
pub mod config;
pub mod export;
pub mod import;
pub mod rendering;
pub mod snapshot;
pub mod strokecontent;
pub mod visual_debug;

// Re-exports
pub use animation::Animation;
pub use config::EngineConfig;
pub use config::EngineConfigShared;
pub use export::ExportPrefs;
pub use import::ImportPrefs;
pub use snapshot::EngineSnapshot;
pub use strokecontent::{LayeredStroke, StrokeContent};

// Imports
use crate::Image;
use crate::document::{Layout, SavedViewport};
use crate::pens::PenMode;
use crate::pens::{Pen, PenStyle};
use crate::store::render_comp::{self, RenderCompState};
use crate::store::{LayerId, StrokeKey, ZOrderChange};
use crate::strokes::content::GeneratedContentImages;
use crate::strokes::textstroke::{TextAttribute, TextStyle};
use crate::{Camera, Document, PenHolder, StrokeStore};
use crate::{SelectionCollision, WidgetFlags};
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use futures::channel::{mpsc, oneshot};
use p2d::bounding_volume::{Aabb, BoundingVolume};
use p2d::math::Vector2;
use rnote_compose::eventresult::EventPropagation;
use rnote_compose::ext::AabbExt;
use rnote_compose::penevent::{PenEvent, ShortcutKey};
use rnote_compose::{Color, SplitOrder};
use serde::{Deserialize, Serialize};
use snapshot::Snapshotable;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Instant;
use tracing::error;

/// An immutable view into the engine, excluding the penholder.
#[derive(Debug)]
pub struct EngineView<'a> {
    pub tasks_tx: EngineTaskSender,
    pub config: &'a EngineConfig,
    pub document: &'a Document,
    pub store: &'a StrokeStore,
    pub camera: &'a Camera,
    #[cfg(feature = "ui")]
    pub audioplayer: &'a Option<crate::AudioPlayer>,
    pub animation: &'a Animation,
}

/// Constructs an `EngineView` from an identifier containing an `Engine` instance.
#[macro_export]
macro_rules! engine_view {
    ($engine:ident) => {
        $crate::engine::EngineView {
            tasks_tx: $engine.tasks_tx.clone(),
            config: &$engine.config.read(),
            document: &$engine.document,
            store: &$engine.store,
            camera: &$engine.camera,
            #[cfg(feature = "ui")]
            audioplayer: &$engine.audioplayer,
            animation: &$engine.animation,
        }
    };
}

/// A mutable view into the engine, excluding the penholder.
#[derive(Debug)]
pub struct EngineViewMut<'a> {
    pub tasks_tx: EngineTaskSender,
    pub config: &'a mut EngineConfig,
    pub document: &'a mut Document,
    pub store: &'a mut StrokeStore,
    pub camera: &'a mut Camera,
    #[cfg(feature = "ui")]
    pub audioplayer: &'a mut Option<crate::AudioPlayer>,
    pub animation: &'a mut Animation,
}

/// Constructs an `EngineViewMut` from an identifier containing an `Engine` instance.
#[macro_export]
macro_rules! engine_view_mut {
    ($engine:ident) => {
        $crate::engine::EngineViewMut {
            tasks_tx: $engine.tasks_tx.clone(),
            config: &mut $engine.config.write(),
            document: &mut $engine.document,
            store: &mut $engine.store,
            camera: &mut $engine.camera,
            #[cfg(feature = "ui")]
            audioplayer: &mut $engine.audioplayer,
            animation: &mut $engine.animation,
        }
    };
}

impl EngineViewMut<'_> {
    // Converts itself to the immutable view.
    pub(crate) fn as_im<'m>(&'m self) -> EngineView<'m> {
        EngineView::<'m> {
            tasks_tx: self.tasks_tx.clone(),
            config: self.config,
            document: self.document,
            store: self.store,
            camera: self.camera,
            #[cfg(feature = "ui")]
            audioplayer: self.audioplayer,
            animation: self.animation,
        }
    }
}

#[derive(Debug, Clone)]
/// An engine task, usually coming from a spawned thread and to be processed with [Engine::handle_engine_task].
pub enum EngineTask {
    /// Replace the images for rendering of the given stroke.
    ///
    /// The state of the render component should be set **before** spawning a thread, generating images and sending this task,
    /// to avoid spawning large amounts of already outdated rendering tasks when checking the render component's state on resize/zooming, etc. .
    UpdateStrokeWithImages {
        /// The stroke key.
        key: StrokeKey,
        /// The generated images.
        images: GeneratedContentImages,
        /// The image scale-factor the render task was using while generating the images.
        image_scale: f64,
    },
    /// Appends the images to the rendering of the given stroke.
    ///
    /// The state of the render component should be set **before** spawning a thread, generating images and sending this task,
    /// to avoid spawning large amounts of already outdated rendering tasks when checking the render component's state on resize/zooming, etc. .
    AppendImagesToStroke {
        /// The stroke key
        key: StrokeKey,
        /// The generated images
        images: GeneratedContentImages,
    },
    /// Requests that the typewriter cursor should be blinked/toggled
    BlinkTypewriterCursor,
    /// Change the permanent zoom to the given value
    Zoom(f64),
    /// Indicates that the application is quitting. Sent to quit the handler which receives the tasks.
    Quit,
}

#[derive(Debug, Clone)]
pub struct EngineTaskSender(mpsc::UnboundedSender<EngineTask>);

impl EngineTaskSender {
    pub fn send(&self, task: EngineTask) {
        if let Err(e) = self.0.unbounded_send(task) {
            let err = format!("{e:?}");
            error!(
                "Failed to send engine task {:?}, Err: {err}",
                e.into_inner()
            );
        }
    }
}

#[derive(Debug)]
pub struct EngineTaskReceiver(mpsc::UnboundedReceiver<EngineTask>);

impl EngineTaskReceiver {
    pub fn recv(&mut self) -> futures::stream::Next<'_, UnboundedReceiver<EngineTask>> {
        self.0.next()
    }
}

/// Measurements of the selection, in millimetres on paper (at the resolution of the document format).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measurements {
    /// The number of strokes that are selected.
    pub count: usize,
    /// The width of the bounds of the selection.
    pub width: f64,
    /// The height of the bounds of the selection.
    pub height: f64,
    /// The length of the outlines of the selected brush strokes and shapes together, when there are any.
    pub length: Option<f64>,
    /// The area in square millimetres that is enclosed, when a single closed stroke or shape is selected.
    pub area: Option<f64>,
}

/// What strokes have in common with the selection, for selecting more of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimilarBy {
    /// The same stroke colour.
    Color,
    /// The same kind: brush strokes, shapes, text, or images.
    Kind,
}

/// What selected strokes are aligned with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment {
    Left,
    HorizontalCenter,
    Right,
    Top,
    VerticalCenter,
    Bottom,
}

/// The engine.
#[derive(Debug, Serialize, Deserialize)]
#[serde(default, rename = "engine")]
pub struct Engine {
    #[serde(rename = "config")]
    pub(crate) config: EngineConfigShared,
    #[serde(rename = "document")]
    pub document: Document,
    #[serde(rename = "store")]
    pub store: StrokeStore,
    #[serde(rename = "camera")]
    pub camera: Camera,
    #[serde(rename = "penholder")]
    pub penholder: PenHolder,

    #[cfg(feature = "ui")]
    #[serde(skip)]
    audioplayer: Option<crate::AudioPlayer>,
    #[serde(skip)]
    pub animation: Animation,
    // the task sender. Must not be modified, only cloned.
    #[serde(skip)]
    tasks_tx: EngineTaskSender,
    #[serde(skip)]
    tasks_rx: Option<EngineTaskReceiver>,
    // Background rendering
    #[serde(skip)]
    background_tile_image: Option<Image>,
    #[cfg(feature = "ui")]
    #[serde(skip)]
    background_rendernodes: Vec<gtk4::gsk::RenderNode>,
    // Origin indicator rendering
    #[serde(skip)]
    origin_indicator_image: Option<Image>,
    #[cfg(feature = "ui")]
    #[serde(skip)]
    origin_indicator_rendernode: Option<gtk4::gsk::RenderNode>,
}

impl Default for Engine {
    fn default() -> Self {
        let (tasks_tx, tasks_rx) = futures::channel::mpsc::unbounded::<EngineTask>();

        Self {
            config: EngineConfigShared(Arc::new(RwLock::new(EngineConfig::default()))),
            document: Document::default(),
            store: StrokeStore::default(),
            camera: Camera::default(),
            penholder: PenHolder::default(),

            #[cfg(feature = "ui")]
            audioplayer: None,
            animation: Animation::default(),
            tasks_tx: EngineTaskSender(tasks_tx),
            tasks_rx: Some(EngineTaskReceiver(tasks_rx)),
            background_tile_image: None,
            #[cfg(feature = "ui")]
            background_rendernodes: Vec::default(),
            origin_indicator_image: None,
            #[cfg(feature = "ui")]
            origin_indicator_rendernode: None,
        }
    }
}

impl Engine {
    pub(crate) const STROKE_BOUNDS_INTERSECTION_TOLERANCE: f64 = 1e-3;

    pub fn install_config(
        &mut self,
        config: &EngineConfigShared,
        data_dir: Option<PathBuf>,
    ) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();

        let pen_sounds = config.read().pen_sounds;

        self.config = config.clone();
        self.set_pen_sounds(pen_sounds, data_dir);

        widget_flags |= self
            .penholder
            .reinstall_pen_current_style(&mut engine_view_mut!(self));
        widget_flags |= self.doc_resize_to_fit_content();
        widget_flags.redraw = true;
        widget_flags.refresh_ui = true;
        widget_flags
    }

    pub fn engine_tasks_tx(&self) -> EngineTaskSender {
        self.tasks_tx.clone()
    }

    pub fn take_engine_tasks_rx(&mut self) -> Option<EngineTaskReceiver> {
        self.tasks_rx.take()
    }

    /// Whether pen sounds are enabled.
    pub fn pen_sounds(&self) -> bool {
        self.config.read().pen_sounds
    }

    /// Enables/disables the pen sounds.
    ///
    /// If pen sound should be enabled, the pkg data dir must be provided.
    pub fn set_pen_sounds(&mut self, pen_sounds: bool, pkg_data_dir: Option<PathBuf>) {
        self.config.write().pen_sounds = pen_sounds;

        #[cfg(feature = "ui")]
        {
            if pen_sounds {
                if let Some(pkg_data_dir) = pkg_data_dir {
                    // Only create and init a new audioplayer if it does not already exist
                    if self.audioplayer.is_none() {
                        self.audioplayer = match crate::AudioPlayer::new_init(pkg_data_dir) {
                            Ok(audioplayer) => Some(audioplayer),
                            Err(e) => {
                                error!(
                                    "Creating a new audioplayer failed while enabling pen sounds, Err: {e:?}"
                                );
                                None
                            }
                        }
                    }
                }
            } else {
                self.audioplayer.take();
            }
        }
        #[cfg(not(feature = "ui"))]
        {
            let _ = pkg_data_dir;
        }
    }

    pub fn optimize_epd(&self) -> bool {
        self.config.read().optimize_epd
    }

    /// Takes a snapshot of the current state.
    pub fn take_snapshot(&self) -> EngineSnapshot {
        let mut store_history_entry = self.store.create_history_entry();

        // Remove all trashed strokes
        let trashed_keys = store_history_entry
            .trash_components
            .iter()
            .filter_map(|(key, trash_comp)| if trash_comp.trashed { Some(key) } else { None })
            .collect::<Vec<StrokeKey>>();

        for key in trashed_keys {
            Arc::make_mut(&mut store_history_entry.stroke_components).remove(key);
        }

        EngineSnapshot {
            document: self.document.extract_snapshot_data(),
            camera: self.camera.extract_snapshot_data(),
            stroke_components: Arc::clone(&store_history_entry.stroke_components),
            chrono_components: Arc::clone(&store_history_entry.chrono_components),
            chrono_counter: store_history_entry.chrono_counter,
            layers: Arc::clone(&store_history_entry.layers),
        }
    }

    /// Imports an engine snapshot. A save file should always be loaded with this method.
    pub fn load_snapshot(&mut self, snapshot: EngineSnapshot) -> WidgetFlags {
        self.document = snapshot.document.extract_snapshot_data();
        self.camera = snapshot.camera.extract_snapshot_data();
        let mut widget_flags = self.store.import_from_snapshot(&snapshot)
            | self.doc_resize_autoexpand()
            | self.current_pen_update_state()
            | self.background_rendering_regenerate()
            | self.update_content_rendering_current_viewport();
        widget_flags.refresh_ui = true;
        widget_flags.view_modified = true;
        widget_flags
    }

    /// Records the current store state and saves it as a history entry.
    pub fn record(&mut self, now: Instant) -> WidgetFlags {
        self.apply_history_limit();
        self.store.record(now)
    }

    /// Makes the history as long as the settings say.
    fn apply_history_limit(&mut self) {
        let limit = self.config.read().history_limit.clamp(
            EngineConfig::HISTORY_LIMIT_MIN,
            EngineConfig::HISTORY_LIMIT_MAX,
        );
        // The current state is held in the history as well.
        self.store.set_history_max_len(limit + 1);
    }

    /// How many steps can be undone right now.
    pub fn undo_steps(&self) -> usize {
        self.store.undo_steps()
    }

    /// Update the state of the latest history entry with the current document state.
    pub fn update_latest_history_entry(&mut self, now: Instant) -> WidgetFlags {
        self.store.update_latest_history_entry(now)
    }

    /// Undo the latest changes.
    pub fn undo(&mut self, now: Instant) -> WidgetFlags {
        self.store.undo(now)
            | self.doc_resize_autoexpand()
            | self.current_pen_update_state()
            | self.update_rendering_current_viewport()
    }

    /// Redo the latest changes.
    pub fn redo(&mut self, now: Instant) -> WidgetFlags {
        self.store.redo(now)
            | self.doc_resize_autoexpand()
            | self.current_pen_update_state()
            | self.update_rendering_current_viewport()
    }

    pub fn can_undo(&self) -> bool {
        self.store.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.store.can_redo()
    }

    // Clears the entire engine.
    pub fn clear(&mut self) -> WidgetFlags {
        self.store.clear() | self.current_pen_update_state() | self.return_to_origin(None)
    }

    /// Handle a received task from tasks_rx.
    /// Returns [WidgetFlags] to indicate what needs to be updated in the UI.
    ///
    /// An example of how to use it:
    /// ```rust, ignore
    ///
    /// glib::spawn_future_local(clone!(@weak canvas, @weak appwindow => async move {
    ///    let mut task_rx = canvas.engine_mut().regenerate_channel();
    ///
    ///    loop {
    ///        if let Some(task) = task_rx.next().await {
    ///            let (widget_flags, quit) = canvas.engine_mut().handle_engine_task(task);
    ///            canvas.emit_handle_widget_flags(widget_flags);
    ///
    ///            if quit {
    ///                break;
    ///            }
    ///        }
    ///    }
    /// }));
    /// ```
    pub fn handle_engine_task(&mut self, task: EngineTask) -> (WidgetFlags, bool) {
        let mut widget_flags = WidgetFlags::default();
        let mut quit = false;

        match task {
            EngineTask::UpdateStrokeWithImages {
                key,
                images,
                image_scale,
            } => {
                if let Some(state) = self.store.render_comp_state(key) {
                    match state {
                        RenderCompState::Complete | RenderCompState::ForViewport(_) => {
                            // The rendering was already regenerated in the meantime,
                            // so we just discard the render task result
                        }
                        RenderCompState::BusyRenderingInTask => {
                            if (self.camera.image_scale()
                                - render_comp::RENDER_IMAGE_SCALE_TOLERANCE
                                ..self.camera.image_scale()
                                    + render_comp::RENDER_IMAGE_SCALE_TOLERANCE)
                                .contains(&image_scale)
                            {
                                // Only when the image scale is roughly the same as when the render task was started,
                                // the new images are considered valid and can replace the old.
                                self.store.replace_rendering_with_images(key, images);
                            }
                            widget_flags.redraw = true;
                        }
                        RenderCompState::Dirty => {
                            // If the state was flagged dirty in the meantime,
                            // it is expected that retriggering rendering will be handled elsewhere
                        }
                    }
                }
            }
            EngineTask::AppendImagesToStroke { key, images } => {
                self.store.append_rendering_images(key, images);
                widget_flags.redraw = true;
            }
            EngineTask::BlinkTypewriterCursor => {
                if let Pen::Typewriter(typewriter) = self.penholder.current_pen_mut() {
                    typewriter.toggle_cursor_visibility();
                    widget_flags.redraw = true;
                }
            }
            EngineTask::Zoom(zoom) => {
                widget_flags |= self.camera.zoom_temporarily_to(1.0) | self.camera.zoom_to(zoom);

                let all_strokes = self.store.stroke_keys_unordered();
                self.store.set_rendering_dirty_for_strokes(&all_strokes);
                widget_flags |= self.doc_resize_autoexpand()
                    | self.background_rendering_regenerate()
                    | self.update_rendering_current_viewport();
            }
            EngineTask::Quit => {
                widget_flags |= self.set_active(false);
                quit = true;
            }
        }

        (widget_flags, quit)
    }

    /// Handle a pen event.
    pub fn handle_pen_event(
        &mut self,
        event: PenEvent,
        pen_mode: Option<PenMode>,
        now: Instant,
    ) -> (EventPropagation, WidgetFlags) {
        // The pens record on their own.
        self.apply_history_limit();
        self.penholder
            .handle_pen_event(event, pen_mode, now, &mut engine_view_mut!(self))
    }

    /// Handle a pressed shortcut key.
    pub fn handle_pressed_shortcut_key(
        &mut self,
        shortcut_key: ShortcutKey,
        now: Instant,
    ) -> (EventPropagation, WidgetFlags) {
        self.penholder
            .handle_pressed_shortcut_key(shortcut_key, now, &mut engine_view_mut!(self))
    }

    /// Change the pen style.
    pub fn change_pen_style(&mut self, new_style: PenStyle) -> WidgetFlags {
        self.penholder
            .change_style(new_style, &mut engine_view_mut!(self))
    }

    /// Switches to the tool of another slot.
    ///
    /// The current tool is put away into the slot that was active as it is now, with all its settings, and the
    /// tool of the other slot is taken out as it was left.
    pub fn activate_tool_slot(&mut self, index: usize) -> WidgetFlags {
        use crate::pens::pensconfig::{ToolSlot, ToolSlots};

        if index >= ToolSlots::COUNT {
            return WidgetFlags::default();
        }
        let current_style = self.penholder.current_pen_style(&engine_view!(self));
        let new_style = {
            let mut config = self.config.write();
            config.tool_slots.sanitize();
            let active = config.tool_slots.active;
            config.tool_slots.slots[active] = ToolSlot::capture(&config.pens_config, current_style);
            let slot = config.tool_slots.slots[index].clone();
            slot.apply(&mut config.pens_config);
            config.tool_slots.active = index;
            slot.pen_style
        };
        let mut widget_flags = self.change_pen_style(new_style);
        widget_flags |= self.change_pen_style_override(None);
        // The settings of the pen changed under it.
        widget_flags |= self.reinstall_pen_current_style();
        widget_flags.refresh_ui = true;
        widget_flags.redraw = true;
        widget_flags
    }

    /// Changes a property of the tool in use. Returns the value it got, if the tool has that property.
    fn change_active_tool(
        &mut self,
        change: impl FnOnce(&mut crate::pens::PensConfig, PenStyle) -> Option<f64>,
    ) -> (Option<f64>, WidgetFlags) {
        let pen_style = self.current_pen_style_w_override();
        let value = change(&mut self.config.write().pens_config, pen_style);
        let mut widget_flags = WidgetFlags::default();
        if value.is_some() {
            widget_flags |= self.reinstall_pen_current_style();
            widget_flags.refresh_ui = true;
        }
        (value, widget_flags)
    }

    /// Sets the size of the tool in use.
    pub fn set_active_tool_width(&mut self, width: f64) -> (Option<f64>, WidgetFlags) {
        self.change_active_tool(|config, style| config.set_tool_width(style, width))
    }

    /// Steps the size of the tool in use up (`steps > 0`) or down, in proportion to the size.
    pub fn step_active_tool_width(&mut self, steps: i32) -> (Option<f64>, WidgetFlags) {
        self.change_active_tool(|config, style| {
            let width = config.tool_width(style)?;
            config.set_tool_width(style, width * Self::TOOL_WIDTH_STEP.powi(steps))
        })
    }

    /// Steps the opacity of the colour of the tool in use up (`steps > 0`) or down, by tenths.
    pub fn step_active_tool_opacity(&mut self, steps: i32) -> (Option<f64>, WidgetFlags) {
        self.change_active_tool(|config, style| {
            let opacity = config.tool_color(style)?.a;
            // On the grid of tenths, so that the steps come back to round values.
            let stepped = ((opacity * 10.0).round() + f64::from(steps)) / 10.0;
            config.set_tool_opacity(style, stepped)
        })
    }

    /// The factor one step of [`Self::step_active_tool_width`] changes the size by.
    pub const TOOL_WIDTH_STEP: f64 = 1.15;

    /// Sets the opacity of the colour of the tool in use.
    pub fn set_active_tool_opacity(&mut self, opacity: f64) -> (Option<f64>, WidgetFlags) {
        self.change_active_tool(|config, style| config.set_tool_opacity(style, opacity))
    }

    /// Sets how much the lines of the tool in use are smoothed.
    pub fn set_active_tool_smoothness(&mut self, smoothness: f64) -> (Option<f64>, WidgetFlags) {
        self.change_active_tool(|config, style| config.set_tool_smoothness(style, smoothness))
    }

    /// The tool slots as they are now: the active one holds the current tool with its current settings.
    pub fn tool_slots(&self) -> crate::pens::pensconfig::ToolSlots {
        use crate::pens::pensconfig::ToolSlot;

        let current_style = self.penholder.current_pen_style(&engine_view!(self));
        let config = self.config.read();
        let mut slots = config.tool_slots.clone();
        slots.sanitize();
        let active = slots.active;
        slots.slots[active] = ToolSlot::capture(&config.pens_config, current_style);
        slots
    }

    /// Puts the tools the slots started with back into them, and switches to the first.
    pub fn reset_tool_slots(&mut self) -> WidgetFlags {
        use crate::pens::pensconfig::ToolSlots;

        {
            let mut config = self.config.write();
            config.tool_slots = ToolSlots::default();
            // The first slot is taken out below. What is put away before that must be its default too.
            let first = config.tool_slots.slots[0].clone();
            first.apply(&mut config.pens_config);
        }
        let first_style = self.config.read().tool_slots.slots[0].pen_style;
        let mut widget_flags = self.change_pen_style(first_style);
        widget_flags |= self.change_pen_style_override(None);
        widget_flags |= self.reinstall_pen_current_style();
        widget_flags.refresh_ui = true;
        widget_flags.redraw = true;
        widget_flags
    }

    /// Change the pen style (temporary) override.
    pub fn change_pen_style_override(
        &mut self,
        new_style_override: Option<PenStyle>,
    ) -> WidgetFlags {
        self.penholder
            .change_style_override(new_style_override, &mut engine_view_mut!(self))
    }

    /// Change the pen mode. Relevant for stylus input.
    pub fn change_pen_mode(&mut self, pen_mode: PenMode) -> WidgetFlags {
        self.penholder
            .change_pen_mode(pen_mode, &mut engine_view_mut!(self))
    }

    /// Reinstall the pen in the current style.
    pub fn reinstall_pen_current_style(&mut self) -> WidgetFlags {
        self.penholder
            .reinstall_pen_current_style(&mut engine_view_mut!(self))
    }

    /// Set the engine active or inactive.
    pub fn set_active(&mut self, active: bool) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if active {
            widget_flags |= self.reinstall_pen_current_style()
                | self.background_rendering_regenerate()
                | self.update_content_rendering_current_viewport();
            widget_flags.view_modified = true;
        } else {
            widget_flags |= self.clear_rendering() | self.penholder.deinit_current_pen();
        }
        widget_flags
    }

    /// Generate bounds for each page on the document which contains content.
    pub fn pages_bounds_w_content(&self, split_order: SplitOrder) -> Vec<Aabb> {
        let doc_bounds = self.document.bounds();
        let keys = self.store.stroke_keys_as_rendered();

        let strokes_bounds = self.store.strokes_bounds(&keys);

        let pages_bounds = doc_bounds
            .split_extended_origin_aligned(self.document.config.format.size(), split_order)
            .into_iter()
            .filter(|page_bounds| {
                // Filter the pages out that don't intersect with any stroke
                strokes_bounds.iter().any(|stroke_bounds| {
                    stroke_bounds.intersects_w_tolerance(
                        page_bounds,
                        Self::STROKE_BOUNDS_INTERSECTION_TOLERANCE,
                    )
                })
            })
            .collect::<Vec<Aabb>>();

        if pages_bounds.is_empty() {
            // If no page has content, return the origin page
            vec![Aabb::new(Vector2::ZERO, self.document.config.format.size())]
        } else {
            pages_bounds
        }
    }

    /// Generates bounds which contain all pages on the doc with content, extended to fit the current format.
    pub fn bounds_w_content_extended(&self) -> Option<Aabb> {
        let pages_bounds = self.pages_bounds_w_content(SplitOrder::default());

        if pages_bounds.is_empty() {
            return None;
        }

        Some(
            pages_bounds
                .into_iter()
                .fold(Aabb::new_invalid(), |prev, next| prev.merged(&next)),
        )
    }

    /// First zoom temporarily and then permanently after a timeout.
    ///
    /// Repeated calls to this function reset the timeout.
    pub fn zoom_w_timeout(&mut self, zoom: f64) -> WidgetFlags {
        self.camera.zoom_w_timeout(zoom, self.tasks_tx.clone())
    }

    pub fn set_scale_factor(&mut self, scale_factor: f64) -> WidgetFlags {
        self.store
            .set_rendering_dirty_for_strokes(&self.store.stroke_keys_as_rendered());
        self.camera.set_scale_factor(scale_factor)
            | self.background_rendering_regenerate()
            | self.update_content_rendering_current_viewport()
    }

    /// Resizes the doc to the format and to fit all strokes.
    ///
    /// Background rendering then needs to be updated.
    pub fn doc_resize_to_fit_content(&mut self) -> WidgetFlags {
        let widget_flags = self
            .document
            .resize_to_fit_content(&self.store, &self.camera);
        widget_flags | self.update_rendering_current_viewport()
    }

    pub fn return_to_origin(&mut self, parent_width: Option<f64>) -> WidgetFlags {
        let zoom = self.camera.zoom();
        let new_offset = if let Some(parent_width) = parent_width {
            if self.document.config.format.width() * zoom <= parent_width {
                Vector2::new(
                    (self.document.config.format.width() * 0.5 * zoom) - parent_width * 0.5,
                    -Document::SHADOW_WIDTH * zoom,
                )
            } else {
                // If the zoomed format width is larger than the displayed surface, we zoom to a fixed origin
                Vector2::new(
                    -Document::SHADOW_WIDTH * zoom,
                    -Document::SHADOW_WIDTH * zoom,
                )
            }
        } else {
            Vector2::new(
                -Document::SHADOW_WIDTH * zoom,
                -Document::SHADOW_WIDTH * zoom,
            )
        };
        self.camera_set_offset_expand(new_offset)
    }

    /// Resize the doc when in autoexpanding layouts. called e.g. when finishing a new stroke.
    ///
    /// Background rendering then needs to be updated.
    pub fn doc_resize_autoexpand(&mut self) -> WidgetFlags {
        let widget_flags = self.document.resize_autoexpand(&self.store, &self.camera);
        widget_flags | self.update_rendering_current_viewport()
    }

    /// Expand the doc to the camera when in autoexpanding layouts. called e.g. when dragging with touch.
    ///
    /// Background and content rendering then need to be updated.
    pub fn doc_expand_autoexpand(&mut self) -> WidgetFlags {
        self.document.expand_autoexpand(&self.camera, &self.store)
    }

    /// Add a page to the document when in fixed size layout.
    ///
    /// Document layout must be set to fixed-size.
    pub fn doc_add_page_fixed_size(&mut self) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if self.document.add_page_fixed_size() {
            widget_flags |= self.update_rendering_current_viewport();
            widget_flags.resize = true;
        }
        widget_flags
    }

    /// Remove a page from the document when in fixed size layout.
    ///
    /// Document layout must be set to fixed-size.
    pub fn doc_remove_page_fixed_size(&mut self) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if self.document.remove_page_fixed_size() {
            self.store.set_trashed_keys(
                &self
                    .store
                    .keys_below_y(self.document.y + self.document.height),
                true,
            );
            widget_flags |= self.record(Instant::now()) | self.update_rendering_current_viewport();
            widget_flags.resize = true;
        }
        widget_flags
    }

    /// Update the viewport offset of the camera, clamped to mins and maxs values depending on the document layout.
    ///
    /// Background and content rendering then need to be updated.
    pub fn camera_set_offset(&mut self, offset: Vector2) -> WidgetFlags {
        self.camera.set_offset(offset, &self.document)
    }

    /// Update the viewport offset of the camera, clamped to mins and maxs values depending on the document layout.
    ///
    /// Expands the document when in autoexpanding layouts.
    ///
    /// Background and content rendering then need to be updated.
    pub fn camera_set_offset_expand(&mut self, offset: Vector2) -> WidgetFlags {
        let widget_flags = self.camera.set_offset(offset, &self.document);
        widget_flags | self.doc_expand_autoexpand()
    }

    /// Set the view rotation (radians), keeping the document position under `pivot` (in surface coordinates)
    /// at the same place on the surface. Pass `None` to rotate around the viewport center.
    ///
    /// Background and content rendering then need to be updated.
    pub fn camera_set_rotation_w_pivot(
        &mut self,
        rotation: f64,
        pivot: Option<Vector2>,
    ) -> WidgetFlags {
        let pivot = pivot.unwrap_or(self.camera.size() * 0.5);
        let pivot_doc = self.camera.transform().inverse().transform_point2(pivot);
        let mut widget_flags = self.camera.set_rotation(rotation);
        let offset = self.camera.offset_for_doc_pos_at_surface_pos(
            pivot_doc,
            pivot,
            self.camera.total_zoom(),
        );
        widget_flags |= self.camera_set_offset_expand(offset);
        widget_flags
    }

    /// Snap the view rotation onto the closest multiple of 90 degrees if it is close to it.
    ///
    /// Background and content rendering then need to be updated.
    pub fn camera_snap_rotation(&mut self, pivot: Option<Vector2>) -> WidgetFlags {
        let snapped = Camera::snapped_rotation(self.camera.rotation());
        if snapped == self.camera.rotation() {
            return WidgetFlags::default();
        }
        self.camera_set_rotation_w_pivot(snapped, pivot)
    }

    /// Update the viewport size of the camera.
    ///
    /// Background and content rendering then need to be updated.
    pub fn camera_set_size(&mut self, size: Vector2) -> WidgetFlags {
        self.camera.set_size(size)
    }

    /// The minimum and maximum surface bounds (document including overshoot) in surface coordinate space.
    pub fn camera_surface_mins_maxs(&self) -> (Vector2, Vector2) {
        self.camera.surface_mins_maxs(&self.document)
    }

    /// Update the current pen with the current engine state.
    ///
    /// Needs to be called when the engine state was changed outside of pen events.
    /// ( e.g. trash all strokes, set strokes selected, etc. )
    pub fn current_pen_update_state(&mut self) -> WidgetFlags {
        self.penholder
            .current_pen_update_state(&mut engine_view_mut!(self))
    }

    /// Fetch clipboard content from the current pen.
    #[allow(clippy::type_complexity)]
    pub fn fetch_clipboard_content(
        &self,
    ) -> oneshot::Receiver<anyhow::Result<(Vec<(Vec<u8>, String)>, WidgetFlags)>> {
        self.penholder.fetch_clipboard_content(&engine_view!(self))
    }

    /// Cut clipboard content from the current pen.
    #[allow(clippy::type_complexity)]
    pub fn cut_clipboard_content(
        &mut self,
    ) -> oneshot::Receiver<anyhow::Result<(Vec<(Vec<u8>, String)>, WidgetFlags)>> {
        self.penholder
            .cut_clipboard_content(&mut engine_view_mut!(self))
    }

    pub fn set_doc_layout(&mut self, layout: Layout) -> WidgetFlags {
        if self.document.config.layout != layout {
            self.document.config.layout = layout;
            self.doc_resize_to_fit_content()
        } else {
            self.doc_resize_autoexpand()
        }
    }

    pub fn select_all_strokes(&mut self) -> WidgetFlags {
        let widget_flags = self.change_pen_style(PenStyle::Selector);
        self.store
            .set_selected_keys(&self.store.stroke_keys_as_rendered(), true);
        widget_flags
            | self.current_pen_update_state()
            | self.doc_resize_autoexpand()
            | self.record(Instant::now())
            | self.update_rendering_current_viewport()
    }

    pub fn deselect_all_strokes(&mut self) -> WidgetFlags {
        let widget_flags = self.change_pen_style(PenStyle::Selector);
        self.store
            .set_selected_keys(&self.store.selection_keys_as_rendered(), false);
        widget_flags
            | self.current_pen_update_state()
            | self.doc_resize_autoexpand()
            | self.record(Instant::now())
            | self.update_rendering_current_viewport()
    }

    pub fn select_with_bounds(
        &mut self,
        bounds: Aabb,
        collision: SelectionCollision,
    ) -> WidgetFlags {
        let select = match collision {
            SelectionCollision::Contains => self.store.stroke_keys_as_rendered_in_bounds(bounds),
            SelectionCollision::Intersects => self
                .store
                .stroke_keys_as_rendered_intersecting_bounds(bounds),
        };
        self.store.set_selected_keys(&select, true);
        self.doc_resize_autoexpand()
            | self.record(Instant::now())
            | self.update_rendering_current_viewport()
    }

    pub fn duplicate_selection(&mut self) -> WidgetFlags {
        let new_selected = self.store.duplicate_selection();
        self.store.update_geometry_for_strokes(&new_selected);
        self.current_pen_update_state()
            | self.doc_resize_autoexpand()
            | self.record(Instant::now())
            | self.update_rendering_current_viewport()
    }

    /// The user layers of the document, from the bottom to the top.
    pub fn layers(&self) -> &crate::store::Layers {
        self.store.layers()
    }

    /// Finishes a change of the layers: records it in the history and updates what depends on it.
    fn layers_changed(&mut self, changed: bool) -> WidgetFlags {
        if !changed {
            return WidgetFlags::default();
        }
        let mut widget_flags = self.current_pen_update_state()
            | self.record(Instant::now())
            | self.update_rendering_current_viewport();
        widget_flags.store_modified = true;
        widget_flags.redraw = true;
        widget_flags
    }

    /// Makes a layer the one new strokes are drawn on. This is not recorded in the history on its own.
    pub fn layer_set_active(&mut self, id: LayerId) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if self.store.set_active_layer(id) {
            widget_flags.store_modified = true;
        }
        widget_flags
    }

    /// Adds a layer above the active one and makes it the active layer.
    pub fn layer_add(&mut self) -> WidgetFlags {
        self.store.add_layer(None);
        self.layers_changed(true)
    }

    pub fn layer_rename(&mut self, id: LayerId, name: &str) -> WidgetFlags {
        let changed = self.store.rename_layer(id, name);
        self.layers_changed(changed)
    }

    pub fn layer_set_visible(&mut self, id: LayerId, visible: bool) -> WidgetFlags {
        let changed = self.store.set_layer_visible(id, visible);
        self.layers_changed(changed)
    }

    pub fn layer_set_locked(&mut self, id: LayerId, locked: bool) -> WidgetFlags {
        let changed = self.store.set_layer_locked(id, locked);
        self.layers_changed(changed)
    }

    /// Sets the opacity of a layer.
    ///
    /// When `coalesce` is true, the change is merged into the latest history entry (e.g. while a slider is dragged).
    pub fn layer_set_opacity(&mut self, id: LayerId, opacity: f64, coalesce: bool) -> WidgetFlags {
        if !self.store.set_layer_opacity(id, opacity) {
            return WidgetFlags::default();
        }
        let mut widget_flags = if coalesce {
            self.update_latest_history_entry(Instant::now())
        } else {
            self.record(Instant::now())
        };
        widget_flags.store_modified = true;
        widget_flags.redraw = true;
        widget_flags
    }

    /// Moves a layer to the given position in the stack, 0 is the bottom.
    pub fn layer_move(&mut self, id: LayerId, position: usize) -> WidgetFlags {
        let changed = self.store.move_layer(id, position);
        self.layers_changed(changed)
    }

    /// Removes a layer with its strokes. The last layer can not be removed.
    pub fn layer_remove(&mut self, id: LayerId) -> WidgetFlags {
        let changed = self.store.remove_layer(id);
        self.layers_changed(changed) | self.doc_resize_autoexpand()
    }

    /// Merges a layer into the one below it.
    pub fn layer_merge_down(&mut self, id: LayerId) -> WidgetFlags {
        let changed = self.store.merge_layer_down(id).is_some();
        self.layers_changed(changed)
    }

    /// Duplicates a layer with its strokes.
    pub fn layer_duplicate(&mut self, id: LayerId) -> WidgetFlags {
        let changed = self.store.duplicate_layer(id).is_some();
        self.layers_changed(changed)
    }

    /// Selects all strokes of a layer, replacing the current selection.
    pub fn layer_select_contents(&mut self, id: LayerId) -> WidgetFlags {
        let widget_flags = self.change_pen_style(PenStyle::Selector);
        self.store
            .set_selected_keys(&self.store.selection_keys_as_rendered(), false);
        self.store
            .set_selected_keys(&self.store.keys_on_layer(id), true);
        widget_flags
            | self.current_pen_update_state()
            | self.record(Instant::now())
            | self.update_rendering_current_viewport()
    }

    /// Moves the selected strokes onto a layer.
    pub fn layer_move_selection_to(&mut self, id: LayerId) -> WidgetFlags {
        let selection_keys = self.store.selection_keys_as_rendered();
        let moved = self.store.move_strokes_to_layer(&selection_keys, id);
        // Strokes moved onto a locked or hidden layer can not stay selected.
        if self
            .store
            .layers()
            .get(id)
            .is_some_and(|l| !l.accepts_strokes())
        {
            self.store.set_selected_keys(&moved, false);
        }
        self.layers_changed(!moved.is_empty())
    }

    /// Changes the stacking order of the selected strokes within their layer.
    pub fn change_selection_z_order(&mut self, change: ZOrderChange) -> WidgetFlags {
        let selection_keys = self.store.selection_keys_as_rendered();
        if !self.store.change_z_order(&selection_keys, change) {
            return WidgetFlags::default();
        }
        self.current_pen_update_state()
            | self.record(Instant::now())
            | self.update_rendering_current_viewport()
    }

    /// Mirrors the selection about the centre of its bounds: left-right when `horizontal`, else top-bottom.
    ///
    /// Text is moved to its mirrored position but stays readable.
    pub fn flip_selection(&mut self, horizontal: bool) -> WidgetFlags {
        let keys = self.store.selection_keys_as_rendered();
        let Some(bounds) = self.store.bounds_for_strokes(&keys) else {
            return WidgetFlags::default();
        };
        let center = bounds.center();
        let scale = if horizontal {
            Vector2::new(-1.0, 1.0)
        } else {
            Vector2::new(1.0, -1.0)
        };
        let (text_keys, other_keys): (Vec<StrokeKey>, Vec<StrokeKey>) =
            keys.iter().partition(|&&key| {
                matches!(
                    self.store.get_stroke_ref(key),
                    Some(crate::strokes::Stroke::TextStroke(_))
                )
            });
        self.store
            .scale_strokes_with_pivot(&other_keys, scale, center);
        for key in text_keys {
            if let Some(text_bounds) = self.store.bounds_for_strokes(&[key]) {
                let text_center = text_bounds.center();
                let mirrored = center + (text_center - center) * scale;
                self.store.translate_strokes(&[key], mirrored - text_center);
            }
        }
        self.store.set_rendering_dirty_for_strokes(&keys);

        let mut widget_flags = self.current_pen_update_state()
            | self.record(Instant::now())
            | self.update_content_rendering_current_viewport();
        widget_flags.store_modified = true;
        widget_flags.redraw = true;
        widget_flags
    }

    /// Shows a shape guide of the kind in the middle of the view, or hides the guide with `None`.
    ///
    /// While a guide is shown, brush strokes are drawn along it. Choosing the kind that is already shown keeps the guide as it is.
    pub fn set_guide(&mut self, kind: Option<crate::guide::GuideKind>) -> WidgetFlags {
        use crate::guide::Guide;

        let new_guide = match kind {
            None => None,
            Some(kind) => match self.document.guide {
                Some(guide) if guide.kind() == kind => Some(guide),
                _ => Some(Guide::new_in(kind, self.camera.viewport())),
            },
        };
        if new_guide == self.document.guide {
            return WidgetFlags::default();
        }
        self.document.guide = new_guide;
        WidgetFlags {
            redraw: true,
            store_modified: true,
            ..Default::default()
        }
    }

    /// The perspective grid, if one is shown.
    pub fn perspective_grid(&self) -> Option<&crate::perspective::PerspectiveGrid> {
        self.document.perspective.as_ref()
    }

    /// Shows a perspective grid with the preset's vanishing points around the middle of the view, keeping the
    /// settings of the grid that is shown. `None` hides the grid.
    pub fn set_perspective_preset(
        &mut self,
        preset: Option<crate::perspective::PerspectivePreset>,
    ) -> WidgetFlags {
        let center = self.camera.viewport().center();
        let zoom = self.camera.total_zoom();
        let new_grid = preset.map(|preset| {
            let mut grid = self.document.perspective.clone().unwrap_or_default();
            grid.apply_preset(preset, center, zoom);
            grid
        });
        self.set_perspective_grid(new_grid)
    }

    /// Changes the number of vanishing points of the grid that is shown, or shows a grid of the kind.
    pub fn set_perspective_kind(
        &mut self,
        kind: crate::perspective::PerspectiveKind,
    ) -> WidgetFlags {
        match self.document.perspective.clone() {
            Some(mut grid) => {
                grid.set_kind(kind, 350.0 / self.camera.total_zoom());
                self.set_perspective_grid(Some(grid))
            }
            None => self.set_perspective_preset(Some(kind.presets()[0])),
        }
    }

    /// Changes the settings of the perspective grid that is shown.
    pub fn update_perspective_grid(
        &mut self,
        f: impl FnOnce(&mut crate::perspective::PerspectiveGrid),
    ) -> WidgetFlags {
        let Some(mut grid) = self.document.perspective.clone() else {
            return WidgetFlags::default();
        };
        f(&mut grid);
        self.set_perspective_grid(Some(grid))
    }

    fn set_perspective_grid(
        &mut self,
        grid: Option<crate::perspective::PerspectiveGrid>,
    ) -> WidgetFlags {
        if grid == self.document.perspective {
            return WidgetFlags::default();
        }
        self.document.perspective = grid;
        WidgetFlags {
            redraw: true,
            store_modified: true,
            ..Default::default()
        }
    }

    /// The kind of the shape guide that is shown, if any.
    pub fn guide_kind(&self) -> Option<crate::guide::GuideKind> {
        self.document.guide.map(|guide| guide.kind())
    }

    /// Measures the selection. Is `None` when nothing is selected.
    ///
    /// The values do not depend on the zoom or the rotation of the view.
    pub fn selection_measurements(&self) -> Option<Measurements> {
        use crate::strokes::Stroke;

        /// A brush stroke is closed when its ends are nearer than this fraction of its length.
        const CLOSED_GAP: f64 = 0.05;

        let keys = self.store.selection_keys_as_rendered();
        let bounds = self.store.bounds_for_strokes(&keys)?;
        let mm_per_unit = 25.4 / self.document.config.format.dpi();
        if !mm_per_unit.is_finite() {
            return None;
        }

        // The outline of every stroke that has one, and whether it is closed.
        let outlines: Vec<(Vec<Vector2>, bool)> = keys
            .iter()
            .filter_map(|&key| match self.store.get_stroke_ref(key)? {
                Stroke::BrushStroke(brushstroke) => {
                    let points = brushstroke.path.flattened();
                    let length: f64 = points.windows(2).map(|p| (p[1] - p[0]).length()).sum();
                    let gap = (*points.last()? - *points.first()?).length();
                    let closed = points.len() > 2 && gap <= CLOSED_GAP * length;
                    Some((points, closed))
                }
                Stroke::ShapeStroke(shapestroke) => Some(shapestroke.shape.outline_points()),
                _ => None,
            })
            .collect();
        let length = (!outlines.is_empty()).then(|| {
            outlines
                .iter()
                .map(|(points, closed)| {
                    let open: f64 = points.windows(2).map(|p| (p[1] - p[0]).length()).sum();
                    let closing = match (closed, points.first(), points.last()) {
                        (true, Some(first), Some(last)) => (*first - *last).length(),
                        _ => 0.0,
                    };
                    open + closing
                })
                .sum::<f64>()
                * mm_per_unit
        });
        let area = match (keys.len(), outlines.first()) {
            (1, Some((points, true))) => {
                // The shoelace formula.
                let n = points.len();
                let twice_area: f64 = (0..n)
                    .map(|i| points[i].perp_dot(points[(i + 1) % n]))
                    .sum();
                Some(twice_area.abs() * 0.5 * mm_per_unit * mm_per_unit)
            }
            _ => None,
        };

        Some(Measurements {
            count: keys.len(),
            width: (bounds.maxs.x - bounds.mins.x) * mm_per_unit,
            height: (bounds.maxs.y - bounds.mins.y) * mm_per_unit,
            length,
            area,
        })
    }

    /// Finishes a change of the positions of selected strokes.
    fn selection_moved(&mut self) -> WidgetFlags {
        let mut widget_flags = self.current_pen_update_state()
            | self.doc_resize_autoexpand()
            | self.record(Instant::now())
            | self.update_content_rendering_current_viewport();
        widget_flags.store_modified = true;
        widget_flags.redraw = true;
        widget_flags
    }

    /// Groups the selected strokes: from then on, selecting one of them selects all.
    pub fn group_selection(&mut self) -> WidgetFlags {
        let keys = self.store.selection_keys_as_rendered();
        if !self.store.group_strokes(&keys) {
            return WidgetFlags::default();
        }
        let mut widget_flags = self.record(Instant::now());
        widget_flags.store_modified = true;
        widget_flags
    }

    /// Dissolves the groups of the selected strokes.
    pub fn ungroup_selection(&mut self) -> WidgetFlags {
        let keys = self.store.selection_keys_as_rendered();
        if !self.store.ungroup_strokes(&keys) {
            return WidgetFlags::default();
        }
        let mut widget_flags = self.record(Instant::now());
        widget_flags.store_modified = true;
        widget_flags
    }

    /// Whether any of the selected strokes is in a group.
    pub fn selection_has_group(&self) -> bool {
        self.store
            .selection_keys_as_rendered()
            .into_iter()
            .any(|key| self.store.group_of(key) != 0)
    }

    /// Selects what is not selected, and deselects what is.
    pub fn invert_selection(&mut self) -> WidgetFlags {
        // Switching to the selector can change the selection, so it is read first.
        let selected = self.store.selection_keys_as_rendered();
        let widget_flags = self.change_pen_style(PenStyle::Selector);
        let others: Vec<StrokeKey> = self
            .store
            .stroke_keys_as_rendered()
            .into_iter()
            .filter(|key| !selected.contains(key))
            .collect();
        self.store.set_selected_keys(&selected, false);
        self.store.set_selected_keys(&others, true);
        widget_flags
            | self.current_pen_update_state()
            | self.doc_resize_autoexpand()
            | self.record(Instant::now())
            | self.update_rendering_current_viewport()
    }

    /// Adds every stroke to the selection that has the same colour, or is of the same kind, as one that is selected.
    pub fn select_similar(&mut self, by: SimilarBy) -> WidgetFlags {
        use crate::strokes::Stroke;

        // The colour as RGBA8, so that colours that only differ by rounding are the same.
        let color_of = |stroke: &Stroke| -> Option<u32> {
            match stroke {
                Stroke::BrushStroke(brushstroke) => brushstroke.style.stroke_color(),
                Stroke::ShapeStroke(shapestroke) => shapestroke.style.stroke_color(),
                Stroke::TextStroke(textstroke) => Some(textstroke.text_style.color),
                _ => None,
            }
            .map(u32::from)
        };
        let matches = |a: &Stroke, b: &Stroke| match by {
            SimilarBy::Color => color_of(a).is_some() && color_of(a) == color_of(b),
            SimilarBy::Kind => std::mem::discriminant(a) == std::mem::discriminant(b),
        };

        let selected = self.store.selection_keys_as_rendered();
        let similar: Vec<StrokeKey> = self
            .store
            .stroke_keys_as_rendered()
            .into_iter()
            .filter(|key| !selected.contains(key))
            .filter(|&key| {
                let Some(stroke) = self.store.get_stroke_ref(key) else {
                    return false;
                };
                selected.iter().any(|&other| {
                    self.store
                        .get_stroke_ref(other)
                        .is_some_and(|other| matches(stroke, other))
                })
            })
            .collect();
        if similar.is_empty() {
            return WidgetFlags::default();
        }
        self.store.set_selected_keys(&similar, true);
        self.current_pen_update_state()
            | self.doc_resize_autoexpand()
            | self.record(Instant::now())
            | self.update_rendering_current_viewport()
    }

    /// The selected strokes as the units that are moved together (groups stay together), with their bounds.
    fn selection_units(&self) -> Vec<(Vec<StrokeKey>, Aabb)> {
        self.store
            .group_units(&self.store.selection_keys_as_rendered())
            .into_iter()
            .filter_map(|unit| {
                let bounds = self.store.bounds_for_strokes(&unit)?;
                Some((unit, bounds))
            })
            .collect()
    }

    /// Aligns the selected strokes with an edge or the centre of the selection. Groups are moved as a whole.
    pub fn align_selection(&mut self, alignment: Alignment) -> WidgetFlags {
        let units = self.selection_units();
        let Some(all) = self.store.selection_bounds() else {
            return WidgetFlags::default();
        };
        if units.len() < 2 {
            return WidgetFlags::default();
        }
        let mut moved = false;
        for (keys, bounds) in units {
            let offset = match alignment {
                Alignment::Left => Vector2::new(all.mins.x - bounds.mins.x, 0.0),
                Alignment::HorizontalCenter => {
                    Vector2::new(all.center().x - bounds.center().x, 0.0)
                }
                Alignment::Right => Vector2::new(all.maxs.x - bounds.maxs.x, 0.0),
                Alignment::Top => Vector2::new(0.0, all.mins.y - bounds.mins.y),
                Alignment::VerticalCenter => Vector2::new(0.0, all.center().y - bounds.center().y),
                Alignment::Bottom => Vector2::new(0.0, all.maxs.y - bounds.maxs.y),
            };
            if offset != Vector2::ZERO {
                self.store.translate_strokes(&keys, offset);
                self.store.translate_strokes_images(&keys, offset);
                moved = true;
            }
        }
        if moved {
            self.selection_moved()
        } else {
            WidgetFlags::default()
        }
    }

    /// Spreads the selected strokes out so that the gaps between them are equal. The outermost ones stay in place.
    pub fn distribute_selection(&mut self, horizontal: bool) -> WidgetFlags {
        let axis = |v: Vector2| if horizontal { v.x } else { v.y };
        let mut units = self.selection_units();
        if units.len() < 3 {
            return WidgetFlags::default();
        }
        units.sort_by(|a, b| axis(a.1.center()).total_cmp(&axis(b.1.center())));
        let start = axis(units[0].1.mins);
        let end = units
            .iter()
            .map(|(_, bounds)| axis(bounds.maxs))
            .fold(f64::NEG_INFINITY, f64::max);
        let sizes: f64 = units.iter().map(|(_, b)| axis(b.maxs) - axis(b.mins)).sum();
        let gap = (end - start - sizes) / (units.len() - 1) as f64;
        let mut pos = start;
        let mut moved = false;
        for (keys, bounds) in units {
            let delta = pos - axis(bounds.mins);
            if delta.abs() > 1e-9 {
                let offset = if horizontal {
                    Vector2::new(delta, 0.0)
                } else {
                    Vector2::new(0.0, delta)
                };
                self.store.translate_strokes(&keys, offset);
                self.store.translate_strokes_images(&keys, offset);
                moved = true;
            }
            pos += axis(bounds.maxs) - axis(bounds.mins) + gap;
        }
        if moved {
            self.selection_moved()
        } else {
            WidgetFlags::default()
        }
    }

    /// The part of the view that content is fitted into, the rest is left as a margin around it.
    pub const FIT_VIEW_FRACTION: f64 = 0.9;

    /// The zoom at which the given document bounds fill the view, leaving a margin.
    ///
    /// Takes the view rotation into account.
    pub fn zoom_for_fit(&self, bounds: Aabb) -> f64 {
        let extents = bounds.extents();
        let (sin, cos) = self.camera.rotation().sin_cos();
        // The size of the bounds on the surface at a total zoom of 1.
        let width = (cos.abs() * extents[0] + sin.abs() * extents[1]).max(1.0);
        let height = (sin.abs() * extents[0] + cos.abs() * extents[1]).max(1.0);
        let size = self.camera.size();
        let total_zoom = (size[0] / width).min(size[1] / height) * Self::FIT_VIEW_FRACTION;
        let zoom = total_zoom / self.camera.scale_factor();
        if zoom.is_finite() && zoom > 0.0 {
            zoom.clamp(Camera::ZOOM_MIN, Camera::ZOOM_MAX)
        } else {
            Camera::ZOOM_DEFAULT
        }
    }

    /// The artboard, if the drawing has one.
    pub fn artboard(&self) -> Option<crate::document::artboard::Artboard> {
        self.document.artboard
    }

    fn set_artboard(
        &mut self,
        artboard: Option<crate::document::artboard::Artboard>,
    ) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if self.document.artboard == artboard {
            return widget_flags;
        }
        self.document.artboard = artboard;
        widget_flags.redraw = true;
        widget_flags.refresh_ui = true;
        widget_flags.store_modified = true;
        widget_flags
    }

    /// Sets the size of the artboard, around its centre. A new artboard is put in the middle of the view.
    pub fn set_artboard_size(&mut self, width: f64, height: f64) -> WidgetFlags {
        use crate::document::artboard::Artboard;
        let artboard = match self.document.artboard {
            Some(artboard) => artboard.resized(width, height),
            None => Artboard::centered(self.camera.viewport().center(), width, height),
        };
        self.set_artboard(Some(artboard))
    }

    /// Sets the artboard to a preset of [`ARTBOARD_PRESETS`](crate::document::artboard::ARTBOARD_PRESETS).
    ///
    /// An artboard that is there already keeps its orientation.
    pub fn set_artboard_to_preset(&mut self, index: usize) -> WidgetFlags {
        use crate::document::artboard::ARTBOARD_PRESETS;
        let Some(preset) = ARTBOARD_PRESETS.get(index) else {
            return WidgetFlags::default();
        };
        let (mut width, mut height) = (preset.width, preset.height);
        if let Some(artboard) = self.document.artboard
            && artboard.width != artboard.height
            && artboard.is_landscape() != (width > height)
        {
            std::mem::swap(&mut width, &mut height);
        }
        self.set_artboard_size(width, height)
    }

    /// Sets the artboard to what is in view.
    pub fn set_artboard_to_screen(&mut self) -> WidgetFlags {
        use crate::document::artboard::Artboard;
        let viewport = self.camera.viewport();
        let extents = viewport.extents();
        self.set_artboard(Some(Artboard::centered(
            viewport.center(),
            extents[0],
            extents[1],
        )))
    }

    /// Turns the artboard from portrait to landscape or back.
    pub fn flip_artboard(&mut self) -> WidgetFlags {
        let flipped = self.document.artboard.map(|artboard| artboard.flipped());
        self.set_artboard(flipped)
    }

    /// Moves the artboard so that its centre is at the position.
    pub fn move_artboard_to(&mut self, center: Vector2) -> WidgetFlags {
        use crate::document::artboard::Artboard;
        let moved = self
            .document
            .artboard
            .map(|artboard| Artboard::centered(center, artboard.width, artboard.height));
        self.set_artboard(moved)
    }

    /// Removes the artboard: the canvas is infinite again.
    pub fn remove_artboard(&mut self) -> WidgetFlags {
        self.set_artboard(None)
    }

    /// Saves the current view (position, zoom and rotation) with the document. Returns its index.
    ///
    /// Without a name it is called "View" with the next free number.
    pub fn save_viewport(&mut self, name: Option<String>) -> (usize, WidgetFlags) {
        let name = name
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| {
                let taken = |n: usize| {
                    self.document
                        .viewports
                        .iter()
                        .any(|viewport| viewport.name == format!("View {n}"))
                };
                let n = (1..).find(|&n| !taken(n)).unwrap_or(1);
                format!("View {n}")
            });
        let center = self.camera.viewport_center();
        self.document.viewports.push(SavedViewport {
            name,
            center: [center.x, center.y],
            zoom: self.camera.total_zoom() / self.camera.scale_factor(),
            rotation: self.camera.rotation(),
        });
        let mut widget_flags = WidgetFlags::default();
        widget_flags.store_modified = true;
        (self.document.viewports.len() - 1, widget_flags)
    }

    /// The views that are saved with the document.
    pub fn saved_viewports(&self) -> &[SavedViewport] {
        &self.document.viewports
    }

    /// Shows a saved view again. Does nothing when there is none with this index.
    pub fn go_to_viewport(&mut self, index: usize) -> WidgetFlags {
        let Some(viewport) = self.document.viewports.get(index).cloned() else {
            return WidgetFlags::default();
        };
        let zoom = if viewport.zoom.is_finite() && viewport.zoom > 0.0 {
            viewport.zoom.clamp(Camera::ZOOM_MIN, Camera::ZOOM_MAX)
        } else {
            Camera::ZOOM_DEFAULT
        };
        let mut widget_flags = WidgetFlags::default();
        if viewport.rotation.is_finite() {
            widget_flags |= self.camera.set_rotation(viewport.rotation);
        }
        widget_flags |= self.zoom_w_timeout(zoom);
        let center = Vector2::new(viewport.center[0], viewport.center[1]);
        if center.x.is_finite() && center.y.is_finite() {
            widget_flags |= self.camera.set_viewport_center(center);
        }
        widget_flags | self.doc_resize_autoexpand() | self.update_rendering_current_viewport()
    }

    /// Renames a saved view. Does nothing when there is none with this index, or the name is empty.
    pub fn rename_viewport(&mut self, index: usize, name: &str) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        let name = name.trim();
        if let Some(viewport) = self.document.viewports.get_mut(index)
            && !name.is_empty()
        {
            viewport.name = name.to_string();
            widget_flags.store_modified = true;
        }
        widget_flags
    }

    /// Removes a saved view. Does nothing when there is none with this index.
    pub fn remove_viewport(&mut self, index: usize) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if index < self.document.viewports.len() {
            self.document.viewports.remove(index);
            widget_flags.store_modified = true;
        }
        widget_flags
    }

    /// Removes all saved views.
    pub fn clear_viewports(&mut self) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if !self.document.viewports.is_empty() {
            self.document.viewports.clear();
            widget_flags.store_modified = true;
        }
        widget_flags
    }

    /// The bounds of all visible strokes.
    pub fn content_bounds(&self) -> Option<Aabb> {
        self.store
            .bounds_for_strokes(&self.store.stroke_keys_as_rendered())
    }

    /// The bounds of the selected strokes.
    pub fn selection_bounds(&self) -> Option<Aabb> {
        self.store
            .bounds_for_strokes(&self.store.selection_keys_as_rendered())
    }

    /// The number of masks that are shown.
    pub fn mask_count(&self) -> usize {
        self.store.mask_keys().len()
    }

    /// Removes all masks, which brings back the ink they hide. Can be undone.
    pub fn clear_masks(&mut self) -> WidgetFlags {
        if self.store.clear_masks().is_empty() {
            return WidgetFlags::default();
        }
        let mut widget_flags = self.current_pen_update_state()
            | self.doc_resize_autoexpand()
            | self.record(Instant::now())
            | self.update_rendering_current_viewport();
        widget_flags.store_modified = true;
        widget_flags.redraw = true;
        widget_flags
    }

    pub fn trash_selection(&mut self) -> WidgetFlags {
        let selection_keys = self.store.selection_keys_as_rendered();
        self.store.set_trashed_keys(&selection_keys, true);
        self.current_pen_update_state()
            | self.doc_resize_autoexpand()
            | self.record(Instant::now())
            | self.update_rendering_current_viewport()
    }

    pub fn nothing_selected(&self) -> bool {
        self.store.selection_keys_unordered().is_empty()
    }

    pub fn change_selection_stroke_colors(&mut self, stroke_color: Color) -> WidgetFlags {
        self.store
            .change_stroke_colors(&self.store.selection_keys_as_rendered(), stroke_color)
            | self.record(Instant::now())
            | self.update_content_rendering_current_viewport()
    }

    /// Regenerate the selected brush strokes from their retained raw input with a new smoothness.
    ///
    /// When `coalesce` is true, the change is merged into the latest history entry
    /// (e.g. while a slider is being dragged), otherwise a new history entry is recorded.
    pub fn change_selection_smoothness(&mut self, smoothness: f64, coalesce: bool) -> WidgetFlags {
        let keys = self.store.selection_keys_as_rendered();
        if self.store.resmooth_strokes(&keys, smoothness) == 0 {
            return WidgetFlags::default();
        }
        let mut widget_flags = WidgetFlags {
            redraw: true,
            store_modified: true,
            ..Default::default()
        };
        widget_flags |= if coalesce {
            self.update_latest_history_entry(Instant::now())
        } else {
            self.record(Instant::now())
        };
        widget_flags
            | self.current_pen_update_state()
            | self.update_content_rendering_current_viewport()
    }

    /// Finishes a change of a property of the selection.
    fn selection_property_changed(&mut self, changed: bool, coalesce: bool) -> WidgetFlags {
        if !changed {
            return WidgetFlags::default();
        }
        let mut widget_flags = WidgetFlags {
            redraw: true,
            store_modified: true,
            ..Default::default()
        };
        widget_flags |= if coalesce {
            self.update_latest_history_entry(Instant::now())
        } else {
            self.record(Instant::now())
        };
        widget_flags
            | self.current_pen_update_state()
            | self.update_content_rendering_current_viewport()
    }

    /// Sets the stroke width of the selected brush and shape strokes. The geometry is not changed.
    ///
    /// When `coalesce` is true, the change is merged into the latest history entry (e.g. while a slider is dragged).
    pub fn change_selection_stroke_width(&mut self, width: f64, coalesce: bool) -> WidgetFlags {
        let width = width.clamp(
            crate::pens::pensconfig::BrushConfig::STROKE_WIDTH_MIN,
            crate::pens::pensconfig::BrushConfig::STROKE_WIDTH_MAX,
        );
        let keys = self.store.selection_keys_as_rendered();
        let changed = self.store.change_stroke_widths(&keys, width) > 0;
        self.selection_property_changed(changed, coalesce)
    }

    /// The stroke width of the selection: the one of its first brush or shape stroke.
    pub fn selection_stroke_width(&self) -> Option<f64> {
        self.store
            .stroke_width_of_strokes(&self.store.selection_keys_as_rendered())
    }

    /// Sets the opacity (0.0 to 1.0) of the colours of the selected strokes.
    pub fn change_selection_opacity(&mut self, opacity: f64, coalesce: bool) -> WidgetFlags {
        let keys = self.store.selection_keys_as_rendered();
        let changed = self.store.change_stroke_opacities(&keys, opacity) > 0;
        self.selection_property_changed(changed, coalesce)
    }

    /// The opacity of the selection: the one of its first stroke that has a colour.
    pub fn selection_opacity(&self) -> Option<f64> {
        self.store
            .stroke_opacity_of_strokes(&self.store.selection_keys_as_rendered())
    }

    /// The smoothness of the selected brush strokes, if any of them has retained raw input.
    pub fn selection_smoothness(&self) -> Option<f64> {
        self.store
            .smoothness_of_strokes(&self.store.selection_keys_as_rendered())
    }

    pub fn change_selection_fill_colors(&mut self, fill_color: Color) -> WidgetFlags {
        self.store
            .change_fill_colors(&self.store.selection_keys_as_rendered(), fill_color)
            | self.record(Instant::now())
            | self.update_content_rendering_current_viewport()
    }

    pub fn invert_selection_colors(&mut self) -> WidgetFlags {
        self.store
            .invert_color_brightness(&self.store.selection_keys_as_rendered())
            | self.record(Instant::now())
            | self.update_content_rendering_current_viewport()
    }

    pub fn text_selection_change_style<F>(&mut self, modify_func: F) -> WidgetFlags
    where
        F: FnOnce(&mut TextStyle),
    {
        let mut widget_flags = WidgetFlags::default();
        if let Pen::Typewriter(typewriter) = self.penholder.current_pen_mut() {
            widget_flags |= typewriter
                .change_text_style_in_modifying_stroke(modify_func, &mut engine_view_mut!(self))
        }
        widget_flags
    }

    pub fn text_selection_remove_attributes(&mut self) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if let Pen::Typewriter(typewriter) = self.penholder.current_pen_mut() {
            widget_flags |=
                typewriter.remove_text_attributes_current_selection(&mut engine_view_mut!(self))
        }
        widget_flags
    }

    pub fn text_select_closest_word(&mut self) {
        if let Pen::Typewriter(typewriter) = self.penholder.current_pen_mut() {
            typewriter.select_closest_word(&mut engine_view_mut!(self))
        }
    }

    pub fn text_select_closest_line(&mut self) {
        if let Pen::Typewriter(typewriter) = self.penholder.current_pen_mut() {
            typewriter.select_closest_line(&mut engine_view_mut!(self))
        }
    }

    pub fn text_selection_toggle_attribute(
        &mut self,
        text_attribute: TextAttribute,
    ) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if let Pen::Typewriter(typewriter) = self.penholder.current_pen_mut() {
            widget_flags |= typewriter.toggle_text_attribute_current_selection(
                text_attribute,
                &mut engine_view_mut!(self),
            )
        }
        widget_flags
    }

    pub fn text_selection_add_attribute(&mut self, text_attribute: TextAttribute) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if let Pen::Typewriter(typewriter) = self.penholder.current_pen_mut() {
            widget_flags |= typewriter
                .add_text_attribute_current_selection(text_attribute, &mut engine_view_mut!(self))
        }
        widget_flags
    }

    pub fn text_change_color(&mut self, color: Color) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if let Pen::Typewriter(typewriter) = self.penholder.current_pen_mut() {
            if typewriter.selection_range().is_some() {
                widget_flags |= typewriter.replace_text_attribute_current_selection(
                    TextAttribute::TextColor(color),
                    &mut engine_view_mut!(self),
                )
            } else {
                widget_flags |= typewriter.change_text_style_in_modifying_stroke(
                    |style| style.color = color,
                    &mut engine_view_mut!(self),
                )
            }
        }
        widget_flags
    }

    /// Handle a requested animation frame.
    ///
    /// Can request another frame using `EngineViewMut#animation.claim_frame()`.
    pub fn handle_animation_frame(&mut self) {
        self.penholder
            .handle_animation_frame(&mut engine_view_mut!(self));
    }

    pub fn current_pen_style_w_override(&self) -> PenStyle {
        self.penholder
            .current_pen_style_w_override(&engine_view!(self))
    }
}
