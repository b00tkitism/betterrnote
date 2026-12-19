// Imports
use crate::Image;
use crate::{Engine, WidgetFlags};
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use piet::RenderContext;
use rnote_compose::color;
use tracing::error;

impl Engine {
    /// Update the background rendering for the current viewport.
    ///
    /// If the background pattern or zoom has changed, the background pattern needs to be regenerated first.
    pub fn update_background_rendering_current_viewport(&mut self) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();

        #[cfg(feature = "ui")]
        {
            use crate::ext::GrapheneRectExt;
            use gtk4::{graphene, gsk, prelude::*};
            use rnote_compose::ext::AabbExt;

            let viewport = self.camera.viewport();
            let mut rendernodes: Vec<gsk::RenderNode> = vec![];
            let tile_size = self.document.config.background.tile_size();
            // Below this on-screen size the pattern would only produce moiré noise, so only the background
            // colour is drawn (level of detail for low zoom levels).
            const TILE_MIN_SURFACE_SIZE: f64 = 6.0;
            let pattern_visible =
                tile_size.min_element() * self.camera.total_zoom() >= TILE_MIN_SURFACE_SIZE;

            if let Some(image) = self
                .background_tile_image
                .as_ref()
                .filter(|_| pattern_visible)
            {
                // Only create the texture once, it is expensive
                let new_texture = match image.to_memtexture() {
                    Ok(t) => t,
                    Err(e) => {
                        error!(
                            "Failed to generate memory-texture of background tile image, Err: {e:?}"
                        );
                        return widget_flags;
                    }
                };

                // A single repeat node covers the viewport with the origin-aligned tile, so the cost does not
                // depend on how many tiles are visible.
                let tile_bounds = Aabb::new(Vector2::ZERO, tile_size);
                let repeat_bounds = viewport.extend_by(tile_size);
                let tile_node = gsk::TextureNode::new(
                    &new_texture,
                    &graphene::Rect::from_p2d_aabb(tile_bounds),
                );
                rendernodes.push(
                    gsk::RepeatNode::new(
                        &graphene::Rect::from_p2d_aabb(repeat_bounds),
                        tile_node,
                        Some(&graphene::Rect::from_p2d_aabb(tile_bounds)),
                    )
                    .upcast(),
                );
            }

            self.background_rendernodes = rendernodes;
        }

        #[cfg(feature = "ui")]
        {
            use crate::ext::GrapheneRectExt;
            use gtk4::{graphene, gsk, prelude::*};

            let total_zoom = self.camera.total_zoom();

            if let Some(image) = &self.origin_indicator_image {
                // Only create the texture once, it is expensive
                let new_texture = match image.to_memtexture() {
                    Ok(t) => t,
                    Err(e) => {
                        error!(
                            "Failed to generate memory-texture of origin indicator image, Err: {e:?}"
                        );
                        return widget_flags;
                    }
                };

                self.origin_indicator_rendernode = Some(
                    gsk::TextureNode::new(
                        &new_texture,
                        &graphene::Rect::from_p2d_aabb(
                            origin_indicator_bounds().scaled(Vector2::splat(1.0 / total_zoom)),
                        ),
                    )
                    .upcast(),
                );
            }
        }

