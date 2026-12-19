use crate::Engine;
use crate::engine::EngineSnapshot;
use approx::assert_relative_eq;
use p2d::math::Vector2;

fn engine_with_view() -> Engine {
    let mut engine = Engine::default();
    let _ = engine.camera_set_size(Vector2::new(800.0, 600.0));
    let _ = engine.camera_set_offset_expand(Vector2::new(200.0, 300.0));
    engine
}

#[test]
fn rotation_around_pivot_keeps_pivot_fixed() {
    let mut engine = engine_with_view();
    let pivot = Vector2::new(600.0, 150.0);
    let doc_under_pivot = engine.camera.transform().inverse().transform_point2(pivot);

    let _ = engine.camera_set_rotation_w_pivot(0.8, Some(pivot));

    assert_relative_eq!(engine.camera.rotation(), 0.8);
    assert_relative_eq!(
        engine.camera.transform().transform_point2(doc_under_pivot),
        pivot,
        epsilon = 1e-6
    );
}

#[test]
fn rotation_snaps_near_right_angles() {
    let mut engine = engine_with_view();
    let deg = std::f64::consts::PI / 180.0;
    let _ = engine.camera_set_rotation_w_pivot(93.0 * deg, None);
    let _ = engine.camera_snap_rotation(None);
    assert_relative_eq!(engine.camera.rotation(), 90.0 * deg, epsilon = 1e-12);

    let _ = engine.camera_set_rotation_w_pivot(30.0 * deg, None);
    let _ = engine.camera_snap_rotation(None);
    assert_relative_eq!(engine.camera.rotation(), 30.0 * deg, epsilon = 1e-12);
}

#[test]
fn rotation_survives_rnote_file_round_trip() {
    let mut engine = engine_with_view();
    let _ = engine.camera_set_rotation_w_pivot(-1.1, None);

    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);

    assert_relative_eq!(loaded.camera.rotation(), -1.1);
}
