# Agent instructions for GPUI.Calx apps

- Keep UI views pure: do not call `notify()` inside `render()`.
- Give every interactive or scrollable `Element.div()` a stable `.id(...)`.
- Test view interactions with `gpx_testing.UiSession` before adding platform-specific code.
- Run `calx test` after edits to verify zero leaks and zero unused bindings.
