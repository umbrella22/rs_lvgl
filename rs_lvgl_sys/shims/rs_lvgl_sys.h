#ifndef LVGL_API_H
#define LVGL_API_H

#ifdef __cplusplus
extern "C" {
#endif

/* Vendored LVGL main header (rs_lvgl_sys/vendor/lvgl-9.6/lvgl.h, on the
 * include path through build.rs). */
#include "lvgl.h"

/* Bits: 1 = synchronous software-only configuration, 2 = caches disabled.
 * This reports the effective compiled header, including application headers. */
uint32_t lv_rs_loaded_resource_support(void);

/* Read the period of a live timer in this pinned native provider. */
uint32_t lv_rs_timer_get_period(const lv_timer_t *timer);

/* A UI-thread-only font with 0 to 16 mask slots. Destroy once after the last synchronous user.
 * No other font descriptor may be passed to this destructor. */
lv_font_t *lv_rs_cached_montserrat_14_create(uint8_t mask_count);
void lv_rs_cached_montserrat_14_destroy(lv_font_t *font);

/* Immutable Style::plain() label defaults. Never reset or free this style. */
const lv_style_t *lv_rs_plain_label_style(void);

#if LV_USE_BARCODE
/* Returns the encoded pixel width, or zero for invalid/unrepresentable data. */
uint32_t lv_rs_barcode_width(const char *data, lv_barcode_encoding_t encoding, uint16_t scale);
#endif

#if LV_USE_LOTTIE
/* The source must be NUL terminated; length excludes that terminator.
 * Returns false if the widget's native playback animation is absent. */
bool lv_rs_lottie_set_source(lv_obj_t *obj, const char *source, uint32_t length);
#endif

#ifdef __cplusplus
} /* extern "C" */
#endif

#endif /*LVGL_API*/
