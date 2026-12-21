fn main() {
    lynx_css_build::compile_global("src/panel.css", "panel.lynx.css")
        .expect("compile launcher stylesheet");
}
