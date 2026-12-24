/* Exercise public software display contracts independently of Rust bindgen. */
#include "lvgl.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

#ifdef NDEBUG
#error This test requires assertions
#endif
#if LVGL_VERSION_MAJOR != EXPECTED_MAJOR
#error Wrong LVGL source tree
#endif

enum { WIDTH = 13, HEIGHT = 7, STRIDE = 28, ROWS = 3 };
static _Alignas(16) uint8_t pixels[ROWS * STRIDE];
static unsigned next_y, calls, mapped_calls;
static uint16_t expected;

static void verify(lv_display_t *display, const lv_area_t *area, const uint8_t *data, unsigned stride)
{
    assert(data != NULL && stride == STRIDE);
    assert(area->x1 == 0 && area->x2 == WIDTH - 1);
    assert(area->y1 == (int)next_y && area->y2 >= area->y1 && area->y2 < HEIGHT);
    assert(area->y2 - area->y1 + 1 <= ROWS);
    for(int y = area->y1; y <= area->y2; ++y) {
        for(unsigned x = 0; x < WIDTH; ++x) {
            uint16_t pixel;
            memcpy(&pixel, data + (y - area->y1) * stride + 2 * x, sizeof(pixel));
            assert(pixel == expected);
        }
    }
    next_y = area->y2 + 1;
    assert(lv_display_flush_is_last(display) == (next_y == HEIGHT));
    ++calls;
}

static void flush(lv_display_t *display, const lv_area_t *area, uint8_t *data)
{
    const lv_draw_buf_t *buf = lv_display_get_buf_active(display);
    assert(buf != NULL);
#if LVGL_VERSION_MAJOR == 10
    unsigned stride = lv_draw_buf_get_header(buf)->stride;
#else
    unsigned stride = buf->header.stride;
#endif
    verify(display, area, data, stride);
    lv_display_flush_ready(display);
}

#if LVGL_VERSION_MAJOR == 10
/* The buffer callback owns its CPU view. Its origin is local to the
 * partial buffer, even on strips with a nonzero display y coordinate. */
static void mapped_flush(lv_display_t *display, const lv_area_t *area, lv_draw_buf_t *buf)
{
    ++mapped_calls;
    lv_draw_buf_mapping_t view;
    lv_area_t local = {0, 0, area->x2 - area->x1, area->y2 - area->y1};
    assert(lv_draw_buf_map(buf, &local, LV_DRAW_BUF_ACCESS_READ, &view) == LV_RESULT_OK);
    assert(view.cf == LV_COLOR_FORMAT_RGB565);
    verify(display, area, view.data, view.stride);
    lv_draw_buf_unmap(&view);
    assert(view.data == NULL);
    lv_display_flush_ready(display);
}
#endif

static void repaint(lv_display_t *display, uint32_t rgb, uint16_t rgb565)
{
    next_y = calls = 0;
    expected = rgb565;
    lv_obj_t *screen = lv_display_get_screen_active(display);
    lv_obj_set_style_bg_color(screen, lv_color_hex(rgb), 0);
    lv_obj_set_style_bg_opa(screen, LV_OPA_COVER, 0);
    lv_obj_invalidate(screen);
    lv_refr_now(display);
    lv_draw_wait_for_finish();
#if LVGL_VERSION_MAJOR == 10
    /* Outside the callbacks, release any native raw flush mapping. */
    lv_display_wait_flush(display);
#endif
    assert(next_y == HEIGHT && calls == 3);
}

int main(void)
{
    lv_init();
    lv_display_t *display = lv_display_create(WIDTH, HEIGHT);
    assert(display != NULL);
    lv_display_set_color_format(display, LV_COLOR_FORMAT_RGB565);
#if LVGL_VERSION_MAJOR == 10
    lv_result_t result = lv_display_set_buffers_with_stride(display, pixels, NULL, sizeof(pixels),
                                                            STRIDE, LV_DISPLAY_RENDER_MODE_PARTIAL);
    assert(result == LV_RESULT_OK);
#else
    lv_display_set_buffers_with_stride(display, pixels, NULL, sizeof(pixels), STRIDE,
                                       LV_DISPLAY_RENDER_MODE_PARTIAL);
#endif
    assert(lv_display_get_buf_active(display) != NULL);
    lv_display_set_flush_cb(display, flush);
    repaint(display, 0xff0000, 0xf800);
#if LVGL_VERSION_MAJOR == 10
    lv_display_set_draw_buf_flush_cb(display, mapped_flush);
    assert(lv_display_get_flush_cb(display) == NULL);
#endif
    repaint(display, 0x00ff00, 0x07e0);
    lv_display_set_flush_cb(display, flush);
    repaint(display, 0x0000ff, 0x001f);
    assert(mapped_calls == (LVGL_VERSION_MAJOR == 10 ? 3u : 0u));
    lv_display_delete(display);
    lv_deinit();
    printf("v%d RGB565 13x7 stride=28 frames=3 flushes/frame=%u\n", LVGL_VERSION_MAJOR, calls);
    return 0;
}
