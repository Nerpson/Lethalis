// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! CLAP GUI extension that parents the iced editor.
//!
//! Written before the glue. The host reads an embedded window whose size is
//! the editor's, the present mode is `AutoNoVsync`, and `ICED_PRESENT_MODE`
//! is not read. The window itself is opened only when `DISPLAY` is set.

use std::fs;
use std::path::Path;

use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, PluginGui};
use clack_host::prelude::*;
use clack_plugin::prelude::SinglePluginEntry;
use iced_baseview::wgpu::PresentMode;
use lethalis_gui::{HEIGHT, WIDTH, surface};
use lethalis_plugin::LethalisPlugin;
use lethalis_plugin::gui::{PRESENT_MODE, editor_settings};

#[test]
fn the_gui_glue_uses_the_released_parent_stack() {
    let manifest = include_str!("../Cargo.toml");
    let dependencies = section(manifest, "[dependencies]");
    assert!(
        dependencies.contains("iced_baseview") && dependencies.contains("=0.6.0"),
        "iced_baseview 0.6.0 must be a normal dependency"
    );
    assert!(
        dependencies.contains("\nbaseview =") && dependencies.contains("=0.4.1"),
        "baseview 0.4.1 must be a normal dependency"
    );
    assert!(
        dependencies.contains("raw-window-handle") && dependencies.contains("=0.6.2"),
        "raw-window-handle 0.6.2 must be a normal dependency"
    );
    assert!(
        dependencies.contains("raw-window-handle_06"),
        "clack must use raw-window-handle 0.6"
    );
    assert!(
        !dependencies.contains("nice-plug"),
        "nice-plug-iced is a reference, not a dependency"
    );
    assert!(
        !dependencies.contains("clack-host"),
        "the in-process host must not ship in the plugin"
    );

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let gui =
        fs::read_to_string(root.join("crates/lethalis-gui/Cargo.toml")).expect("gui manifest");
    for needle in ["clack", "baseview", "iced_baseview"] {
        assert!(!gui.contains(needle), "lethalis-gui must not name {needle}");
    }
    let lock = fs::read_to_string(root.join("Cargo.lock")).expect("lockfile");
    for name in ["iced_baseview", "baseview", "raw-window-handle"] {
        let block = package_block(&lock, name);
        assert!(
            block.contains("registry+https://github.com/rust-lang/crates.io-index"),
            "{name} must come from crates.io"
        );
        assert!(!block.contains("git+"), "{name} must not be a git source");
    }
    assert!(
        !lock.contains("name = \"nice-plug"),
        "nice-plug-iced must not be in the lockfile"
    );

    let mut sources = Vec::new();
    collect_rust(&root.join("crates/lethalis-plugin/src"), &mut sources);
    collect_rust(&root.join("crates/lethalis-gui/src"), &mut sources);
    for path in sources {
        let text = fs::read_to_string(&path).expect("source");
        assert!(
            !text.contains("ICED_PRESENT_MODE"),
            "{} reads ICED_PRESENT_MODE",
            path.display()
        );
    }
}

#[test]
fn the_product_present_mode_is_auto_no_vsync() {
    assert!(!editor_settings().vsync);
    assert_eq!(PRESENT_MODE, PresentMode::AutoNoVsync);
}

