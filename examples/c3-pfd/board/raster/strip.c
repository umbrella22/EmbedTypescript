// Comparison backend for the pinned LVGL 9.6.1 software renderer only.
#include "lvgl.h"
#include <string.h>
#include "src/draw/sw/lv_draw_sw_mask_private.h"
#include "src/draw/lv_draw_private.h"
#include "src/draw/sw/lv_draw_sw.h"
#include "src/draw/sw/blend/lv_draw_sw_blend_private.h"
#include "src/misc/lv_area_private.h"

#if LV_USE_OS != LV_OS_NONE || !LV_USE_DRAW_SW || LV_DRAW_SW_DRAW_UNIT_CNT != 1
#error This probe needs one synchronous software draw unit
#endif

typedef struct {
    int32_t op, p[6];
    uint32_t color;
    char text[24];
} command_t;
_Static_assert(sizeof(command_t) == 56, "command layout");

#if LV_FONT_MONTSERRAT_28
LV_FONT_DECLARE(gallery_han)
#endif

static const lv_font_t *font_for(int size) {
    switch(size) {
        case 10: return &lv_font_montserrat_10;
        case 12: return &lv_font_montserrat_12;
        case 16: return &lv_font_montserrat_16;
        case 18: return &lv_font_montserrat_18;
#if LV_FONT_MONTSERRAT_28
        case 28: return &lv_font_montserrat_28;
#endif
        default: return &lv_font_montserrat_14;
    }
}

static uint16_t *pixel(lv_layer_t *l, int x, int y) {
    return lv_draw_layer_go_to_xy(l, x - l->buf_area.x1, y - l->buf_area.y1);
}

// Only cache monochrome built-in digits. Consult the font for every
// pair's advance so kerning remains identical to the label path.
static _Alignas(4) uint8_t small[10][56], large[10][156];
static uint8_t strides[2][10];
static unsigned hits, fast, fallback, captions;

// Built-in Montserrat 16 only. Store alpha, metrics and pair-specific
// advances, never the font's temporary draw data or a borrowed pointer.
typedef struct {
    _Alignas(4) uint8_t mask[192];
    uint8_t advance[16];
    uint8_t stride, width, height;
    int8_t x, y;
} caption_glyph_t;
static caption_glyph_t atlas[15];
_Static_assert(sizeof(atlas) + sizeof(small) + sizeof(large) + sizeof(strides) <= 5500,
               "limit numeric atlas storage");

static bool caption(lv_layer_t *l, const command_t *cmd, uint16_t color) {
    const uint8_t *s = (const uint8_t *)cmd->text;
    const lv_font_t *font = &lv_font_montserrat_16;
    static const uint16_t codes[] = {'0','1','2','3','4','5','6','7','8','9','+','-','.','G',176,0};
    unsigned ids[9], count = 0;
    while(*s) {
        if(count == 8) return false;
        unsigned c = *s++;
        if(c == 0xc2 && *s == 0xb0) c = *s++;
        unsigned id = 0;
        while(id < 15 && codes[id] != c) ++id;
        if(id == 15) return false;
        ids[count++] = id;
    }
    ids[count] = 15;
    // Resolve the entire string before writing even one pixel. On a
    // miss the normal LVGL label path must see the untouched background.
    for(unsigned i=0; i<count; ++i) {
        caption_glyph_t *entry = &atlas[ids[i]];
        unsigned next = ids[i+1];
        if(entry->advance[next]) continue;
        lv_font_glyph_dsc_t g = {0};
        bool ok = lv_font_get_glyph_dsc(font, &g, codes[ids[i]], codes[next]);
        if(ok && !entry->stride) {
            lv_draw_buf_t buf;
            uint32_t stride = lv_draw_buf_width_to_stride(g.box_w, LV_COLOR_FORMAT_A8);
            int dy = font->line_height - font->base_line - g.box_h - g.ofs_y;
            ok = stride && stride <= 16 && g.box_h && g.box_h <= 16 &&
                 stride*g.box_h <= sizeof(entry->mask) && g.ofs_x >= -128 && g.ofs_x <= 127 &&
                 dy >= -128 && dy <= 127 &&
                 lv_draw_buf_init(&buf, g.box_w, g.box_h, LV_COLOR_FORMAT_A8, stride,
                                  entry->mask, sizeof(entry->mask)) == LV_RESULT_OK &&
                 lv_font_get_glyph_bitmap(&g, &buf) == &buf;
            if(ok) {
                entry->stride=stride; entry->width=g.box_w; entry->height=g.box_h;
                entry->x=g.ofs_x; entry->y=dy;
            }
        }
        unsigned advance = g.adv_w;
        if(g.resolved_font) lv_font_glyph_release_draw_data(&g);
        if(!ok || !advance || advance > 255) return false;
        entry->advance[next] = advance;
    }
    int pen = cmd->p[0];
    for(unsigned i=0; i<count; ++i) {
        const caption_glyph_t *entry = &atlas[ids[i]];
        int x = pen + entry->x, y = cmd->p[1] + entry->y;
        pen += entry->advance[ids[i+1]];
        lv_area_t box = {x,y,x+entry->width-1,y+entry->height-1}, r;
        if(!lv_area_intersect(&r, &box, &l->_clip_area)) continue;
        for(int j=r.y1; j<=r.y2; ++j) {
            uint16_t *dst = pixel(l,r.x1,j);
            const uint8_t *mask = entry->mask + ((j-y)*entry->stride+r.x1-x);
            for(int k=0; k<=r.x2-r.x1; ++k) {
                if(mask[k] >= LV_OPA_MAX) dst[k] = color;
                else if(mask[k]) dst[k] = lv_color_16_16_mix_inlined(color, dst[k], mask[k]);
            }
        }
    }
    ++captions;
    return true;
}