        widget_flags.redraw = true;
        widget_flags
    }

    /// Update the content rendering for the current viewport.
    pub fn update_content_rendering_current_viewport(&mut self) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        self.store.regenerate_rendering_in_viewport_threaded(
            self.engine_tasks_tx(),
            false,
            self.camera.viewport(),
            self.camera.image_scale(),
        );
        widget_flags.redraw = true;
        widget_flags
    }

    /// Update the content and background rendering for the current viewport.
    ///
    /// If the background pattern or zoom has changed, the background pattern needs to be regenerated first.
    pub fn update_rendering_current_viewport(&mut self) -> WidgetFlags {
        self.update_background_rendering_current_viewport()
            | self.update_content_rendering_current_viewport()
    }

    /// Clear the rendering of the entire engine (e.g. when it becomes off-screen).
    pub fn clear_rendering(&mut self) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        self.store.clear_rendering();
        self.background_tile_image.take();
        self.origin_indicator_image.take();
        #[cfg(feature = "ui")]
        {
            self.background_rendernodes.clear();
            self.origin_indicator_rendernode.take();
        }
        widget_flags.redraw = true;
        widget_flags
    }

    /// Regenerate the background tile image, origin indicator and updates the background rendering.
    pub fn background_rendering_regenerate(&mut self) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        let scale_factor = self.camera.scale_factor();
        // Cap the tile bitmap size. At very high zoom levels the tile would otherwise exceed texture size limits,
        // there it gets magnified instead.
        const TILE_IMAGE_MAX_SIZE: f64 = 2048.0;
        let tile_extent = self
            .document
            .config
            .background
            .tile_size()
            .max_element()
            .max(1.0);
        let image_scale = self
            .camera
            .image_scale()
            .min(TILE_IMAGE_MAX_SIZE / tile_extent);

        match self.document.config.background.gen_tile_image(image_scale) {
            Ok(image) => {
                self.background_tile_image = Some(image);
            }
            Err(e) => {
                error!("Regenerating background tile image failed, Err: {e:?}");
                return widget_flags;
            }
        }

        match gen_origin_indicator_image(scale_factor) {
            Ok(image) => {
                self.origin_indicator_image = Some(image);
            }
            Err(e) => {
                error!("Regenerating origin indicator image failed, Err: {e:?}");
                widget_flags.redraw = true;
                return widget_flags;
            }
        }

        widget_flags |= self.update_background_rendering_current_viewport();
        widget_flags.redraw = true;
        widget_flags
    }

    /// Draws the entire engine (doc, pens, strokes, selection, ..) to a GTK snapshot.
    #[cfg(feature = "ui")]
    pub fn draw_to_gtk_snapshot(
        &self,
        snapshot: &gtk4::Snapshot,
        surface_bounds: p2d::bounding_volume::Aabb,
    ) -> anyhow::Result<()> {
        use crate::engine::visual_debug;
        use crate::engine_view;
        use crate::{drawable::DrawableOnDoc, ext::GrapheneRectExt};
        use gtk4::{graphene, prelude::*};

        let doc_bounds = self.document.bounds();
        let viewport = self.camera.viewport();
        let camera_transform = self.camera.transform_for_gtk_snapshot();

        snapshot.save();
        snapshot.transform(Some(&camera_transform));

        self.draw_document_shadow_to_gtk_snapshot(snapshot);

        let (non_highlighter_keys, highlighter_keys) = self
            .store
            .stroke_keys_as_rendered_intersecting_bounds_partitioned(viewport);

        // push clip
        snapshot.push_clip(&graphene::Rect::from_p2d_aabb(doc_bounds));

        // push blend mode for each highlighter stroke
        for _ in highlighter_keys.iter() {
            snapshot.push_blend(gtk4::gsk::BlendMode::Multiply);
        }

        self.draw_background_to_gtk_snapshot(snapshot)?;
        self.draw_format_borders_to_gtk_snapshot(snapshot)?;
        self.draw_perspective_grid_to_gtk_snapshot(snapshot);

        // bottom image in blend (regular content)
        // Consecutive strokes of the same layer are drawn as a group, so the layer opacity applies to it as a whole.
        for group in non_highlighter_keys
            .chunk_by(|&a, &b| self.store.user_layer_of(a) == self.store.user_layer_of(b))
        {
            let opacity = self.store.layer_opacity_of(group[0]);
            if opacity <= 0.0 {
                continue;
            }
            let translucent = opacity < 1.0;
            if translucent {
                snapshot.push_opacity(opacity);
            }
            let runs = mask_runs(group, |key| self.store.is_mask(key));
            // A mask hides what was drawn before it on the layer, so the masks nest: the last one is the outermost.
            for run in runs.iter().rev() {
                if run.masks.is_empty() {
                    continue;
                }
                snapshot.push_mask(gtk4::gsk::MaskMode::InvertedAlpha);
                for &key in &run.masks {
                    self.store.draw_stroke_key_to_gtk_snapshot(snapshot, key);
                }
                // The masks are done, what they are applied to follows.
                snapshot.pop();
            }
            for run in &runs {
                if !run.masks.is_empty() {
                    snapshot.pop();
                }
                for &key in &run.content {
                    self.store.draw_stroke_key_to_gtk_snapshot(snapshot, key);
                }
            }
            if translucent {
                snapshot.pop();
            }
        }

        // top image in blend (highlighter layer)
        for &key in highlighter_keys.iter() {
            // pop blend bottom image
            snapshot.pop();

            self.store.draw_stroke_key_to_gtk_snapshot(snapshot, key);

            // pop blend top image
            snapshot.pop();
        }

        // pop clip
        snapshot.pop();

        self.draw_artboard_to_gtk_snapshot(snapshot);
        self.draw_origin_indicator_to_gtk_snapshot(snapshot)?;

        snapshot.restore();
        /*
               let cairo_cx = snapshot.append_cairo(&graphene::Rect::from_p2d_aabb(surface_bounds));
               let mut piet_cx = piet_cairo::CairoRenderContext::new(&cairo_cx);
               piet_cx.transform(self.camera.transform().to_kurbo());
               self.store.draw_strokes_immediate(
                   &mut piet_cx,
                   doc_bounds,
                   viewport,
                   self.camera.image_scale(),
               );
        */
        self.penholder
            .draw_on_doc_to_gtk_snapshot(snapshot, &engine_view!(self))?;

        if self.config.read().visual_debug {
            snapshot.save();
            snapshot.transform(Some(&camera_transform));
            visual_debug::draw_stroke_debug_to_gtk_snapshot(snapshot, self, surface_bounds)?;
            snapshot.restore();

            visual_debug::draw_statistics_to_gtk_snapshot(snapshot, self, surface_bounds)?;
        }

        Ok(())
    }

    #[cfg(feature = "ui")]
    fn draw_document_shadow_to_gtk_snapshot(&self, snapshot: &gtk4::Snapshot) {
        use crate::Document;
        use crate::ext::{GdkRGBAExt, GrapheneRectExt};
        use gtk4::{gdk, graphene, gsk, prelude::*};

        let shadow_width = Document::SHADOW_WIDTH;
        let shadow_offset = Document::SHADOW_OFFSET;
        let doc_bounds = self.document.bounds();

        let corner_radius =
            graphene::Size::new(shadow_width as f32 * 0.25, shadow_width as f32 * 0.25);

        let rounded_rect = gsk::RoundedRect::new(
            graphene::Rect::from_p2d_aabb(doc_bounds),
            corner_radius,
            corner_radius,
            corner_radius,
            corner_radius,
        );

        snapshot.append_outset_shadow(
            &rounded_rect,
            &gdk::RGBA::from_compose_color(Document::SHADOW_COLOR),
            shadow_offset[0] as f32,
            shadow_offset[1] as f32,
            0.0,
            (shadow_width) as f32,
        );
    }

    #[cfg(feature = "ui")]
    fn draw_background_to_gtk_snapshot(&self, snapshot: &gtk4::Snapshot) -> anyhow::Result<()> {
        use crate::ext::{GdkRGBAExt, GrapheneRectExt};
        use gtk4::{gdk, graphene, gsk, prelude::*};

        let doc_bounds = self.document.bounds();

        snapshot.push_clip(&graphene::Rect::from_p2d_aabb(doc_bounds));

        // Fill with background color just in case there is any space left between the tiles
        snapshot.append_node(
            gsk::ColorNode::new(
                &gdk::RGBA::from_compose_color(self.document.config.background.color),
                //&gdk::RGBA::RED,
                &graphene::Rect::from_p2d_aabb(doc_bounds),
            )
            .upcast(),
        );

        for r in self.background_rendernodes.iter() {
            snapshot.append_node(r);
        }

        snapshot.pop();
        Ok(())
    }

    #[cfg(feature = "ui")]
    fn draw_format_borders_to_gtk_snapshot(&self, snapshot: &gtk4::Snapshot) -> anyhow::Result<()> {
        use crate::ext::{GdkRGBAExt, GrapheneRectExt};
        use gtk4::{gdk, graphene, gsk, prelude::*};
        use p2d::bounding_volume::BoundingVolume;
        use rnote_compose::SplitOrder;
        use rnote_compose::ext::AabbExt;

        if self.document.config.format.show_borders {
            let total_zoom = self.camera.total_zoom();
            let border_width = 1.0 / total_zoom;
            let viewport = self.camera.viewport();
            let doc_bounds = self.document.bounds();

            snapshot.push_clip(&graphene::Rect::from_p2d_aabb(doc_bounds.loosened(2.0)));

            for page_bounds in doc_bounds.split_extended_origin_aligned(
                self.document.config.format.size(),
                SplitOrder::default(),
            ) {
                if !page_bounds.intersects(&viewport) {
                    continue;
                }

                let rounded_rect = gsk::RoundedRect::new(
                    graphene::Rect::from_p2d_aabb(page_bounds),
                    graphene::Size::zero(),
                    graphene::Size::zero(),
                    graphene::Size::zero(),
                    graphene::Size::zero(),
                );

                snapshot.append_border(
                    &rounded_rect,
                    &[
                        border_width as f32,
                        border_width as f32,
                        border_width as f32,
                        border_width as f32,
                    ],
                    &[
                        gdk::RGBA::from_compose_color(self.document.config.format.border_color),
                        gdk::RGBA::from_compose_color(self.document.config.format.border_color),
                        gdk::RGBA::from_compose_color(self.document.config.format.border_color),
                        gdk::RGBA::from_compose_color(self.document.config.format.border_color),
                    ],
                )
            }

            snapshot.pop();
        }

        Ok(())
    }

    /// The perspective grid: the lines through the vanishing points, the horizon and a ring around each vanishing point.
    #[cfg(feature = "ui")]
    fn draw_perspective_grid_to_gtk_snapshot(&self, snapshot: &gtk4::Snapshot) {
        use crate::ext::GdkRGBAExt;
        use gtk4::{gdk, gsk, prelude::*};
        use p2d::bounding_volume::BoundingVolume;

        let Some(grid) = self.document.perspective.as_ref() else {
            return;
        };
        let total_zoom = self.camera.total_zoom();
        let mut bounds = self.camera.viewport().loosened(2.0 / total_zoom);
        if grid.confine_to_artboard
            && let Some(artboard) = self.document.artboard
        {
            let artboard = artboard.bounds();
            if !artboard.intersects(&bounds) {
                return;
            }
            bounds = artboard.intersection(&bounds).unwrap_or(artboard);
        }
        let color = grid
            .color
            .unwrap_or(self.document.config.background.pattern_color);
        let mut rgba = gdk::RGBA::from_compose_color(color);
        rgba.set_alpha(rgba.alpha() * grid.opacity.clamp(0.0, 1.0) as f32);

        let path = gsk::PathBuilder::new();
        for (a, b) in grid.lines_in(bounds) {
            path.move_to(a.x as f32, a.y as f32);
            path.line_to(b.x as f32, b.y as f32);
        }
        let radius =
            (crate::perspective::PerspectiveGrid::VANISHING_POINT_RADIUS / total_zoom) as f32;
        for point in &grid.vanishing_points {
            path.add_circle(
                &gtk4::graphene::Point::new(point.x as f32, point.y as f32),
                radius,
            );
        }
        let stroke = gsk::Stroke::new((grid.line_width / total_zoom) as f32);
        snapshot.append_stroke(&path.to_path(), &stroke, &rgba);
    }

    /// The artboard: the canvas outside it is dimmed, and it has a thin frame.
    #[cfg(feature = "ui")]
    fn draw_artboard_to_gtk_snapshot(&self, snapshot: &gtk4::Snapshot) {
        use crate::ext::GrapheneRectExt;
        use gtk4::{gdk, graphene, gsk, prelude::*};
        use p2d::bounding_volume::BoundingVolume;

        let Some(artboard) = self.document.artboard else {
            return;
        };
        let total_zoom = self.camera.total_zoom();
        let viewport = self.camera.viewport().loosened(2.0 / total_zoom);
        let dim = gdk::RGBA::new(0.5, 0.5, 0.5, 0.16);
        for part in artboard.outside_parts(viewport) {
            snapshot.append_color(&dim, &graphene::Rect::from_p2d_aabb(part));
        }
        let bounds = artboard.bounds();
        if !bounds.intersects(&viewport) {
            return;
        }
        let width = (1.0 / total_zoom) as f32;
        let frame = gdk::RGBA::new(0.25, 0.25, 0.25, 0.7);
        snapshot.append_border(
            &gsk::RoundedRect::from_rect(graphene::Rect::from_p2d_aabb(bounds), 0.0),
            &[width; 4],
            &[frame; 4],
        );
    }

    /// Draw the document origin indicator cross.
    #[cfg(feature = "ui")]
    fn draw_origin_indicator_to_gtk_snapshot(
        &self,
        snapshot: &gtk4::Snapshot,
    ) -> anyhow::Result<()> {
        use gtk4::prelude::*;

        if self.document.config.format.show_origin_indicator
            && let Some(r) = &self.origin_indicator_rendernode
        {
            snapshot.append_node(r);
        }

        Ok(())
    }
}

