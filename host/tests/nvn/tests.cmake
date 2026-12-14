# The host's NVN layer (tests/README.md): what a submission replays, and the programs a recording keeps.
set(nvn_flags -Wno-unused-function -Wno-unused-parameter -Wno-unused-variable "$<$<COMPILE_LANGUAGE:C>:-std=gnu11>"
    "$<$<COMPILE_LANGUAGE:C>:-fno-strict-aliasing>")
set(nvn_inc "${REPO}/gpu/render" "${REPO}/gpu/vk/compat")
if(NOT WIN32)
  list(APPEND nvn_inc "${REPO}/host/posix")   # (its windows.h)
endif()
ls_test(submit_own SOURCES submit_own.cpp submit_own_replay.cpp submit_own_host.c NO_DOCTEST
        CUTS nvn_own_types nvn_own_host nvn_own_replay_head nvn_own_replay_cases INCLUDES ${nvn_inc} FLAGS ${nvn_flags})
set(nvn_keep SOURCES program_keep.cpp keep_replay.cpp keep_host.c NO_DOCTEST
        CUTS nvn_keep_types nvn_keep_host nvn_keep_posix nvn_keep_head nvn_keep_kept nvn_keep_lower nvn_keep_codes nvn_keep_released
        nvn_keep_bank nvn_keep_payload nvn_keep_do_released nvn_keep_locked nvn_keep_program INCLUDES ${nvn_inc}
        FLAGS ${nvn_flags} -Wall -Wextra)
ls_test(program_keep ${nvn_keep})
# (batch 22: the scene's targets in RGBA16F under PsychoV35, and their wiring)
ls_test(scene_format_rgba16f SOURCES scene_format_rgba16f.c "${REPO}/host/nvn_layout.c" NO_DOCTEST CUTS scene_made_desc
        INCLUDES "${REPO}/host" FLAGS -std=c11 WARN)
# (batch 23-24: a texture's storage size covers the game's widths and level counts)
ls_test(nvn_layout_sizes SOURCES nvn_layout_sizes.c "${REPO}/host/nvn_layout.c" NO_DOCTEST FLAGS -std=gnu11 -O1 -Wall)
# Build the same Rust crate longshot-rs links, alongside the standalone C oracle.
find_program(LS_CARGO cargo)
if(LS_CARGO AND NOT TARGET ls_hos_nvn)
  set(nvn_dir "${CMAKE_BINARY_DIR}/cargo-hos-nvn")
  if(WIN32)
    set(nvn_target --target x86_64-pc-windows-gnullvm)
    set(nvn_lib "${nvn_dir}/x86_64-pc-windows-gnullvm/game/libhos_nvn.a")
    set(nvn_deps ntdll userenv ws2_32 bcrypt)
  else()
    set(nvn_lib "${nvn_dir}/game/libhos_nvn.a")
    set(nvn_deps pthread dl m)
  endif()
  file(GLOB_RECURSE nvn_srcs CONFIGURE_DEPENDS "${REPO}/game/crates/hos-nvn/*")
  add_custom_command(OUTPUT "${nvn_lib}"
    COMMAND "${LS_CARGO}" rustc --locked -p hos-nvn --lib --profile game --crate-type staticlib
            ${nvn_target} --target-dir "${nvn_dir}"
    WORKING_DIRECTORY "${REPO}" DEPENDS ${nvn_srcs} "${REPO}/Cargo.lock" "${REPO}/Cargo.toml" USES_TERMINAL)
  add_custom_target(ls_hos_nvn_build DEPENDS "${nvn_lib}")
  add_library(ls_hos_nvn INTERFACE)
  target_link_libraries(ls_hos_nvn INTERFACE "${nvn_lib}" ${nvn_deps})
  add_dependencies(ls_hos_nvn ls_hos_nvn_build)
elseif(NOT LS_CARGO AND LS_STRICT)
  message(SEND_ERROR "NVN layout parity needs cargo")