static bool digits(lv_layer_t *l, const command_t *cmd, uint16_t color) {
    int size = cmd->p[2];
    int bank = size == 10 ? 0 : size == 18 ? 1 : -1;
    if(bank < 0) return false;
    const char *s = cmd->text;
    unsigned count = 0;
    while(s[count] >= '0' && s[count] <= '9') count++;
    if(!count || count > 4 || s[count]) return false;
    const lv_font_t *font = font_for(size);
    lv_font_glyph_dsc_t glyph[4] = {0};
    unsigned ready = 0;
    for(; ready < count; ready++) {
        lv_font_glyph_dsc_t *g = &glyph[ready];
        if(!lv_font_get_glyph_dsc(font, g, s[ready], s[ready+1])) break;
        unsigned digit = s[ready]-'0';
        if(!strides[bank][digit]) {
            lv_draw_buf_t buf;
            uint32_t stride = lv_draw_buf_width_to_stride(g->box_w, LV_COLOR_FORMAT_A8);
            if(!stride || stride > 16 || !g->box_h || g->box_h > 16 || stride*g->box_h > (bank ? 156 : 56) ||
               lv_draw_buf_init(&buf, g->box_w, g->box_h, LV_COLOR_FORMAT_A8,
                                stride, bank ? large[digit] : small[digit], bank ? 156 : 56) != LV_RESULT_OK ||
               lv_font_get_glyph_bitmap(g, &buf) != &buf) break;
            strides[bank][digit] = stride;
        }
    }
    int pen = cmd->p[0];
    if(ready == count) {
        for(unsigned i = 0; i < count; ++i) {
            lv_font_glyph_dsc_t *g = &glyph[i];
            unsigned digit = s[i]-'0';
            int x = pen + g->ofs_x;
            int y = cmd->p[1] + font->line_height - font->base_line - g->box_h - g->ofs_y;
            lv_area_t box = {x, y, x + g->box_w - 1, y + g->box_h - 1}, r;
            if(lv_area_intersect(&r, &box, &l->_clip_area)) {
                for(int j = r.y1; j <= r.y2; ++j) {
                    uint16_t *dst = pixel(l, r.x1, j);
                    const uint8_t *mask = (bank ? large[digit] : small[digit]) + ((j-y)*strides[bank][digit] + r.x1-x);
                    for(int k = 0; k <= r.x2-r.x1; ++k) {
                        if(mask[k] >= LV_OPA_MAX) dst[k] = color;
                        else if(mask[k]) dst[k] = lv_color_16_16_mix_inlined(color, dst[k], mask[k]);
                    }
                }
            }
            pen += g->adv_w;
        }
    }
    for(unsigned i = 0; i < count; ++i)
        if(glyph[i].resolved_font) lv_font_glyph_release_draw_data(&glyph[i]);
    if(ready == count) ++hits;
    return ready == count;
}

