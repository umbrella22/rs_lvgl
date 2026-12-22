// Include the implementation to exercise both its public compression functions
// and the private writer destructor before ownership has been transferred.
#include "src/libs/thorvg/tvgCompressor.cpp"

#include <cstdio>
#include <cstdlib>
#include <cstring>

static_assert(LV_USE_STDLIB_MALLOC == LV_STDLIB_BUILTIN, "LVGL heap must be observable");
static_assert(LV_USE_THORVG_INTERNAL, "The internal ThorVG implementation is required");

static void require(bool condition, const char* message)
{
    if (!condition) {
        std::fprintf(stderr, "%s\n", message);
        std::exit(1);
    }
}

static void require_heap_balance(const lv_mem_monitor_t& before)
{
    lv_mem_monitor_t after{};
    lv_mem_monitor(&after);
    require(after.used_cnt == before.used_cnt, "LVGL allocation count changed");
    require(after.free_size == before.free_size, "LVGL free bytes changed");
    require(lv_mem_test() == LV_RESULT_OK, "LVGL heap integrity check failed");
}

int main()
{
    lv_init();
    lv_mem_monitor_t before{};
    lv_mem_monitor(&before);
    require(before.total_size > 0, "LVGL heap monitor returned no capacity");

    // Deterministic input with enough variation to grow the initial 1024-byte
    // LZW buffer without exceeding the first dictionary's capacity.
    uint8_t input[2048];
    uint32_t rng = 0x12345678;
    for (auto& byte : input) {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        byte = static_cast<uint8_t>(rng);
    }

    std::puts("checking LZW buffer growth and round trip");
    std::fflush(stdout);
    uint32_t bytes = 0, bits = 0;
    auto encoded = tvg::lzwEncode(input, sizeof(input), &bytes, &bits);
    require(encoded != nullptr, "LZW encoder returned no buffer");
    require(bytes > 1024 && bits > 8192, "LZW test did not grow the writer buffer");
    auto decoded = tvg::lzwDecode(encoded, bytes, bits, sizeof(input));
    require(decoded != nullptr, "LZW decoder returned no buffer");
    require(std::memcmp(input, decoded, sizeof(input)) == 0, "LZW round trip changed bytes");
    lv_free(decoded);
    lv_free(encoded);
    require_heap_balance(before);

    std::puts("checking writer destruction without ownership transfer");
    std::fflush(stdout);
    {
        tvg::BitStreamWriter writer;
        writer.appendBitsU64(0x55, 8);
        require(writer.stream != nullptr && writer.getByteCount() == 1,
                "writer did not retain its buffer");
    }
    require_heap_balance(before);
    lv_deinit();

    std::printf("ThorVG allocator: PASS (%u compressed bytes)\n", bytes);
}
