#include "rs_lvgl_sys.h"
#include "src/misc/lv_timer_private.h"

/* Match the label properties written by apply_style_selector for Style::plain().
 * Keep inherited text properties and content min/max bounds unset. LVGL reads
 * this table directly, including after a new init/deinit cycle. */
const lv_style_t *lv_rs_plain_label_style(void)
{
    static const lv_style_const_prop_t props[] = {
        LV_STYLE_CONST_WIDTH(LV_SIZE_CONTENT),
        LV_STYLE_CONST_HEIGHT(LV_SIZE_CONTENT),
        LV_STYLE_CONST_PAD_LEFT(0),
        LV_STYLE_CONST_PAD_RIGHT(0),
        LV_STYLE_CONST_PAD_TOP(0),
        LV_STYLE_CONST_PAD_BOTTOM(0),
        LV_STYLE_CONST_BORDER_WIDTH(0),
        LV_STYLE_CONST_BORDER_COLOR(LV_COLOR_MAKE(0, 0, 0)),
        LV_STYLE_CONST_RADIUS(0),
        LV_STYLE_CONST_BG_OPA(LV_OPA_TRANSP),
        LV_STYLE_CONST_BG_COLOR(LV_COLOR_MAKE(0, 0, 0)),
        LV_STYLE_CONST_OPA(LV_OPA_COVER),
        LV_STYLE_CONST_ALIGN(LV_ALIGN_TOP_LEFT),
        LV_STYLE_CONST_ANIM_DURATION(0),
#if LV_USE_FLEX
        LV_STYLE_CONST_FLEX_GROW(0),
#endif
        LV_STYLE_CONST_PROPS_END
    };
    static LV_STYLE_CONST_INIT(style, props);
    return &style;
}

uint32_t lv_rs_timer_get_period(const lv_timer_t *timer)
{
    return timer->period;
}

uint32_t lv_rs_loaded_resource_support(void)
{
    uint32_t support = 0;
#if LV_USE_OS == LV_OS_NONE && LV_USE_DRAW_SW && \
    !LV_USE_DRAW_VG_LITE && !LV_USE_DRAW_DAVE2D && !LV_USE_DRAW_PXP && \
    !LV_USE_DRAW_DMA2D && !LV_USE_DRAW_EVE && !LV_USE_DRAW_G2D && \
    !LV_USE_DRAW_NANOVG && !LV_USE_DRAW_OPENGLES && !LV_USE_DRAW_SDL && \
    !LV_USE_DRAW_ARM2D_SYNC
    support |= 1;
#endif
#if LV_CACHE_DEF_SIZE == 0 && LV_IMAGE_HEADER_CACHE_DEF_CNT == 0
    support |= 2;
#endif
    return support;
}

#if LV_USE_LOTTIE
#include "widgets/lottie/lv_lottie_private.h"
#include "misc/lv_anim_private.h"
#include "misc/cache/lv_cache.h"
#include <math.h>
#include <limits.h>

/* LVGL's void source setter ignores decoder errors and uses unchecked frame
 * metadata. Check every result before changing its native animation clock. */
bool lv_rs_lottie_set_source(lv_obj_t *obj, const char *source, uint32_t length)
{
    lv_lottie_t *lottie = (lv_lottie_t *)obj;
    lv_anim_t *anim = lv_lottie_get_anim(obj);
    if (!source || !length || !lottie->tvg_anim || !lottie->tvg_paint ||
        !lottie->tvg_canvas || !anim) return false;
    if (tvg_picture_load_data(lottie->tvg_paint, source, length, "lottie", true) != TVG_RESULT_SUCCESS)
        return false;
    float frames = 0.0f, duration = 0.0f;
    if (tvg_animation_get_total_frame(lottie->tvg_anim, &frames) != TVG_RESULT_SUCCESS ||
        tvg_animation_get_duration(lottie->tvg_anim, &duration) != TVG_RESULT_SUCCESS ||
        !isfinite(frames) || !isfinite(duration) || frames < 1.0f ||
        (double)frames > INT32_MAX || duration <= 0.0f ||
        (double)duration * 1000.0 + 0.5 > INT32_MAX) return false;
    lv_draw_buf_t *buffer = lv_canvas_get_draw_buf(obj);
    if (!buffer || tvg_picture_set_size(lottie->tvg_paint, buffer->header.w,
                                       buffer->header.h) != TVG_RESULT_SUCCESS) return false;
    uint32_t ms = (uint32_t)((double)duration * 1000.0 + 0.5);
    if (!ms) return false;
    lv_anim_set_duration(anim, ms);
    anim->act_time = 0;
    anim->end_value = (int32_t)frames;
    anim->reverse_play_in_progress = false;
    lottie->last_rendered_time = 0;
    /* A new widget has not been laid out yet, so the animation callback's
     * visibility check can suppress frame zero. Finish the initial draw here,
     * matching the upstream source setter, and report renderer failures. */
    lv_draw_buf_clear(buffer, NULL);
    lv_image_cache_drop(lv_image_get_src(obj));
    tvg_animation_set_frame(lottie->tvg_anim, 0);
    if (tvg_canvas_update(lottie->tvg_canvas) != TVG_RESULT_SUCCESS ||
        tvg_canvas_draw(lottie->tvg_canvas) != TVG_RESULT_SUCCESS ||
        tvg_canvas_sync(lottie->tvg_canvas) != TVG_RESULT_SUCCESS) return false;
    lv_obj_invalidate(obj);
    return true;
}
#endif

