# GPUI.Calx

Calx port of [GPUI.NET](https://github.com/jvz-devx/GPUI.NET) based on upstream `main` commit `30881097d08623ce5951654b5939bf374140d33f`, compiled and verified with the [Calx](https://github.com/ellipog/calx) compiler.

## Repository layout

- `packages/gpx`: Core UI framework (geometry, Oklab color, styling, CSS/WPF grid tracks, UAX #14 line breaking for Unicode 17.0.0, Flexbox and CSS Grid layout, scene batching, skyline atlas, CPU software rasterizer with PNG export, keymaps, input, focus, accessibility, `EntityStore`, reactive `State<T>`, fluent `Element`, `Window`, `App`).
- `packages/gpx_platform_headless`: Virtual clock, headless platform, and `TestAppContext`.
- `packages/gpx_platform_mac` + `native/`: Objective-C/Metal/CoreText/AppKit native shim (`libgpx_native.a`) and flat C ABI bridge (`native/src/gpx_calx_bridge.c`).
- `packages/gpx_renderer_wgpu` + `packages/gpx_cross_native` + `native/gpx_cross_rs`: Hardware `wgpu` 24 GPU renderer (all 9 `gpx.wgsl` pipelines), `cosmic-text` + `swash` text shaping/rasterization, `winit` live windowing, `accesskit_winit` accessibility, and `arboard` clipboard bound via [uniffi-bindgen-calx](https://github.com/jvz-devx/uniffi-bindgen-calx).
- `packages/gpx_platform_linux`, `packages/gpx_platform_windows`, `packages/gpx_platform_web`: Cross-platform desktop hosts (Linux Wayland/X11, Windows Win32/DX12/Vulkan) and freestanding WebAssembly + WebGPU/Canvas browser runtime (`artifacts/web/gpx_web.wasm`, zero host imports).
- `packages/gpx_components`: `TextEditModel`, `render_text_input`, and `VirtualGridState`.
- `packages/gpx_kit`: Themeable control kit (20 controls, `RovingFocus`, `KeyDisplay`, 100k-row virtualized `kit_data_grid`).
- `packages/gpx_desktop`, `packages/gpx_devtools`, `packages/gpx_testing`, `packages/gpx_lint`: Launcher config, live inspector, Playwright-style UI testing, and static architecture linter.
- `examples/`: All 9 GPUI.NET examples (`counter`, `actions_todo`, `canvas`, `style_gallery`, `kit_gallery`, `workbench`, `notes`, `inbox`, `testing_sample`).
- `tests/`: Integration suite and official Unicode 17.0.0 `LineBreakTest.txt` conformance suite.
- `bench/`: Release headless benchmark runner.
- `tools/`: Unicode line break generator (`tools/linebreakgen/generate.py`), public API snapshot checker (`tools/api_tool/api_export.calx`), preview PNG tool (`tools/preview/preview.calx`), and lint CLI (`tools/gpx_lint_cli.calx`).
- `templates/gpx-app/`: Starter application template.
- `packaging/`: Consumer smoke test and package verification scripts.

## Use in your project (`calx.toml`)

Add `gpui_calx` as a Git dependency (no manual `make` or `cargo` build needed on macOS or headless hosts — the Objective-C/Metal shim compiles automatically via `[c.macos]`):

```toml
[package]
name = "hello_gpui"
version = "0.1.0"

[dependencies]
gpui_calx = { git = "https://github.com/jvz-devx/GPUI.Calx.git", tag = "v0.1.0" }
```

```calx
import gpui_calx.{AppView, Element, Kit, UiCommand, ViewCx, mount_app, run_app, vstack}

struct CounterApp {
    count: i32 = 0
}

impl AppView for CounterApp {
    fn render(self, cx: mut ViewCx) -> Element {
        let k = Kit.from_cx(cx)
        return k.root(
            vstack([
                k.button("Clicks: {self.count}").id("inc").primary().on_click("inc").el(),
                k.button("Decrement").id("dec").secondary().on_click("dec").el(),
            ]).size_full().center().gap_3()
        )
    }

    fn update(mut self, cmd: UiCommand, cx: mut ViewCx) {
        if cmd.is_action("inc") {
            self.count += 1
            cx.notify()
        } else if cmd.is_action("dec") {
            self.count -= 1
            cx.notify()
        }
    }
}

fn main() {
    _ = run_app(CounterApp(), "Counter", 360.0, 240.0)
}

@test
fn test_counter() ! String {
    var app = mount_app(CounterApp(), 360.0, 240.0, "Counter")
    try app.click_button("Clicks: 0")
    assert(app.view.inner.count == 1)
    try app.expect_button("Clicks: 1")
}
```

Run `calx run main.calx -- --live` to open an interactive window, or `calx test main.calx` to run headless UI tests.

## Quick start (developing this repo)

```sh
export CALX_BIN=/path/to/calx   # omit if calx is on PATH
./gpx build-cross               # optional: cross-platform Rust engine (wgpu, cosmic-text, winit, accesskit)
./gpx build-web                 # optional: freestanding WebAssembly bundle (artifacts/web/gpx_web.wasm)
./gpx test                      # all 78 tests (facade, packages, examples, Unicode 17.0.0, WASM/Chrome, Rust)
./gpx verify-packages           # licenses, API snapshots, template, consumer, wasm32
./gpx lint                      # static and architecture checks
./gpx bench                     # release headless benchmarks
./gpx run kit_gallery -- --live # launch interactive native window (add GPX_RENDERER=wgpu for wgpu/winit)
```

## Benchmarks

Measured with `./gpx bench` (`calx run --release bench/headless_bench.calx`) on Apple Silicon macOS:

| Workload | Result |
|---|---:|
| Layout and scene build (64-cell CSS Grid) | 0.062 ms/frame |
| CPU software rasterizer (320x240) | 0.027 ms/frame |
| Unicode 17.0.0 UAX #14 line break | 0.00055 ms/call |
| 100,000-row virtualized grid frame | 0.076 ms/frame |

## Documentation

- [Parity inventory](docs/PARITY.md)
- [Native interop, adaptations, and gaps](docs/INTEROP_AND_GAPS.md)
- [API guide](docs/API-GUIDE.md)

## Licensing and notices

- MIT License: [LICENSE](LICENSE)
- Third-party notices: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
- Security policy: [SECURITY.md](SECURITY.md)
- Unicode Character Database 17.0.0 data: [tools/linebreakgen/LICENSE.unicode](tools/linebreakgen/LICENSE.unicode)
- wgpu and webgpu-headers notices: `native/wgpu/licenses/`
