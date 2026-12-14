/* Non-macOS link-safety stub for gpx_platform_mac symbols so gpx_desktop and all examples
 * compile and link cleanly on Linux and Windows without macOS frameworks or libgpx_native.a. */
#include <stdint.h>
#include <stddef.h>

int32_t gpx_calx_abi_version(void) { return 0; }
uint8_t* gpx_calx_gpu_create(void) { return NULL; }
void gpx_calx_gpu_destroy(uint8_t* gpu) { (void)gpu; }
int32_t gpx_calx_gpu_device_name_utf8(uint8_t* gpu, uint8_t* out, int32_t cap) { (void)gpu; (void)out; (void)cap; return 0; }
int32_t gpx_calx_system_has_metal(uint8_t* gpu) { (void)gpu; return 0; }
int32_t gpx_calx_system_display_count(uint8_t* gpu) { (void)gpu; return 0; }
int32_t gpx_calx_gpu_atlas_ensure(uint8_t* gpu, int32_t kind, int32_t index, int32_t w, int32_t h) { (void)gpu; (void)kind; (void)index; (void)w; (void)h; return 0; }
void gpx_calx_gpu_atlas_upload(uint8_t* gpu, int32_t kind, int32_t index, int32_t x, int32_t y, int32_t w, int32_t h, const uint8_t* pixels, int32_t bytes_per_row) {
    (void)gpu; (void)kind; (void)index; (void)x; (void)y; (void)w; (void)h; (void)pixels; (void)bytes_per_row;
}
void gpx_calx_gpu_atlas_remove(uint8_t* gpu, int32_t kind, int32_t index) { (void)gpu; (void)kind; (void)index; }

uint8_t* gpx_calx_surface_host_create(uint8_t* gpu) { (void)gpu; return NULL; }
void gpx_calx_surface_host_destroy(uint8_t* host) { (void)host; }
void gpx_calx_surface_upload(uint8_t* host, uint64_t id, uint64_t gen, int32_t w, int32_t h, const uint8_t* rgba) {
    (void)host; (void)id; (void)gen; (void)w; (void)h; (void)rgba;
}