endif()
set(nvn_early SOURCES early_calls.c NO_DOCTEST CUTS nvn_early_calls FLAGS -std=gnu11 -O2 -Wno-missing-field-initializers WARN)
set(nvn_device SOURCES device_modes.c NO_DOCTEST CUTS nvn_device_modes FLAGS -std=gnu11 -Wno-unused-function -Wno-unused-parameter WARN)
set(nvn_handle SOURCES texture_handle.c NO_DOCTEST CUTS nvn_texture_handle nvn_register_entries FLAGS -std=c11 -O2)
set(nvn_procs SOURCES procedures.c NO_DOCTEST CUTS nvn_procedures FLAGS -std=gnu11 -O2 -Wno-unused-function WARN)
ls_test(nvn_procedures ${nvn_procs})
ls_test(nvn_procedures_strict ${nvn_procs} ARGS strict)
ls_test(nvn_early ${nvn_early})
set(nvn_watch SOURCES watch_draw.c NO_DOCTEST CUTS nvn_watch_draw INCLUDES ${nvn_inc} FLAGS -std=gnu11 -O2 WARN)
ls_test(watch_draw ${nvn_watch})
if(TARGET ls_hos_nvn)
  ls_test(watch_draw_rust ${nvn_watch} LIBS ls_hos_nvn DEFINES A64_RUNTIME)
  ls_test(nvn_procedures_rust ${nvn_procs} LIBS ls_hos_nvn DEFINES A64_RUNTIME)
  ls_test(nvn_procedures_strict_rust ${nvn_procs} ARGS strict LIBS ls_hos_nvn DEFINES A64_RUNTIME)
  ls_test(device_modes_rust ${nvn_device} LIBS ls_hos_nvn DEFINES A64_RUNTIME)
  ls_test(texture_handle_rust ${nvn_handle} LIBS ls_hos_nvn DEFINES A64_RUNTIME)
  ls_test(nvn_early_rust ${nvn_early} LIBS ls_hos_nvn DEFINES A64_RUNTIME)
  ls_test(nvn_cpu_texels SOURCES texels_parity.c "${REPO}/host/nvn_layout.c" NO_DOCTEST CUTS nvn_cpu_texels
          LIBS ls_hos_nvn FLAGS -std=gnu11 -O2 WARN MUTANTS "omit the guest write mark after readback")
  ls_test(nvn_sync_parity SOURCES sync_parity.c "${REPO}/host/nvn_layout.c" NO_DOCTEST CUTS nvn_sync_calls scene_made_desc
          LIBS ls_hos_nvn FLAGS -std=gnu11 -O2 WARN
          MUTANTS "reuse a stale held count" "omit the wait flush" "restore the full guest timeout after a partial wait"
                  "drop the renderer duration from the present trace")
  # Exercise the full Rust layout bridge here. The other sync executable links the C layout.
  ls_test(nvn_sync_block SOURCES sync_parity.c "${REPO}/host/nvn_layout.c" NO_DOCTEST CUTS nvn_sync_calls scene_made_desc
          ARGS block DEFINES A64_RUNTIME
          LIBS ls_hos_nvn FLAGS -std=gnu11 -O2 WARN)
  ls_test(nvn_layout_parity SOURCES layout_parity.c "${REPO}/host/nvn_layout.c" NO_DOCTEST
          LIBS ls_hos_nvn DEFINES A64_RUNTIME FLAGS -std=gnu11 -O2 WARN MUTANTS "ignore packaged tiles")
  ls_test(nvn_data_records SOURCES data_records.c NO_DOCTEST CUTS bs_types nvn_data_host nvn_data_calls nvn_texture_calls
          LIBS ls_hos_nvn FLAGS -std=gnu11 -O2 WARN
          MUTANTS "use the bytes after the caller changed them" "lose the indirect stride" "truncate barrier flags"
                  "clear the reserved tail of multisample state")
  ls_test(submit_own_rust SOURCES submit_own.cpp submit_own_replay.cpp submit_own_host.c NO_DOCTEST
          CUTS nvn_own_types nvn_own_host nvn_own_replay_head nvn_own_replay_cases INCLUDES ${nvn_inc} FLAGS ${nvn_flags}
          LIBS ls_hos_nvn DEFINES A64_RUNTIME)
  ls_test(program_keep_rust ${nvn_keep} LIBS ls_hos_nvn DEFINES A64_RUNTIME)
  ls_test(null_pool_rust SOURCES null_pool.c NO_DOCTEST CUTS nvn_null_pool nvn_native_ptr FLAGS -std=c11 -O2 -fno-strict-aliasing
          LIBS ls_hos_nvn DEFINES A64_RUNTIME)
  ls_test(buffer_map_rust SOURCES buffer_map.c NO_DOCTEST CUTS nvn_buffer_map FLAGS -std=c11 -O2 -fno-strict-aliasing
          LIBS ls_hos_nvn DEFINES A64_RUNTIME)
  ls_test(buffer_map_zero_size_rust SOURCES buffer_map.c NO_DOCTEST CUTS nvn_buffer_map FLAGS -std=c11 -O2 -fno-strict-aliasing
          LIBS ls_hos_nvn DEFINES A64_RUNTIME ARGS zero-size)
  ls_test(host_tables_rust SOURCES host_tables.c NO_DOCTEST CUTS bs_range nvn_host_tables INCLUDES "${REPO}/gpu/render"
          FLAGS -std=gnu11 -fno-strict-aliasing LIBS ls_hos_nvn DEFINES A64_RUNTIME)
