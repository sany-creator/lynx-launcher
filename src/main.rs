mod search;

use base64::{Engine, engine::general_purpose::STANDARD};
use lynx_dioxus::prelude::*;
use lynx_host::{
    HostCapabilities, OverlayAnchor, OverlayConfig, ScreenAnchor, WindowHandle, WindowInput,
    WindowPresentation,
};
use lynx_launcher_platform::Launcher;
use lynx_renderer::{Error, Mountable, RendererApi, Status};
use search::{ROWS, Search};
use std::sync::{Arc, OnceLock};

struct Session {
    launcher: Launcher,
    names: Vec<String>,
    icons: Vec<OnceLock<Option<String>>>,
    input: async_channel::Receiver<WindowInput>,
    window: Arc<OnceLock<WindowHandle>>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (sender, input) = async_channel::unbounded();
    let handle = Arc::new(OnceLock::new());
    let window = handle.clone();
    // Start discovery before winit/EGL. Join only once the native view can
    // mount its page, so the first visible frame already contains results.
    let discovery = std::thread::Builder::new()
        .name("app-discovery".into())
        .spawn(move || {
            let launcher = Launcher::discover()?;
            let session = Arc::new(Session {
                names: launcher
                    .applications()
                    .iter()
                    .map(|app| app.name().to_lowercase())
                    .collect(),
                icons: (0..launcher.applications().len())
                    .map(|_| OnceLock::new())
                    .collect(),
                launcher,
                input,
                window,
            });
            for &index in Search::new(&session.names).matches.iter().take(ROWS) {
                session.icon(index);
            }
            Ok::<_, lynx_launcher_platform::Error>(session)
        })?;
    lynx_host::run(move |host| {
        let caps = host.capabilities();
        let overlay = caps.contains(HostCapabilities::OVERLAY);
        let transparent = overlay || caps.contains(HostCapabilities::TRANSPARENT);
        let mut config = WindowConfig::default()
            .with_title("Lynx Launcher")
            .with_size(560.0, 448.0)
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(transparent)
            .with_background_color(if transparent { 0 } else { 0xff171918 });
        if overlay {
            config.presentation = WindowPresentation::Overlay(OverlayConfig {
                anchor: OverlayAnchor::new(ScreenAnchor::Center, 0.0, 0.0),
            });
        }
        config.ime_cursor_area = Some((62, 23, 2, 26));
        config.on_input = Some(Arc::new(move |event| {
            let _ = sender.try_send(event);
        }));
        let page = move |api: &RendererApi, id| {
            let session = discovery
                .join()
                .map_err(|_| Error::new(Status::HostError, "application discovery panicked"))?
                .map_err(|err| {
                    Error::new(
                        Status::HostError,
                        format!("application discovery failed: {err}"),
                    )
                })?;
            DioxusApp::new(panel)
                .with_context(session)
                .with_compiled_css(
                    include_bytes!(concat!(env!("OUT_DIR"), "/panel.lynx.css")).as_slice(),
                )
                .mount(api, id)
        };
        let window = host.open(config, page).expect("open launcher");
        handle.set(window).ok().expect("single window");
    })
}

impl Session {
    fn close(&self) {
        self.input.close();
        if let Some(window) = self.window.get() {
            window.close();
        }
    }

    fn launch(&self, index: usize, mut search: Signal<Search>) {
        if self.input.is_closed() {
            return;
        }
        let app = &self.launcher.applications()[index];
        match self.launcher.launch(app.id()) {
            Ok(()) => self.close(),
            Err(err) => {
                eprintln!("{}: {err}", app.name());
                search.write().failed = true;
            }
        }
    }