uint8_t* gpx_calx_frame_create(int32_t width, int32_t height, float cr, float cg, float cb, float ca) {
    (void)width; (void)height; (void)cr; (void)cg; (void)cb; (void)ca; return NULL;
}
void gpx_calx_frame_set_surface_host(uint8_t* fb, uint8_t* host) { (void)fb; (void)host; }
void gpx_calx_frame_destroy(uint8_t* fb) { (void)fb; }
void gpx_calx_frame_add_quad(
    uint8_t* fb, uint32_t order, uint32_t border_style,
    float bx, float by, float bw, float bh,
    float mx, float my, float mw, float mh,
    uint32_t bg_kind, float bg_angle,
    float c0r, float c0g, float c0b, float c0a, float stop0,
    float c1r, float c1g, float c1b, float c1a, float stop1,
    float bcr, float bcg, float bcb, float bca,
    float rtl, float rtr, float rbr, float rbl,
    float bt, float br, float bb, float bl) {
    (void)fb; (void)order; (void)border_style; (void)bx; (void)by; (void)bw; (void)bh;
    (void)mx; (void)my; (void)mw; (void)mh; (void)bg_kind; (void)bg_angle;
    (void)c0r; (void)c0g; (void)c0b; (void)c0a; (void)stop0;
    (void)c1r; (void)c1g; (void)c1b; (void)c1a; (void)stop1;
    (void)bcr; (void)bcg; (void)bcb; (void)bca;
    (void)rtl; (void)rtr; (void)rbr; (void)rbl; (void)bt; (void)br; (void)bb; (void)bl;
}
void gpx_calx_frame_add_shadow(
    uint8_t* fb, uint32_t order, float blur,
    float bx, float by, float bw, float bh,
    float rtl, float rtr, float rbr, float rbl,
    float mx, float my, float mw, float mh,
    float cr, float cg, float cb, float ca) {
    (void)fb; (void)order; (void)blur; (void)bx; (void)by; (void)bw; (void)bh;
    (void)rtl; (void)rtr; (void)rbr; (void)rbl; (void)mx; (void)my; (void)mw; (void)mh;
    (void)cr; (void)cg; (void)cb; (void)ca;
}
void gpx_calx_frame_add_inset_shadow(
    uint8_t* fb, uint32_t order, float blur,
    float bx, float by, float bw, float bh,
    float rtl, float rtr, float rbr, float rbl,
    float mx, float my, float mw, float mh,
    float cr, float cg, float cb, float ca,
    float hx, float hy, float hw, float hh,
    float htl, float htr, float hbr, float hbl) {
    (void)fb; (void)order; (void)blur; (void)bx; (void)by; (void)bw; (void)bh;
    (void)rtl; (void)rtr; (void)rbr; (void)rbl; (void)mx; (void)my; (void)mw; (void)mh;
    (void)cr; (void)cg; (void)cb; (void)ca;
    (void)hx; (void)hy; (void)hw; (void)hh; (void)htl; (void)htr; (void)hbr; (void)hbl;
}
void gpx_calx_frame_add_underline(
    uint8_t* fb, uint32_t order, uint32_t wavy,
    float bx, float by, float bw, float bh,
    float mx, float my, float mw, float mh,
    float cr, float cg, float cb, float ca,
    float thickness) {
    (void)fb; (void)order; (void)wavy; (void)bx; (void)by; (void)bw; (void)bh;
    (void)mx; (void)my; (void)mw; (void)mh; (void)cr; (void)cg; (void)cb; (void)ca; (void)thickness;
}
void gpx_calx_frame_add_mono(
    uint8_t* fb, uint32_t order,
    float bx, float by, float bw, float bh,
    float mx, float my, float mw, float mh,
    float cr, float cg, float cb, float ca,
    uint32_t tex_index, uint32_t tile_id, int32_t tx, int32_t ty, int32_t tw, int32_t th) {
    (void)fb; (void)order; (void)bx; (void)by; (void)bw; (void)bh;
    (void)mx; (void)my; (void)mw; (void)mh; (void)cr; (void)cg; (void)cb; (void)ca;
    (void)tex_index; (void)tile_id; (void)tx; (void)ty; (void)tw; (void)th;
}
void gpx_calx_frame_add_poly(
    uint8_t* fb, uint32_t order, uint32_t grayscale, float opacity,
    float bx, float by, float bw, float bh,
    float mx, float my, float mw, float mh,
    float rtl, float rtr, float rbr, float rbl,
    uint32_t tex_index, uint32_t tile_id, int32_t tx, int32_t ty, int32_t tw, int32_t th) {
    (void)fb; (void)order; (void)grayscale; (void)opacity; (void)bx; (void)by; (void)bw; (void)bh;
    (void)mx; (void)my; (void)mw; (void)mh; (void)rtl; (void)rtr; (void)rbr; (void)rbl;
    (void)tex_index; (void)tile_id; (void)tx; (void)ty; (void)tw; (void)th;
}
void gpx_calx_frame_add_surface(
    uint8_t* fb, uint32_t order, float opacity,
    float bx, float by, float bw, float bh,
    float mx, float my, float mw, float mh,
    float rtl, float rtr, float rbr, float rbl,
    uint64_t surface_id, uint64_t generation) {
    (void)fb; (void)order; (void)opacity; (void)bx; (void)by; (void)bw; (void)bh;
    (void)mx; (void)my; (void)mw; (void)mh; (void)rtl; (void)rtr; (void)rbr; (void)rbl;
    (void)surface_id; (void)generation;
}
void gpx_calx_frame_add_path(
    uint8_t* fb, uint32_t order,
    float bx, float by, float bw, float bh,
    float mx, float my, float mw, float mh,
    uint32_t bg_kind, float bg_angle,
    float c0r, float c0g, float c0b, float c0a, float stop0,
    float c1r, float c1g, float c1b, float c1a, float stop1,
    const float* xy_st_quads, int32_t vertex_count) {
    (void)fb; (void)order; (void)bx; (void)by; (void)bw; (void)bh;
    (void)mx; (void)my; (void)mw; (void)mh; (void)bg_kind; (void)bg_angle;
    (void)c0r; (void)c0g; (void)c0b; (void)c0a; (void)stop0;
    (void)c1r; (void)c1g; (void)c1b; (void)c1a; (void)stop1;
    (void)xy_st_quads; (void)vertex_count;
}
int32_t gpx_calx_frame_render_offscreen(uint8_t* gpu, uint8_t* fb, uint8_t* out_rgba, int32_t use_cg, double* out_cpu_ms) {
    (void)gpu; (void)fb; (void)out_rgba; (void)use_cg;
    if (out_cpu_ms) *out_cpu_ms = 0.0;
    return 0;
}
int32_t gpx_calx_window_draw_frame(uint8_t* win, uint8_t* fb) { (void)win; (void)fb; return 0; }
int32_t gpx_calx_render_single_quad_offscreen(
    uint8_t* gpu, int32_t width, int32_t height,
    float clear_r, float clear_g, float clear_b, float clear_a,
    float qx, float qy, float qw, float qh,
    float qr, float qg, float qb, float qa,
    float radius, uint8_t* out_rgba, int32_t use_coregraphics) {
    (void)gpu; (void)width; (void)height; (void)clear_r; (void)clear_g; (void)clear_b; (void)clear_a;
    (void)qx; (void)qy; (void)qw; (void)qh; (void)qr; (void)qg; (void)qb; (void)qa;
    (void)radius; (void)out_rgba; (void)use_coregraphics;
    return 0;
}

