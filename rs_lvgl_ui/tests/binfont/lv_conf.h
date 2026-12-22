/* Isolated host test. Keep production filesystems and allocator unchanged. */
#include "../../../rs_lvgl_sys/vendor/include-9.6/lv_conf.h"
#undef LV_USE_STDLIB_MALLOC
#define LV_USE_STDLIB_MALLOC LV_STDLIB_BUILTIN
#define LV_MEM_SIZE (8U * 1024U * 1024U)
#define LV_MEM_ADR 0
#define LV_MEM_POOL_EXPAND_SIZE 0
#undef LV_USE_FS_STDIO
#define LV_USE_FS_STDIO 1
#define LV_FS_STDIO_LETTER 83
#define LV_FS_STDIO_PATH ""
#define LV_FS_STDIO_CACHE_SIZE 0
