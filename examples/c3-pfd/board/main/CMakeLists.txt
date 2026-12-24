idf_component_register(SRCS "panel.c" "download.c" "sensors.c" PRIV_REQUIRES esp_hal_uart esp_system esp_timer heap esp_driver_i2c esp_driver_gpio esp_driver_spi esp_lcd)
# The Rust archive follows libmain. Pull the C bridge into the link before
# resolving Rust's reference, even when no other C unit calls it.
target_link_options(${COMPONENT_LIB} INTERFACE "-Wl,-u,pfd_snapshot")
target_link_libraries(${COMPONENT_LIB} PUBLIC "${CMAKE_CURRENT_LIST_DIR}/../target/riscv32imc-unknown-none-elf/release/libpfd.a")
foreach(symbol lv_draw_rect lv_draw_line lv_draw_label lv_draw_triangle
               lv_draw_sw_fill lv_draw_sw_line lv_draw_sw_label lv_draw_sw_triangle)
    target_link_libraries(${COMPONENT_LIB} INTERFACE "-Wl,--wrap=${symbol}")
endforeach()
if(PFD_LIVE_COMPARE)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE PFD_LIVE_COMPARE=1)
endif()
if(PFD_FRAME_TRACE)
    if(PFD_LIVE_COMPARE)
        message(FATAL_ERROR "Select only one frame pacing experiment")
    endif()
    target_sources(${COMPONENT_LIB} PRIVATE "frame_trace.c")
    target_compile_definitions(${COMPONENT_LIB} PRIVATE PFD_FRAME_TRACE=1)
endif()