void gpx_calx_app_init(int32_t activation_policy, int32_t no_activate) { (void)activation_policy; (void)no_activate; }
int32_t gpx_calx_app_pump(double seconds) { (void)seconds; return 0; }
int32_t gpx_calx_next_window_id(void) { return 0; }
uint8_t* gpx_calx_window_create(uint8_t* gpu, int32_t window_id, float w, float h, const uint8_t* title, int32_t title_len, int32_t background_mode, int32_t renderer_kind) {
    (void)gpu; (void)window_id; (void)w; (void)h; (void)title; (void)title_len; (void)background_mode; (void)renderer_kind;
    return NULL;
}
void gpx_calx_window_close(uint8_t* win) { (void)win; }
void gpx_calx_window_destroy_with_id(uint8_t* win, int32_t window_id) { (void)win; (void)window_id; }
void gpx_calx_window_info(uint8_t* win, float* out_whs3) {
    (void)win;
    if (out_whs3) { out_whs3[0] = 0.0f; out_whs3[1] = 0.0f; out_whs3[2] = 1.0f; }
}
int32_t gpx_calx_window_capture(uint8_t* win, uint8_t* out_rgba, int32_t cap_bytes, int32_t* out_wh2) {
    (void)win; (void)out_rgba; (void)cap_bytes; (void)out_wh2; return 0;
}
void gpx_calx_window_post_mouse(uint8_t* win, int32_t ev_type, int32_t button, float x, float y, uint32_t mods, int32_t click_count) {
    (void)win; (void)ev_type; (void)button; (void)x; (void)y; (void)mods; (void)click_count;
}
void gpx_calx_window_post_scroll(uint8_t* win, float x, float y, float dx, float dy, uint32_t mods) {
    (void)win; (void)x; (void)y; (void)dx; (void)dy; (void)mods;
}
void gpx_calx_window_post_key(uint8_t* win, int32_t down, uint16_t key_code, uint32_t mods, const uint8_t* chars, int32_t chars_len) {
    (void)win; (void)down; (void)key_code; (void)mods; (void)chars; (void)chars_len;
}
int32_t gpx_calx_poll_event_for_window(int32_t target_window_id, int32_t* out_i6, float* out_f4, uint8_t* out_text, int32_t text_cap, uint8_t* out_unmod, int32_t unmod_cap, int32_t* out_unmod_len) {
    (void)target_window_id; (void)out_i6; (void)out_f4; (void)out_text; (void)text_cap; (void)out_unmod; (void)unmod_cap;
    if (out_unmod_len) *out_unmod_len = 0;
    return 0;
}

