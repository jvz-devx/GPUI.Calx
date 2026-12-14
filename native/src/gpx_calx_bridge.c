// gpx_calx_bridge.c — Flat C ABI bridge between Calx extern "C" and gpx_native.h.
// Supports full GpxFrame packing (all 8 primitive kinds in exact batch Z-order), Metal atlas & surface upload,
// real CoreText glyph shaping (with UTF-8 byte offsets and per-glyph advances), live per-window AppKit events,
// NSPasteboard clipboard, cursors, and native SVG rasterization.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <CoreFoundation/CoreFoundation.h>
#include "gpx_native.h"

typedef struct { float x, y, w, h; } GBounds;
typedef struct { float r, g, b, a; } GColor;
typedef struct { float tl, tr, br, bl; } GCorners;
typedef struct { float top, right, bottom, left; } GEdges;
typedef struct { uint32_t kind; float angle; GColor c0; float stop0; GColor c1; float stop1; } GBackground;
typedef struct { uint32_t order, border_style; GBounds bounds, mask; GBackground bg; GColor border_color; GCorners radii; GEdges border; } GQuad;
typedef struct { uint32_t order; float blur; GBounds bounds; GCorners radii; GBounds mask; GColor color; } GShadow;
typedef struct { uint32_t order, wavy; GBounds bounds, mask; GColor color; float thickness, pad; } GUnderline;
typedef struct { uint32_t tex_index, tex_kind, tile_id; int32_t padding; int32_t x, y, w, h; } GTile;
typedef struct { uint32_t order, pad; GBounds bounds, mask; GColor color; GTile tile; } GMono;
typedef struct { uint32_t order, grayscale; float opacity, pad; GBounds bounds, mask; GCorners radii; GTile tile; } GPoly;
typedef struct { uint32_t order, pad0; float opacity, pad1; GBounds bounds, mask; GCorners radii; uint32_t id_lo, id_hi, gen_lo, gen_hi; } GSurface;
typedef struct { uint32_t order, pad; GBounds bounds, mask; GBackground bg; int32_t vstart, vcount; } GPath;
typedef struct { float x, y, s, t; } GPathVertex;
typedef struct { uint32_t order; float blur; GBounds bounds; GCorners radii; GBounds mask; GColor color; GBounds hole; GCorners hole_radii; } GInsetShadow;

_Static_assert(sizeof(GQuad) == 136, "GQuad size");
_Static_assert(sizeof(GShadow) == 72, "GShadow size");
_Static_assert(sizeof(GUnderline) == 64, "GUnderline size");
_Static_assert(sizeof(GMono) == 88, "GMono size");
_Static_assert(sizeof(GPoly) == 96, "GPoly size");
_Static_assert(sizeof(GSurface) == 80, "GSurface size");
_Static_assert(sizeof(GPath) == 96, "GPath size");
_Static_assert(sizeof(GPathVertex) == 16, "GPathVertex size");
_Static_assert(sizeof(GInsetShadow) == 104, "GInsetShadow size");

static uint16_t* utf8_to_utf16_mapped(const uint8_t* s, int32_t len, int32_t* out_len, int32_t** out_u16_to_u8) {
    if (!s || len <= 0) {
        *out_len = 0;
        if (out_u16_to_u8) *out_u16_to_u8 = NULL;
        return NULL;
    }
    uint16_t* buf = (uint16_t*)malloc((size_t)(len + 1) * sizeof(uint16_t));
    int32_t* map = out_u16_to_u8 ? (int32_t*)malloc((size_t)(len + 2) * sizeof(int32_t)) : NULL;
    if (!buf || (out_u16_to_u8 && !map)) {
        free(buf);
        free(map);
        *out_len = 0;
        if (out_u16_to_u8) *out_u16_to_u8 = NULL;
        return NULL;
    }
    int32_t n = 0;
    for (int32_t i = 0; i < len;) {
        int32_t byte_start = i;
        uint32_t cp = 0;
        uint8_t c = s[i];
        if (c < 0x80) {
            cp = c;
            i += 1;
        } else if ((c & 0xE0) == 0xC0 && i + 1 < len) {
            cp = ((uint32_t)(c & 0x1F) << 6) | (uint32_t)(s[i + 1] & 0x3F);
            i += 2;
        } else if ((c & 0xF0) == 0xE0 && i + 2 < len) {
            cp = ((uint32_t)(c & 0x0F) << 12) | ((uint32_t)(s[i + 1] & 0x3F) << 6) | (uint32_t)(s[i + 2] & 0x3F);
            i += 3;
        } else if ((c & 0xF8) == 0xF0 && i + 3 < len) {
            cp = ((uint32_t)(c & 0x07) << 18) | ((uint32_t)(s[i + 1] & 0x3F) << 12) |
                 ((uint32_t)(s[i + 2] & 0x3F) << 6) | (uint32_t)(s[i + 3] & 0x3F);
            i += 4;
        } else {
            cp = 0xFFFD;
            i += 1;
        }
        if (cp <= 0xFFFF) {
            if (map) map[n] = byte_start;
            buf[n++] = (uint16_t)cp;
        } else {
            cp -= 0x10000;
            if (map) map[n] = byte_start;
            buf[n++] = (uint16_t)(0xD800 | (cp >> 10));
            if (map) map[n] = byte_start;
            buf[n++] = (uint16_t)(0xDC00 | (cp & 0x3FF));
        }
    }
    if (map) map[n] = len;
    *out_len = n;
    if (out_u16_to_u8) *out_u16_to_u8 = map;
    return buf;
}

static uint16_t* utf8_to_utf16(const uint8_t* s, int32_t len, int32_t* out_len) {
    return utf8_to_utf16_mapped(s, len, out_len, NULL);
}

static int32_t utf16_to_utf8(const uint16_t* u16, int32_t u16_len, uint8_t* out, int32_t cap) {
    if (!u16 || u16_len <= 0 || !out || cap <= 0) return 0;
    int32_t n = 0;
    for (int32_t i = 0; i < u16_len; i++) {
        uint32_t cp = u16[i];
        if (cp >= 0xD800 && cp <= 0xDBFF && i + 1 < u16_len) {
            uint32_t lo = u16[i + 1];
            if (lo >= 0xDC00 && lo <= 0xDFFF) {
                cp = 0x10000 + (((cp - 0xD800) << 10) | (lo - 0xDC00));
                i++;
            }
        }
        if (cp < 0x80) {
            if (n + 1 > cap) break;
            out[n++] = (uint8_t)cp;
        } else if (cp < 0x800) {
            if (n + 2 > cap) break;
            out[n++] = (uint8_t)(0xC0 | (cp >> 6));
            out[n++] = (uint8_t)(0x80 | (cp & 0x3F));
        } else if (cp < 0x10000) {
            if (n + 3 > cap) break;
            out[n++] = (uint8_t)(0xE0 | (cp >> 12));
            out[n++] = (uint8_t)(0x80 | ((cp >> 6) & 0x3F));
            out[n++] = (uint8_t)(0x80 | (cp & 0x3F));
        } else {
            if (n + 4 > cap) break;
            out[n++] = (uint8_t)(0xF0 | (cp >> 18));
            out[n++] = (uint8_t)(0x80 | ((cp >> 12) & 0x3F));
            out[n++] = (uint8_t)(0x80 | ((cp >> 6) & 0x3F));
            out[n++] = (uint8_t)(0x80 | (cp & 0x3F));
        }
    }
    return n;
}

// ---------------------------------------------------------------- Full-Scene Frame Builder (all 8 primitive kinds)
typedef struct {
    int32_t width, height;
    float clear[4];
    void* surface_host;
    GShadow* shadows; int32_t shadow_len, shadow_cap;
    GQuad* quads; int32_t quad_len, quad_cap;
    GUnderline* underlines; int32_t underline_len, underline_cap;
    GMono* monos; int32_t mono_len, mono_cap;
    GPoly* polys; int32_t poly_len, poly_cap;
    GSurface* surfaces; int32_t surface_len, surface_cap;
    GPath* paths; int32_t path_len, path_cap;
    GPathVertex* path_verts; int32_t pvert_len, pvert_cap;
    GInsetShadow* insets; int32_t inset_len, inset_cap;
    GpxBatch* batches; int32_t batch_len, batch_cap;
} CalxFrameBuilder;

static void* grow_buf(void* ptr, int32_t* cap, int32_t needed, size_t elem_size) {
    if (needed <= *cap) return ptr;
    int32_t next = *cap > 0 ? *cap * 2 : 16;
    while (next < needed) next *= 2;
    void* p = realloc(ptr, (size_t)next * elem_size);
    if (!p) return NULL;
    *cap = next;
    return p;
}

static void push_batch_item(CalxFrameBuilder* fb, int32_t kind, int32_t idx, uint32_t tex_index, uint32_t tex_kind) {
    if (fb->batch_len > 0) {
        GpxBatch* last = &fb->batches[fb->batch_len - 1];
        if (last->kind == kind && last->tex_index == tex_index && last->tex_kind == tex_kind && last->start + last->count == idx) {
            last->count += 1;
            return;
        }
    }
    GpxBatch* nb = (GpxBatch*)grow_buf(fb->batches, &fb->batch_cap, fb->batch_len + 1, sizeof(GpxBatch));
    if (!nb) return;
    fb->batches = nb;
    fb->batches[fb->batch_len++] = (GpxBatch){ kind, idx, 1, tex_index, tex_kind };
}

