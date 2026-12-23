idf_component_register(SRCS "panel.c" "download.c" PRIV_REQUIRES esp_hal_uart esp_system esp_timer heap esp_driver_gpio esp_driver_spi esp_lcd)
target_link_libraries(${COMPONENT_LIB} PUBLIC "${CMAKE_CURRENT_LIST_DIR}/../target/riscv32imc-unknown-none-elf/release/libpfd.a")
foreach(symbol lv_draw_rect lv_draw_line lv_draw_label lv_draw_triangle
               lv_draw_sw_fill lv_draw_sw_line lv_draw_sw_label lv_draw_sw_triangle)
    target_link_libraries(${COMPONENT_LIB} INTERFACE "-Wl,--wrap=${symbol}")
endforeach()