#[test]
fn an_idle_editor_does_not_present_on_the_host_thread() {
    use std::time::Duration;

    use lethalis_gui::FramePacer;
    use lethalis_plugin::gui::{
        CLIP_CHILDREN, CLIP_SIBLINGS, IDLE_POLL_INTERVAL, POLL_INTERVAL, PaintDispatch,
        child_style_for_host, class_name_is_editor, paint_dispatch, parent_style_for_host,
        present_on_host_thread,
    };

    // 60 Hz is one frame. A poll that fast makes iced_baseview present on
    // the host UI thread. FL Studio then stops painting its workspace.
    assert!(
        POLL_INTERVAL >= Duration::from_millis(250),
        "poll interval {POLL_INTERVAL:?} still wakes the host at frame rate"
    );
    assert_eq!(POLL_INTERVAL, IDLE_POLL_INTERVAL);

    let mut pacer = FramePacer::new();
    let start = std::time::Instant::now();
    assert!(present_on_host_thread(pacer.should_draw(start), false));
    assert!(
        !present_on_host_thread(pacer.should_draw(start + Duration::from_millis(5)), false),
        "a rejected 5 ms wake must not present"
    );
    assert!(
        present_on_host_thread(pacer.should_draw(start + Duration::from_millis(5)), true),
        "host damage still draws when the pacer would wait"
    );

    // Win32: WS_CLIPSIBLINGS is 0x04000000, WS_CLIPCHILDREN is 0x02000000,
    // WS_CHILD is 0x40000000. baseview 0.4.1 parents with WS_CHILD only.
    assert_eq!(CLIP_SIBLINGS, 0x0400_0000);
    assert_eq!(CLIP_CHILDREN, 0x0200_0000);
    let child = child_style_for_host(0x4000_0000);
    assert_eq!(child & CLIP_SIBLINGS, CLIP_SIBLINGS);
    assert_eq!(child & CLIP_CHILDREN, CLIP_CHILDREN);
    assert_eq!(child & 0x4000_0000, 0x4000_0000);
    assert_eq!(child_style_for_host(child), child);

    let parent = parent_style_for_host(0x00CF_0000);
    assert_eq!(parent & CLIP_CHILDREN, CLIP_CHILDREN);
    assert_eq!(parent & 0x00CF_0000, 0x00CF_0000);
    assert_eq!(
        parent & CLIP_SIBLINGS,
        0,
        "the parent keeps its own siblings"
    );

    assert_eq!(paint_dispatch(false), PaintDispatch::ClearWithoutDrawing);
    assert_eq!(paint_dispatch(true), PaintDispatch::Draw);

    let editor_class: Vec<u16> = "Baseview-6f0c".encode_utf16().collect();
    assert!(class_name_is_editor(&editor_class));
    assert!(!class_name_is_editor(
        &"Other".encode_utf16().collect::<Vec<_>>()
    ));
}

#[test]
fn the_gui_extension_parents_an_embedded_editor() {
    let entry = PluginEntry::load_from_clack::<SinglePluginEntry<LethalisPlugin>>(c"Lethalis.clap")
        .expect("entry");
    let host = HostInfo::new(
        "Lethalis test host",
        "Nerpson",
        "https://gitlab.com/Nerpson/lethalis",
        "0.0.0",
    )
    .expect("host");
    let mut instance =
        PluginInstance::<()>::new(|()| (), |()| (), &entry, c"com.nerpson.lethalis", &host)
            .expect("instantiate");
    let handle = instance.plugin_handle();
    let gui = handle.get_extension::<PluginGui>().expect("gui extension");
    let preferred = gui.get_preferred_api(&handle).expect("preferred api");
    assert!(!preferred.is_floating);
    assert_embedded(&preferred.api_type);
    assert!(gui.is_api_supported(&handle, preferred));
    assert!(!gui.is_api_supported(
        &handle,
        GuiConfiguration {
            api_type: preferred.api_type,
            is_floating: true,
        }
    ));
    assert!(!gui.is_api_supported(
        &handle,
        GuiConfiguration {
            api_type: GuiApiType::WAYLAND,
            is_floating: false,
        }
    ));
    gui.create(
        &handle,
        GuiConfiguration {
            api_type: preferred.api_type,
            is_floating: true,
        },
    )
    .expect_err("a floating window is not the editor");
    gui.create(&handle, preferred).expect("create");
    assert_eq!(gui.get_size(&handle), Some(pixels(1.0)));
    assert!(!gui.can_resize(&handle));
    gui.set_scale(&handle, 2.0).expect("scale");
    assert_eq!(gui.get_size(&handle), Some(pixels(2.0)));
    gui.set_scale(&handle, 0.0).expect_err("scale 0");
    gui.set_scale(&handle, f64::NAN)
        .expect_err("non-finite scale");
    assert_eq!(
        gui.get_size(&handle),
        Some(pixels(2.0)),
        "a rejected scale leaves the previous size"
    );
    gui.destroy(&handle);
}

