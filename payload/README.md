# payload

SnowLuma native artifacts, vendored as an addon/library pair per platform.

- `linux-x64/`, `linux-arm64/`: `snowluma-*.node` (injector, N-API) + `snowluma-*.so` (payload)
- `win32-x64/`: `snowluma-win32-x64.node` + `snowluma-win32-x64.dll`

The addon is loaded by the Node injector host (`scripts/node-injector/injector.mjs`);
the library is the payload passed to `loadModuleManualAsync`.

`manifest.json` records sha256, git blob ids, sizes and the source mirror.
Never mix a `.node` from one build with a `.so`/`.dll` from another: the loader
validates exports and the exception-table layout.