uint8_t* gpx_calx_ax_builder_create(void) { return NULL; }
void gpx_calx_ax_builder_add_ex(
    uint8_t* bp, int32_t parent, int32_t flags, int32_t secure_len,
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
    const uint8_t* shortcut_s, int32_t shortcut_len) {
    (void)bp; (void)parent; (void)flags; (void)secure_len; (void)x; (void)y; (void)w; (void)h;
    (void)num_val; (void)num_min; (void)num_max; (void)level; (void)pos_in_set; (void)set_size;
    (void)row_index; (void)col_index; (void)row_count; (void)col_count;
    (void)id_s; (void)id_len; (void)role_s; (void)role_len; (void)label_s; (void)label_len;
    (void)help_s; (void)help_len; (void)val_s; (void)val_len; (void)ph_s; (void)ph_len;
    (void)shortcut_s; (void)shortcut_len;
}
void gpx_calx_ax_builder_commit(uint8_t* bp, uint8_t* win, int32_t focused) { (void)bp; (void)win; (void)focused; }
void gpx_calx_ax_builder_destroy(uint8_t* bp) { (void)bp; }
int32_t gpx_calx_window_ax_dump(uint8_t* win, uint8_t* out_utf8, int32_t cap) { (void)win; (void)out_utf8; (void)cap; return 0; }
int32_t gpx_calx_window_ax_perform(uint8_t* win, const uint8_t* label_utf8, int32_t label_len, int32_t action) {
    (void)win; (void)label_utf8; (void)label_len; (void)action; return 0;
}
void gpx_calx_window_set_ime_enabled(uint8_t* win, int32_t enabled) { (void)win; (void)enabled; }
void gpx_calx_window_sync_ime_state(
    int32_t window_id, int32_t accepts_text,
    const uint8_t* text_utf8, int32_t text_len,
    int32_t sel_start_u8, int32_t sel_end_u8,
    int32_t has_marked, int32_t mark_start_u8, int32_t mark_end_u8,
    float caret_x, float caret_y, float caret_w, float caret_h) {
    (void)window_id; (void)accepts_text; (void)text_utf8; (void)text_len;
    (void)sel_start_u8; (void)sel_end_u8; (void)has_marked; (void)mark_start_u8; (void)mark_end_u8;
    (void)caret_x; (void)caret_y; (void)caret_w; (void)caret_h;
}
void gpx_calx_window_ime_insert_utf8(uint8_t* win, const uint8_t* text, int32_t len) { (void)win; (void)text; (void)len; }
void gpx_calx_window_ime_insert_range_utf8(uint8_t* win, int32_t start_u16, int32_t end_u16, const uint8_t* text, int32_t len) {
    (void)win; (void)start_u16; (void)end_u16; (void)text; (void)len;
}
void gpx_calx_window_ime_mark_utf8(uint8_t* win, const uint8_t* text, int32_t len) { (void)win; (void)text; (void)len; }
void gpx_calx_window_ime_unmark(uint8_t* win) { (void)win; }
int32_t gpx_calx_window_ime_first_rect(uint8_t* win, int32_t start, int32_t end, float* out_xywh4) {
    (void)win; (void)start; (void)end;
    if (out_xywh4) { out_xywh4[0] = 0.0f; out_xywh4[1] = 0.0f; out_xywh4[2] = 0.0f; out_xywh4[3] = 0.0f; }
    return 0;
}

void gpx_calx_menu_begin(void) {}
void gpx_calx_menu_add_menu_utf8(const uint8_t* title, int32_t len) { (void)title; (void)len; }
void gpx_calx_menu_add_item_utf8(const uint8_t* title, int32_t len, const uint8_t* key, int32_t key_len, uint32_t keymods, int32_t tag, int32_t os_action) {
    (void)title; (void)len; (void)key; (void)key_len; (void)keymods; (void)tag; (void)os_action;
}
void gpx_calx_menu_add_separator(void) {}
void gpx_calx_menu_end(void) {}
int32_t gpx_calx_menu_describe_utf8(int32_t dock, uint8_t* out_utf8, int32_t cap) { (void)dock; (void)out_utf8; (void)cap; return 0; }
int32_t gpx_calx_menu_perform_utf8(const uint8_t* path, int32_t len) { (void)path; (void)len; return 0; }
int32_t gpx_calx_alert_describe_utf8(
    int32_t level, const uint8_t* msg, int32_t mlen, const uint8_t* detail, int32_t dlen,
    const uint8_t* ok_label, int32_t ok_len, const uint8_t* cancel_label, int32_t cancel_len,
    uint8_t* out_utf8, int32_t cap) {
    (void)level; (void)msg; (void)mlen; (void)detail; (void)dlen;
    (void)ok_label; (void)ok_len; (void)cancel_label; (void)cancel_len; (void)out_utf8; (void)cap;
    return 0;
}
int32_t gpx_calx_prompt_describe_utf8(
    int32_t files, int32_t dirs, int32_t multiple, int32_t save,
    const uint8_t* prompt, int32_t plen, const uint8_t* dir, int32_t dlen,
    const uint8_t* name, int32_t nlen, uint8_t* out_utf8, int32_t cap) {
    (void)files; (void)dirs; (void)multiple; (void)save; (void)prompt; (void)plen;
    (void)dir; (void)dlen; (void)name; (void)nlen; (void)out_utf8; (void)cap;
    return 0;
}