endif()
# (batch 31-32: the array binds check their count and whole span before a read)
ls_test(bind_span SOURCES bind_span.cpp bind_span.c NO_DOCTEST CUTS bs_range bs_types bs_nvn INCLUDES ${nvn_inc}
        FLAGS ${nvn_flags} $<$<COMPILE_LANGUAGE:C>:-O2> NEEDS unix TIMEOUT 300)
ls_test(buffer_map SOURCES buffer_map.c NO_DOCTEST CUTS nvn_buffer_map FLAGS -std=c11 -O2 -fno-strict-aliasing)
ls_test(buffer_map_zero_size SOURCES buffer_map.c NO_DOCTEST CUTS nvn_buffer_map FLAGS -std=c11 -O2 -fno-strict-aliasing ARGS zero-size)
ls_test(null_pool SOURCES null_pool.c NO_DOCTEST CUTS nvn_null_pool nvn_native_ptr FLAGS -std=c11 -O2 -fno-strict-aliasing)
ls_test(device_modes ${nvn_device})
ls_test(tex_builder_guard SOURCES tex_builder_guard.c NO_DOCTEST CUTS nvn_tex_builder FLAGS -std=c11 -O2 -fno-strict-aliasing)
ls_test(texture_handle ${nvn_handle})
ls_test(host_tables SOURCES host_tables.c NO_DOCTEST CUTS bs_range nvn_host_tables INCLUDES "${REPO}/gpu/render" FLAGS -std=gnu11 -fno-strict-aliasing)
ls_test(watch_tex SOURCES watch_tex.cpp watch_tex.c NO_DOCTEST CUTS wt_watch wt_fibers INCLUDES ${nvn_inc}
        FLAGS ${nvn_flags} $<$<COMPILE_LANGUAGE:C>:-O2> NEEDS unix TIMEOUT 300)
# (batch 33-34: EndRecording's log line with the lock and the core let go; a run each: core held or not, line or sweep)
foreach(run "1;0" "0;0" "1;1" "0;1")
  string(REPLACE ";" "_" n "${run}")
  set(nvn_handoff SOURCES rec_log_handoff.c NO_DOCTEST CUTS nvn_rec_index nvn_rec_publish ARGS ${run}
      FLAGS -std=gnu11 -Wno-unused-function -Wno-unused-variable)
  ls_test(rec_log_handoff_${n} ${nvn_handoff})
  if(TARGET ls_hos_nvn)
    ls_test(rec_log_handoff_${n}_rust ${nvn_handoff} LIBS ls_hos_nvn DEFINES A64_RUNTIME)
  endif()
endforeach()
# (batch 33-34: a ramped shadow map's slot, host/shadow_slot.h, and its wiring)
ls_test(shadow_slot SOURCES shadow_slot.c NO_DOCTEST FLAGS -std=c11 -O2 WARN)