static void solid(lv_layer_t *l, const lv_area_t *bounds, uint16_t color) {
    lv_area_t r;
    if(!lv_area_intersect(&r, bounds, &l->_clip_area)) return;
    for(int y = r.y1; y <= r.y2; ++y) {
        uint16_t *dst = pixel(l, r.x1, y);
        for(int i = 0; i <= r.x2-r.x1; ++i) dst[i] = color;
    }
}

// The PFD issues only single-pixel solid lines without round caps.
// Use LVGL 9.6.1's own four half-plane masks, preserving both its initial
// endpoint rejection and its wider AA clip. Only coverage is reusable.
// LVGL subtracts the origin before sampling. Keep the original delta
// and the entire clip relative to that origin, including partial rows.
typedef struct {
    int16_t dx, dy, left, top, width, height;
} line_key_t;
typedef struct {
    line_key_t key;
    lv_opa_t mask[84];
} line_entry_t;
static line_entry_t lines[64];
_Static_assert(sizeof(lines) == 6144, "line coverage cache budget");
static unsigned line_calls, line_hits, line_misses;

static void blend_row(uint16_t *dst, const uint8_t *mask, int w, uint16_t color) {
    for(int i = 0; i < w; ++i) {
        if(mask[i] >= LV_OPA_MAX) dst[i] = color;
        else if(mask[i]) dst[i] = lv_color_16_16_mix_inlined(color, dst[i], mask[i]);
    }
}

static void thin_line(lv_layer_t *l, const int32_t *p, const lv_area_t *bounds,
                      uint16_t color, bool cache) {
    ++line_calls;
    int i = p[1] < p[3] ? 0 : 2;
    int x = p[i], y = p[i+1], u = p[2-i], v = p[3-i];
    int dx = u-x, dy = v-y;
    lv_area_t core = {LV_MIN(x,u), y, LV_MAX(x,u), v}, r;
    if(!lv_area_intersect(&r, &core, &l->_clip_area)) return;
    if(!dx || !dy) {
        // The last pixel is excluded on axis-aligned lines.
        if(!dx && !dy) return;
        if(!dy) --core.x2;
        else --core.y2;
        solid(l, &core, color);
        return;
    }
    if(!lv_area_intersect(&r, bounds, &l->_clip_area)) return;
    int w = r.x2-r.x1+1, h = r.y2-r.y1+1;
    line_entry_t *entry = NULL;
    if(cache && w*h <= 84) {
        // Inputs are bounded by the dashboard viewport and its projected
        // horizon. A zeroed key cannot describe a slanted line.
        line_key_t key = {dx, dy, r.x1-x, r.y1-y, w, h};
        uint32_t hash = (uint32_t)dx*31u + (uint32_t)dy*137u +
                        (uint32_t)key.left*17u + (uint32_t)key.top*53u + w + h*7u;
        entry = &lines[(hash ^ (hash >> 6)) & 63u];
        if(memcmp(&key, &entry->key, sizeof(key)) == 0) {
            ++line_hits;
            for(int j=0; j<h; ++j)
                blend_row(pixel(l, r.x1, r.y1+j), entry->mask+j*w, w, color);
            return;
        }
        ++line_misses;
        entry->key = key;
    }

    // At width one LVGL's slope correction always rounds to one.
    lv_draw_sw_mask_line_param_t edge[4];
    void *masks[] = {&edge[0], &edge[1], &edge[2], &edge[3], NULL};
    bool flat = LV_ABS(dx) > dy;
    int sx = flat ? 0 : 1, sy = flat && dx < 0;
    lv_draw_sw_mask_line_points_init(&edge[0], x+sx, y+sy, u+sx, v+sy, LV_DRAW_SW_MASK_LINE_SIDE_LEFT);
    sy = flat && dx > 0;
    lv_draw_sw_mask_line_points_init(&edge[1], x, y+sy, u, v+sy, LV_DRAW_SW_MASK_LINE_SIDE_RIGHT);
    lv_draw_sw_mask_line_points_init(&edge[2], x, y, x-dy, y+dx, LV_DRAW_SW_MASK_LINE_SIDE_BOTTOM);
    lv_draw_sw_mask_line_points_init(&edge[3], u, v, u-dy, v+dx, LV_DRAW_SW_MASK_LINE_SIDE_TOP);
    lv_opa_t row[240];
    for(int j=0; j<h; ++j) {
        lv_opa_t *mask = entry ? entry->mask+j*w : row;
        memset(mask, 255, w);
        if(lv_draw_sw_mask_apply(masks, mask, r.x1, r.y1+j, w) == LV_DRAW_SW_MASK_RES_TRANSP) {
            if(entry) memset(mask, 0, w);
            continue;
        }
        blend_row(pixel(l, r.x1, r.y1+j), mask, w, color);
    }
    for(int j=0; j<4; ++j) lv_draw_sw_mask_free_param(&edge[j]);
}

