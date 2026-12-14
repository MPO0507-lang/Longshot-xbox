// mesh_capture_spirv.h alone (#1449, the mesh capture): each module named is patched (a task module with patch_task, a
// mesh module with patch_mesh, by its execution model) and written beside it as <name>.cap.spv, for spirv-val.
//   (ctest runs it with no module; by hand: bin/gpu/vk/tests/mesh_capture_spirv <module.spv> ...)
// The modules come out of a local program cache (game data: they stay local).
#include "std_all.h"

#include "mesh_capture_spirv.h"

int main(int argc, char** argv) {
    int bad = 0;
    for (int i = 1; i < argc; i++) {
        std::vector<uint32_t> in, out;
        FILE* f = fopen(argv[i], "rb");
        if (!f) { printf("%s: not read\n", argv[i]); bad++; continue; }
        fseek(f, 0, SEEK_END);
        in.resize((size_t)ftell(f) / 4);
        fseek(f, 0, SEEK_SET);
        const size_t got = fread(in.data(), 4, in.size(), f);
        fclose(f);
        const char* why = "";
        const bool task = got == in.size() && mesh_capture_spirv::patch_task(in, out, &why);
        const char* why_mesh = "";
        if (!task && (got != in.size() || !mesh_capture_spirv::patch_mesh(in, out, &why_mesh))) {
            printf("%s: left alone: as a task module: %s; as a mesh module: %s\n", argv[i], why, why_mesh);
            continue;
        }
        const std::string to = std::string(argv[i]) + ".cap.spv";
        f = fopen(to.c_str(), "wb");
        if (!f || fwrite(out.data(), 4, out.size(), f) != out.size()) { printf("%s: not written\n", to.c_str()); bad++; }
        if (f) fclose(f);
        printf("%s: patched as a %s module, %zu -> %zu words\n", argv[i], task ? "task" : "mesh", in.size(), out.size());
    }
    return bad;
}
