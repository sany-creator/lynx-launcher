# Native input and IME bridges

For the launcher's pinned Linux implementation, see [Linux native input](#linux-native-input).
The platform comparison uses the released 0.3.0 baseline.

Scope: `lynx-host`, `lynx-dioxus`, `lynx-dom` and `lynx-renderer` at
LynxRust `v0.3.0` (the crates.io 0.3.0 sources resolved by `cargo metadata`
match the tag), plus LynxEngine commit
[`fb3beae2`](https://github.com/lynx-family/lynx/tree/fb3beae2f0d2f7e536b686fb551f1d4723d14eef)
with the 18-patch series from
[`patches/lynx/series`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/patches/lynx/series)
(no patch in the series adds or modifies IME/text-input handling). **Proven**
means observable in the cited source or build arguments; **unverified** means
runtime/device behavior that was not exercised here.

Linux is the only host with an application-level text input API:
`WindowInput::{Text, Preedit}` and `WindowConfig::{on_input, ime_cursor_area}`
are all `#[cfg(target_os = "linux")]`
([lib.rs](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/lib.rs#L484-L515)).

## Summary

| Platform | 0.3.0 host path | Native IME/text path found | Gap |
| --- | --- | --- | --- |
| macOS | Windowed AppKit + Clay embedder | Clay's `FlutterTextInputPlugin` (`NSTextInputContext` / `NSTextInputClient`) for engine editable views | Host crate has no application keyboard/text callback and never loads `lynx_view_register_ime_handler`; custom launcher text fields have no bridge |
| Windows | `winit` + `softbuffer` driving the **windowless** renderer | Host enables winit IME, forwards `Ime::Commit` as synthetic key down/up, and positions the IME via winit | No preedit forwarding; windowless C API has no composition/editing-state channel; engine's Win32 IMM path is in the unused windowed renderer |
| Android | Thin JNI bridge to `LynxView` | Example Kotlin behavior backs `<input>` with a native `EditText` + `InputMethodManager` | Bridge lives in `examples/android`, not `lynx-host`; upstream xelement input module is not in the prebuilt AAR tasks; no device/emulator CI |
| Linux | Wayland layer-shell / winit | Clay `input` works with a prototype host bridge | Released overlays only send keyboard input to the application. Inline composition needs additional engine support. |

## Linux: 0.3.0 baseline

Tested a minimal Dioxus `input` with `"focus": true`, `onfocus` and
`oninput`, with no custom editor. The `on_input` callback only logged host
events. Tests used the Linux x86-64 SDK `lynx-sdk-fb3beae2-429158e2`, isolated
Mutter + Niri sessions and Fcitx5/Rime. Enter `abc`, press Backspace, then
type `nihao` and choose the first candidate with Space. Compare the Wayland
trace, host events, `oninput` values and compositor screenshots.

| Configuration | Observed result |
| --- | --- |
| Stock winit, software | Focus and IME activation worked. Plain letters reached the host but did not populate the field. The Chinese commit produced `oninput("你好")`. |
| Stock overlay, software | The field received focus. Without `ime_cursor_area`, text-input-v3 was not enabled. With it, the host received preedit and commit. Neither case produced native `oninput`. |
| Experimental overlay, software and EGL | No static IME area. The field requested text input. `oninput` reported `a`, `ab`, `abc`, `ab`, `ab你好`. Candidates were visible, inline `ni hao` was absent. |

The experiment changed a temporary copy of `lynx-host` only. It forwarded
committed UTF-8 via `dispatch_synthesized_text`, Backspace as a key pair,
and native focus and rectangle callbacks to Wayland. With software rendering,
successive screenshots showed the built-in caret blinking. Clicking after
`a` in `abc` and typing `x` produced `axbc`. Some isolated sessions reported
a portal directory cleanup error after the test driver exited successfully.

Relevant paths in version 0.3.0:

- [Layer input](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/linux.rs#L1710-L1738)
  dispatches keys to the application. [winit](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/linux.rs#L2903-L2910)
  forwards physical keys and synthesizes text only on IME commit.
- [IME activation](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/linux_layer_shell.rs#L590-L616)
  requires a configured rectangle. Engine [focus and caret updates](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/linux.rs#L2811-L2825)
  only reach winit. [Caret and marked-text callbacks](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/linux.rs#L1195-L1227)
  share a destination and ignore the editable transform. The probe observed
  successive rectangles with different origins. A production bridge must
  resolve surface-local coordinates before updating candidate placement.

### Linux native input

The Linux host requests IME activation on focus. Patch `0019` reports the
caret rectangle after painting. The host sends committed UTF-8 through
the existing synthesized key path. Preedit is observed through `on_input`
to guard shortcuts during candidate selection. The native field and
`oninput` search results only reflect committed text.
Escape creates a fresh field when clearing a nonempty query.

The launcher handles Emacs shortcuts locally. A raw `selectionchange`
listener tracks Clay's UTF-16 selection. `LynxBridge::post_with_context`
looks up the current `#query` element and invokes `setSelectionRange` for
movement or `setValue` with an `index` for replacements. Shortcut edits
are skipped during preedit.

In isolated Niri sessions, verify that `ab` stays visible during composition
and becomes `ab你好` on commit. In Launcher, cancel `ni` and verify the
query remains empty. Commit `你好` with Space and launch the match with Enter.
The 0.3.0 source analysis below describes the released SDK.

### Search field alignment check

In an isolated Wayland session capture the empty search field after the
entrance transition, then paste `搜索应用` and capture the same region.
Compare the glyph bounds excluding the mint caret. At 1× scale the first
glyph and baseline should stay within one pixel. Repeat after clearing the
query with Escape. Compare identical text because Latin and CJK glyphs
can have different ink bounds even on the same baseline.

## Shared engine hooks and paths

### Windowless renderer: key events only

The windowless C API exposes
`lynx_windowless_renderer_send_key_event` plus engine-to-host callbacks for
clipboard, cursor, `show_text_input`, caret/marked-text rects, cursor position
and editable transform
([`lynx_windowless_renderer_capi.h`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/embedder/public/capi/lynx_windowless_renderer_capi.h#L245-L282)).
A key event carries `type`, physical/logical key codes, a `character` string
and `synthesized`
([`lynx_types.h`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/embedder/public/capi/lynx_types.h#L683-L719));
there is no preedit/composing field and no host-to-engine editing-state call.

On the engine side, `ClayHeadlessEngine` wires those callbacks to the headless
delegate, but its `SetTextInputClient` only records a client id and
`ClearTextInputClient` clears it; the headless dispatch table does not install a
`set_editing_state_callback`
([`clay_headless_engine.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/headless/clay_headless_engine.cc#L147-L170),
[`#L348-L354`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/headless/clay_headless_engine.cc#L348-L354);
the embedder only forwards it when non-null:
[`platform_view_embedder.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/embedder/platform_view_embedder.cc#L182-L193)).
`LynxUIRendererWindowless::RegisterIMEHandler` is a no-op
([`lynx_ui_renderer_windowless.h`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/embedder/windowless/lynx_ui_renderer_windowless.h#L51-L54)).
Its `InsertText` implementation synthesizes a DOWN/UP key pair with the text as
the DOWN character
([`lynx_ui_renderer_windowless.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/embedder/windowless/lynx_ui_renderer_windowless.cc#L282-L299)).

The only public text insertion hook found is the **DevTool event-simulation**
API (`lynx_view_set_event_simulation_callbacks` /
`lynx_insert_text_fn`)
([`lynx_view_capi.h`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/embedder/public/capi/lynx_view_capi.h#L188-L206),
[`lynx_template_renderer.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/embedder/core/lynx_template_renderer.cc#L928-L932)).
It is not an IME composition API.

### Engine editable views (`input` / `textarea`)

Clay registers `input`, `textarea`, `x-input`, `x-textarea`, `x-input-ng` and
`x-textarea-ng` only when `ENABLE_CLAY_TEXT_INPUT` is defined and
`ENABLE_CLAY_LITE` is not
([`builtin_views.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/ui/component/builtin_views.cc#L9-L17),
[`#L78-L87`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/ui/component/builtin_views.cc#L78-L87)).
Defaults are `enable_clay_lite = false` and `enable_clay_text_input = true`
([`config.gni`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/common/config.gni#L15),
[`#L50-L55`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/common/config.gni#L50-L55)).
The v0.3.0 SDK script sets `enable_clay_standalone = true`,
`enable_clay = true`, `is_headless = true` for macOS and Windows without
overriding either input flag, so source build arguments imply text input is
compiled in; the prebuilt binaries themselves were not inspected (**unverified**)
([`build-lynx-sdk.sh`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/scripts/build-lynx-sdk.sh#L271-L300),
[`#L667-L680`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/scripts/build-lynx-sdk.sh#L667-L680)).

`EditableView` calls `SetClient` / `SetEditableTransform` / `SetEditingState` /
`Show` on focus
([`editable_view.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/ui/component/editable/editable_view.cc#L1078-L1094)),
emits `input` with `value`, `selectionStart`, `selectionEnd`, `isComposing`
([`#L641-L653`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/ui/component/editable/editable_view.cc#L641-L653)),
and implements `OnCommitText` / `OnComposingText`
([`#L655-L676`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/ui/component/editable/editable_view.cc#L655-L676)).
On desktop/headless, ordinary key events with characters are returned unhandled
("PC IME will handle it"); only events marked `synthesized` insert text through
`HandleSynthesizedKeyEvent`
([`#L736-L870`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/ui/component/editable/editable_view.cc#L736-L870)).
The internal composition callback (`OnComposingText`) exists, but no wire path
was found from the windowless C API to it.

`lynx-dom` passes `<input>` through unchanged
([`mapping.rs`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-dom/src/mapping.rs#L5-L14));
Dioxus `oninput` form data reads `value`/`text` from the event JSON, while
keyboard and composition payloads are empty
([`events.rs`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-dioxus/src/events.rs#L323-L355),
[`#L601-L620`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-dioxus/src/events.rs#L601-L620)).
The 20-primitive `LynxRendererApi` itself has no key, text-input or IME
operations
([`lynx-renderer-sys`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-renderer-sys/src/lib.rs#L300-L339)).

### `lynx_view_register_ime_handler`

The C API documents this as registering an IME/keyboard-event handler; setting
it to `NULL` releases it
([`lynx_view_capi.h`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/embedder/public/capi/lynx_view_capi.h#L175-L181)).
It is a raw key-event redirection hook, not an IME client:

- **macOS (windowed):** `requestIME:` stores a raw `NSEvent*` callback. When
  set, `ClayViewProvider` sends `keyDown`/`keyUp`/`flagsChanged` to it and
  returns before `FlutterTextInputPlugin` and the keyboard manager; mouse events
  still go to Clay
  ([`ClayViewProvider.mm`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/darwin/macos/framework/Source/ClayViewProvider.mm#L793-L818),
  [`LynxUIRenderer.mm`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/darwin/macos/common/LynxUIRenderer.mm#L437-L443)).
  The embedder must then handle text/IME itself.
- **Windows (windowed):** `RegisterIMEHandler` posts `kRequestIME`; the window
  procedure stores the callback and routes `WM_IME_*`, `WM_CHAR` and
  `WM_KEY*` messages to it instead of the built-in IME/keyboard handlers
  ([`lynx_ui_renderer_win.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/windows/common/lynx_ui_renderer_win.cc#L307-L311),
  [`window.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/windows/window.cc#L509-L593)).
- **Windowless:** no-op
  ([`lynx_ui_renderer_windowless.h`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/embedder/windowless/lynx_ui_renderer_windowless.h#L51-L54)).

## Platform details

### macOS

**Host wiring (proven).** Regular windows create an `NSWindow` with a plain
`NSView` content view, pass that view via `lynx_view_builder_set_parent`, and
call `lynx_view_create`; only `render_headless` uses the windowless symbols
([`macos.rs`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/macos.rs#L758-L811),
[`#L1461-L1490`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/macos.rs#L1461-L1490)).
With no windowless renderer, the engine selects the platform windowed renderer,
`LynxUIRendererImpl` + `ClayViewProvider`
([`lynx_view.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/embedder/lynx_view.cc#L181-L192),
[`LynxUIRenderer.mm`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/darwin/macos/common/LynxUIRenderer.mm#L201-L202)).
The host's loaded-symbol list has no key, text or `lynx_view_register_ime_handler`
entry, so the host exposes no key/text callback to the application
([`macos.rs`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/macos.rs#L203-L235)).

**Engine path (proven).** `ClayViewProvider` attaches its `FlutterView` to the
parent and installs `FlutterKeyboardManager` and `FlutterTextInputPlugin`
([`ClayViewProvider.mm`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/darwin/macos/framework/Source/ClayViewProvider.mm#L395-L409),
[`#L534-L539`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/darwin/macos/framework/Source/ClayViewProvider.mm#L534-L539)).
`FlutterView` accepts first responder and forwards key events to the provider
([`FlutterView.mm`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/darwin/macos/framework/Source/FlutterView.mm#L151-L161),
[`#L271-L281`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/darwin/macos/framework/Source/FlutterView.mm#L271-L281)).
`FlutterTextInputPlugin` owns an `NSTextInputContext`, makes itself first
responder on `showTextInput`, feeds key events to `handleEvent:`, and implements
`insertText:replacementRange:`, `setMarkedText:...`, `unmarkText`,
`markedRange`, `hasMarkedText` and `inputContext`
([`FlutterTextInputPlugin.mm`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/darwin/macos/framework/Source/FlutterTextInputPlugin.mm#L257-L272),
[`#L293-L302`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/darwin/macos/framework/Source/FlutterTextInputPlugin.mm#L293-L302),
[`#L489-L510`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/darwin/macos/framework/Source/FlutterTextInputPlugin.mm#L489-L510),
[`#L593-L765`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/darwin/macos/framework/Source/FlutterTextInputPlugin.mm#L593-L765)).
`FlutterEngine` connects platform text-input callbacks to this plugin
([`FlutterEngine.mm`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/darwin/macos/framework/Source/FlutterEngine.mm#L269-L332)).

**Gap and uncertainty.** This engine IME path is only reached if an engine
editable view (`input` / `textarea`) receives focus and triggers
`ShowTextInput`. A launcher-owned editor rendered as text/div receives no text
or IME path from `lynx-host` in 0.3.0. Whether the plain host `NSView` gives
`FlutterView` initial key focus before an engine editable is focused, and actual
macOS IME behavior, is **unverified**. Using
`lynx_view_register_ime_handler` would require the host to implement its own
`NSTextInputClient` and would bypass Clay's plugin while installed (**source
behavior proven; runtime unverified**).

### Windows

**Host wiring (proven).** The Windows backend uses `winit` + `softbuffer` and
creates the **windowless** software renderer
([`windows.rs`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/windows.rs#L1-L6),
[`#L1619-L1680`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/windows.rs#L1619-L1680)).
It binds `show_text_input` to `window.set_ime_allowed`, maps
`update_caret_position` and `set_marked_text_rect` to
`window.set_ime_cursor_area`, and treats `set_cursor_position` and
`set_editable_transform` as no-ops
([`#L1087-L1156`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/windows.rs#L1087-L1156),
[`#L1975-L1987`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/windows.rs#L1975-L1987)).
Clipboard get/set callbacks are also bound to `arboard`
([`#L1650-L1657`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/windows.rs#L1650-L1657)).
The host does not load `lynx_view_register_ime_handler`; its windowless
implementation would be a no-op anyway
([`#L386-L415`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/windows.rs#L386-L415)).

**Event flow (proven).** `KeyboardInput` is forwarded as a `LynxKeyEvent`
including `event.text` as `character`; `Ime::Commit(text)` is converted into a
synthetic DOWN/UP pair with the text as the DOWN `character`, physical `KeyA`
and unidentified logical key
([`#L2126-L2144`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/windows.rs#L2126-L2144),
[`#L2163-L2195`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/windows.rs#L2163-L2195),
[`#L2352-L2390`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/windows.rs#L2352-L2390)).
`Ime::Preedit` is not handled and falls through to `_ => {}`; there is no
composition state tracked. After dispatch, engine editable views consume the
synthetic DOWN character as committed text
([`editable_view.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/ui/component/editable/editable_view.cc#L811-L870)).

**Why preedit is absent.** The windowless C API has no preedit/editing-state
input, and the headless engine has no text-input plugin or edit-state
forwarding (see above). The engine's full Win32 IME implementation lives in the
windowed renderer used by `LynxUIRendererWin`: Win32 IMM composition in
`TextInputManager` / `Window::OnIme*`, and `TextInputPlugin` composition hooks
([`window.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/windows/window.cc#L195-L246),
[`text_input_manager.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/windows/text_input_manager.cc#L149-L175),
[`text_input_plugin.cc`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/clay/shell/platform/windows/text_input_plugin.cc#L79-L186)).
That path is not selected by the 0.3.0 Windows host, which always attaches the
windowless renderer to the view builder.

**Unverified.** Candidate window placement, whether winit emits duplicate
`KeyboardInput` text and `Ime::Commit` during composition, and preedit rendering
for engine editables were not runtime-tested. The code has no explicit
composing guard around `KeyboardInput`.

### Android

**Host wiring (proven).** `lynx-host` only bridges `HostApp::open` /
`WindowHandle::{replace, close}` to JNI `LynxHostRuntime` and an existing
`LynxView`; it has no input handling and `WindowConfig::on_input` /
`ime_cursor_area` do not exist on Android
([`android.rs`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/android.rs#L1-L6),
[`lib.rs`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/crates/lynx-host/src/lib.rs#L503-L515)).
The example `LynxHostActivity` builds a `LynxView` with
`ThreadStrategyForRendering.ALL_ON_UI` and registers it with the native
renderer host
([`LynxHostActivity.kt`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/examples/android/app/src/main/java/com/lynx/host/LynxHostActivity.kt#L32-L50)).
`LynxHostRuntime.init` registers `LynxHostInputBehavior` with `LynxEnv` before
loading the native library
([`LynxHostRuntime.kt`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/examples/android/app/src/main/java/com/lynx/host/LynxHostRuntime.kt#L43-L66)).

**Example native `<input>` bridge (proven, demo-only).**
`LynxHostInputBehavior` registers tag `input` backed by an Android `EditText`
(single-line, `TYPE_CLASS_TEXT | TYPE_TEXT_VARIATION_URI`); it requests focus
and calls `InputMethodManager.showSoftInput` on focus, hides it on blur, and
emits a custom `input` event with `detail.value` from a `TextWatcher`; it maps
`placeholder`, `value`, `color` and font size mutations
([`LynxHostInputBehavior.kt`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/examples/android/app/src/main/java/com/lynx/host/LynxHostInputBehavior.kt#L19-L74),
[`#L87-L102`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/examples/android/app/src/main/java/com/lynx/host/LynxHostInputBehavior.kt#L87-L102)).
This is an application-level behavior in `examples/android`; the repo notes
there is no reusable AAR/library artifact and no CI device or emulator job
([`limitations.md`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/docs/limitations.md#L14)).

**Engine alternative.** Android core `BuiltInBehavior` registers `view`, `text`,
`raw-text`, `list`, `scroll-view` and others but no `input`/`textarea`
([`BuiltInBehavior.java`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/android/lynx_android/src/main/java/com/lynx/tasm/behavior/BuiltInBehavior.java#L27-L145)).
Engine's `lynx_xelement_input` module provides a fuller `EditText`-based bridge
(`LynxEditTextView`, focus/soft-keyboard handling, `input` events with
`selectionStart`, `selectionEnd`, `isComposing`, `inputType`; auto-registered
for `input`)
([`LynxUIBaseInput.kt`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/android/lynx_xelement/lynx_xelement_input/src/main/java/com/lynx/xelement/input/LynxUIBaseInput.kt#L138-L168),
[`#L189-L217`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/android/lynx_xelement/lynx_xelement_input/src/main/java/com/lynx/xelement/input/LynxUIBaseInput.kt#L189-L217),
[`LynxUIInputAutoRegistry.kt`](https://github.com/lynx-family/lynx/blob/fb3beae2f0d2f7e536b686fb551f1d4723d14eef/platform/android/lynx_xelement/lynx_xelement/src/main/java/com/lynx/xelement/LynxUIInputAutoRegistry.kt#L14-L17)).
The v0.3.0 prebuilt script builds only `ServiceAPI`, `LynxBase`, `LynxGfx`,
`LynxTrace` and `LynxAndroid`, republishing the last as `lynx-native-renderer`;
the example app depends only on that artifact
([`build-lynx-sdk.sh`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/scripts/build-lynx-sdk.sh#L426-L445),
[`#L478-L506`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/scripts/build-lynx-sdk.sh#L478-L506),
[`build.gradle.kts`](https://github.com/sany-creator/lynx-rust/blob/v0.3.0/examples/android/app/build.gradle.kts#L215-L218)).
Using xelement input would require adding its module/artifact or porting the
example behavior; **unverified** on device/emulator.

## Practical implications

- **Proven:** LynxRust 0.3.0 has no shared host-level text/IME event API outside
  Linux. Engine windowless input is key-event-only; preedit/composition cannot
  be sent through its C API, and only synthetic key characters are inserted into
  engine editables on desktop/headless.
- **Proven:** A custom launcher editor cannot get native IME through
  `lynx-host` on macOS, Windows or Android without new host/platform code.
  Existing pieces to build on are Android's `EditText` behavior and Clay's
  windowed macOS `NSTextInputClient` path (via engine `<input>` views).
- **Implementation shapes (source-based, unverified):**
  - Shared Rust event type (preedit/commit/cursor/focus) implemented per host.
  - macOS: add an `NSTextInputClient` responder (or hidden field editor) in the
    host, or use engine `input` views and accept engine-owned text editing;
    `lynx_view_register_ime_handler` only supplies raw `NSEvent`s.
  - Windows: host-side winit IME (`Ime::Preedit` + `Ime::Commit`) with caret
    updates, or port explicit IMM composition; do not expect windowless renderer
    callbacks to display preedit. Engine's Win32 path lives in the windowed
    renderer, not the 0.3.0 windowless host.
  - Android: ship a reusable `EditText` behavior/library (or depend on xelement
    input) and propagate `input` events to the Rust page.
- **Unverified:** all runtime IME behavior on macOS/Windows/Android, SDK binary
  contents, responder/focus handoff, candidate placement and real soft-keyboard
  composition.