void pfd_counts(unsigned *out) {
    out[0]=fast; out[1]=hits; out[2]=fallback; out[3]=captions;
    out[4]=line_calls; out[5]=line_hits; out[6]=line_misses;
    line_calls=line_hits=line_misses=0;
    // Start every measured batch cold. No UI operation is in flight.
    memset(lines, 0, sizeof(lines));
    hits=fast=fallback=captions=0;
}

#ifdef __riscv
extern bool pfd_measuring;
extern uint32_t clock_us(void);
extern void account(unsigned slot, unsigned usec);
#endif

// Only the oversized PFD ground triangle can use this path. Require
// positive winding and a conservative inward margin from both sides
// over the *entire* clip. Ordinary triangles retain the stock kernel.
static bool inside_edge(const lv_area_t *r, int x, int y, int u, int v) {
    int dx = u-x, dy = v-y;
    int a = dx >= 0 ? r->y1 : r->y2;
    int b = dy >= 0 ? r->x2 : r->x1;
    return dx*(a-y) - dy*(b-x) > 8*(LV_ABS(dx) + LV_ABS(dy));
}

static bool ground(lv_layer_t *l, const int32_t *p, const lv_area_t *bounds, uint16_t color) {
    if(p[1] == p[3] || p[0] >= 42 || p[2] <= 197) return false;
    for(int i=0; i<6; ++i)
        if(p[i] < -1024 || p[i] > 1024) return false;
    lv_area_t r;
    if(!lv_area_intersect(&r, bounds, &l->_clip_area)) return false;
    int w = r.x2-r.x1+1;
    if(w > 156 || !inside_edge(&r, p[2], p[3], p[4], p[5]) ||
       !inside_edge(&r, p[4], p[5], p[0], p[1])) return false;
    lv_draw_sw_mask_line_param_t edge;
    lv_draw_sw_mask_line_points_init(&edge, p[0], p[1], p[2], p[3], LV_DRAW_SW_MASK_LINE_SIDE_BOTTOM);
    void *masks[] = {&edge, NULL};
    lv_opa_t row[156];
    for(int y=r.y1; y<=r.y2; ++y) {
        memset(row, 255, w);
        lv_draw_sw_mask_res_t state = lv_draw_sw_mask_apply(masks, row, r.x1, y, w);
        if(state == LV_DRAW_SW_MASK_RES_TRANSP) continue;
        uint16_t *dst = pixel(l, r.x1, y);
        if(state == LV_DRAW_SW_MASK_RES_FULL_COVER) {
            for(int i=0; i<w; ++i) dst[i] = color;
        } else blend_row(dst, row, w, color);
    }
    lv_draw_sw_mask_free_param(&edge);
    return true;
}