void* gpx_calx_frame_create(int32_t width, int32_t height, float cr, float cg, float cb, float ca) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)calloc(1, sizeof(CalxFrameBuilder));
    if (!fb) return NULL;
    fb->width = width;
    fb->height = height;
    fb->clear[0] = cr;
    fb->clear[1] = cg;
    fb->clear[2] = cb;
    fb->clear[3] = ca;
    return fb;
}

void gpx_calx_frame_set_surface_host(void* ptr, void* host) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)ptr;
    if (fb) fb->surface_host = host;
}

void gpx_calx_frame_destroy(void* ptr) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)ptr;
    if (!fb) return;
    free(fb->shadows);
    free(fb->quads);
    free(fb->underlines);
    free(fb->monos);
    free(fb->polys);
    free(fb->surfaces);
    free(fb->paths);
    free(fb->path_verts);
    free(fb->insets);
    free(fb->batches);
    free(fb);
}

void gpx_calx_frame_add_quad(
    void* ptr, uint32_t order, uint32_t border_style,
    float bx, float by, float bw, float bh,
    float mx, float my, float mw, float mh,
    uint32_t bg_kind, float bg_angle,
    float c0r, float c0g, float c0b, float c0a, float stop0,
    float c1r, float c1g, float c1b, float c1a, float stop1,
    float bcr, float bcg, float bcb, float bca,
    float rtl, float rtr, float rbr, float rbl,
    float bt, float br, float bb, float bl
) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)ptr;
    if (!fb) return;
    GQuad* arr = (GQuad*)grow_buf(fb->quads, &fb->quad_cap, fb->quad_len + 1, sizeof(GQuad));
    if (!arr) return;
    fb->quads = arr;
    int32_t idx = fb->quad_len++;
    GQuad* q = &fb->quads[idx];
    q->order = order;
    q->border_style = border_style;
    q->bounds = (GBounds){ bx, by, bw, bh };
    q->mask = (GBounds){ mx, my, mw, mh };
    q->bg = (GBackground){ bg_kind, bg_angle, { c0r, c0g, c0b, c0a }, stop0, { c1r, c1g, c1b, c1a }, stop1 };
    q->border_color = (GColor){ bcr, bcg, bcb, bca };
    q->radii = (GCorners){ rtl, rtr, rbr, rbl };
    q->border = (GEdges){ bt, br, bb, bl };
    push_batch_item(fb, GPX_PRIM_QUAD, idx, 0u, 0u);
}

void gpx_calx_frame_add_shadow(
    void* ptr, uint32_t order, float blur,
    float bx, float by, float bw, float bh,
    float rtl, float rtr, float rbr, float rbl,
    float mx, float my, float mw, float mh,
    float cr, float cg, float cb, float ca
) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)ptr;
    if (!fb) return;
    GShadow* arr = (GShadow*)grow_buf(fb->shadows, &fb->shadow_cap, fb->shadow_len + 1, sizeof(GShadow));
    if (!arr) return;
    fb->shadows = arr;
    int32_t idx = fb->shadow_len++;
    GShadow* s = &fb->shadows[idx];
    s->order = order;
    s->blur = blur;
    s->bounds = (GBounds){ bx, by, bw, bh };
    s->radii = (GCorners){ rtl, rtr, rbr, rbl };
    s->mask = (GBounds){ mx, my, mw, mh };
    s->color = (GColor){ cr, cg, cb, ca };
    push_batch_item(fb, GPX_PRIM_SHADOW, idx, 0u, 0u);
}

void gpx_calx_frame_add_inset_shadow(
    void* ptr, uint32_t order, float blur,
    float bx, float by, float bw, float bh,
    float rtl, float rtr, float rbr, float rbl,
    float mx, float my, float mw, float mh,
    float cr, float cg, float cb, float ca,
    float hx, float hy, float hw, float hh,
    float htl, float htr, float hbr, float hbl
) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)ptr;
    if (!fb) return;
    GInsetShadow* arr = (GInsetShadow*)grow_buf(fb->insets, &fb->inset_cap, fb->inset_len + 1, sizeof(GInsetShadow));
    if (!arr) return;
    fb->insets = arr;
    int32_t idx = fb->inset_len++;
    GInsetShadow* s = &fb->insets[idx];
    s->order = order;
    s->blur = blur;
    s->bounds = (GBounds){ bx, by, bw, bh };
    s->radii = (GCorners){ rtl, rtr, rbr, rbl };
    s->mask = (GBounds){ mx, my, mw, mh };
    s->color = (GColor){ cr, cg, cb, ca };
    s->hole = (GBounds){ hx, hy, hw, hh };
    s->hole_radii = (GCorners){ htl, htr, hbr, hbl };
    push_batch_item(fb, GPX_PRIM_INSET_SHADOW, idx, 0u, 0u);
}

void gpx_calx_frame_add_underline(
    void* ptr, uint32_t order, uint32_t wavy,
    float bx, float by, float bw, float bh,
    float mx, float my, float mw, float mh,
    float cr, float cg, float cb, float ca,
    float thickness
) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)ptr;
    if (!fb) return;
    GUnderline* arr = (GUnderline*)grow_buf(fb->underlines, &fb->underline_cap, fb->underline_len + 1, sizeof(GUnderline));
    if (!arr) return;
    fb->underlines = arr;
    int32_t idx = fb->underline_len++;
    GUnderline* u = &fb->underlines[idx];
    u->order = order;
    u->wavy = wavy;
    u->bounds = (GBounds){ bx, by, bw, bh };
    u->mask = (GBounds){ mx, my, mw, mh };
    u->color = (GColor){ cr, cg, cb, ca };
    u->thickness = thickness;
    u->pad = 0.0f;
    push_batch_item(fb, GPX_PRIM_UNDERLINE, idx, 0u, 0u);
}

void gpx_calx_frame_add_mono(
    void* ptr, uint32_t order,
    float bx, float by, float bw, float bh,
    float mx, float my, float mw, float mh,
    float cr, float cg, float cb, float ca,
    uint32_t tex_index, uint32_t tile_id, int32_t tx, int32_t ty, int32_t tw, int32_t th
) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)ptr;
    if (!fb) return;
    GMono* arr = (GMono*)grow_buf(fb->monos, &fb->mono_cap, fb->mono_len + 1, sizeof(GMono));
    if (!arr) return;
    fb->monos = arr;
    int32_t idx = fb->mono_len++;
    GMono* m = &fb->monos[idx];
    m->order = order;
    m->pad = 0u;
    m->bounds = (GBounds){ bx, by, bw, bh };
    m->mask = (GBounds){ mx, my, mw, mh };
    m->color = (GColor){ cr, cg, cb, ca };
    m->tile = (GTile){ tex_index, 0u, tile_id, 0, tx, ty, tw, th };
    push_batch_item(fb, GPX_PRIM_MONO, idx, tex_index, 0u);
}

void gpx_calx_frame_add_poly(
    void* ptr, uint32_t order, uint32_t grayscale, float opacity,
    float bx, float by, float bw, float bh,
    float mx, float my, float mw, float mh,
    float rtl, float rtr, float rbr, float rbl,
    uint32_t tex_index, uint32_t tile_id, int32_t tx, int32_t ty, int32_t tw, int32_t th
) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)ptr;
    if (!fb) return;
    GPoly* arr = (GPoly*)grow_buf(fb->polys, &fb->poly_cap, fb->poly_len + 1, sizeof(GPoly));
    if (!arr) return;
    fb->polys = arr;
    int32_t idx = fb->poly_len++;
    GPoly* p = &fb->polys[idx];
    p->order = order;
    p->grayscale = grayscale;
    p->opacity = opacity;
    p->pad = 0.0f;
    p->bounds = (GBounds){ bx, by, bw, bh };
    p->mask = (GBounds){ mx, my, mw, mh };
    p->radii = (GCorners){ rtl, rtr, rbr, rbl };
    p->tile = (GTile){ tex_index, 1u, tile_id, 0, tx, ty, tw, th };
    push_batch_item(fb, GPX_PRIM_POLY, idx, tex_index, 1u);
}

void gpx_calx_frame_add_surface(
    void* ptr, uint32_t order, float opacity,
    float bx, float by, float bw, float bh,
    float mx, float my, float mw, float mh,
    float rtl, float rtr, float rbr, float rbl,
    uint64_t surface_id, uint64_t generation
) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)ptr;
    if (!fb) return;
    GSurface* arr = (GSurface*)grow_buf(fb->surfaces, &fb->surface_cap, fb->surface_len + 1, sizeof(GSurface));
    if (!arr) return;
    fb->surfaces = arr;
    int32_t idx = fb->surface_len++;
    GSurface* s = &fb->surfaces[idx];
    s->order = order;
    s->pad0 = 0u;
    s->opacity = opacity;
    s->pad1 = 0.0f;
    s->bounds = (GBounds){ bx, by, bw, bh };
    s->mask = (GBounds){ mx, my, mw, mh };
    s->radii = (GCorners){ rtl, rtr, rbr, rbl };
    s->id_lo = (uint32_t)(surface_id & 0xFFFFFFFFull);
    s->id_hi = (uint32_t)(surface_id >> 32);
    s->gen_lo = (uint32_t)(generation & 0xFFFFFFFFull);
    s->gen_hi = (uint32_t)(generation >> 32);
    push_batch_item(fb, GPX_PRIM_SURFACE, idx, 0u, 0u);
}