/// Origin indicator bounds in document coordinate space.
fn origin_indicator_bounds() -> Aabb {
    const SIZE: Vector2 = Vector2::splat(17.);
    Aabb::from_half_extents(Vector2::ZERO, SIZE * 0.5)
}

fn gen_origin_indicator_image(scale_factor: f64) -> anyhow::Result<Image> {
    const PATH_COLOR: piet::Color = color::GNOME_GREENS[4];
    const PATH_WIDTH: f64 = 1.5;
    let bounds = origin_indicator_bounds();

    Image::gen_with_piet(
        |piet_cx| {
            let path = kurbo::BezPath::from_iter([
                kurbo::PathEl::MoveTo(kurbo::Point::new(
                    bounds.mins[0] + PATH_WIDTH * 0.5,
                    bounds.mins[1] + PATH_WIDTH * 0.5,
                )),
                kurbo::PathEl::LineTo(kurbo::Point::new(
                    bounds.maxs[0] - PATH_WIDTH * 0.5,
                    bounds.maxs[1] - PATH_WIDTH * 0.5,
                )),
                kurbo::PathEl::MoveTo(kurbo::Point::new(
                    bounds.mins[0] + PATH_WIDTH * 0.5,
                    bounds.maxs[1] - PATH_WIDTH * 0.5,
                )),
                kurbo::PathEl::LineTo(kurbo::Point::new(
                    bounds.maxs[0] - PATH_WIDTH * 0.5,
                    bounds.mins[1] + PATH_WIDTH * 0.5,
                )),
            ]);
            piet_cx.stroke_styled(
                path,
                &PATH_COLOR,
                PATH_WIDTH,
                &piet::StrokeStyle::default().line_cap(piet::LineCap::Round),
            );
            Ok(())
        },
        bounds,
        scale_factor,
    )
}

