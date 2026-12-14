# GPUI.Calx API guide

GPUI.Calx mirrors GPUI.NET's layered architecture in 13 Calx packages, paired with a Calx-native fluent builder and mounted view API.

## Package dependency layers

1. `gpx`: Core geometry, Oklab/Hsla/Rgba colors, CSS/WPF grid track parsing, UAX #14 line breaking (Unicode 17.0.0), Flexbox and CSS Grid layout, scene batching, CPU software rasterizer with PNG export, keymap and action dispatch, focus, accessibility, reactive `State<T>`, `EntityStore`, fluent `Element`, `gpx.ui` layout shorthands (`div`, `row`, `col`, `vstack`, `hstack`, `grid`, `heading`, `label`, `text`, `spacer`), `View` and `TypedView<M>`, `ViewCx`, `Window`, and `App`.
2. `gpx_platform_headless`: Virtual clock, `HeadlessPlatform`, `HeadlessTextSystem`, and `TestAppContext`.
3. `gpx_platform_mac`, `gpx_platform_linux`, `gpx_platform_windows`, `gpx_platform_web`, `gpx_renderer_wgpu`: Platform and GPU backends.
4. `gpx_components`: Reusable editing and virtualization building blocks (`TextEditModel`, `render_text_input`, `VirtualGridState`).
5. `gpx_kit`: Themeable control library with fluent `Kit` builders (`Kit.from_cx(cx)`, `Kit.dark()`, `Kit.light()`), `KitTheme`, `RovingFocus`, `KeyDisplay`, and 20 controls including virtualized `data_grid`.
6. `gpx_desktop`, `gpx_devtools`, `gpx_testing`, `gpx_lint`: Desktop launcher config, live inspector snapshot and panel, Playwright-style `UiSession`, `MountedSession`, and `Loc` locators, and static architecture linter.

## Building views with `View`, `gpx.ui`, and `Kit`

Implement `View` (or `TypedView<M>` for exhaustive `enum` message matching) and use `Kit.from_cx(cx)` with `vstack([...])`, `hstack([...])`, and `grid(...)`:

```calx
import gpx.element.{Element, UiCommand}
import gpx.ui.{vstack}
import gpx.view.{View, ViewCx}
import gpx_kit.{Kit}
import gpx_testing.{UiSession}

pub struct CounterApp {
    pub count: i32 = 0
}

impl View for CounterApp {
    fn render(self, cx: mut ViewCx) -> Element {
        let k = Kit.from_cx(cx)
        return k.root(
            vstack([
                k.button("Clicks: {self.count}").id("counter-btn").primary().on_click("inc").el(),
                k.button("Decrement").id("dec-btn").secondary().on_click("dec").el(),
            ]).id("counter-root").size_full().center().gap_3().key_context("Counter")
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
```

## Reactive state with `ViewCx`

Create tracked cells with `cx.state(initial, "Name")`, read them inside `render` with `cx.read(self.cell)`, and mutate them with `cx.write(mut self.cell, next)`:

```calx
let fs = cx.read(self.font_size)
```

## Testing mounted views headlessly

`UiSession.mount` renders the initial frame, auto-dispatches commands to `View.update`, and redraws after every click or key press. Use `Loc` (`Loc.button`, `Loc.checkbox`, `Loc.tab`, `Loc.dialog`, `Loc.role`, `Loc.role_named`, `Loc.test_id`) or direct helpers like `click_button` and `expect_button`:

```calx
@test
fn test_counter() ! String {
    var app = UiSession.mount(CounterApp(), 360.0, 240.0, "Counter")
    try app.bind_key("up", "inc", "Counter")
    try app.click_button("Clicks: 0")
    try app.press("up up")
    assert(app.view.count == 3)
    try app.expect_button("Clicks: 3")
}
```

For exhaustive `enum` messages, implement `TypedView<MyMsg>` and mount with `UiSession.mount_typed<MyMsg, MyView>(view, 400.0, 300.0, "Title")`.

## CLI runner (`./gpx`)

Set `CALX_BIN=/path/to/calx` if `calx` is not on your `PATH`, then run:

- `./gpx build-native`: Build `artifacts/native/libgpx_native.a` and `libgpx_native.dylib` on macOS.
- `./gpx check`: Type-check all 13 packages, 9 examples, integration tests, Unicode conformance tests, and the `wasm32` web target.
- `./gpx test`: Run all package unit tests, example tests, integration tests, Unicode 17.0.0 UAX #14 conformance tests, starter template tests, and external consumer tests.
- `./gpx run <example>`: Run one of the 9 examples (`counter`, `actions_todo`, `canvas`, `style_gallery`, `kit_gallery`, `workbench`, `notes`, `inbox`, `testing_sample`).
- `./gpx bench`: Run headless release benchmarks.
- `./gpx lint`: Run `gpx_lint` static and architecture layer checks across all `.calx` files.
- `./gpx api-export` / `./gpx api-check`: Export or check public API snapshots under `api/`.
- `./gpx preview [out.png]`: Render a sample Kit card via the CPU software rasterizer and save a PNG.
- `./gpx verify-packages`: Verify licenses, manifests, API snapshots, template, consumer smoke package, and `wasm32` check.