void gpx_calx_frame_add_path(
    void* ptr, uint32_t order,
    float bx, float by, float bw, float bh,
    float mx, float my, float mw, float mh,
    uint32_t bg_kind, float bg_angle,
    float c0r, float c0g, float c0b, float c0a, float stop0,
    float c1r, float c1g, float c1b, float c1a, float stop1,
    const float* xy_st_quads, int32_t vertex_count
) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)ptr;
    if (!fb || !xy_st_quads || vertex_count < 3) return;
    GPathVertex* varr = (GPathVertex*)grow_buf(fb->path_verts, &fb->pvert_cap, fb->pvert_len + vertex_count, sizeof(GPathVertex));
    if (!varr) return;
    fb->path_verts = varr;
    int32_t vstart = fb->pvert_len;
    for (int32_t i = 0; i < vertex_count; i++) {
        fb->path_verts[vstart + i] = (GPathVertex){
            xy_st_quads[i * 4 + 0],
            xy_st_quads[i * 4 + 1],
            xy_st_quads[i * 4 + 2],
            xy_st_quads[i * 4 + 3]
        };
    }
    fb->pvert_len += vertex_count;

    GPath* parr = (GPath*)grow_buf(fb->paths, &fb->path_cap, fb->path_len + 1, sizeof(GPath));
    if (!parr) return;
    fb->paths = parr;
    int32_t idx = fb->path_len++;
    GPath* p = &fb->paths[idx];
    p->order = order;
    p->pad = 0u;
    p->bounds = (GBounds){ bx, by, bw, bh };
    p->mask = (GBounds){ mx, my, mw, mh };
    p->bg = (GBackground){ bg_kind, bg_angle, { c0r, c0g, c0b, c0a }, stop0, { c1r, c1g, c1b, c1a }, stop1 };
    p->vstart = vstart;
    p->vcount = vertex_count;
    push_batch_item(fb, GPX_PRIM_PATH, idx, 0u, 0u);
}

static GpxFrame build_gpx_frame(const CalxFrameBuilder* fb) {
    GpxFrame frame;
    memset(&frame, 0, sizeof(frame));
    frame.width = fb->width;
    frame.height = fb->height;
    frame.clear[0] = fb->clear[0];
    frame.clear[1] = fb->clear[1];
    frame.clear[2] = fb->clear[2];
    frame.clear[3] = fb->clear[3];
    frame.shadows = fb->shadows;
    frame.shadow_count = fb->shadow_len;
    frame.quads = fb->quads;
    frame.quad_count = fb->quad_len;
    frame.underlines = fb->underlines;
    frame.underline_count = fb->underline_len;
    frame.monos = fb->monos;
    frame.mono_count = fb->mono_len;
    frame.polys = fb->polys;
    frame.poly_count = fb->poly_len;
    frame.surfaces = fb->surfaces;
    frame.surface_count = fb->surface_len;
    frame.surface_host = fb->surface_host;
    frame.paths = fb->paths;
    frame.path_count = fb->path_len;
    frame.path_vertices = fb->path_verts;
    frame.path_vertex_count = fb->pvert_len;
    frame.inset_shadows = fb->insets;
    frame.inset_shadow_count = fb->inset_len;
    frame.batches = fb->batches;
    frame.batch_count = fb->batch_len;
    return frame;
}

void* gpx_calx_surface_host_create(void* gpu) { return gpx_surface_host_create(gpu); }
void gpx_calx_surface_host_destroy(void* host) { if (host) gpx_surface_host_destroy(host); }
void gpx_calx_surface_upload(void* host, uint64_t id, uint64_t gen, int32_t w, int32_t h, const uint8_t* rgba) {
    if (host && rgba && w > 0 && h > 0) gpx_surface_upload(host, id, gen, w, h, rgba);
}

int32_t gpx_calx_gpu_atlas_ensure(void* gpu, int32_t kind, int32_t index, int32_t w, int32_t h) {
    return gpx_gpu_atlas_add_texture(gpu, kind, index, w, h);
}

void gpx_calx_gpu_atlas_upload(void* gpu, int32_t kind, int32_t index, int32_t x, int32_t y, int32_t w, int32_t h, const uint8_t* pixels, int32_t bytes_per_row) {
    gpx_gpu_atlas_upload(gpu, kind, index, x, y, w, h, pixels, bytes_per_row);
}

void gpx_calx_gpu_atlas_remove(void* gpu, int32_t kind, int32_t index) {
    gpx_gpu_atlas_remove_texture(gpu, kind, index);
}

int32_t gpx_calx_frame_render_offscreen(void* gpu, void* fb_ptr, uint8_t* out_rgba, int32_t use_cg, double* out_cpu_ms) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)fb_ptr;
    if (!fb) return 0;
    GpxFrame frame = build_gpx_frame(fb);
    if (use_cg) {
        if (out_cpu_ms) *out_cpu_ms = 0.0;
        return gpx_cg_render(gpu, &frame, out_rgba);
    }
    GpxFrameStats stats;
    memset(&stats, 0, sizeof(stats));
    int32_t ok = gpx_gpu_render_offscreen(gpu, &frame, out_rgba, &stats);
    if (out_cpu_ms) *out_cpu_ms = stats.cpu_encode_ms;
    return ok;
}

int32_t gpx_calx_window_draw_frame(void* window, void* fb_ptr) {
    CalxFrameBuilder* fb = (CalxFrameBuilder*)fb_ptr;
    if (!window || !fb) return 0;
    GpxFrame frame = build_gpx_frame(fb);
    return gpx_window_draw(window, &frame);
}

// ---------------------------------------------------------------- Live Per-Window NSApp, NSWindow, NSAccessibility & IME Event Queue Bridge
typedef struct {
    int32_t kind;        // 1=mouse_down, 2=mouse_up, 3=mouse_move, 4=scroll, 5=key_down, 6=key_up, 7=resize, 8=frame, 9=closed, 10=ax_action, 11=ime_insert, 12=ime_mark, 13=ime_unmark, 14=menu_action
    int32_t window_id;
    int32_t button;      // also stores ax action for kind=10, menu tag for kind=14
    int32_t click_count;
    uint32_t modifiers;
    uint16_t key_code;
    float x, y, dx, dy;
    uint8_t text_utf8[256];
    int32_t text_len;
    uint8_t unmod_utf8[32];
    int32_t unmod_len;
} CalxQueuedEvent;

#define CALX_EV_CAP 512
static CalxQueuedEvent g_ev_queue[CALX_EV_CAP];
static int32_t g_ev_head = 0;
static int32_t g_ev_tail = 0;
static int32_t g_app_inited = 0;
static int32_t g_next_window_id = 1;

int32_t gpx_calx_next_window_id(void) {
    return g_next_window_id++;
}

#define CALX_MAX_MENU_SHORTCUTS 64
typedef struct { uint8_t key_ch; uint32_t mods; } CalxMenuShortcut;
static CalxMenuShortcut g_menu_shortcuts[CALX_MAX_MENU_SHORTCUTS];
static int32_t g_menu_shortcut_count = 0;

static int32_t is_registered_menu_shortcut(uint8_t ch, uint32_t mods) {
    if (ch >= 'A' && ch <= 'Z') ch = (uint8_t)(ch - 'A' + 'a');
    // Standard macOS Cmd+Q / Cmd+H / Cmd+M pass through to NSMenu unless overridden
    if (mods == GPX_MOD_CMD && (ch == 'q' || ch == 'h' || ch == 'm')) return 1;
    for (int32_t i = 0; i < g_menu_shortcut_count; i++) {
        if (g_menu_shortcuts[i].key_ch == ch && g_menu_shortcuts[i].mods == mods) return 1;
    }
    return 0;
}

#define CALX_MAX_IME_WINS 32
typedef struct {
    int32_t window_id;
    uint16_t* text_u16;
    int32_t text_len;
    int32_t sel_start;
    int32_t sel_end;
    int32_t has_marked;
    int32_t mark_start;
    int32_t mark_end;
    int32_t accepts_text;
    float caret_x, caret_y, caret_w, caret_h;
    int32_t active;
} CalxImeWinState;

static CalxImeWinState g_ime_states[CALX_MAX_IME_WINS];

static CalxImeWinState* find_ime_state(int32_t window_id, int32_t create) {
    int32_t free_slot = -1;
    for (int32_t i = 0; i < CALX_MAX_IME_WINS; i++) {
        if (g_ime_states[i].active && g_ime_states[i].window_id == window_id) {
            return &g_ime_states[i];
        }
        if (!g_ime_states[i].active && free_slot < 0) free_slot = i;
    }
    if (create && free_slot >= 0) {
        memset(&g_ime_states[free_slot], 0, sizeof(CalxImeWinState));
        g_ime_states[free_slot].active = 1;
        g_ime_states[free_slot].window_id = window_id;
        return &g_ime_states[free_slot];
    }
    return NULL;
}