// Synchronous software kernels on a display or scratch layer. No
// pointer to a stack descriptor survives this call. Keep edge masks in
// LVGL for slants, triangles and rounded corners.
void pfd_draw(lv_layer_t *l, const command_t *cmd, const lv_area_t *a, int mode) {
    const int32_t *p = cmd->p;
    lv_color_t c = lv_color_hex(cmd->color);
    bool direct = l->draw_buf && l->color_format == LV_COLOR_FORMAT_RGB565
                  && l->opa == LV_OPA_COVER;
    for(lv_draw_task_t *q = l->draw_task_head; direct && q; q = q->next)
        if(q->state != LV_DRAW_TASK_STATE_FINISHED) direct = false;
    if(direct) ++fast;
    else {
        // A standalone scratch layer may never enqueue a deferred task.
        ++fallback;
        return;
    }
    if(cmd->op == 2 && mode >= 5 && l->_clip_area.x1 >= 0 && l->_clip_area.x2 < 240 &&
       l->_clip_area.y1 >= 0 && l->_clip_area.y2 < 320 &&
       p[0] >= -1024 && p[0] <= 1024 && p[1] >= -1024 && p[1] <= 1024 &&
       p[2] >= -1024 && p[2] <= 1024 && p[3] >= -1024 && p[3] <= 1024) {
#ifdef __riscv
        uint32_t start = pfd_measuring ? clock_us() : 0;
#endif
        thin_line(l, p, a, lv_color_to_u16(c), mode >= 6);
#ifdef __riscv
        if(pfd_measuring) account(1, clock_us()-start);
#endif
        return;
    }
    lv_draw_task_t t = {.target_layer=l, .area=*a, ._real_area=*a, .clip_area=l->_clip_area, .opa=l->opa};
    if(cmd->op == 2) {
        lv_draw_line_dsc_t d;
        lv_draw_line_dsc_init(&d);
        d.color=c; d.width=1;
        d.p1.x=p[0]; d.p1.y=p[1]; d.p2.x=p[2]; d.p2.y=p[3];
        t.type=LV_DRAW_TASK_TYPE_LINE; t.draw_dsc=&d; d.base.layer=l;
        lv_draw_sw_line(&t, &d);
    } else if(cmd->op == 8) {
        // Below the entire sloping horizon this triangle is solid. Keep
        // LVGL's masks on every band that can touch the antialiased edge.
        if(mode != 0 && p[0] < 42 && p[2] > 197) {
            int left = p[1]+(p[3]-p[1])*(42-p[0])/(p[2]-p[0]);
            int right = p[1]+(p[3]-p[1])*(197-p[0])/(p[2]-p[0]);
            if(l->_clip_area.y1 > LV_MAX(left,right)+5) {
                solid(l, a, lv_color_to_u16(c));
                return;
            }
        }
        if(mode == 7 && p[0] < 42 && p[2] > 197) {
#ifdef __riscv
            uint32_t start = pfd_measuring ? clock_us() : 0;
#endif
            if(ground(l, p, a, lv_color_to_u16(c))) {
#ifdef __riscv
                if(pfd_measuring) account(3, clock_us()-start);
#endif
                return;
            }
        }
        lv_draw_triangle_dsc_t d;
        lv_draw_triangle_dsc_init(&d);
        d.color=c;
        for(int i=0; i<3; ++i) { d.p[i].x=p[2*i]; d.p[i].y=p[2*i+1]; }
        t.type=LV_DRAW_TASK_TYPE_TRIANGLE; t.draw_dsc=&d; d.base.layer=l;
        lv_draw_sw_triangle(&t, &d);
    } else if(cmd->op == 9) {
        if(p[2] == 16 && (mode == 2 || mode >= 4) && caption(l, cmd, lv_color_to_u16(c))) return;
        if(digits(l, cmd, lv_color_to_u16(c))) return;
        lv_draw_label_dsc_t d;
        lv_draw_label_dsc_init(&d);
        d.color=c; d.text=cmd->text; d.font=font_for(p[2]);
#if LV_FONT_MONTSERRAT_28
        if(p[2] == 14) {
            for(const unsigned char *s = (const unsigned char *)cmd->text; *s; ++s) {
                if(*s >= 0xe0) { d.font = &gallery_han; break; }
            }
        }
#endif
        t.type=LV_DRAW_TASK_TYPE_LABEL; t.draw_dsc=&d; d.base.layer=l;
        lv_draw_sw_label(&t, &d, a);
    } else if(!p[4]) {
        solid(l, a, lv_color_to_u16(c));
    } else {
        lv_draw_fill_dsc_t d;
        lv_draw_fill_dsc_init(&d);
        d.radius=p[4]; d.color=c; d.opa=255;
        t.type=LV_DRAW_TASK_TYPE_FILL; t.draw_dsc=&d; d.base.layer=l;
        lv_draw_sw_fill(&t, &d, a);
    }
}
