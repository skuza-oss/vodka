# AMD shader compiler workaround

Some Radeon drivers crash in `amdxc64.dll` while Vodka creates a D3D12
pipeline from translated compute DXIL. On an RX 7600 XT, the native shader
`a1266cc7391ae0d6` crashed in Vodka's isolated `translate --pipelines`
check, but the same native shader compiled when translated by the AMD build.
At least three other compute shaders caused the same driver crash in sequence.

`tools/prepare-amd-compute.py` uses the locally cached native shaders and an
installed AMD-compatible `larp.exe` to create Vodka shader replacements. It
does not ship game shaders or translated DXIL. Run it with both programs closed:

```powershell
python tools/prepare-amd-compute.py `
  --cache '.../Vodka/cache/pipelines/created-shaders.bin' `
  --amd-larp '.../larp-amd/release/larp.exe' `
  --amd-replacements '.../larp-amd/shader-replace' `
  --vodka-replacements '.../Vodka/shader-replace' `
  --work-dir '.../amd-work'
```

Use actual paths for the installation. The tool keeps its inputs, translated
DXIL and a translation log in `--work-dir`, so a new game update can be
processed again. The Vodka cache and AMD build's files are read, not changed.
If the game crashes on a graphics shader, this compute-only workaround will
not cover it; the pipeline trace can identify its hash.

## Finding a crashing pipeline

Set `LARP_TRACE_AMD_PIPELINES=1` on an AMD device. Each pipeline compile logs
`AMD pipeline compile starting` with its key and shader hashes, then
`AMD pipeline compile finished` with the same key. After a crash, the keys that
started but did not finish are the pipelines the driver was compiling; pass
their shader hash to `LARP_LEAVE_OUT` to confirm.