static void release_ime_state(int32_t window_id) {
    for (int32_t i = 0; i < CALX_MAX_IME_WINS; i++) {
        if (g_ime_states[i].active && g_ime_states[i].window_id == window_id) {
            free(g_ime_states[i].text_u16);
            memset(&g_ime_states[i], 0, sizeof(CalxImeWinState));
            return;
        }
    }
}

static void push_queued_ev(const CalxQueuedEvent* ev) {
    int32_t next = (g_ev_tail + 1) % CALX_EV_CAP;
    if (next == g_ev_head) {
        g_ev_head = (g_ev_head + 1) % CALX_EV_CAP;
    }
    g_ev_queue[g_ev_tail] = *ev;
    g_ev_tail = next;
}

static int32_t utf16_offset_to_utf8_bytes(const uint16_t* u16, int32_t u16_len, int32_t u16_pos) {
    if (!u16 || u16_len <= 0 || u16_pos <= 0) return 0;
    int32_t limit = u16_pos < u16_len ? u16_pos : u16_len;
    int32_t bytes = 0;
    for (int32_t i = 0; i < limit;) {
        uint32_t cp = u16[i];
        if (cp >= 0xD800 && cp <= 0xDBFF && i + 1 < limit) {
            uint32_t lo = u16[i + 1];
            if (lo >= 0xDC00 && lo <= 0xDFFF) {
                bytes += 4;
                i += 2;
                continue;
            }
        }
        if (cp < 0x80) bytes += 1;
        else if (cp < 0x800) bytes += 2;
        else bytes += 3;
        i += 1;
    }
    return bytes;
}

static int32_t is_mac_text_or_dead_key(const GpxEvent* ev) {
    if (ev->chars_len > 0) {
        return (ev->chars[0] >= 0x20 && ev->chars[0] != 0x7F && ev->chars[0] < 0xF700) ? 1 : 0;
    }
    // Dead keys on macOS (e.g. Option+E/U/I/N/`) arrive with chars_len == 0 on character keycodes.
    // Exclude return, tab, backspace, escape, modifiers, function keys, and navigation keys.
    uint16_t kc = ev->key_code;
    if (kc == 36 || kc == 48 || kc == 51 || kc == 53 || kc == 76) return 0;
    if (kc >= 54 && kc <= 63) return 0;
    if (kc >= 96 && kc <= 126) return 0;
    return 1;
}

static int32_t cb_win_event(void* ctx, const GpxEvent* ev) {
    if (!ev) return 0;
    int32_t wid = (int32_t)(uintptr_t)ctx;
    if (ev->type == GPX_EV_KEY_DOWN) {
        // Allow registered NSMenu key equivalents (e.g. Cmd+Q, Cmd+N) to reach AppKit's performKeyEquivalent:
        if ((ev->modifiers & GPX_MOD_CMD) != 0 && ev->chars_unmod_len == 1 && ev->chars_unmod[0] < 128) {
            if (is_registered_menu_shortcut((uint8_t)ev->chars_unmod[0], ev->modifiers)) {
                return 0;
            }
        }
        // When a text field is focused (accepts_text != 0) and this is a plain or dead-key keystroke
        // without Cmd/Ctrl, return 0 so gpx_window.m routes it through [NSView interpretKeyEvents:] (live IME!).
        CalxImeWinState* st = find_ime_state(wid, 0);
        if (st && st->accepts_text && (ev->modifiers & (GPX_MOD_CMD | GPX_MOD_CTRL)) == 0) {
            if (is_mac_text_or_dead_key(ev)) {
                return 0;
            }
        }
    }
    CalxQueuedEvent q;
    memset(&q, 0, sizeof(q));
    q.window_id = wid;
    q.x = ev->x;
    q.y = ev->y;
    q.dx = ev->dx;
    q.dy = ev->dy;
    q.button = ev->button;
    q.click_count = ev->click_count;
    q.modifiers = ev->modifiers;
    q.key_code = ev->key_code;
    if (ev->chars_len > 0) {
        q.text_len = utf16_to_utf8(ev->chars, ev->chars_len, q.text_utf8, 256);
    }
    if (ev->chars_unmod_len > 0) {
        q.unmod_len = utf16_to_utf8(ev->chars_unmod, ev->chars_unmod_len, q.unmod_utf8, 32);
    }
    switch (ev->type) {
        case GPX_EV_MOUSE_DOWN: q.kind = 1; break;
        case GPX_EV_MOUSE_UP: q.kind = 2; break;
        case GPX_EV_MOUSE_MOVE: q.kind = 3; break;
        case GPX_EV_SCROLL: q.kind = 4; break;
        case GPX_EV_KEY_DOWN: q.kind = 5; break;
        case GPX_EV_KEY_UP: q.kind = 6; break;
        default: return 0;
    }
    push_queued_ev(&q);
    return 1;
}

static void cb_win_frame(void* ctx, int32_t force) {
    CalxQueuedEvent q;
    memset(&q, 0, sizeof(q));
    q.window_id = (int32_t)(uintptr_t)ctx;
    q.kind = 8;
    q.button = force;
    push_queued_ev(&q);
}

static void cb_win_resize(void* ctx, float w, float h, float scale) {
    CalxQueuedEvent q;
    memset(&q, 0, sizeof(q));
    q.window_id = (int32_t)(uintptr_t)ctx;
    q.kind = 7;
    q.x = w;
    q.y = h;
    q.dx = scale;
    push_queued_ev(&q);
}

static int32_t cb_win_should_close(void* ctx) {
    (void)ctx;
    return 1;
}

static void cb_win_closed(void* ctx) {
    CalxQueuedEvent q;
    memset(&q, 0, sizeof(q));
    q.window_id = (int32_t)(uintptr_t)ctx;
    q.kind = 9;
    push_queued_ev(&q);
}

static int32_t cb_ax_action(void* ctx, const uint16_t* node_id, int32_t len, int32_t action) {
    CalxQueuedEvent q;
    memset(&q, 0, sizeof(q));
    q.window_id = (int32_t)(uintptr_t)ctx;
    q.kind = 10;
    q.button = action;
    if (node_id && len > 0) {
        q.text_len = utf16_to_utf8(node_id, len, q.text_utf8, 256);
    }
    push_queued_ev(&q);
    return 1;
}

static int32_t cb_ime_accepts(void* ctx) {
    CalxImeWinState* st = find_ime_state((int32_t)(uintptr_t)ctx, 0);
    return (st && st->accepts_text) ? 1 : 0;
}

static int32_t utf8_off_to_utf16_off(const int32_t* u16_to_u8, int32_t u16_len, int32_t u8_off) {
    if (!u16_to_u8 || u16_len <= 0 || u8_off <= 0) return 0;
    for (int32_t i = 0; i <= u16_len; i++) {
        if (u16_to_u8[i] >= u8_off) return i;
    }
    return u16_len;
}

void gpx_calx_window_sync_ime_state(
    int32_t window_id,
    int32_t accepts_text,
    const uint8_t* text_utf8, int32_t text_len,
    int32_t sel_start_u8, int32_t sel_end_u8,
    int32_t has_marked, int32_t mark_start_u8, int32_t mark_end_u8,
    float caret_x, float caret_y, float caret_w, float caret_h
) {
    CalxImeWinState* st = find_ime_state(window_id, 1);
    if (!st) return;
    st->accepts_text = accepts_text ? 1 : 0;
    free(st->text_u16);
    st->text_u16 = NULL;
    st->text_len = 0;
    int32_t* map = NULL;
    int32_t u16_len = 0;
    if (text_utf8 && text_len > 0) {
        st->text_u16 = utf8_to_utf16_mapped(text_utf8, text_len, &u16_len, &map);
        st->text_len = u16_len;
    }
    st->sel_start = utf8_off_to_utf16_off(map, u16_len, sel_start_u8);
    st->sel_end = utf8_off_to_utf16_off(map, u16_len, sel_end_u8);
    if (st->sel_end < st->sel_start) { int32_t t = st->sel_start; st->sel_start = st->sel_end; st->sel_end = t; }
    // If this window is no longer accepting text, always clear stale marked text so AppKit won't swallow keys.
    if (!st->accepts_text) {
        st->has_marked = 0;
        st->mark_start = 0;
        st->mark_end = 0;
    } else if (has_marked >= 0) {
        st->has_marked = has_marked ? 1 : 0;
        st->mark_start = utf8_off_to_utf16_off(map, u16_len, mark_start_u8);
        st->mark_end = utf8_off_to_utf16_off(map, u16_len, mark_end_u8);
        if (st->mark_end < st->mark_start) { int32_t t = st->mark_start; st->mark_start = st->mark_end; st->mark_end = t; }
    }
    st->caret_x = caret_x;
    st->caret_y = caret_y;
    st->caret_w = caret_w > 1.0f ? caret_w : 2.0f;
    st->caret_h = caret_h > 1.0f ? caret_h : 18.0f;
    free(map);
}