/// A part of the strokes of a layer: masks, and the strokes that were drawn after them and before the next masks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct MaskRun<K> {
    /// Masks that follow each other. They hide the strokes of all runs before this one.
    pub(crate) masks: Vec<K>,
    /// The strokes that are drawn on top of what the masks left.
    pub(crate) content: Vec<K>,
}

/// Divides the strokes of a layer, in drawing order, into runs. The first run has no masks.
pub(crate) fn mask_runs<K: Copy>(keys: &[K], is_mask: impl Fn(K) -> bool) -> Vec<MaskRun<K>> {
    let mut runs = vec![MaskRun {
        masks: vec![],
        content: vec![],
    }];
    for &key in keys {
        let masked = is_mask(key);
        let last_has_content = runs.last().is_some_and(|run| !run.content.is_empty());
        if masked && (last_has_content || runs.len() == 1) {
            runs.push(MaskRun {
                masks: vec![key],
                content: vec![],
            });
        } else if let Some(run) = runs.last_mut() {
            if masked {
                run.masks.push(key);
            } else {
                run.content.push(key);
            }
        }
    }
    runs
}

#[cfg(test)]
mod mask_runs_tests {
    use super::*;

    fn runs(keys: &str) -> Vec<(String, String)> {
        let keys: Vec<char> = keys.chars().collect();
        mask_runs(&keys, |c| c.is_ascii_uppercase())
            .into_iter()
            .map(|run| (run.masks.iter().collect(), run.content.iter().collect()))
            .collect()
    }

    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        expected
            .iter()
            .map(|(m, c)| (m.to_string(), c.to_string()))
            .collect()
    }

    #[test]
    fn strokes_are_divided_at_the_masks() {
        // Capital letters are masks.
        assert_eq!(runs("abc"), pairs(&[("", "abc")]));
        assert_eq!(runs(""), pairs(&[("", "")]));
        assert_eq!(runs("abMcd"), pairs(&[("", "ab"), ("M", "cd")]));
        // Masks that follow each other are one run.
        assert_eq!(runs("aMNbOc"), pairs(&[("", "a"), ("MN", "b"), ("O", "c")]));
        // Masks at the start and at the end.
        assert_eq!(runs("Mab"), pairs(&[("", ""), ("M", "ab")]));
        assert_eq!(runs("abM"), pairs(&[("", "ab"), ("M", "")]));
        assert_eq!(runs("MN"), pairs(&[("", ""), ("MN", "")]));
    }

    #[test]
    fn every_stroke_is_in_exactly_one_run_and_the_order_is_kept() {
        let keys: Vec<char> = "aBcDEfgHi".chars().collect();
        let runs = mask_runs(&keys, |c| c.is_ascii_uppercase());
        let flat: String = runs
            .iter()
            .flat_map(|run| run.masks.iter().chain(run.content.iter()))
            .collect();
        assert_eq!(flat, "aBcDEfgHi");
        assert!(runs[0].masks.is_empty());
        assert!(runs.iter().skip(1).all(|run| !run.masks.is_empty()));
    }
}
