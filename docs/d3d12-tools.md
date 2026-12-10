# Direct3D 12: tools

The Direct3D 12 back end's diagnostics (`gpu/d3d12/d3d_diag.cpp`), and the tools they feed. No tool is a dependency: each
is loaded when a switch asks for it, and one that is missing is logged and left out. Their switches are the
`RX_D3D12_*` rows in `gpu/vk/switches.def` (the diagnostics ship off); the renderer's own switch rows are the source of
truth for a default.

## 1. PIX

PIX on Windows (installed under `Program Files`) captures one frame. `RX_D3D12_PIX=<file.wpix>` loads PIX's capturer and
takes the frame the draw log names (`RX_D3D12_LOG_DRAWS=<n>` or `RX_D3D12_LOG_DRAWS_BUSY`), then ends the capture at the
present after it. The back end's objects and passes are named, and its markers (`RX_D3D12_MARKERS`) show in the capture.

`gpu/d3d12/tools/pix_read.py` reads a `.wpix` capture's draw calls and resources without PIX installed;
`pix_timing.ps1` runs a capture and keeps its timing.

## 2. RenderDoc

`RX_D3D12_RENDERDOC=<path template>` loads RenderDoc's `renderdoc.dll` (or the one `RX_D3D12_RENDERDOC_DLL` names) and
captures the draw log's frame to the template's path, as PIX's capture is taken. `gpu/d3d12/tools/rdc_check.py` opens the
capture and reports the draws and their state; `rdc_compare.py` compares two captures of the same frame.

## 3. The debug layer and GPU-based validation

`RX_D3D12_DEBUG=1` enables the Direct3D 12 debug layer; `=2` adds GPU-based validation (Windows' Graphics Tools); `=3`
validates the draw log's frame alone (`RX_D3D12_LOG_DRAWS` or `_DRAWS_BUSY`), with the other command lists' shaders patched to
track resource states only (`3:none` leaves them unpatched). The layer's messages are logged as they come.

## 4. DRED

`RX_D3D12_DRED` makes a removed device log the allocations at a page fault's address and leave a mark in `cache/`; the
next start (or `=1`) also turns DRED's breadcrumbs on, once: each unfinished command list's operations around the one that
failed, and the pass it was in when `RX_D3D12_MARKERS` is on. `=0` turns DRED off.

## 5. GPU times, markers and dumps

- `RX_D3D12_GPU_TIMES=<presents>` puts timestamps at each pass's edges and logs a report every `<presents>` presents,
  with the GPU's idle between command lists and how much of it was the replay's.
- `RX_D3D12_MARKERS=1` marks the replay's passes as PIX events (2 marks each draw and dispatch too); PIX, RenderDoc and
  DRED show them.
- `RX_D3D12_DUMP_TARGETS` dumps the draw log's frame's targets as the list left them.
- `RX_D3D12_DUMP_SPV` and `RX_D3D12_DUMP_DXIL` write each stage's SPIR-V and DXIL containers to a folder; `dxc -dumpbin`
  disassembles the DXIL and `dxv` validates it.
- `RX_D3D12_BLOCKS=<program key>` has one program's shader count the threads that start each block, and logs the counts
  of the draw log's frame's first dispatch, for reading a program's branches.