static int32_t cb_ime_selected_range(void* ctx, GpxRange* out, int32_t* reversed) {
    CalxImeWinState* st = find_ime_state((int32_t)(uintptr_t)ctx, 0);
    if (!st || !out) return 0;
    out->start = st->sel_start;
    out->end = st->sel_end;
    if (reversed) *reversed = 0;
    return 1;
}

static int32_t cb_ime_marked_range(void* ctx, GpxRange* out) {
    CalxImeWinState* st = find_ime_state((int32_t)(uintptr_t)ctx, 0);
    if (!st || !st->has_marked || !out) return 0;
    out->start = st->mark_start;
    out->end = st->mark_end;
    return 1;
}

static int32_t cb_ime_text_for_range(void* ctx, GpxRange range, GpxRange* adjusted, uint16_t** text, int32_t* len) {
    CalxImeWinState* st = find_ime_state((int32_t)(uintptr_t)ctx, 0);
    if (!st || !text || !len) return 0;
    int32_t s = range.start < 0 ? 0 : (range.start > st->text_len ? st->text_len : range.start);
    int32_t e = range.end < s ? s : (range.end > st->text_len ? st->text_len : range.end);
    int32_t n = e - s;
    if (adjusted) { adjusted->start = s; adjusted->end = e; }
    uint16_t* copy = (uint16_t*)malloc((size_t)(n > 0 ? n : 1) * sizeof(uint16_t));
    if (!copy) return 0;
    if (n > 0 && st->text_u16) memcpy(copy, st->text_u16 + s, (size_t)n * sizeof(uint16_t));
    *text = copy;
    *len = n;
    return 1;
}

static int32_t cb_ime_bounds_for_range(void* ctx, GpxRange range, GpxRect* out) {
    (void)range;
    CalxImeWinState* st = find_ime_state((int32_t)(uintptr_t)ctx, 0);
    if (!st || !out) return 0;
    out->x = st->caret_x;
    out->y = st->caret_y;
    out->w = st->caret_w;
    out->h = st->caret_h;
    return 1;
}

static int32_t cb_ime_char_index_for_point(void* ctx, float x, float y) {
    (void)x; (void)y;
    CalxImeWinState* st = find_ime_state((int32_t)(uintptr_t)ctx, 0);
    if (!st) return -1;
    return st->sel_start;
}

static void cb_app_menu_action(int32_t tag) {
    CalxQueuedEvent q;
    memset(&q, 0, sizeof(q));
    q.window_id = 0;
    q.kind = 14;
    q.button = tag;
    push_queued_ev(&q);
}

static int32_t cb_menu_validate(int32_t tag) {
    (void)tag;
    return 1;
}

static void cb_ime_replace(void* ctx, int32_t has_range, GpxRange range, const uint16_t* text, int32_t len) {
    int32_t wid = (int32_t)(uintptr_t)ctx;
    CalxImeWinState* st = find_ime_state(wid, 0);
    int32_t rs_u8 = 0;
    int32_t re_u8 = 0;
    if (st) {
        if (has_range) {
            rs_u8 = utf16_offset_to_utf8_bytes(st->text_u16, st->text_len, range.start);
            re_u8 = utf16_offset_to_utf8_bytes(st->text_u16, st->text_len, range.end);
        }
        st->has_marked = 0; st->mark_start = 0; st->mark_end = 0;
    }
    CalxQueuedEvent q;
    memset(&q, 0, sizeof(q));
    q.window_id = wid;
    q.kind = 11;
    q.button = has_range ? 1 : 0;
    q.click_count = rs_u8;
    q.modifiers = (uint32_t)(re_u8 >= 0 ? re_u8 : 0);
    if (text && len > 0) q.text_len = utf16_to_utf8(text, len, q.text_utf8, 256);
    push_queued_ev(&q);
}

static void cb_ime_replace_and_mark(void* ctx, int32_t has_range, GpxRange range, const uint16_t* text, int32_t len, int32_t has_sel, GpxRange sel) {
    int32_t wid = (int32_t)(uintptr_t)ctx;
    CalxImeWinState* st = find_ime_state(wid, 1);
    int32_t rs_u8 = 0;
    int32_t re_u8 = 0;
    if (st) {
        if (has_range) {
            rs_u8 = utf16_offset_to_utf8_bytes(st->text_u16, st->text_len, range.start);
            re_u8 = utf16_offset_to_utf8_bytes(st->text_u16, st->text_len, range.end);
        }
        int32_t mbase = has_range ? range.start : (st->has_marked ? st->mark_start : st->sel_start);
        st->has_marked = len > 0 ? 1 : 0;
        st->mark_start = mbase;
        st->mark_end = mbase + (len > 0 ? len : 0);
    }
    int32_t ss_u8 = has_sel ? utf16_offset_to_utf8_bytes(text, len, sel.start) : 0;
    int32_t se_u8 = has_sel ? utf16_offset_to_utf8_bytes(text, len, sel.end) : 0;
    CalxQueuedEvent q;
    memset(&q, 0, sizeof(q));
    q.window_id = wid;
    q.kind = 12;
    q.button = has_range ? 1 : 0;
    q.click_count = rs_u8;
    q.modifiers = (uint32_t)(re_u8 >= 0 ? re_u8 : 0);
    q.key_code = has_sel ? 1 : 0;
    q.x = (float)ss_u8;
    q.y = (float)se_u8;
    if (text && len > 0) q.text_len = utf16_to_utf8(text, len, q.text_utf8, 256);
    push_queued_ev(&q);
}

static void cb_ime_unmark(void* ctx) {
    int32_t wid = (int32_t)(uintptr_t)ctx;
    CalxImeWinState* st = find_ime_state(wid, 0);
    if (st) { st->has_marked = 0; st->mark_start = 0; st->mark_end = 0; }
    CalxQueuedEvent q;
    memset(&q, 0, sizeof(q));
    q.window_id = wid;
    q.kind = 13;
    push_queued_ev(&q);
}

void gpx_calx_app_init(int32_t activation_policy, int32_t no_activate) {
    if (!g_app_inited) {
        GpxCallbacks cbs;
        memset(&cbs, 0, sizeof(cbs));
        cbs.app_menu_action = cb_app_menu_action;
        cbs.menu_validate = cb_menu_validate;
        cbs.win_event = cb_win_event;
        cbs.win_frame = cb_win_frame;
        cbs.win_resize = cb_win_resize;
        cbs.win_should_close = cb_win_should_close;
        cbs.win_closed = cb_win_closed;
        cbs.ax_action = cb_ax_action;
        cbs.ime_accepts = cb_ime_accepts;
        cbs.ime_selected_range = cb_ime_selected_range;
        cbs.ime_marked_range = cb_ime_marked_range;
        cbs.ime_text_for_range = cb_ime_text_for_range;
        cbs.ime_replace = cb_ime_replace;
        cbs.ime_replace_and_mark = cb_ime_replace_and_mark;
        cbs.ime_unmark = cb_ime_unmark;
        cbs.ime_bounds_for_range = cb_ime_bounds_for_range;
        cbs.ime_char_index_for_point = cb_ime_char_index_for_point;
        gpx_set_callbacks(&cbs);
        gpx_app_set_no_activate(no_activate);
        gpx_app_init(activation_policy);
        g_app_inited = 1;
    } else {
        gpx_app_set_no_activate(no_activate);
    }
}

int32_t gpx_calx_app_pump(double seconds) { return gpx_app_pump(seconds); }

void* gpx_calx_window_create(void* gpu, int32_t window_id, float w, float h, const uint8_t* title_utf8, int32_t title_len, int32_t background_mode, int32_t renderer_kind) {
    GpxWindowOptions opts;
    memset(&opts, 0, sizeof(opts));
    opts.x = 120.0f;
    opts.y = 120.0f;
    opts.w = w;
    opts.h = h;
    opts.has_bounds = 1;
    opts.min_w = 160.0f;
    opts.min_h = 120.0f;
    opts.focus = background_mode ? 0 : 1;
    opts.show = 1;
    opts.resizable = 1;
    opts.movable = 1;
    opts.kind = 0;
    opts.bg[0] = 0.09f; opts.bg[1] = 0.10f; opts.bg[2] = 0.13f; opts.bg[3] = 1.0f;
    opts.renderer = renderer_kind;
    opts.background = background_mode;
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(title_utf8, title_len, &u16_len);
    void* win = gpx_window_create(gpu, (void*)(uintptr_t)window_id, &opts, u16, u16_len);
    free(u16);
    return win;
}

void gpx_calx_window_close(void* win) { if (win) gpx_window_close(win); }
void gpx_calx_window_destroy(void* win) { if (win) gpx_window_destroy(win); }
void gpx_calx_window_destroy_with_id(void* win, int32_t window_id) {
    release_ime_state(window_id);
    if (win) gpx_window_destroy(win);
}

void gpx_calx_window_info(void* win, float* out_whs3) {
    if (!win || !out_whs3) return;
    GpxWindowInfo info;
    memset(&info, 0, sizeof(info));
    gpx_window_info(win, &info);
    out_whs3[0] = info.width;
    out_whs3[1] = info.height;
    out_whs3[2] = info.scale > 0.0f ? info.scale : 1.0f;
}

