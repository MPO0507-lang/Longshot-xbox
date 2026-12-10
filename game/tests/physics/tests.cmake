# The production EPA adapter and its kernels, built with the same floating-point options as the crate.
set(physics_kernels "${REPO}/game/crates/physics/kernels")
set_source_files_properties("${physics_kernels}/physics_vbox.c" PROPERTIES
                            COMPILE_OPTIONS "-ffp-model=strict;-ffp-contract=off")
if(WIN32)
  set(physics_native_platform windows)
else()
  set(physics_native_platform linux)
endif()
ls_test(physics_native SOURCES native.cpp native_fixture.c "${physics_kernels}/physics_native.c"
        "${physics_kernels}/physics_epabox.c" "${physics_kernels}/physics_vbox.c"
        INCLUDES "${REPO}/builder/rt" "${REPO}/game/crates/native-hook/include"
        FLAGS -O2 $<$<COMPILE_LANGUAGE:C>:-std=gnu11> $<$<COMPILE_LANGUAGE:C>:-ffp-contract=off>
        $<$<COMPILE_LANGUAGE:C>:-fno-strict-aliasing> NEEDS ${physics_native_platform} NO_DOCTEST)
