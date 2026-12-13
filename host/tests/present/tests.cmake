# The present (tests/README.md): its hook sites' callbacks (host/nvn_native.c), HOS_PRESENT_TRACE, and the sites' rows.
set(present_sites SOURCES sites.c NO_DOCTEST CUTS present_nowait present_queue_mark INCLUDES "${REPO}/gpu/vk/compat"
    FLAGS -std=gnu11 -Wno-unused-function -Wno-unused-variable WARN)
ls_test(present_sites ${present_sites})
ls_test(present_sites_polled ${present_sites} ARGS polled ENV HOS_PRESENT_NOWAIT=0)
ls_test(present_sites_flags ${present_sites} ARGS flags)
if(TARGET ls_hos_nvn)
  list(APPEND present_sites LIBS ls_hos_nvn DEFINES A64_RUNTIME)
  ls_test(present_sites_rust ${present_sites})
  ls_test(present_sites_polled_rust ${present_sites} ARGS polled ENV HOS_PRESENT_NOWAIT=0)
  ls_test(present_sites_flags_rust ${present_sites} ARGS flags)
endif()
ls_test(present_trace SOURCES trace.cpp NO_DOCTEST CUTS trace_pacing_type trace_vi trace_present trace_close_win trace_quit_win
        trace_stop_win FLAGS -Wno-unused-function -Wno-unused-variable WARN TIMEOUT 60)
