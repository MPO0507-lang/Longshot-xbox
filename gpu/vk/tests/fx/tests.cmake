# The script mods' screen effects in the renderer (tests/README.md; docs/modding/gfx.md).
ls_test(fx_template SOURCES fx_template.cpp fx_spirv_c.c)
ls_test(fx_template_glsl SOURCES fx_template.cpp fx_spirv_c.c DEFINES FX_GLSL NEEDS glslang)
ls_test(fx_list SOURCES fx_list.cpp INCLUDES "${REPO}/gpu/vk")
ls_test(fx_headers SOURCES fx_headers.cpp NEEDS glslang)
ls_test(crt_raster SOURCES crt_raster.cpp INCLUDES "${REPO}/gpu/vk" WARN)
ls_test(fx_depth SOURCES fx_depth.cpp INCLUDES "${REPO}/gpu/vk" WARN)
set(rgb9e5_case SOURCES fx_rgb9e5.cpp CUTS fx_e5_effects fx_e5_texture fx_e5_load fx_e5_store FLAGS -Wall -Wextra)
ls_test(fx_rgb9e5 ${rgb9e5_case})
ls_test(fx_rgb9e5_swap ${rgb9e5_case} DEFINES FX_SWAP)
find_program(LS_CARGO cargo)
if(LS_CARGO)
  ls_test(fx_rgb9e5_rust ${rgb9e5_case} LIBS ls_hos_nvn DEFINES LS_NVN_PARITY)
  ls_test(fx_rgb9e5_swap_rust ${rgb9e5_case} LIBS ls_hos_nvn DEFINES FX_SWAP LS_NVN_PARITY)
endif()
# (batch 19-20: ReShade's preset list changed while the game runs; the real fx_packs.cpp and fx_files.cpp over a stand-in host)
ls_test(reshade_hot_reload SOURCES reshade_hot_reload.cpp "${REPO}/gpu/vk/reshade/fx_packs.cpp" "${REPO}/gpu/vk/reshade/fx_files.cpp"
        INCLUDES "${CMAKE_CURRENT_LIST_DIR}/reshade_stand_in" "${REPO}/gpu/vk/reshade"
        CUTS rh_game_structs rh_request rh_prepared rh_state rh_runtime_fns rh_select rh_settings FLAGS -O1 -Wno-deprecated-declarations)
