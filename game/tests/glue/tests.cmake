# Match the game's clang flags for the leaves, then vary the CPU level and optimisation.
if(CMAKE_SYSTEM_PROCESSOR MATCHES "^(x86_64|AMD64|amd64)$")
  set(glue_kernels "${REPO}/game/crates/glue/kernels")
  function(glue_kernel_check name cpu opt)
    ls_test(${name}
      SOURCES kernels.cpp kernels_fixture.c "${glue_kernels}/glue_kernels.c"
      INCLUDES "${glue_kernels}" WARN
      FLAGS "$<$<COMPILE_LANGUAGE:C>:-std=gnu11>" "$<$<COMPILE_LANGUAGE:C>:-fno-exceptions>"
            "$<$<COMPILE_LANGUAGE:C>:-ffp-contract=off>" "$<$<COMPILE_LANGUAGE:C>:-fno-strict-aliasing>"
            "$<$<COMPILE_LANGUAGE:C>:-march=${cpu}>" "$<$<COMPILE_LANGUAGE:C>:${opt}>"
      ${ARGN})
  endfunction()

  glue_kernel_check(glue_kernels native -O2 DEFINES GLUE_DIGEST_REFERENCE)
  set_tests_properties(game/glue_kernels PROPERTIES FIXTURES_SETUP glue_kernels_digest)
  # The C++ driver is built at baseline and checks CPUID before calling the v2 C fixture.
  glue_kernel_check(glue_kernels_v2 x86-64-v2 -O2 DEFINES GLUE_NEEDS_V2 LABELS may_skip)
  glue_kernel_check(glue_kernels_x86_64 x86-64 -O2)
  glue_kernel_check(glue_kernels_o0 x86-64 -O0)
  set_tests_properties(game/glue_kernels_v2 game/glue_kernels_x86_64 game/glue_kernels_o0
    PROPERTIES FIXTURES_REQUIRED glue_kernels_digest)
endif()
