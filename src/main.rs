mod editing;
mod history;
mod search;

use base64::{Engine, engine::general_purpose::STANDARD};
use lynx_dioxus::prelude::*;
use lynx_host::{
    HostCapabilities, OverlayAnchor, OverlayConfig, ScreenAnchor, WindowHandle, WindowInput,
    WindowPresentation,
};
use lynx_launcher_platform::Launcher;
use lynx_renderer::{Error, Mountable, RendererApi, Status};
use search::{Entry, ROWS, Search};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

struct Session {
    launcher: Launcher,
    names: Vec<Entry>,
    icons: Vec<OnceLock<Option<String>>>,
    input: async_channel::Receiver<WindowInput>,
    window: Arc<OnceLock<WindowHandle>>,
    launched: Arc<OnceLock<String>>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (sender, input) = async_channel::unbounded();
    let handle = Arc::new(OnceLock::new());
    let window = handle.clone();
    let launched = Arc::new(OnceLock::<String>::new());
    let history_id = launched.clone();
    // Start discovery before winit/EGL. Join only once the native view can
    // mount its page, so the first visible frame already contains results.
    let discovery = std::thread::Builder::new()
        .name("app-discovery".into())
        .spawn(move || {
            let launcher = Launcher::discover()?;
            let counts = history::load().unwrap_or_else(|err| {
                eprintln!("Cannot read launch counts: {err}");
                Default::default()
            });
            let session = Arc::new(Session {
                names: launcher
                    .applications()
                    .iter()
                    .map(|app| Entry::new(app.name(), counts.get(app.id()).copied().unwrap_or(0)))
                    .collect(),
                icons: (0..launcher.applications().len())
                    .map(|_| OnceLock::new())
                    .collect(),
                launcher,
                input,
                window,
                launched,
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
            .with_on_close(move || {
                if let Some(id) = history_id.get()
                    && let Err(err) = history::record(id)
                {
                    eprintln!("Cannot save launch counts: {err}");
                }
            })
            .with_title("Lynx Launcher")
            .with_size(500.0, 410.0)
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(transparent)
            .with_background_color(if transparent { 0 } else { 0xff171918 });
        if overlay {
            config.presentation = WindowPresentation::Overlay(OverlayConfig {
                anchor: OverlayAnchor::new(ScreenAnchor::Center, 0.0, 0.0),
            });
        }
        config.on_input = Some(Arc::new(move |event| {
            use WindowInput::*;
            if matches!(
                event,
                Preedit(_) | FocusLost | Enter | Escape | Up | Down | Ctrl(_)
            ) {
                let _ = sender.try_send(event);
            }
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
    fn escape(&self, mut search: Signal<Search>) {
        if search.write().escape(&self.names) {
            self.close();
        }
    }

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
            Ok(()) => {
                let _ = self.launched.set(app.id().to_owned());
                self.close();
            }
            Err(err) => {
                eprintln!("{}: {err}", app.name());
                search.write().failed = true;
            }
        }
    }

    fn cached_icon(&self, index: usize) -> Option<&str> {
        self.icons[index].get()?.as_deref()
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
    let mut entered = use_signal(|| false);
    let session = use_context::<Arc<Session>>();
    let mut search = use_signal(|| Search::new(&session.names));
    let bridge = use_lynx_bridge();
    let mut selection = use_signal(|| 0..0);
    let mut scroller = use_signal(|| None::<Rc<MountedData>>);
    let mut scroll_top = use_signal(|| 0.0f64);
    let mut icons_rev = use_signal(|| 0u64);
    let icon_loader = session.clone();
    use_future(move || {
        let session = icon_loader.clone();
        async move {
            let (tx, rx) = async_channel::bounded::<()>(4);
            let order: Vec<usize> = Search::new(&session.names)
                .matches
                .into_iter()
                .skip(ROWS)
                .collect();
            if order.is_empty() {
                return;
            }
            let _ = std::thread::Builder::new()
                .name("icon-loader".into())
                .spawn(move || {
                    for chunk in order.chunks(16) {
                        for &index in chunk {
                            session.icon(index);
                        }
                        if tx.send_blocking(()).is_err() {
                            break;
                        }
                    }
                });
            while rx.recv().await.is_ok() {
                icons_rev += 1;
            }
        }
    });
    let attrs = vec![dioxus_core::Attribute::new(
        "onselectionchange",
        dioxus_core::AttributeValue::listener(
            move |e: Event<dioxus_elements::PlatformEventData>| {
                if let Some(payload) = e.downcast::<LynxEventData>().and_then(LynxEventData::json)
                    && let Some(start) = payload["detail"]["start"].as_u64()
                    && let Some(end) = payload["detail"]["end"].as_u64()
                {
                    selection.set(start as usize..end as usize);
                }
            },
        ),
        None,
        false,
    )];
    let listener = session.clone();
    use_future(move || {
        let session = listener.clone();
        let bridge = bridge.clone();
        async move {
            let mut killed = String::new();
            while let Ok(input) = session.input.recv().await {
                match input {
                    WindowInput::Enter if search.peek().composing => continue,
                    WindowInput::Escape => {
                        session.escape(search);
                        scroll_top.set(0.0);
                        if let Some(el) = scroller.peek().clone() {
                            let _ = el
                                .scroll(PixelsVector2D::new(0.0, 0.0), ScrollBehavior::Instant)
                                .await;
                        }
                    }
                    WindowInput::FocusLost | WindowInput::Ctrl('g') => {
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
                    WindowInput::Ctrl(key) if !matches!(key, 'n' | 'p') => {
                        let state = search.peek();
                        if !state.composing {
                            let range = if state.query.is_empty() {
                                0..0
                            } else {
                                selection.peek().clone()
                            };
                            editing::apply(&bridge, key, &state.query, range, &mut killed);
                        }
                    }
                    event => {
                        let navigated = search.write().update(event);
                        if navigated {
                            let current = *scroll_top.peek();
                            if let Some(target) = search.peek().scroll_target(current) {
                                scroll_top.set(target);
                                if let Some(el) = scroller.peek().clone() {
                                    let _ = el
                                        .scroll(
                                            PixelsVector2D::new(0.0, target),
                                            ScrollBehavior::Instant,
                                        )
                                        .await;
                                }
                            }
                        }
                    }
                }
            }
        }
    });
    let state = search.read();
    let empty = state.query.is_empty() && !state.composing;
    let icons_version = icons_rev();
    let results = session.clone();
    rsx! {
        div { class: if entered() { "panel entered" } else { "panel" },
            "ignore-focus": true,
            onmounted: move |event| async move {
                // Let Lynx apply the initial transform before switching classes.
                let _ = event.get_client_rect().await;
                entered.set(true);
            },
            div { class: "search",
                div { class: if empty { "lens" } else { "lens typing" },
                    div { class: if empty { "stem" } else { "stem typing-stem" } }
                }
                // Clay owns the selection. Remount only when clearing the query.
                for generation in [state.generation] {
                    input {
                        key: "{generation}",
                        id: "query",
                        "ignore-focus": false,
                        class: "query",
                        "focus": true,
                        "caret-color": "#86ead4",
                        "placeholder-color": "#adb5b2",
                        placeholder: "搜索应用",
                        oninput: {
                            let results = results.clone();
                            move |e: FormEvent| {
                                search.write().set_query(e.value(), &results.names);
                                scroll_top.set(0.0);
                                if let Some(el) = scroller.peek().clone() {
                                    spawn(async move {
                                        let _ = el
                                            .scroll(
                                                PixelsVector2D::new(0.0, 0.0),
                                                ScrollBehavior::Instant,
                                            )
                                            .await;
                                    });
                                }
                            }
                        },
                        ..attrs.clone()
                    }
                }
                if !state.composing {
                    p {
                        class: "key",
                        onclick: move |_| {
                            session.escape(search);
                            scroll_top.set(0.0);
                            if let Some(el) = scroller.peek().clone() {
                                spawn(async move {
                                    let _ = el
                                        .scroll(
                                            PixelsVector2D::new(0.0, 0.0),
                                            ScrollBehavior::Instant,
                                        )
                                        .await;
                                });
                            }
                        },
                        "Esc"
                    }
                } else {
                    p { class: "key disabled", "Esc" }
                }
            }
            div {
                class: "list",
                overflow_y: "scroll",
                onmounted: move |e| scroller.set(Some(e.data())),
                onscroll: move |e| scroll_top.set(e.data().scroll_top()),
                div { class: "list-content",
                    if state.matches.is_empty() {
                        div { class: "empty",
                            p { class: "note", if state.query.trim().is_empty() { "没有可用的应用" } else { "没有匹配的应用，试试更短的关键词" } }
                        }
                    }
                    for &index in state.matches.iter() {
                        Row {
                            key: "{index}",
                            index,
                            active: state.selected() == Some(index),
                            launch_failed: state.failed && state.selected() == Some(index),
                            icons_version,
                            search,
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Row(
    index: usize,
    active: bool,
    launch_failed: bool,
    icons_version: u64,
    mut search: Signal<Search>,
) -> Element {
    let _ = icons_version;
    let session = use_context::<Arc<Session>>();
    let name = session.launcher.applications()[index].name().to_owned();
    let initial = name.chars().next().unwrap_or('?');
    let mut failed = use_signal(|| false);
    let icon = session
        .cached_icon(index)
        .map(str::to_owned)
        .filter(|_| !failed());
    rsx! {
        div { class: if active { "row selected" } else { "row" },
            onmouseover: move |_| {
                if search.peek().selected() != Some(index) {
                    search.write().hover(index);
                }
            },
            onclick: move |_| {
                search.write().hover(index);
                session.launch(index, search);
            },
            if let Some(src) = icon {
                img { class: "icon", src, "mode": "aspectFit", onerror: move |_| failed.set(true) }
            } else {
                div { class: "icon initial", p { color: "#eceeed", font_size: "15px", "{initial}" } }
            }
            p { class: "name", "{name}" }
            if launch_failed {
                p { class: "error", "启动失败" }
            } else if active { div { class: "return", div { class: "arrow" } } }
        }
    }
}