    fn icon(&self, index: usize) -> Option<&str> {
        self.icons[index]
            .get_or_init(|| {
                let id = self.launcher.applications()[index].id();
                let path = self.launcher.resolve_icon(id, 64).ok()??;
                match path.extension()?.to_str()? {
                    "png" | "jpg" | "jpeg" | "webp" => Some(format!("file://{}", path.display())),
                    "svg" => {
                        use resvg::{tiny_skia, usvg};
                        if path.metadata().ok()?.len() > 2_000_000 {
                            return None;
                        }
                        let tree = usvg::Tree::from_data(
                            &std::fs::read(path).ok()?,
                            &usvg::Options::default(),
                        )
                        .ok()?;
                        let size = tree.size();
                        let scale = 64.0 / size.width().max(size.height());
                        let mut pixmap = tiny_skia::Pixmap::new(64, 64)?;
                        let transform = tiny_skia::Transform::from_scale(scale, scale)
                            .post_translate(
                                (64.0 - size.width() * scale) / 2.0,
                                (64.0 - size.height() * scale) / 2.0,
                            );
                        resvg::render(&tree, transform, &mut pixmap.as_mut());
                        Some(format!(
                            "data:image/png;base64,{}",
                            STANDARD.encode(pixmap.encode_png().ok()?)
                        ))
                    }
                    _ => None,
                }
            })
            .as_deref()
    }
}

fn panel() -> Element {
    let session = use_context::<Arc<Session>>();
    let mut search = use_signal(|| Search::new(&session.names));
    let listener = session.clone();
    use_future(move || {
        let session = listener.clone();
        async move {
            while let Ok(input) = session.input.recv().await {
                match input {
                    WindowInput::Enter | WindowInput::Escape
                        if !search.peek().preedit.is_empty() =>
                    {
                        continue;
                    }
                    WindowInput::FocusLost | WindowInput::Escape => {
                        session.close();
                        break;
                    }
                    WindowInput::Enter => {
                        let selected = search.peek().selected();
                        if let Some(index) = selected {
                            session.launch(index, search);
                        }
                        if session.input.is_closed() {
                            break;
                        }
                    }
                    event => search.write().update(event, &session.names),
                }
            }
        }
    });
    let state = search.read();
    let count = state.matches.len();
    let current = state.cursor + 1;
    let preedit = visible_tail(&state.preedit, 18);
    let tail = visible_tail(
        &state.query,
        18usize.saturating_sub(preedit.chars().count()),
    );
    rsx! {
        div { class: "panel",
            div { class: "search",
                div { class: "lens", div { class: "stem" } }
                if !tail.is_empty() { p { class: "query", "{tail}" } }
                if !preedit.is_empty() { p { class: "query", color: "#86ead4", "{preedit}" } }
                div { class: "caret" }
                if tail.is_empty() && preedit.is_empty() { p { class: "hint", "搜索应用" } }
                div { class: "space" }
                p { class: "key", onclick: move |_| session.close(), "Esc" }
            }
            div { class: "list",
                if count == 0 {
                    div { class: "empty",
                        p { class: "note", if state.query.trim().is_empty() { "没有可用的应用" } else { "没有匹配的应用，试试更短的关键词" } }
                    }
                }
                for &index in state.matches.iter().skip(state.first).take(ROWS) {
                    Row { key: "{index}", index, active: state.selected() == Some(index), search }
                }
            }
            div { class: "footer",
                if state.failed {
                    p { class: "error", "启动失败，请检查应用是否已安装" }
                } else if count > 0 {
                    p { class: "note", "{current} / {count}" }
                }
                div { class: "space" }
                if count > 0 { p { class: "note", "↑ ↓  选择      回车  打开" } }
            }
        }
    }
}

fn visible_tail(text: &str, limit: usize) -> &str {
    match text.char_indices().rev().nth(limit) {
        Some((i, c)) => &text[i + c.len_utf8()..],
        None => text,
    }
}

#[component]
fn Row(index: usize, active: bool, search: Signal<Search>) -> Element {
    let session = use_context::<Arc<Session>>();
    let name = session.launcher.applications()[index].name().to_owned();
    let initial = name.chars().next().unwrap_or('?');
    let mut failed = use_signal(|| false);
    let icon = session.icon(index).map(str::to_owned).filter(|_| !failed());
    rsx! {
        div { class: if active { "row selected" } else { "row" },
            onclick: move |_| session.launch(index, search),
            if let Some(src) = icon {
                img { class: "icon", src, "mode": "aspectFit", onerror: move |_| failed.set(true) }
            } else {
                div { class: "icon initial", p { color: "#eceeed", font_size: "15px", "{initial}" } }
            }
            p { class: "name", "{name}" }
            if active { div { class: "return", div { class: "arrow" } } }
        }
    }
}
