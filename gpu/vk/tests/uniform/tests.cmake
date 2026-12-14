# The uniform updates' and snapshot's checks (tests/README.md): the update gap and word cache, the batched flush, the
# snapshot's GPU-write guard, and their wiring.
set(ub_history_cuts ub_update_struct ub_lifecycle ub_history ub_owner_defs ub_owner_table)
set(ub_words_case SOURCES ub_words.cpp CUTS ${ub_history_cuts} ub_publication ub_gap_fn ub_word_cache FLAGS -O2 WARN)
ls_test(ub_words ${ub_words_case})
if(LS_CARGO)
  ls_test(ub_words_rust ${ub_words_case} LIBS ls_hos_nvn DEFINES LS_NVN_PARITY)
endif()
set(ub_update_case SOURCES ub_update_batch.cpp CUTS dw_buffer_ref ${ub_history_cuts} inline_work_note inline_work_wrappers
        inline_full_barrier ub_batch NEEDS vulkan_headers FLAGS -O1 -Wno-missing-field-initializers -Wno-unused-parameter)
ls_test(ub_update_batch ${ub_update_case})
if(LS_CARGO)
  ls_test(ub_update_batch_rust ${ub_update_case} LIBS ls_hos_nvn DEFINES LS_NVN_PARITY)
endif()
ls_test(ub_gpu_writes SOURCES ub_gpu_writes.cpp CUTS ub_gpu_write_guard WARN)