#[test]
fn the_editor_window_is_skipped_when_display_is_unset() {
    if std::env::var_os("DISPLAY").is_none() {
        eprintln!("skipped: DISPLAY is unset");
        return;
    }
    open_the_editor_in_a_parent();
}

fn pixels(scale: f32) -> GuiSize {
    let size = surface(WIDTH, HEIGHT, scale).expect("editor surface");
    GuiSize {
        width: size.width,
        height: size.height,
    }
}

fn assert_embedded(api: &GuiApiType<'_>) {
    #[cfg(target_os = "linux")]
    assert_eq!(*api, GuiApiType::X11);
    #[cfg(target_os = "windows")]
    assert_eq!(*api, GuiApiType::WIN32);
    #[cfg(target_os = "macos")]
    assert_eq!(*api, GuiApiType::COCOA);
}

fn open_the_editor_in_a_parent() {
    #[cfg(not(target_os = "linux"))]
    eprintln!("skipped: the parent window in this test is an X11 window");
    #[cfg(target_os = "linux")]
    open_the_editor_on_x11();
}

#[cfg(target_os = "linux")]
fn open_the_editor_on_x11() {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt as _, CreateWindowAux, WindowClass};

    let (connection, screen_num) = x11rb::connect(None).expect("X display");
    let screen = &connection.setup().roots[screen_num];
    let parent = connection.generate_id().expect("window id");
    connection
        .create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            parent,
            screen.root,
            0,
            0,
            480,
            320,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new().background_pixel(screen.black_pixel),
        )
        .expect("parent window");
    connection.map_window(parent).expect("map parent");
    connection.flush().expect("flush");

    let entry = PluginEntry::load_from_clack::<SinglePluginEntry<LethalisPlugin>>(c"Lethalis.clap")
        .expect("entry");
    let host = HostInfo::new(
        "Lethalis test host",
        "Nerpson",
        "https://gitlab.com/Nerpson/lethalis",
        "0.0.0",
    )
    .expect("host");
    let mut instance =
        PluginInstance::<()>::new(|()| (), |()| (), &entry, c"com.nerpson.lethalis", &host)
            .expect("instantiate");
    let handle = instance.plugin_handle();
    let gui = handle.get_extension::<PluginGui>().expect("gui");
    let preferred = gui.get_preferred_api(&handle).expect("preferred");
    gui.create(&handle, preferred).expect("create");
    let parent_window =
        clack_extensions::gui::Window::from_x11_handle(u64::from(parent) as std::os::raw::c_ulong);
    // SAFETY: `parent` is a mapped X11 window on `connection`, and it stays
    // mapped until `destroy` returns and this function drops the connection.
    unsafe { gui.set_parent(&handle, parent_window) }.expect("set parent");
    gui.show(&handle).expect("show");
    gui.hide(&handle).expect("hide");
    gui.destroy(&handle);
    let _ = connection.destroy_window(parent);
    let _ = connection.flush();
}

fn section<'a>(manifest: &'a str, header: &str) -> &'a str {
    let needle = format!("\n{header}");
    let start = manifest
        .find(&needle)
        .map_or_else(|| panic!("manifest has no {header}"), |index| index + 1);
    let body = &manifest[start + header.len()..];
    let end = body.find("\n[").unwrap_or(body.len());
    &body[..end]
}

fn package_block<'a>(lock: &'a str, name: &str) -> &'a str {
    let needle = format!("name = \"{name}\"");
    let start = lock
        .find(&needle)
        .unwrap_or_else(|| panic!("Cargo.lock has no {name}"));
    let rest = &lock[start..];
    let end = rest[needle.len()..]
        .find("\n[[package]]")
        .map_or(rest.len(), |index| index + needle.len());
    &rest[..end]
}

fn collect_rust(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|_| panic!("read {}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|_| panic!("read {}", dir.display()));
        let path = entry.path();
        if path.is_dir() {
            collect_rust(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            out.push(path);
        }
    }
}