int32_t gpx_calx_window_capture(void* win, uint8_t* out_rgba, int32_t cap_bytes, int32_t* out_wh2) {
    int32_t w = 0, h = 0;
    int32_t ok = gpx_window_capture(win, out_rgba, cap_bytes, &w, &h);
    if (out_wh2) { out_wh2[0] = w; out_wh2[1] = h; }
    return ok;
}

void gpx_calx_window_post_mouse(void* win, int32_t ev_type, int32_t button, float x, float y, uint32_t mods, int32_t click_count) {
    if (win) gpx_window_post_mouse(win, ev_type, button, x, y, mods, click_count);
}

void gpx_calx_window_post_scroll(void* win, float x, float y, float dx, float dy, uint32_t mods) {
    if (win) gpx_window_post_scroll(win, x, y, dx, dy, 1, GPX_PHASE_MOVED, mods);
}

void gpx_calx_window_post_key(void* win, int32_t down, uint16_t key_code, uint32_t mods, const uint8_t* chars_utf8, int32_t chars_len) {
    if (!win) return;
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(chars_utf8, chars_len, &u16_len);
    gpx_window_post_key(win, down, key_code, mods, 0, u16, u16_len, u16, u16_len);
    free(u16);
}

int32_t gpx_calx_poll_event_for_window(
    int32_t target_window_id,
    int32_t* out_i6,   // [kind, button, modifiers, key_code, window_id, click_count]
    float* out_f4,     // [x, y, dx, dy]
    uint8_t* out_text,
    int32_t text_cap,
    uint8_t* out_unmod,
    int32_t unmod_cap,
    int32_t* out_unmod_len
) {
    if (g_ev_head == g_ev_tail) return 0;
    int32_t idx = g_ev_head;
    int32_t found = -1;
    while (idx != g_ev_tail) {
        int32_t wid = g_ev_queue[idx].window_id;
        if (target_window_id == 0 || wid == 0 || wid == target_window_id) {
            found = idx;
            break;
        }
        idx = (idx + 1) % CALX_EV_CAP;
    }
    if (found < 0) return 0;
    CalxQueuedEvent ev = g_ev_queue[found];
    if (found == g_ev_head) {
        g_ev_head = (g_ev_head + 1) % CALX_EV_CAP;
    } else {
        int32_t cur = found;
        while (1) {
            int32_t next = (cur + 1) % CALX_EV_CAP;
            if (next == g_ev_tail) {
                g_ev_tail = cur;
                break;
            }
            g_ev_queue[cur] = g_ev_queue[next];
            cur = next;
        }
    }
    if (out_i6) {
        out_i6[0] = ev.kind;
        out_i6[1] = ev.button;
        out_i6[2] = (int32_t)ev.modifiers;
        out_i6[3] = (int32_t)ev.key_code;
        out_i6[4] = ev.window_id;
        out_i6[5] = ev.click_count;
    }
    if (out_f4) {
        out_f4[0] = ev.x;
        out_f4[1] = ev.y;
        out_f4[2] = ev.dx;
        out_f4[3] = ev.dy;
    }
    int32_t n = ev.text_len < text_cap ? ev.text_len : text_cap;
    if (out_text && n > 0) memcpy(out_text, ev.text_utf8, (size_t)n);
    int32_t un = ev.unmod_len < unmod_cap ? ev.unmod_len : unmod_cap;
    if (out_unmod && un > 0) memcpy(out_unmod, ev.unmod_utf8, (size_t)un);
    if (out_unmod_len) *out_unmod_len = un;
    return n + 1;
}

int32_t gpx_calx_poll_event(
    int32_t* out_i6,
    float* out_f4,
    uint8_t* out_text,
    int32_t text_cap,
    uint8_t* out_unmod,
    int32_t unmod_cap,
    int32_t* out_unmod_len
) {
    return gpx_calx_poll_event_for_window(0, out_i6, out_f4, out_text, text_cap, out_unmod, unmod_cap, out_unmod_len);
}

// ---------------------------------------------------------------- Live NSAccessibility & IME Bridge
typedef struct {
    GpxAxNode* nodes;
    int32_t count, cap;
    uint16_t* strs;
    int32_t str_len, str_cap;
} CalxAxBuilder;

static void ax_push_str(CalxAxBuilder* b, const uint8_t* utf8, int32_t len, int32_t* out_off, int32_t* out_len) {
    if (!utf8 || len <= 0) { *out_off = 0; *out_len = -1; return; }
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(utf8, len, &u16_len);
    if (!u16 || u16_len <= 0) { free(u16); *out_off = 0; *out_len = -1; return; }
    if (b->str_len + u16_len > b->str_cap) {
        int32_t nc = b->str_cap ? b->str_cap * 2 : 512;
        while (nc < b->str_len + u16_len) nc *= 2;
        b->strs = (uint16_t*)realloc(b->strs, (size_t)nc * sizeof(uint16_t));
        b->str_cap = nc;
    }
    *out_off = b->str_len;
    *out_len = u16_len;
    memcpy(b->strs + b->str_len, u16, (size_t)u16_len * sizeof(uint16_t));
    b->str_len += u16_len;
    free(u16);
}

void* gpx_calx_ax_builder_create(void) {
    CalxAxBuilder* b = (CalxAxBuilder*)calloc(1, sizeof(CalxAxBuilder));
    return b;
}

void gpx_calx_ax_builder_add_ex(
    void* bp, int32_t parent, int32_t flags, int32_t secure_len,
    float x, float y, float w, float h,
    double num_val, double num_min, double num_max,
    int32_t level, int32_t pos_in_set, int32_t set_size,
    int32_t row_index, int32_t col_index, int32_t row_count, int32_t col_count,
    const uint8_t* id_s, int32_t id_len,
    const uint8_t* role_s, int32_t role_len,
    const uint8_t* label_s, int32_t label_len,
    const uint8_t* help_s, int32_t help_len,
    const uint8_t* val_s, int32_t val_len,
    const uint8_t* ph_s, int32_t ph_len,
    const uint8_t* shortcut_s, int32_t shortcut_len
) {
    CalxAxBuilder* b = (CalxAxBuilder*)bp;
    if (!b) return;
    if (b->count == b->cap) {
        int32_t nc = b->cap ? b->cap * 2 : 32;
        b->nodes = (GpxAxNode*)realloc(b->nodes, (size_t)nc * sizeof(GpxAxNode));
        b->cap = nc;
    }
    GpxAxNode n;
    memset(&n, 0, sizeof(n));
    n.parent = parent;
    n.flags = flags;
    n.secure_len = secure_len;
    n.x = x; n.y = y; n.w = w; n.h = h;
    n.value = num_val; n.min = num_min; n.max = num_max;
    for (int i = 0; i < GPX_AX_STR_COUNT; i++) { n.str_off[i] = 0; n.str_len[i] = -1; }
    ax_push_str(b, id_s, id_len, &n.str_off[0], &n.str_len[0]);
    ax_push_str(b, role_s, role_len, &n.str_off[1], &n.str_len[1]);
    ax_push_str(b, label_s, label_len, &n.str_off[3], &n.str_len[3]);
    ax_push_str(b, help_s, help_len, &n.str_off[4], &n.str_len[4]);
    ax_push_str(b, val_s, val_len, &n.str_off[5], &n.str_len[5]);
    ax_push_str(b, ph_s, ph_len, &n.str_off[7], &n.str_len[7]);
    ax_push_str(b, shortcut_s, shortcut_len, &n.str_off[8], &n.str_len[8]);
    n.level = level;
    n.pos_in_set = pos_in_set;
    n.set_size = set_size;
    n.row_index = row_index;
    n.col_index = col_index;
    n.row_count = row_count;
    n.col_count = col_count;
    n.cmd_mods = -1;
    b->nodes[b->count++] = n;
}

void gpx_calx_ax_builder_add(
    void* bp, int32_t parent, int32_t flags, float x, float y, float w, float h,
    const uint8_t* id_s, int32_t id_len,
    const uint8_t* role_s, int32_t role_len,
    const uint8_t* label_s, int32_t label_len,
    const uint8_t* val_s, int32_t val_len,
    const uint8_t* ph_s, int32_t ph_len
) {
    gpx_calx_ax_builder_add_ex(
        bp, parent, flags, 0, x, y, w, h,
        0.0, 0.0, 0.0,
        -1, -1, -1, -1, -1, -1, -1,
        id_s, id_len, role_s, role_len, label_s, label_len,
        NULL, 0, val_s, val_len, ph_s, ph_len, NULL, 0
    );
}

void gpx_calx_ax_builder_commit(void* bp, void* win, int32_t focused) {
    CalxAxBuilder* b = (CalxAxBuilder*)bp;
    if (!b || !win) return;
    gpx_window_ax_update(win, b->nodes, b->count, b->strs, focused);
}

void gpx_calx_ax_builder_destroy(void* bp) {
    CalxAxBuilder* b = (CalxAxBuilder*)bp;
    if (!b) return;
    free(b->nodes);
    free(b->strs);
    free(b);
}

