//! Cross-platform native backend for GPUI.Calx (wgpu + cosmic-text + winit + accesskit + arboard).
//! Exported to Calx via `uniffi-bindgen-calx`.

uniffi::setup_scaffolding!();

mod platform_engine;
mod text_engine;
mod wgpu_engine;

pub use platform_engine::*;
pub use text_engine::*;
pub use wgpu_engine::*;

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CrossError {
    #[error("WGPU adapter unavailable: {msg}")]
    NoAdapter { msg: String },
    #[error("WGPU device error: {msg}")]
    DeviceError { msg: String },
    #[error("WGPU render error: {msg}")]
    RenderError { msg: String },
    #[error("Platform error: {msg}")]
    PlatformError { msg: String },
    #[error("Clipboard error: {msg}")]
    ClipboardError { msg: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cross_text_unified_font_id_metrics_and_bounds() {
        let eng = CrossTextEngine::new();
        assert!(eng.font_face_count() > 0);
        let fid = eng.resolve_font(".SystemUIFont".to_string(), 400, false);
        assert!(fid > 0);
        let m = eng.font_metrics(fid, 16.0);
        assert!(m.ascent > 0.0 && m.descent > 0.0 && m.units_per_em > 0);
        let gw = eng.glyph_for_char(fid, 'W' as u32);
        let gi = eng.glyph_for_char(fid, 'i' as u32);
        assert!(gw > 0 && gi > 0);
        assert!(eng.glyph_advance(fid, gw, 16.0) > eng.glyph_advance(fid, gi, 16.0) * 1.4);

        let line = eng.shape_line("Line1\nLine2".to_string(), ".SystemUIFont".to_string(), 16.0, 400, false);
        assert!(line.glyphs.len() >= 10);
        assert!(line.glyphs.last().unwrap().y > line.glyphs.first().unwrap().y);

        let b = eng.raster_bounds(fid, gw, 32.0, 0);
        let bm = eng.rasterize_glyph(fid, gw, 32.0, 0);
        assert_eq!(b.width, bm.width);
        assert_eq!(b.height, bm.height);
        assert!(bm.pixels.iter().any(|&p| p > 0));
    }

    #[test]
    fn test_accesskit_guaranteed_window_root_and_no_orphans() {
        let nodes = vec![
            CrossAxNodeInput {
                id: 1,
                parent_id: -1,
                role_name: "button".to_string(),
                label: "First".to_string(),
                value: String::new(),
                x: 0.0,
                y: 0.0,
                width: 80.0,
                height: 30.0,
                disabled: false,
                checked_state: -1,
                has_numeric: false,
                numeric_value: 0.0,
            },
            CrossAxNodeInput {
                id: 2,
                parent_id: -1,
                role_name: "button".to_string(),
                label: "Second".to_string(),
                value: String::new(),
                x: 90.0,
                y: 0.0,
                width: 80.0,
                height: 30.0,
                disabled: false,
                checked_state: -1,
                has_numeric: false,
                numeric_value: 0.0,
            },
        ];
        // Focus id 999 does not exist -> must fall back cleanly to Window root id 0.
        let s = build_accesskit_tree_summary(nodes, 999);
        assert!(s.contains("nodes=3,focus=0"));
        assert!(s.contains("[0:Window:"));
        assert!(s.contains("[1:Button:First]"));
        assert!(s.contains("[2:Button:Second]"));
    }

    #[test]
    fn test_wgpu_engine_safe_pool_oob_guard_and_straight_alpha() {
        let eng = WgpuEngine::new(0).expect("wgpu adapter required");
        assert_eq!(eng.device_generation(), 1);
        // Out-of-bounds atlas sub-tile upload must be ignored cleanly without validation panic.
        eng.upload_atlas_tile(0, 0, 16, 16, 12, 12, 8, 8, vec![255u8; 64]);
        eng.upload_surface(99, 1, 4, 4, vec![255u8; 64]);
        eng.remove_surface(99);

        let frame = WgpuFrameInput {
            width: 16,
            height: 16,
            clear_r: 1.0,
            clear_g: 0.0,
            clear_b: 0.0,
            clear_a: 0.5,
            shadows: vec![],
            quads: vec![],
            underlines: vec![],
            monos: vec![],
            polys: vec![],
            surfaces: vec![],
            paths: vec![],
            path_vertices: vec![],
            insets: vec![],
            batches: vec![],
        };
        let out = eng.render_offscreen(frame).expect("offscreen render");
        assert_eq!(out.pixels.len(), 16 * 16 * 4);
        // Straight-alpha un-premultiplication preserves pure red at ~50% alpha.
        assert!(out.pixels[0] > 240 && out.pixels[1] == 0 && out.pixels[2] == 0);
        assert!(out.pixels[3] >= 120 && out.pixels[3] <= 136);
    }
}
