idf_component_register(SRCS "host.c" "indicator.c" REQUIRED_IDF_TARGETS esp32c3
                       PRIV_REQUIRES esp_timer esp_driver_gpio esp_driver_spi esp_lcd)

# Never link an S31 or Spike archive into this board's image.
if(NOT EXISTS "${EMBEDTS_APP}/libembedts_app.a")
    message(FATAL_ERROR "Set EMBEDTS_APP to the absolute path of the headless staticlib bundle")
endif()
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${EMBEDTS_APP}/capabilities.json")
file(READ "${EMBEDTS_APP}/capabilities.json" manifest)
string(JSON triple GET "${manifest}" target)
string(JSON abi GET "${manifest}" c_abi)
if(NOT triple STREQUAL "riscv32imc-unknown-none-elf" OR NOT abi EQUAL 1)
    message(FATAL_ERROR "Expected an RV32IMC EmbedTS C ABI v1 bundle")
endif()
target_include_directories(${COMPONENT_LIB} PRIVATE "${EMBEDTS_APP}")
target_link_libraries(${COMPONENT_LIB} PRIVATE "${EMBEDTS_APP}/libembedts_app.a")