void gpx_calx_clipboard_use_named_utf8(const uint8_t* name, int32_t len) { (void)name; (void)len; }
void gpx_calx_clipboard_write_utf8(const uint8_t* text, int32_t len) { (void)text; (void)len; }
int32_t gpx_calx_clipboard_read_utf8(uint8_t* out_utf8, int32_t cap) { (void)out_utf8; (void)cap; return -1; }
void gpx_calx_cursor_set(int32_t style) { (void)style; }
int32_t gpx_calx_cursor_describe_utf8(int32_t style, uint8_t* out_utf8, int32_t cap) { (void)style; (void)out_utf8; (void)cap; return 0; }
int32_t gpx_calx_svg_rasterize(const uint8_t* data, int32_t len, int32_t w, int32_t h, uint8_t* out_rgba) {
    (void)data; (void)len; (void)w; (void)h; (void)out_rgba; return 0;
}

uint8_t* gpx_calx_text_create(void) { return NULL; }
void gpx_calx_text_destroy(uint8_t* ts) { (void)ts; }
int32_t gpx_calx_text_resolve(uint8_t* ts, const uint8_t* family, int32_t len, float weight, int32_t italic) {
    (void)ts; (void)family; (void)len; (void)weight; (void)italic; return 0;
}
int32_t gpx_calx_text_glyph_for_char(uint8_t* ts, int32_t font_id, uint32_t code_point) {
    (void)ts; (void)font_id; (void)code_point; return -1;
}
float gpx_calx_text_advance(uint8_t* ts, int32_t font_id, uint32_t glyph_id, float size) {
    (void)ts; (void)font_id; (void)glyph_id; return size * 0.6f;
}
void gpx_calx_text_raster_bounds(uint8_t* ts, int32_t font_id, uint32_t glyph_id, float size, float scale, int32_t is_emoji, int32_t* out4) {
    (void)ts; (void)font_id; (void)glyph_id; (void)size; (void)scale; (void)is_emoji;
    if (out4) { out4[0] = 0; out4[1] = 0; out4[2] = 0; out4[3] = 0; }
}
int32_t gpx_calx_text_rasterize(uint8_t* ts, int32_t font_id, uint32_t glyph_id, float size, float scale, int32_t is_emoji, int32_t bx, int32_t by, int32_t bw, int32_t bh, uint8_t* out_buf, int32_t out_len) {
    (void)ts; (void)font_id; (void)glyph_id; (void)size; (void)scale; (void)is_emoji;
    (void)bx; (void)by; (void)bw; (void)bh; (void)out_buf; (void)out_len; return 0;
}
int32_t gpx_calx_text_layout_line_utf8(
    uint8_t* ts, int32_t font_id, const uint8_t* text, int32_t len, float size,
    uint32_t* out_glyphs, float* out_xs, float* out_ys, float* out_advances,
    int32_t* out_utf8_indices, int32_t* out_is_emoji, int32_t* out_font_ids,
    int32_t max_glyphs, float* out_metrics3) {
    (void)ts; (void)font_id; (void)text; (void)len; (void)size;
    (void)out_glyphs; (void)out_xs; (void)out_ys; (void)out_advances;
    (void)out_utf8_indices; (void)out_is_emoji; (void)out_font_ids; (void)max_glyphs;
    if (out_metrics3) { out_metrics3[0] = 0.0f; out_metrics3[1] = size * 0.8f; out_metrics3[2] = size * 0.2f; }
    return 0;
}
float gpx_calx_text_measure_line_width(uint8_t* ts, int32_t font_id, const uint8_t* text, int32_t len, float size) {
    (void)ts; (void)font_id; (void)text; (void)len; (void)size; return 0.0f;
}
void gpx_calx_text_metrics(uint8_t* ts, int32_t font_id, float* out8) {
    (void)ts; (void)font_id;
    if (out8) { for (int i = 0; i < 8; i++) out8[i] = 0.0f; }
}

int32_t gpx_calx_app_appearance(void) { return 1; }
int32_t gpx_calx_thermal_state(void) { return 0; }
int32_t gpx_calx_low_power_mode(void) { return 0; }
int32_t gpx_calx_auto_hide_scrollbars(void) { return 0; }
int32_t gpx_calx_url_check(const uint8_t* url, int32_t len) { (void)url; (void)len; return 0; }