int32_t gpx_calx_window_ax_dump(void* win, uint8_t* out_utf8, int32_t cap) {
    if (!win || !out_utf8 || cap <= 0) return 0;
    uint16_t u16[4096];
    int32_t n16 = gpx_window_ax_dump(win, u16, 4096);
    if (n16 <= 0) return 0;
    return utf16_to_utf8(u16, n16, out_utf8, cap);
}

int32_t gpx_calx_window_ax_perform(void* win, const uint8_t* label_utf8, int32_t label_len, int32_t action) {
    if (!win || !label_utf8 || label_len <= 0) return -2;
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(label_utf8, label_len, &u16_len);
    int32_t r = gpx_window_ax_perform(win, u16, u16_len, action);
    free(u16);
    return r;
}

void gpx_calx_window_set_ime_enabled(void* win, int32_t enabled) {
    if (win) gpx_window_set_ime_enabled(win, enabled);
}

void gpx_calx_window_ime_insert_utf8(void* win, const uint8_t* text, int32_t len) {
    if (!win) return;
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(text, len, &u16_len);
    GpxRange empty = { 0, 0 };
    gpx_window_ime_insert_text(win, u16, u16_len, 0, empty);
    free(u16);
}

void gpx_calx_window_ime_insert_range_utf8(void* win, int32_t start_u16, int32_t end_u16, const uint8_t* text, int32_t len) {
    if (!win) return;
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(text, len, &u16_len);
    GpxRange rep = { start_u16, end_u16 };
    gpx_window_ime_insert_text(win, u16, u16_len, 1, rep);
    free(u16);
}

void gpx_calx_window_ime_mark_utf8(void* win, const uint8_t* text, int32_t len) {
    if (!win) return;
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(text, len, &u16_len);
    GpxRange sel = { u16_len, u16_len };
    GpxRange empty = { 0, 0 };
    gpx_window_ime_set_marked_text(win, u16, u16_len, sel, 0, empty);
    free(u16);
}

void gpx_calx_window_ime_unmark(void* win) {
    if (win) gpx_window_ime_unmark(win);
}

int32_t gpx_calx_window_ime_first_rect(void* win, int32_t start, int32_t end, float* out_xywh4) {
    if (!win || !out_xywh4) return 0;
    GpxRange r = { start, end };
    GpxRect rect = { 0, 0, 0, 0 };
    int32_t ok = gpx_window_ime_first_rect(win, r, &rect);
    out_xywh4[0] = rect.x;
    out_xywh4[1] = rect.y;
    out_xywh4[2] = rect.w;
    out_xywh4[3] = rect.h;
    return ok;
}

// ---------------------------------------------------------------- Native Menus, Alerts, File Prompts
void gpx_calx_menu_begin(void) {
    g_menu_shortcut_count = 0;
    gpx_menu_begin();
}

void gpx_calx_menu_add_menu_utf8(const uint8_t* title, int32_t len) {
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(title, len, &u16_len);
    gpx_menu_add_menu(u16, u16_len);
    free(u16);
}

void gpx_calx_menu_add_item_utf8(
    const uint8_t* title, int32_t len,
    const uint8_t* key, int32_t key_len,
    uint32_t keymods, int32_t tag, int32_t os_action
) {
    if (key && key_len == 1 && key[0] < 128 && keymods != 0 && g_menu_shortcut_count < CALX_MAX_MENU_SHORTCUTS) {
        uint8_t ch = key[0];
        if (ch >= 'A' && ch <= 'Z') ch = (uint8_t)(ch - 'A' + 'a');
        g_menu_shortcuts[g_menu_shortcut_count++] = (CalxMenuShortcut){ ch, keymods };
    }
    int32_t t16_len = 0, k16_len = 0;
    uint16_t* t16 = utf8_to_utf16(title, len, &t16_len);
    uint16_t* k16 = utf8_to_utf16(key, key_len, &k16_len);
    gpx_menu_add_item(t16, t16_len, k16, k16_len, keymods, tag, os_action);
    free(t16);
    free(k16);
}

void gpx_calx_menu_add_separator(void) { gpx_menu_add_separator(); }
void gpx_calx_menu_end(void) { gpx_menu_end(); }

int32_t gpx_calx_menu_describe_utf8(int32_t dock, uint8_t* out_utf8, int32_t cap) {
    if (!out_utf8 || cap <= 0) return 0;
    uint16_t u16[2048];
    int32_t n16 = gpx_menu_describe(dock, u16, 2048);
    if (n16 <= 0) return 0;
    return utf16_to_utf8(u16, n16, out_utf8, cap);
}

int32_t gpx_calx_menu_perform_utf8(const uint8_t* path, int32_t len) {
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(path, len, &u16_len);
    int32_t r = gpx_menu_perform(u16, u16_len);
    free(u16);
    return r;
}

int32_t gpx_calx_alert_describe_utf8(
    int32_t level,
    const uint8_t* msg, int32_t mlen,
    const uint8_t* detail, int32_t dlen,
    const uint8_t* ok_label, int32_t ok_len,
    const uint8_t* cancel_label, int32_t cancel_len,
    uint8_t* out_utf8, int32_t cap
) {
    int32_t m16_len = 0, d16_len = 0, o16_len = 0, c16_len = 0;
    uint16_t* m16 = utf8_to_utf16(msg, mlen, &m16_len);
    uint16_t* d16 = utf8_to_utf16(detail, dlen, &d16_len);
    uint16_t* o16 = utf8_to_utf16(ok_label, ok_len, &o16_len);
    uint16_t* c16 = utf8_to_utf16(cancel_label, cancel_len, &c16_len);
    int32_t bcount = 0;
    int32_t lens[2] = { 0, 0 };
    int32_t kinds[2] = { 0, 1 };
    uint16_t* joined = (uint16_t*)malloc((size_t)(o16_len + c16_len + 1) * sizeof(uint16_t));
    int32_t jpos = 0;
    if (o16 && o16_len > 0) {
        memcpy(joined + jpos, o16, (size_t)o16_len * sizeof(uint16_t));
        jpos += o16_len;
        lens[bcount] = o16_len;
        kinds[bcount] = 0;
        bcount++;
    }
    if (c16 && c16_len > 0) {
        memcpy(joined + jpos, c16, (size_t)c16_len * sizeof(uint16_t));
        jpos += c16_len;
        lens[bcount] = c16_len;
        kinds[bcount] = 1;
        bcount++;
    }
    void* alert = gpx_alert_create(level, m16, m16_len, d16, d16_len, joined, lens, kinds, bcount);
    uint16_t u16[1024];
    int32_t n16 = alert ? gpx_alert_describe(alert, u16, 1024) : 0;
    if (alert) gpx_alert_release(alert);
    free(joined); free(m16); free(d16); free(o16); free(c16);
    if (n16 <= 0 || !out_utf8 || cap <= 0) return 0;
    return utf16_to_utf8(u16, n16, out_utf8, cap);
}

int32_t gpx_calx_prompt_describe_utf8(
    int32_t files, int32_t dirs, int32_t multiple, int32_t save,
    const uint8_t* prompt, int32_t plen,
    const uint8_t* dir, int32_t dlen,
    const uint8_t* name, int32_t nlen,
    uint8_t* out_utf8, int32_t cap
) {
    GpxPathPrompt opts = { files, dirs, multiple, save };
    int32_t p16_len = 0, d16_len = 0, n16_len = 0;
    uint16_t* p16 = utf8_to_utf16(prompt, plen, &p16_len);
    uint16_t* d16 = utf8_to_utf16(dir, dlen, &d16_len);
    uint16_t* n16 = utf8_to_utf16(name, nlen, &n16_len);
    void* panel = gpx_prompt_create(&opts, p16, p16_len, d16, d16_len, n16, n16_len);
    uint16_t u16[1024];
    int32_t desc_len = panel ? gpx_prompt_describe(panel, u16, 1024) : 0;
    if (panel) gpx_prompt_release(panel);
    free(p16); free(d16); free(n16);
    if (desc_len <= 0 || !out_utf8 || cap <= 0) return 0;
    return utf16_to_utf8(u16, desc_len, out_utf8, cap);
}

// ---------------------------------------------------------------- Clipboard, Cursor, Native SVG, GPU, CoreText
void gpx_calx_clipboard_use_named_utf8(const uint8_t* name, int32_t len) {
    if (!name || len <= 0) {
        gpx_clipboard_use_named(NULL, 0);
        return;
    }
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(name, len, &u16_len);
    gpx_clipboard_use_named(u16, u16_len);
    free(u16);
}

void gpx_calx_clipboard_write_utf8(const uint8_t* text, int32_t len) {
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(text, len, &u16_len);
    gpx_clipboard_write(u16, u16_len);
    free(u16);
}

int32_t gpx_calx_clipboard_read_utf8(uint8_t* out_utf8, int32_t cap) {
    uint16_t* u16 = NULL;
    int32_t u16_len = 0;
    if (!gpx_clipboard_read(&u16, &u16_len) || !u16) return -1;
    int32_t n = utf16_to_utf8(u16, u16_len, out_utf8, cap);
    gpx_free(u16);
    return n;
}

void gpx_calx_cursor_set(int32_t style) { gpx_cursor_set(style); }

