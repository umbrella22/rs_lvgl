/* Standalone host comparison. Each binary links exactly one native version. */
#include "lvgl.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

enum { W = 128, H = 128, ROW = 24, MAX_ROWS = 256 };
static _Alignas(16) uint8_t draw[W * 32 * 3];
static uint8_t screen[H][W * 3];
static unsigned flushes, pixels;

static uint64_t ns(void)
{
    struct timespec t;
#ifdef CLOCK_MONOTONIC_RAW
    int result = clock_gettime(CLOCK_MONOTONIC_RAW, &t);
#else
    int result = clock_gettime(CLOCK_MONOTONIC, &t);
#endif
    assert(result == 0);
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static void capture(lv_display_t * display, const lv_area_t * a, uint8_t * data)
{
    assert(a->x1 >= 0 && a->y1 >= 0 && a->x2 < W && a->y2 < H);
    assert(a->x1 <= a->x2 && a->y1 <= a->y2);
    unsigned width = a->x2 - a->x1 + 1;
    lv_draw_buf_t * active = lv_display_get_buf_active(display);
#if LVGL_VERSION_MAJOR >= 10
    unsigned stride = lv_draw_buf_get_header(active)->stride;
#else
    unsigned stride = active->header.stride;
#endif
    assert(stride >= 3 * width);
    assert(stride * (a->y2 - a->y1 + 1) <= sizeof(draw));
    for(int y = a->y1; y <= a->y2; y++) {
        memcpy(&screen[y][a->x1 * 3], data, 3 * width);
        data += stride;
        pixels += width;
    }
    flushes++;
    lv_display_flush_ready(display);
}

static uint32_t checksum(void)
{
    uint32_t h = 2166136261U;
    for(int y = 0; y < H; ++y)
        for(int x = 0; x < W * 3; ++x) h = (h ^ screen[y][x]) * 16777619U;
    return h;
}

static void run(const char * name, unsigned count, bool flex, bool auto_bar, bool align)
{
    lv_display_t * display = lv_display_create(W, H);
    assert(display);
    lv_display_set_color_format(display, LV_COLOR_FORMAT_RGB888);
    lv_display_set_buffers(display, draw, NULL, sizeof(draw), LV_DISPLAY_RENDER_MODE_PARTIAL);
    lv_display_set_flush_cb(display, capture);
    lv_obj_t * root = lv_display_get_screen_active(display);
    lv_obj_remove_style_all(root);
    lv_obj_set_style_bg_color(root, lv_color_hex(0x102030), 0);
    lv_obj_set_style_bg_opa(root, LV_OPA_COVER, 0);
    lv_obj_set_style_text_color(root, lv_color_hex(0xf0ffff), 0);
    lv_obj_set_style_text_font(root, &lv_font_montserrat_14, 0);
    lv_obj_t * list = lv_obj_create(root);
    lv_obj_remove_style_all(list);
    lv_obj_set_size(list, W, H);
    lv_obj_set_scrollable(list, true);
    lv_obj_set_scroll_dir(list, LV_DIR_VER);
    lv_obj_set_scrollbar_mode(list, auto_bar ? LV_SCROLLBAR_MODE_AUTO : LV_SCROLLBAR_MODE_OFF);
    if(flex) lv_obj_set_flex_flow(list, LV_FLEX_FLOW_COLUMN);
    const bool pool = strcmp(name, "pool") == 0;
    if(pool) {
        lv_obj_t * extent = lv_obj_create(list);
        lv_obj_remove_style_all(extent);
        lv_obj_set_size(extent, 1, 10000 * ROW);
    }
    lv_obj_t * rows[MAX_ROWS];
    for(unsigned i = 0; i < count; i++) {
        char text[20];
        snprintf(text, sizeof(text), "Row %05u", i);
        rows[i] = lv_label_create(list);
        lv_obj_remove_style_all(rows[i]);
        lv_label_set_text(rows[i], text);
        lv_obj_set_size(rows[i], W, ROW);
        if(!flex) lv_obj_set_y(rows[i], i * ROW);
    }
    lv_timer_t * timer = lv_display_get_refr_timer(display);
    assert(timer);
    lv_display_refr_timer(timer);
    assert(lv_obj_get_scroll_bottom(list) == (pool ? 10000 : (int)count) * ROW - H);
    for(int step = 0; step < 36; ++step) {
        flushes = pixels = 0;
        int y = align ? 0 : (step % 18 + 1) * 8;
        if(pool) y = (step + 1) * 8;
        uint64_t start = ns();
        if(align) {
            for(unsigned i = 0; i < count; i++) lv_obj_set_y(rows[i], i * ROW + 1 - step % 2);
        }
        else {
            lv_obj_scroll_to_y(list, y, LV_ANIM_OFF);
            if(pool && y > 2 * ROW && y % ROW == 0) {
                unsigned index = y / ROW - 3 + count;
                char text[20];
                snprintf(text, sizeof(text), "Row %05u", index);
                lv_obj_set_y(rows[index % count], index * ROW);
                lv_label_set_text(rows[index % count], text);
            }
        }
        lv_obj_update_layout(root);
        uint64_t middle = ns();
        lv_display_refr_timer(timer);
        uint64_t end = ns();
        assert(lv_obj_get_scroll_y(list) == y && flushes && pixels);
        if(!pool) assert(lv_obj_get_y(rows[0]) == (align ? 1 - step % 2 : 0));
        if(pool) assert(lv_obj_get_y(rows[(y / ROW) % count]) == y / ROW * ROW);
        printf("%s,%u,%d,%" PRIu64 ",%" PRIu64 ",%u,%u,%" PRIu32 "\n",
               name, count, step, middle - start, end - middle, pixels, flushes, checksum());
    }
    lv_display_delete(display);
}

int main(void)
{
    lv_init();
    puts("case,count,step,update_ns,refresh_ns,pixels,flushes,hash");
    run("pool", 10, false, false, false);
    run("fixed", 16, false, false, false);
    run("flex", 16, true, false, false);
    for(unsigned n = 16; n <= MAX_ROWS; n *= 4) {
        run("move_off", n, false, false, true);
        run("move_auto", n, false, true, true);
    }
    lv_deinit();
    return 0;
}
