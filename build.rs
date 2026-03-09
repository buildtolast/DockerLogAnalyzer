use std::fs;
use std::path::Path;

fn main() {
    let frontend_dir = Path::new("src/frontend");
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let dest = Path::new(&out_dir).join("index.html");

    // Shell fragments
    let shell_head = fs::read_to_string(frontend_dir.join("shell_head.html"))
        .expect("shell_head.html missing");
    let shell_mid = fs::read_to_string(frontend_dir.join("shell_mid.html"))
        .expect("shell_mid.html missing");
    let shell_foot = fs::read_to_string(frontend_dir.join("shell_foot.html"))
        .expect("shell_foot.html missing");

    // CSS files in cascade order (variables first)
    let css_files = [
        "variables.css",
        "layout.css",
        "topbar.css",
        "search.css",
        "logs.css",
        "analytics.css",
        "queries.css",
        "stream.css",
        "panel.css",
        "insights.css",
        "perf.css",
        "health.css",
        "settings.css",
    ];

    // JS files in dependency order (state first, init last)
    let js_files = [
        "d3-path.min.js",
        "d3-shape.min.js",
        "state.js",
        "utils.js",
        "websocket.js",
        "search.js",
        "logs.js",
        "analytics.js",
        "queries.js",
        "stream.js",
        "panel.js",
        "insights.js",
        "perf.js",
        "health.js",
        "app.js",
        "init.js",
    ];

    // Assemble CSS
    let mut css = String::new();
    for name in &css_files {
        let path = frontend_dir.join("styles").join(name);
        if path.exists() {
            css.push_str(&format!("/* === {} === */\n", name));
            css.push_str(&fs::read_to_string(&path).unwrap_or_default());
            css.push('\n');
        }
    }

    // Assemble JS
    let mut js = String::new();
    for name in &js_files {
        let path = frontend_dir.join("js").join(name);
        if path.exists() {
            js.push_str(&format!("// === {} ===\n", name));
            js.push_str(&fs::read_to_string(&path).unwrap_or_default());
            js.push('\n');
        }
    }

    // Concatenate: head + css + mid + js + foot
    let html = format!("{}{}{}{}{}", shell_head, css, shell_mid, js, shell_foot);
    fs::write(&dest, html).expect("Failed to write index.html");

    // Re-run on any frontend change
    println!("cargo:rerun-if-changed=src/frontend/");
}