int32_t gpx_calx_cursor_describe_utf8(int32_t style, uint8_t* out_utf8, int32_t cap) {
    if (!out_utf8 || cap <= 0) return 0;
    return gpx_cursor_describe(style, (char*)out_utf8, cap);
}

int32_t gpx_calx_svg_rasterize(const uint8_t* data, int32_t len, int32_t w, int32_t h, uint8_t* out_rgba) {
    return gpx_svg_rasterize(data, len, w, h, out_rgba);
}

int32_t gpx_calx_abi_version(void) { return gpx_abi_version(); }
void* gpx_calx_gpu_create(void) { return gpx_gpu_create(); }
void gpx_calx_gpu_destroy(void* gpu) {
    if (gpu) {
        CFRelease((CFTypeRef)gpu);
    }
}

int32_t gpx_calx_gpu_device_name_utf8(void* gpu, uint8_t* out_utf8, int32_t cap) {
    uint16_t u16[128];
    int32_t len = gpx_gpu_device_name(gpu, u16, 128);
    if (len <= 0) return 0;
    return utf16_to_utf8(u16, len, out_utf8, cap);
}

int32_t gpx_calx_system_has_metal(void* gpu) {
    GpxSystemInfo info;
    memset(&info, 0, sizeof(info));
    gpx_system_info(gpu, &info);
    return info.has_metal;
}

int32_t gpx_calx_system_display_count(void* gpu) {
    GpxSystemInfo info;
    memset(&info, 0, sizeof(info));
    gpx_system_info(gpu, &info);
    return info.display_count;
}

int32_t gpx_calx_render_single_quad_offscreen(
    void* gpu, int32_t width, int32_t height,
    float clear_r, float clear_g, float clear_b, float clear_a,
    float qx, float qy, float qw, float qh,
    float qr, float qg, float qb, float qa,
    float radius, uint8_t* out_rgba, int32_t use_coregraphics
) {
    void* fb = gpx_calx_frame_create(width, height, clear_r, clear_g, clear_b, clear_a);
    if (!fb) return 0;
    gpx_calx_frame_add_quad(
        fb, 0u, 0u,
        qx, qy, qw, qh,
        0.0f, 0.0f, (float)width, (float)height,
        0u, 0.0f,
        qr, qg, qb, qa, 0.0f,
        qr, qg, qb, qa, 1.0f,
        0.0f, 0.0f, 0.0f, 0.0f,
        radius, radius, radius, radius,
        0.0f, 0.0f, 0.0f, 0.0f
    );
    int32_t ok = gpx_calx_frame_render_offscreen(gpu, fb, out_rgba, use_coregraphics, NULL);
    gpx_calx_frame_destroy(fb);
    return ok;
}

void* gpx_calx_text_create(void) { return gpx_text_create(); }
void gpx_calx_text_destroy(void* ts) { gpx_text_destroy(ts); }

int32_t gpx_calx_text_resolve(void* ts, const uint8_t* family_utf8, int32_t len, float weight, int32_t italic) {
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(family_utf8, len, &u16_len);
    int32_t fid = gpx_text_resolve_ex(ts, u16, u16_len, weight, italic, NULL, 0, NULL, 0);
    free(u16);
    return fid;
}

int32_t gpx_calx_text_glyph_for_char(void* ts, int32_t font_id, uint32_t code_point) {
    uint32_t g = 0;
    if (gpx_text_glyph_for_char(ts, font_id, code_point, &g)) {
        return (int32_t)g;
    }
    return -1;
}

float gpx_calx_text_advance(void* ts, int32_t font_id, uint32_t glyph_id, float size) {
    return gpx_text_advance(ts, font_id, glyph_id, size);
}

void gpx_calx_text_raster_bounds(void* ts, int32_t font_id, uint32_t glyph_id, float size, float scale, int32_t is_emoji, int32_t* out4) {
    GpxGlyphParams p = { font_id, glyph_id, size, scale, 0, 0, is_emoji ? 1 : 0 };
    GpxIntRect b = { 0, 0, 0, 0 };
    gpx_text_raster_bounds(ts, &p, &b);
    if (out4) { out4[0] = b.x; out4[1] = b.y; out4[2] = b.w; out4[3] = b.h; }
}

int32_t gpx_calx_text_rasterize(
    void* ts, int32_t font_id, uint32_t glyph_id, float size, float scale, int32_t is_emoji,
    int32_t bx, int32_t by, int32_t bw, int32_t bh,
    uint8_t* out_buf, int32_t out_len
) {
    GpxGlyphParams p = { font_id, glyph_id, size, scale, 0, 0, is_emoji ? 1 : 0 };
    GpxIntRect b = { bx, by, bw, bh };
    return gpx_text_rasterize(ts, &p, b, out_buf, out_len);
}

int32_t gpx_calx_text_layout_line_utf8(
    void* ts, int32_t font_id, const uint8_t* text_utf8, int32_t len, float size,
    uint32_t* out_glyphs, float* out_xs, float* out_ys, float* out_advances,
    int32_t* out_utf8_indices, int32_t* out_is_emoji, int32_t* out_font_ids,
    int32_t max_glyphs, float* out_metrics3
) {
    int32_t u16_len = 0;
    int32_t* u16_to_u8 = NULL;
    uint16_t* u16 = utf8_to_utf16_mapped(text_utf8, len, &u16_len, &u16_to_u8);
    if (!u16 || u16_len <= 0) {
        free(u16);
        free(u16_to_u8);
        if (out_metrics3) { out_metrics3[0] = 0.0f; out_metrics3[1] = 0.0f; out_metrics3[2] = 0.0f; }
        return 0;
    }
    GpxFontRun run = { u16_len, font_id };
    GpxLine* line = gpx_text_layout_line(ts, u16, u16_len, size, &run, 1);
    free(u16);
    if (!line) {
        free(u16_to_u8);
        if (out_metrics3) { out_metrics3[0] = 0.0f; out_metrics3[1] = 0.0f; out_metrics3[2] = 0.0f; }
        return 0;
    }
    if (out_metrics3) {
        out_metrics3[0] = line->width;
        out_metrics3[1] = line->ascent;
        out_metrics3[2] = line->descent;
    }
    int32_t count = line->glyph_count < max_glyphs ? line->glyph_count : max_glyphs;
    for (int32_t ri = 0; ri < line->run_count; ri++) {
        int32_t rfid = line->runs[ri].font;
        int32_t start = line->runs[ri].glyph_start;
        int32_t end = start + line->runs[ri].glyph_count;
        if (end > count) end = count;
        for (int32_t i = start; i < end; i++) {
            uint32_t gid = line->glyphs[i].glyph;
            int32_t u16_idx = line->glyphs[i].index;
            int32_t u8_idx = (u16_to_u8 && u16_idx >= 0 && u16_idx <= u16_len) ? u16_to_u8[u16_idx] : 0;
            if (out_glyphs) out_glyphs[i] = gid;
            if (out_xs) out_xs[i] = line->glyphs[i].x;
            if (out_ys) out_ys[i] = line->glyphs[i].y;
            if (out_advances) out_advances[i] = gpx_text_advance(ts, rfid, gid, size);
            if (out_utf8_indices) out_utf8_indices[i] = u8_idx;
            if (out_is_emoji) out_is_emoji[i] = line->glyphs[i].is_emoji;
            if (out_font_ids) out_font_ids[i] = rfid;
        }
    }
    free(u16_to_u8);
    gpx_text_line_free(line);
    return count;
}

float gpx_calx_text_measure_line_width(void* ts, int32_t font_id, const uint8_t* text_utf8, int32_t len, float size) {
    float m[3] = { 0.0f, 0.0f, 0.0f };
    (void)gpx_calx_text_layout_line_utf8(ts, font_id, text_utf8, len, size, NULL, NULL, NULL, NULL, NULL, NULL, NULL, 0, m);
    return m[0];
}

void gpx_calx_text_metrics(void* ts, int32_t font_id, float* out8) {
    GpxFontMetrics m;
    memset(&m, 0, sizeof(m));
    gpx_text_metrics(ts, font_id, &m);
    out8[0] = m.units_per_em;
    out8[1] = m.ascent;
    out8[2] = m.descent;
    out8[3] = m.line_gap;
    out8[4] = m.underline_position;
    out8[5] = m.underline_thickness;
    out8[6] = m.cap_height;
    out8[7] = m.x_height;
}

int32_t gpx_calx_app_appearance(void) { return gpx_app_appearance(); }
int32_t gpx_calx_thermal_state(void) { return gpx_thermal_state(); }
int32_t gpx_calx_low_power_mode(void) { return gpx_low_power_mode(); }
int32_t gpx_calx_auto_hide_scrollbars(void) { return gpx_auto_hide_scrollbars(); }
int32_t gpx_calx_cursor_describe(int32_t style, uint8_t* out, int32_t cap) { return gpx_cursor_describe(style, (char*)out, cap); }

int32_t gpx_calx_url_check(const uint8_t* url_utf8, int32_t len) {
    int32_t u16_len = 0;
    uint16_t* u16 = utf8_to_utf16(url_utf8, len, &u16_len);
    int32_t ok = gpx_url_check(u16, u16_len);
    free(u16);
    return ok;
}