#if LV_USE_BARCODE
#include "libs/barcode/code128.h"
#include <limits.h>
uint32_t lv_rs_barcode_width(const char *data, lv_barcode_encoding_t encoding, uint16_t scale)
{
    if (!data || !data[0] || !scale) return 0;
    /* The encoder estimate uses 11 * (len * 11 / 10) + 55, and its internal
     * indices are int. Bound the input before doing that arithmetic. */
    if (lv_strlen(data) > (INT32_MAX - 55) / 121) return 0;
    size_t capacity = code128_estimate_len(data);
    char *pattern = lv_malloc(capacity);
    if (!pattern) return 0;
    size_t bars = encoding == LV_BARCODE_ENCODING_CODE128_RAW
        ? code128_encode_raw(data, pattern, capacity)
        : code128_encode_gs1(data, pattern, capacity);
    lv_free(pattern);
    /* Native image width is a 16-bit field. Reject before canvas allocation. */
    if (!bars || bars > UINT16_MAX / scale) return 0;
    return (uint32_t)bars * scale;
}
#endif

#if LV_FONT_MONTSERRAT_14
/* Only the compiled-in, immutable fmt_txt font is wrapped. No externally
 * loaded font, mutable cache entry or caller draw buffer is retained. */
typedef struct {
    uint32_t letter, next;
    lv_font_glyph_dsc_t glyph;
} rs_metrics_t;

typedef struct {
    uint32_t gid;
    uint16_t stride;
    uint8_t pixels[192];
} rs_mask_t;

typedef struct {
    lv_font_t font;
    rs_metrics_t metrics[32];
    uint8_t mask_count;
    rs_mask_t masks[];
} rs_cached_font_t;

static bool rs_metrics(const lv_font_t *font, lv_font_glyph_dsc_t *out,
                       uint32_t letter, uint32_t next)
{
    rs_cached_font_t *cache = font->user_data;
    rs_metrics_t *slot = &cache->metrics[(letter * 17u + next) % 32u];
    if(slot->letter == letter && slot->next == next && slot->glyph.gid.index != 0) {
        *out = slot->glyph;
        return true;
    }
    const lv_font_t *base = &lv_font_montserrat_14;
    lv_font_glyph_dsc_t glyph = {0};
    if(!base->get_glyph_dsc(base, &glyph, letter, next)) return false;
    *out = glyph;
    slot->letter = letter;
    slot->next = next;
    slot->glyph = glyph;
    return true;
}

static const void *rs_bitmap(lv_font_glyph_dsc_t *glyph, lv_draw_buf_t *buf)
{
    const lv_font_t *base = &lv_font_montserrat_14;
    if(glyph->req_raw_bitmap || !buf || !glyph->gid.index || !glyph->box_h || !glyph->box_w)
        return base->get_glyph_bitmap(glyph, buf);

    rs_cached_font_t *cache = glyph->resolved_font->user_data;
    if(!cache->mask_count) return base->get_glyph_bitmap(glyph, buf);
    rs_mask_t *slot = &cache->masks[glyph->gid.index % cache->mask_count];
    uint32_t stride = buf->header.stride;
    if(stride < glyph->box_w || stride > sizeof(slot->pixels) / glyph->box_h ||
       stride * glyph->box_h > buf->data_size || buf->header.cf != LV_COLOR_FORMAT_A8)
        return base->get_glyph_bitmap(glyph, buf);

    /* Copy active bytes only. Padding in the native scratch buffer may be
     * uninitialized. Cache hits still return the caller's own draw buffer. */
    bool hit = slot->gid == glyph->gid.index && slot->stride == stride;
    if(!hit) {
        const void *result = base->get_glyph_bitmap(glyph, buf);
        if(result != buf) return result;
        slot->gid = glyph->gid.index;
        slot->stride = (uint16_t)stride;
    }
    uint8_t *dst = hit ? buf->data : slot->pixels;
    const uint8_t *src = hit ? slot->pixels : buf->data;
    if(stride == glyph->box_w) lv_memcpy(dst, src, stride * glyph->box_h);
    else {
        for(uint32_t y = 0; y < glyph->box_h; y++)
            lv_memcpy(dst + stride * y, src + stride * y, glyph->box_w);
    }
    return buf;
}
#endif

lv_font_t *lv_rs_cached_montserrat_14_create(uint8_t mask_count)
{
#if LV_FONT_MONTSERRAT_14
    if(mask_count > 16) return NULL;
    rs_cached_font_t *cache = lv_malloc_zeroed(sizeof(*cache) + mask_count * sizeof(rs_mask_t));
    if(!cache) return NULL;
    cache->mask_count = mask_count;
    cache->font = lv_font_montserrat_14;
    cache->font.user_data = cache;
    cache->font.get_glyph_dsc = rs_metrics;
    cache->font.get_glyph_bitmap = rs_bitmap;
    return &cache->font;
#else
    (void)mask_count;
    return NULL;
#endif
}

void lv_rs_cached_montserrat_14_destroy(lv_font_t *font)
{
    /* font is the first member of the allocation. */
    lv_free(font);
}
