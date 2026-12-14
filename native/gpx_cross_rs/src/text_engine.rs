//! Cross-platform system font discovery, multi-script shaping, and antialiased glyph rasterization
//! backed by `cosmic-text` (Fontconfig on Linux, DirectWrite on Windows, CoreText on macOS) and `swash`.

use cosmic_text::{
    Attrs, Buffer, CacheKey, CacheKeyFlags, Family, FontSystem, Metrics, Shaping, Style,
    SwashCache, SwashContent, Weight,
};
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Debug, Clone, uniffi::Record)]
pub struct CrossFontMetrics {
    pub ascent: f32,
    pub descent: f32,
    pub cap_height: f32,
    pub x_height: f32,
    pub line_height: f32,
    pub units_per_em: u32,
    pub is_monospace: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CrossShapedGlyph {
    pub font_id: u32,
    pub glyph_id: u32,
    pub byte_index: u32,
    pub x: f32,
    pub y: f32,
    pub x_advance: f32,
    pub is_color: bool,
    pub cache_key_flags: u8,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CrossShapedLine {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    pub glyphs: Vec<CrossShapedGlyph>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CrossGlyphBounds {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub is_color: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CrossGlyphBitmap {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub is_color: bool,
    pub pixels: Vec<u8>,
}

struct TextState {
    font_system: FontSystem,
    swash_cache: SwashCache,
    font_id_to_idx: HashMap<cosmic_text::fontdb::ID, u32>,
    idx_to_font_id: Vec<cosmic_text::fontdb::ID>,
    color_font_cache: HashMap<cosmic_text::fontdb::ID, bool>,
}

impl TextState {
    fn intern_font_id(&mut self, id: cosmic_text::fontdb::ID) -> u32 {
        if let Some(&idx) = self.font_id_to_idx.get(&id) {
            return idx;
        }
        let idx = (self.idx_to_font_id.len() + 1) as u32;
        self.idx_to_font_id.push(id);
        self.font_id_to_idx.insert(id, idx);
        idx
    }

    fn lookup_font_id(&self, idx: u32) -> Option<cosmic_text::fontdb::ID> {
        if idx == 0 {
            return self.idx_to_font_id.first().copied();
        }
        self.idx_to_font_id.get((idx - 1) as usize).copied()
    }

    fn has_exact_family(&self, family: &str) -> bool {
        if family.is_empty() {
            return false;
        }
        for face in self.font_system.db().faces() {
            for (name, _) in &face.families {
                if name.eq_ignore_ascii_case(family) {
                    return true;
                }
            }
        }
        false
    }

    fn is_color_font(&mut self, fid: cosmic_text::fontdb::ID) -> bool {
        if let Some(&cached) = self.color_font_cache.get(&fid) {
            return cached;
        }
        let is_color = self
            .font_system
            .get_font(fid)
            .map(|font| {
                let sw = font.as_swash();
                sw.color_palettes().next().is_some() || sw.color_strikes().next().is_some()
            })
            .unwrap_or(false);
        self.color_font_cache.insert(fid, is_color);
        is_color
    }

    fn query_font_metrics(&mut self, fid: cosmic_text::fontdb::ID, font_size: f32) -> CrossFontMetrics {
        let fs = font_size.max(1.0);
        if let Some(font) = self.font_system.get_font(fid) {
            let sw = font.as_swash();
            let raw = sw.metrics(&[]);
            let scaled = raw.scale(fs);
            let ascent = if scaled.ascent > 0.0 { scaled.ascent } else { fs * 0.8 };
            let descent = if scaled.descent > 0.0 { scaled.descent } else { fs * 0.2 };
            let cap_height = if scaled.cap_height > 0.0 { scaled.cap_height } else { ascent * 0.88 };
            let x_height = if scaled.x_height > 0.0 { scaled.x_height } else { ascent * 0.62 };
            let line_height = (ascent + descent + scaled.leading.max(0.0)).max(fs);
            return CrossFontMetrics {
                ascent,
                descent,
                cap_height,
                x_height,
                line_height,
                units_per_em: (raw.units_per_em as u32).max(1),
                is_monospace: raw.is_monospace,
            };
        }
        CrossFontMetrics {
            ascent: fs * 0.8,
            descent: fs * 0.2,
            cap_height: fs * 0.7,
            x_height: fs * 0.5,
            line_height: fs * 1.25,
            units_per_em: 1000,
            is_monospace: false,
        }
    }

    fn resolve_family<'a>(&self, family: &'a str) -> Family<'a> {
        if family.is_empty() || family == ".SystemUIFont" || family == "sans-serif" {
            Family::SansSerif
        } else if family == "monospace" {
            Family::Monospace
        } else if family == "serif" {
            Family::Serif
        } else if self.has_exact_family(family) {
            Family::Name(family)
        } else if family.eq_ignore_ascii_case("Menlo")
            || family.eq_ignore_ascii_case("Consolas")
            || family.eq_ignore_ascii_case("DejaVu Sans Mono")
            || family.eq_ignore_ascii_case("Cascadia Mono")
        {
            Family::Monospace
        } else {
            Family::SansSerif
        }
    }
}

#[derive(uniffi::Object)]
pub struct CrossTextEngine {
    state: Mutex<TextState>,
}

#[uniffi::export]
impl CrossTextEngine {
    #[uniffi::constructor]
    pub fn new() -> Self {
        let font_system = FontSystem::new();
        let swash_cache = SwashCache::new();
        Self {
            state: Mutex::new(TextState {
                font_system,
                swash_cache,
                font_id_to_idx: HashMap::new(),
                idx_to_font_id: Vec::new(),
                color_font_cache: HashMap::new(),
            }),
        }
    }

    pub fn font_face_count(&self) -> u32 {
        let st = self.state.lock().unwrap();
        st.font_system.db().len() as u32
    }

    pub fn list_font_families(&self, max_count: u32) -> Vec<String> {
        let st = self.state.lock().unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for face in st.font_system.db().faces() {
            for (name, _) in &face.families {
                seen.insert(name.clone());
                if max_count > 0 && seen.len() >= max_count as usize {
                    break;
                }
            }
            if max_count > 0 && seen.len() >= max_count as usize {
                break;
            }
        }
        seen.into_iter().collect()
    }

    /// Resolves a font specification into a unified 1-based font ID shared across metrics, shaping, and rasterization.
    pub fn resolve_font(&self, family: String, weight: u16, italic: bool) -> u32 {
        let mut st = self.state.lock().unwrap();
        let primary = st.resolve_family(&family);
        let fallback_families = [primary, Family::SansSerif, Family::Monospace, Family::Serif];
        let query = cosmic_text::fontdb::Query {
            families: &fallback_families,
            weight: cosmic_text::fontdb::Weight(weight.clamp(100, 900)),
            stretch: cosmic_text::fontdb::Stretch::Normal,
            style: if italic {
                cosmic_text::fontdb::Style::Italic
            } else {
                cosmic_text::fontdb::Style::Normal
            },
        };
        if let Some(id) = st.font_system.db().query(&query) {
            return st.intern_font_id(id);
        }
        let first_id = st.font_system.db().faces().next().map(|f| f.id);
        if let Some(id) = first_id {
            return st.intern_font_id(id);
        }
        0
    }

    /// Returns real OpenType/TrueType font metrics scaled to `font_size` via `swash::FontRef`.
    pub fn font_metrics(&self, font_id: u32, font_size: f32) -> CrossFontMetrics {
        let mut st = self.state.lock().unwrap();
        let fid = st.lookup_font_id(font_id).or_else(|| {
            st.font_system.db().faces().next().map(|f| f.id)
        });
        if let Some(id) = fid {
            st.query_font_metrics(id, font_size)
        } else {
            let fs = font_size.max(1.0);
            CrossFontMetrics {
                ascent: fs * 0.8,
                descent: fs * 0.2,
                cap_height: fs * 0.7,
                x_height: fs * 0.5,
                line_height: fs * 1.25,
                units_per_em: 1000,
                is_monospace: false,
            }
        }
    }

    /// Maps a Unicode scalar value to a glyph ID in `font_id` using the font's cmap table.
    pub fn glyph_for_char(&self, font_id: u32, codepoint: u32) -> u32 {
        let Some(ch) = char::from_u32(codepoint) else {
            return 0;
        };
        let mut st = self.state.lock().unwrap();
        let Some(fid) = st.lookup_font_id(font_id) else {
            return 0;
        };
        let Some(font) = st.font_system.get_font(fid) else {
            return 0;
        };
        font.as_swash().charmap().map(ch) as u32
    }

    /// Returns the real horizontal advance width for `glyph_id` in `font_id` at `font_size`.
    pub fn glyph_advance(&self, font_id: u32, glyph_id: u32, font_size: f32) -> f32 {
        let fs = font_size.max(1.0);
        let mut st = self.state.lock().unwrap();
        let Some(fid) = st.lookup_font_id(font_id) else {
            return fs * 0.55;
        };
        let Some(font) = st.font_system.get_font(fid) else {
            return fs * 0.55;
        };
        let adv = font
            .as_swash()
            .glyph_metrics(&[])
            .scale(fs)
            .advance_width(glyph_id as u16);
        if adv > 0.0 {
            adv
        } else {
            fs * 0.55
        }
    }

    /// Shapes UTF-8 text with OS font discovery, multi-script fallback, real font metrics, and y-down coordinates.
    pub fn shape_line(
        &self,
        text: String,
        family: String,
        font_size: f32,
        weight: u16,
        italic: bool,
    ) -> CrossShapedLine {
        let fs = font_size.max(1.0);
        let mut st = self.state.lock().unwrap();
        let fam = st.resolve_family(&family);
        let query = cosmic_text::fontdb::Query {
            families: &[fam, Family::SansSerif],
            weight: cosmic_text::fontdb::Weight(weight.clamp(100, 900)),
            stretch: cosmic_text::fontdb::Stretch::Normal,
            style: if italic {
                cosmic_text::fontdb::Style::Italic
            } else {
                cosmic_text::fontdb::Style::Normal
            },
        };
        let base_metrics = if let Some(id) = st.font_system.db().query(&query) {
            st.query_font_metrics(id, fs)
        } else {
            CrossFontMetrics {
                ascent: fs * 0.8,
                descent: fs * 0.2,
                cap_height: fs * 0.7,
                x_height: fs * 0.5,
                line_height: fs * 1.25,
                units_per_em: 1000,
                is_monospace: false,
            }
        };

        if text.is_empty() {
            return CrossShapedLine {
                width: 0.0,
                ascent: base_metrics.ascent,
                descent: base_metrics.descent,
                glyphs: Vec::new(),
            };
        }

        // Compute byte start offsets of each '\n'-delimited line so multi-line inputs preserve document offsets.
        let mut line_starts: Vec<usize> = vec![0];
        for (idx, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(idx + 1);
            }
        }

        let metrics = Metrics::new(fs, base_metrics.line_height);
        let mut buf = Buffer::new(&mut st.font_system, metrics);
        buf.set_size(&mut st.font_system, None, None);

        let attrs = Attrs::new()
            .family(fam)
            .weight(Weight(weight.clamp(100, 900)))
            .style(if italic { Style::Italic } else { Style::Normal });

        buf.set_text(&mut st.font_system, &text, attrs, Shaping::Advanced);
        buf.shape_until_scroll(&mut st.font_system, false);

        let mut total_w: f32 = 0.0;
        let mut raw_glyphs = Vec::new();
        for run in buf.layout_runs() {
            total_w = total_w.max(run.line_w);
            let line_base_byte = line_starts.get(run.line_i).copied().unwrap_or(0);
            let line_y_offset = (run.line_i as f32) * base_metrics.line_height;
            for g in run.glyphs {
                raw_glyphs.push((
                    g.font_id,
                    g.glyph_id as u32,
                    (line_base_byte + g.start) as u32,
                    g.x,
                    // Negate cosmic-text's y-up glyph offset for GPUI's y-down coordinate system.
                    -g.y + line_y_offset,
                    g.w,
                    g.cache_key_flags.bits() as u8,
                ));
            }
        }

        let mut glyphs = Vec::with_capacity(raw_glyphs.len());
        let mut max_ascent = base_metrics.ascent;
        let mut max_descent = base_metrics.descent;
        let mut seen_metric_fids = std::collections::HashSet::new();
        for (fid, gid, byte_index, x, y, x_advance, flags_bits) in raw_glyphs {
            let font_idx = st.intern_font_id(fid);
            // Cheap cached table check instead of rasterizing inside shape_line.
            let is_color = st.is_color_font(fid);
            if seen_metric_fids.insert(fid) {
                let gm = st.query_font_metrics(fid, fs);
                if gm.ascent > max_ascent {
                    max_ascent = gm.ascent;
                }
                if gm.descent > max_descent {
                    max_descent = gm.descent;
                }
            }
            glyphs.push(CrossShapedGlyph {
                font_id: font_idx,
                glyph_id: gid,
                byte_index,
                x,
                y,
                x_advance,
                is_color,
                cache_key_flags: flags_bits,
            });
        }

        CrossShapedLine {
            width: total_w,
            ascent: max_ascent,
            descent: max_descent,
            glyphs,
        }
    }

    /// Returns lightweight glyph raster bounds without copying pixel buffers across UniFFI.
    pub fn raster_bounds(&self, font_id: u32, glyph_id: u32, font_size: f32, cache_key_flags: u8) -> CrossGlyphBounds {
        let mut st = self.state.lock().unwrap();
        let Some(fid) = st.lookup_font_id(font_id) else {
            return CrossGlyphBounds {
                left: 0,
                top: 0,
                width: 0,
                height: 0,
                is_color: false,
            };
        };
        let flags = CacheKeyFlags::from_bits_truncate(cache_key_flags as u32);
        let (key, _x, _y) = CacheKey::new(fid, glyph_id as u16, font_size.max(1.0), (0.0, 0.0), flags);
        let st_ref = &mut *st;
        let Some(img) = st_ref.swash_cache.get_image(&mut st_ref.font_system, key) else {
            return CrossGlyphBounds {
                left: 0,
                top: 0,
                width: 0,
                height: 0,
                is_color: false,
            };
        };
        CrossGlyphBounds {
            left: img.placement.left,
            top: img.placement.top,
            width: img.placement.width,
            height: img.placement.height,
            is_color: matches!(img.content, SwashContent::Color),
        }
    }

    /// Rasterizes a shaped glyph to antialiased R8 alpha (`is_color = false`) or RGBA8 (`is_color = true`).
    pub fn rasterize_glyph(
        &self,
        font_id: u32,
        glyph_id: u32,
        font_size: f32,
        cache_key_flags: u8,
    ) -> CrossGlyphBitmap {
        let mut st = self.state.lock().unwrap();
        let Some(fid) = st.lookup_font_id(font_id) else {
            return CrossGlyphBitmap {
                left: 0,
                top: 0,
                width: 0,
                height: 0,
                is_color: false,
                pixels: Vec::new(),
            };
        };
        let flags = CacheKeyFlags::from_bits_truncate(cache_key_flags as u32);
        let (key, _x, _y) = CacheKey::new(fid, glyph_id as u16, font_size.max(1.0), (0.0, 0.0), flags);
        let st_ref = &mut *st;
        let Some(img) = st_ref.swash_cache.get_image(&mut st_ref.font_system, key) else {
            return CrossGlyphBitmap {
                left: 0,
                top: 0,
                width: 0,
                height: 0,
                is_color: false,
                pixels: Vec::new(),
            };
        };
        let w = img.placement.width;
        let h = img.placement.height;
        match img.content {
            SwashContent::Color => CrossGlyphBitmap {
                left: img.placement.left,
                top: img.placement.top,
                width: w,
                height: h,
                is_color: true,
                pixels: img.data.clone(),
            },
            SwashContent::Mask => CrossGlyphBitmap {
                left: img.placement.left,
                top: img.placement.top,
                width: w,
                height: h,
                is_color: false,
                pixels: img.data.clone(),
            },
            SwashContent::SubpixelMask => {
                let mut mono = Vec::with_capacity((w * h) as usize);
                for px in img.data.chunks_exact(4) {
                    let avg = ((px[0] as u32 + px[1] as u32 + px[2] as u32) / 3) as u8;
                    mono.push(avg);
                }
                CrossGlyphBitmap {
                    left: img.placement.left,
                    top: img.placement.top,
                    width: w,
                    height: h,
                    is_color: false,
                    pixels: mono,
                }
            }
        }
    }
}
