//! Cross-platform windowing (`winit`), `wgpu::Surface` presentation, live `accesskit_winit` OS accessibility
//! (AT-SPI on Linux, UIA on Windows, NSAccessibility on macOS), and `arboard` clipboard.

use crate::wgpu_engine::{Pipelines, WgpuEngine, WgpuFrameInput};
use crate::CrossError;
use accesskit::{Node, NodeId, Rect, Role, Toggled, Tree, TreeUpdate};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window, WindowAttributes, WindowId};

#[derive(Debug, Clone, uniffi::Record)]
pub struct CrossHostInfo {
    pub os_name: String,
    pub display_server: String,
    pub supports_winit: bool,
    pub supports_accesskit: bool,
    pub supports_cosmic_text: bool,
    pub supports_arboard: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CrossAxNodeInput {
    pub id: u64,
    pub parent_id: i64,
    pub role_name: String,
    pub label: String,
    pub value: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub disabled: bool,
    pub checked_state: i8, // -1=none, 0=false, 1=true
    pub has_numeric: bool,
    pub numeric_value: f64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CrossWindowConfig {
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub backend_choice: u8,
    pub max_frames: u32,
    pub visible: bool,
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum CrossWindowEvent {
    Resized {
        width: f32,
        height: f32,
        scale: f32,
    },
    ScaleChanged {
        scale: f32,
    },
    FocusChanged {
        focused: bool,
    },
    MouseMove {
        x: f32,
        y: f32,
        pressed_button: i8,
        ctrl: bool,
        alt: bool,
        shift: bool,
        meta: bool,
    },
    MouseDown {
        x: f32,
        y: f32,
        button: u8,
        click_count: u8,
        ctrl: bool,
        alt: bool,
        shift: bool,
        meta: bool,
    },
    MouseUp {
        x: f32,
        y: f32,
        button: u8,
        click_count: u8,
        ctrl: bool,
        alt: bool,
        shift: bool,
        meta: bool,
    },
    ScrollWheel {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        meta: bool,
    },
    KeyDown {
        key: String,
        text: String,
        is_held: bool,
        ctrl: bool,
        alt: bool,
        shift: bool,
        meta: bool,
    },
    KeyUp {
        key: String,
        ctrl: bool,
        alt: bool,
        shift: bool,
        meta: bool,
    },
    ImeCommit {
        text: String,
    },
    ImePreedit {
        text: String,
        cursor_start: i32,
        cursor_end: i32,
    },
    AxPress {
        node_id: u64,
    },
    CloseRequested,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CrossFrameResponse {
    pub frame: WgpuFrameInput,
    pub wants_redraw: bool,
    pub cursor_style: u8,
    pub ime_enabled: bool,
    pub ime_x: f32,
    pub ime_y: f32,
    pub ime_w: f32,
    pub ime_h: f32,
    pub ax_nodes: Vec<CrossAxNodeInput>,
    pub ax_focus_id: u64,
}

#[uniffi::export(callback_interface)]
pub trait CrossWindowCallbacks: Send + Sync {
    /// Handles an OS input event and returns `true` when the window needs to redraw.
    fn on_event(&self, event: CrossWindowEvent) -> bool;
    /// Produces the GPU frame plus cursor, IME, and accessibility metadata for the current viewport.
    fn render_frame(&self, width: u32, height: u32, scale: f32) -> CrossFrameResponse;
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CrossWindowRunSummary {
    pub backend_name: String,
    pub frames_presented: u64,
}

fn map_accesskit_role(name: &str) -> Role {
    match name {
        "window" => Role::Window,
        "button" => Role::Button,
        "checkbox" => Role::CheckBox,
        "switch" => Role::Switch,
        "radio" => Role::RadioButton,
        "textbox" | "text_input" => Role::TextInput,
        "textarea" | "text_area" => Role::MultilineTextInput,
        "heading" => Role::Heading,
        "link" => Role::Link,
        "list" => Role::List,
        "listitem" => Role::ListItem,
        "tree" => Role::Tree,
        "treeitem" => Role::TreeItem,
        "table" => Role::Table,
        "row" => Role::Row,
        "cell" => Role::Cell,
        "tablist" => Role::TabList,
        "tab" => Role::Tab,
        "menu" => Role::Menu,
        "menuitem" => Role::MenuItem,
        "dialog" => Role::Dialog,
        "alertdialog" => Role::AlertDialog,
        "slider" => Role::Slider,
        "progressbar" => Role::ProgressIndicator,
        "combobox" => Role::ComboBox,
        "toolbar" => Role::Toolbar,
        "splitter" => Role::Splitter,
        "img" | "image" => Role::Image,
        "text" | "static_text" => Role::Label,
        _ => Role::GenericContainer,
    }
}

fn map_cursor_icon(style: u8) -> CursorIcon {
    match style {
        1 => CursorIcon::Text,
        2 => CursorIcon::Pointer,
        3 => CursorIcon::Crosshair,
        4 => CursorIcon::Move,
        5 => CursorIcon::EwResize,
        6 => CursorIcon::NsResize,
        7 => CursorIcon::NotAllowed,
        8 => CursorIcon::Wait,
        _ => CursorIcon::Default,
    }
}

/// Builds a well-formed `accesskit::TreeUpdate` with a guaranteed `Role::Window` root, zero orphaned
/// top-level nodes, and a validated focus node ID.
fn build_accesskit_tree_update(title: &str, nodes: &[CrossAxNodeInput], focus_id: u64) -> TreeUpdate {
    let mut existing_ids: HashSet<u64> = HashSet::with_capacity(nodes.len() + 1);
    for n in nodes {
        existing_ids.insert(n.id.max(1));
    }

    let mut children_map: HashMap<u64, Vec<NodeId>> = HashMap::new();
    let mut top_level_ids: Vec<NodeId> = Vec::new();
    let mut seen_nodes: HashSet<u64> = HashSet::new();

    for n in nodes {
        let nid = n.id.max(1);
        if !seen_nodes.insert(nid) {
            continue;
        }
        let pid = if n.parent_id > 0 { n.parent_id as u64 } else { 0 };
        if pid > 0 && pid != nid && existing_ids.contains(&pid) {
            children_map.entry(pid).or_default().push(NodeId(nid));
        } else {
            top_level_ids.push(NodeId(nid));
        }
    }

    // Guarantee a single Role::Window root node (id = 0) so multiple top-level elements are never orphaned.
    let window_root_id = NodeId(0);
    let mut root_node = Node::new(Role::Window);
    if !title.is_empty() {
        root_node.set_label(title.to_string());
    }
    if !top_level_ids.is_empty() {
        root_node.set_children(top_level_ids);
    }

    let mut built_nodes: Vec<(NodeId, Node)> = Vec::with_capacity(seen_nodes.len() + 1);
    built_nodes.push((window_root_id, root_node));

    let mut emitted: HashSet<u64> = HashSet::new();
    for n in nodes {
        let nid = n.id.max(1);
        if !emitted.insert(nid) {
            continue;
        }
        let mut node = Node::new(map_accesskit_role(&n.role_name));
        if !n.label.is_empty() {
            node.set_label(n.label.clone());
        }
        if !n.value.is_empty() {
            node.set_value(n.value.clone());
        }
        node.set_bounds(Rect::new(n.x, n.y, n.x + n.width, n.y + n.height));
        if n.disabled {
            node.set_disabled();
        }
        if n.checked_state == 0 {
            node.set_toggled(Toggled::False);
        } else if n.checked_state == 1 {
            node.set_toggled(Toggled::True);
        }
        if n.has_numeric {
            node.set_numeric_value(n.numeric_value);
        }
        if let Some(kids) = children_map.get(&nid) {
            node.set_children(kids.clone());
        }
        built_nodes.push((NodeId(nid), node));
    }

    let valid_focus = if focus_id > 0 && emitted.contains(&focus_id) {
        NodeId(focus_id)
    } else {
        window_root_id
    };

    TreeUpdate {
        nodes: built_nodes,
        tree: Some(Tree::new(window_root_id)),
        focus: valid_focus,
    }
}

#[uniffi::export]
pub fn cross_host_info() -> CrossHostInfo {
    let os_name = std::env::consts::OS.to_string();
    let display_server = if cfg!(target_os = "macos") {
        "appkit".to_string()
    } else if cfg!(target_os = "windows") {
        "win32".to_string()
    } else if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        "wayland".to_string()
    } else if std::env::var_os("DISPLAY").is_some() {
        "x11".to_string()
    } else {
        "headless".to_string()
    };
    CrossHostInfo {
        os_name,
        display_server,
        supports_winit: true,
        supports_accesskit: true,
        supports_cosmic_text: true,
        supports_arboard: true,
    }
}

/// Builds a well-formed `accesskit::TreeUpdate` (backing AT-SPI on Linux and UIA on Windows) and returns a summary string.
#[uniffi::export]
pub fn build_accesskit_tree_summary(nodes: Vec<CrossAxNodeInput>, focus_id: u64) -> String {
    let update = build_accesskit_tree_update("GPUI Window", &nodes, focus_id);
    let mut out = format!("accesskit(nodes={},focus={}):", update.nodes.len(), update.focus.0);
    for (nid, node) in &update.nodes {
        let lbl = node.label().unwrap_or("");
        out.push_str(&format!(" [{}:{:?}:{}]", nid.0, node.role(), lbl));
    }
    out
}

#[uniffi::export]
pub fn cross_clipboard_write(text: String) -> Result<(), CrossError> {
    let mut cb = arboard::Clipboard::new().map_err(|e| CrossError::ClipboardError {
        msg: format!("{e}"),
    })?;
    cb.set_text(text).map_err(|e| CrossError::ClipboardError {
        msg: format!("{e}"),
    })
}

#[uniffi::export]
pub fn cross_clipboard_read() -> Result<String, CrossError> {
    let mut cb = arboard::Clipboard::new().map_err(|e| CrossError::ClipboardError {
        msg: format!("{e}"),
    })?;
    cb.get_text().map_err(|e| CrossError::ClipboardError {
        msg: format!("{e}"),
    })
}

fn map_winit_key(key: &Key, raw_text: Option<&str>) -> (String, String) {
    match key {
        Key::Character(s) => {
            let st = s.to_string();
            let txt = raw_text
                .filter(|t| !t.is_empty() && !t.chars().all(|c| c.is_control()))
                .map(|t| t.to_string())
                .unwrap_or_else(|| st.clone());
            (st.to_lowercase(), txt)
        }
        Key::Named(n) => {
            let name = match n {
                NamedKey::Enter => "enter",
                NamedKey::Tab => "tab",
                NamedKey::Space => "space",
                NamedKey::Backspace => "backspace",
                NamedKey::Escape => "escape",
                NamedKey::Delete => "delete",
                NamedKey::Home => "home",
                NamedKey::End => "end",
                NamedKey::PageUp => "pageup",
                NamedKey::PageDown => "pagedown",
                NamedKey::ArrowLeft => "left",
                NamedKey::ArrowRight => "right",
                NamedKey::ArrowUp => "up",
                NamedKey::ArrowDown => "down",
                NamedKey::F1 => "f1",
                NamedKey::F2 => "f2",
                NamedKey::F3 => "f3",
                NamedKey::F4 => "f4",
                NamedKey::F5 => "f5",
                NamedKey::F6 => "f6",
                NamedKey::F7 => "f7",
                NamedKey::F8 => "f8",
                NamedKey::F9 => "f9",
                NamedKey::F10 => "f10",
                NamedKey::F11 => "f11",
                NamedKey::F12 => "f12",
                _ => "unknown",
            };
            let txt = if matches!(n, NamedKey::Space) {
                " ".to_string()
            } else {
                raw_text
                    .filter(|t| !t.is_empty() && !t.chars().all(|c| c.is_control()))
                    .map(|t| t.to_string())
                    .unwrap_or_default()
            };
            (name.to_string(), txt)
        }
        _ => {
            let txt = raw_text
                .filter(|t| !t.is_empty() && !t.chars().all(|c| c.is_control()))
                .map(|t| t.to_string())
                .unwrap_or_default();
            ("unknown".to_string(), txt)
        }
    }
}

#[derive(Debug)]
enum CrossUserEvent {
    AccessKit(accesskit_winit::Event),
}

impl From<accesskit_winit::Event> for CrossUserEvent {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::AccessKit(event)
    }
}

struct LiveWinitApp {
    config: CrossWindowConfig,
    engine: Arc<WgpuEngine>,
    callbacks: Box<dyn CrossWindowCallbacks>,
    proxy: EventLoopProxy<CrossUserEvent>,
    window: Option<Arc<Window>>,
    accesskit: Option<accesskit_winit::Adapter>,
    surface: Option<wgpu::Surface<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    render_view_format: wgpu::TextureFormat,
    surface_pipes: Option<Pipelines>,
    cursor_pos: (f32, f32),
    pressed_button: i8,
    last_click_time: Option<Instant>,
    last_click_pos: (f32, f32),
    click_count: u8,
    modifiers: winit::keyboard::ModifiersState,
    last_cursor_style: u8,
    last_ime_enabled: bool,
    last_ime_rect: (f32, f32, f32, f32),
    last_ax_nodes: Vec<CrossAxNodeInput>,
    last_ax_focus: u64,
    frames_presented: u64,
    error: Option<String>,
}

impl ApplicationHandler<CrossUserEvent> for LiveWinitApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = WindowAttributes::default()
            .with_title(self.config.title.clone())
            .with_inner_size(LogicalSize::new(self.config.width, self.config.height))
            .with_visible(false);
        match event_loop.create_window(attrs) {
            Ok(win) => {
                // Attach live accesskit_winit adapter BEFORE showing window (required by accesskit_winit).
                let ak_adapter = accesskit_winit::Adapter::with_event_loop_proxy(
                    &win,
                    self.proxy.clone(),
                );
                if self.config.visible {
                    win.set_visible(true);
                }
                let win = Arc::new(win);
                let size = win.inner_size();
                match self.engine.instance.create_surface(win.clone()) {
                    Ok(surface) => {
                        let caps = match self.engine.ensure_surface_compatible(&surface) {
                            Ok(c) => c,
                            Err(e) => {
                                self.error = Some(format!("No surface-compatible adapter: {e}"));
                                event_loop.exit();
                                return;
                            }
                        };
                        if caps.formats.is_empty() || caps.alpha_modes.is_empty() {
                            self.error = Some("wgpu surface reported no supported formats or alpha modes".to_string());
                            event_loop.exit();
                            return;
                        }

                        // Prefer non-sRGB format because gpx.wgsl outputs sRGB-encoded colors directly.
                        let surface_fmt = caps
                            .formats
                            .iter()
                            .copied()
                            .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
                            .unwrap_or(caps.formats[0]);
                        let render_fmt = surface_fmt.remove_srgb_suffix();
                        let view_formats = if render_fmt != surface_fmt {
                            vec![render_fmt]
                        } else {
                            vec![]
                        };

                        let sc = wgpu::SurfaceConfiguration {
                            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                            format: surface_fmt,
                            width: size.width.max(1),
                            height: size.height.max(1),
                            present_mode: wgpu::PresentMode::Fifo,
                            alpha_mode: caps.alpha_modes[0],
                            view_formats,
                            desired_maximum_frame_latency: 2,
                        };
                        self.engine.configure_surface(&surface, &sc);
                        let sp = self.engine.build_surface_pipelines(render_fmt);
                        self.render_view_format = render_fmt;
                        self.surface = Some(surface);
                        self.surface_config = Some(sc);
                        self.surface_pipes = Some(sp);
                        self.accesskit = Some(ak_adapter);
                        win.request_redraw();
                        self.window = Some(win);
                    }
                    Err(e) => {
                        self.error = Some(format!("create_surface failed: {e}"));
                        event_loop.exit();
                    }
                }
            }
            Err(e) => {
                self.error = Some(format!("create_window failed: {e}"));
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: CrossUserEvent) {
        match event {
            CrossUserEvent::AccessKit(ak_event) => match ak_event.window_event {
                accesskit_winit::WindowEvent::InitialTreeRequested => {
                    if let Some(ak) = &mut self.accesskit {
                        let title = self.config.title.clone();
                        let nodes = self.last_ax_nodes.clone();
                        let focus = self.last_ax_focus;
                        ak.update_if_active(|| build_accesskit_tree_update(&title, &nodes, focus));
                    }
                }
                accesskit_winit::WindowEvent::ActionRequested(req) => {
                    if req.action == accesskit::Action::Click {
                        let dirty = self.callbacks.on_event(CrossWindowEvent::AxPress {
                            node_id: req.target.0,
                        });
                        if dirty {
                            if let Some(w) = &self.window {
                                w.request_redraw();
                            }
                        }
                    }
                }
                accesskit_winit::WindowEvent::AccessibilityDeactivated => {}
            },
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let (Some(ak), Some(win)) = (&mut self.accesskit, &self.window) {
            ak.process_event(win, &event);
        }

        let ctrl = self.modifiers.control_key();
        let alt = self.modifiers.alt_key();
        let shift = self.modifiers.shift_key();
        let meta = self.modifiers.super_key();

        match event {
            WindowEvent::CloseRequested => {
                let _ = self.callbacks.on_event(CrossWindowEvent::CloseRequested);
                event_loop.exit();
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m.state();
            }
            WindowEvent::Focused(focused) => {
                let dirty = self.callbacks.on_event(CrossWindowEvent::FocusChanged { focused });
                if dirty {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let dirty = self.callbacks.on_event(CrossWindowEvent::ScaleChanged {
                    scale: scale_factor as f32,
                });
                if dirty {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::Resized(new_size) => {
                if let (Some(surf), Some(cfg), Some(win)) = (&self.surface, &mut self.surface_config, &self.window) {
                    cfg.width = new_size.width.max(1);
                    cfg.height = new_size.height.max(1);
                    self.engine.configure_surface(surf, cfg);
                    let scale = win.scale_factor() as f32;
                    let _ = self.callbacks.on_event(CrossWindowEvent::Resized {
                        width: (cfg.width as f32) / scale,
                        height: (cfg.height as f32) / scale,
                        scale,
                    });
                    win.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = self.window.as_ref().map(|w| w.scale_factor() as f32).unwrap_or(1.0);
                self.cursor_pos = ((position.x as f32) / scale, (position.y as f32) / scale);
                let dirty = self.callbacks.on_event(CrossWindowEvent::MouseMove {
                    x: self.cursor_pos.0,
                    y: self.cursor_pos.1,
                    pressed_button: self.pressed_button,
                    ctrl,
                    alt,
                    shift,
                    meta,
                });
                if dirty {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let b: u8 = match button {
                    MouseButton::Right => 1,
                    MouseButton::Middle => 2,
                    _ => 0,
                };
                let dirty = match state {
                    ElementState::Pressed => {
                        self.pressed_button = b as i8;
                        let now = Instant::now();
                        let dx = (self.cursor_pos.0 - self.last_click_pos.0).abs();
                        let dy = (self.cursor_pos.1 - self.last_click_pos.1).abs();
                        if let Some(prev) = self.last_click_time {
                            if now.duration_since(prev) <= Duration::from_millis(500) && dx <= 4.0 && dy <= 4.0 {
                                self.click_count = (self.click_count.saturating_add(1)).min(3);
                            } else {
                                self.click_count = 1;
                            }
                        } else {
                            self.click_count = 1;
                        }
                        self.last_click_time = Some(now);
                        self.last_click_pos = self.cursor_pos;
                        self.callbacks.on_event(CrossWindowEvent::MouseDown {
                            x: self.cursor_pos.0,
                            y: self.cursor_pos.1,
                            button: b,
                            click_count: self.click_count,
                            ctrl,
                            alt,
                            shift,
                            meta,
                        })
                    }
                    ElementState::Released => {
                        self.pressed_button = -1;
                        self.callbacks.on_event(CrossWindowEvent::MouseUp {
                            x: self.cursor_pos.0,
                            y: self.cursor_pos.1,
                            button: b,
                            click_count: self.click_count.max(1),
                            ctrl,
                            alt,
                            shift,
                            meta,
                        })
                    }
                };
                if dirty {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let scale = self.window.as_ref().map(|w| w.scale_factor() as f32).unwrap_or(1.0).max(0.5);
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x * 24.0, y * 24.0),
                    MouseScrollDelta::PixelDelta(p) => ((p.x as f32) / scale, (p.y as f32) / scale),
                };
                let dirty = self.callbacks.on_event(CrossWindowEvent::ScrollWheel {
                    x: self.cursor_pos.0,
                    y: self.cursor_pos.1,
                    dx,
                    dy,
                    ctrl,
                    alt,
                    shift,
                    meta,
                });
                if dirty {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::KeyboardInput { event: ke, .. } => {
                let (key, text) = map_winit_key(&ke.logical_key, ke.text.as_deref());
                let dirty = if ke.state == ElementState::Pressed {
                    self.callbacks.on_event(CrossWindowEvent::KeyDown {
                        key,
                        text,
                        is_held: ke.repeat,
                        ctrl,
                        alt,
                        shift,
                        meta,
                    })
                } else {
                    self.callbacks.on_event(CrossWindowEvent::KeyUp {
                        key,
                        ctrl,
                        alt,
                        shift,
                        meta,
                    })
                };
                if dirty {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::Ime(ime_ev) => {
                let dirty = match ime_ev {
                    Ime::Commit(text) => self.callbacks.on_event(CrossWindowEvent::ImeCommit { text }),
                    Ime::Preedit(text, cursor) => {
                        let (cs, ce) = match cursor {
                            Some((s, e)) => (s as i32, e as i32),
                            None => (-1, -1),
                        };
                        self.callbacks.on_event(CrossWindowEvent::ImePreedit {
                            text,
                            cursor_start: cs,
                            cursor_end: ce,
                        })
                    }
                    _ => false,
                };
                if dirty {
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                if let (Some(surf), Some(cfg), Some(pipes), Some(win)) =
                    (&self.surface, &self.surface_config, &self.surface_pipes, &self.window)
                {
                    let scale = win.scale_factor() as f32;
                    let resp = self.callbacks.render_frame(cfg.width, cfg.height, scale);

                    if resp.cursor_style != self.last_cursor_style {
                        win.set_cursor(map_cursor_icon(resp.cursor_style));
                        self.last_cursor_style = resp.cursor_style;
                    }
                    if resp.ime_enabled != self.last_ime_enabled {
                        win.set_ime_allowed(resp.ime_enabled);
                        self.last_ime_enabled = resp.ime_enabled;
                    }
                    let ime_rect = (resp.ime_x, resp.ime_y, resp.ime_w, resp.ime_h);
                    if resp.ime_enabled && ime_rect != self.last_ime_rect {
                        win.set_ime_cursor_area(
                            LogicalPosition::new(resp.ime_x as f64, resp.ime_y as f64),
                            LogicalSize::new(resp.ime_w.max(1.0) as f64, resp.ime_h.max(1.0) as f64),
                        );
                        self.last_ime_rect = ime_rect;
                    }

                    self.last_ax_nodes = resp.ax_nodes;
                    self.last_ax_focus = resp.ax_focus_id;
                    if let Some(ak) = &mut self.accesskit {
                        let title = self.config.title.clone();
                        let nodes = &self.last_ax_nodes;
                        let focus = self.last_ax_focus;
                        ak.update_if_active(|| build_accesskit_tree_update(&title, nodes, focus));
                    }

                    match surf.get_current_texture() {
                        Ok(output) => {
                            let view = output.texture.create_view(&wgpu::TextureViewDescriptor {
                                format: Some(self.render_view_format),
                                ..Default::default()
                            });
                            self.engine.render_into_surface_view(&view, pipes, &resp.frame);
                            output.present();
                            self.frames_presented += 1;
                            if self.config.max_frames > 0 && self.frames_presented >= self.config.max_frames as u64 {
                                event_loop.exit();
                            } else if self.config.max_frames > 0 || resp.wants_redraw {
                                // Redraw only when bounded smoke test still has frames or app has pending dirty/animation work.
                                win.request_redraw();
                            }
                        }
                        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                            self.engine.configure_surface(surf, cfg);
                            win.request_redraw();
                        }
                        Err(_) => {}
                    }
                }
            }
            _ => {}
        }
    }
}

/// Runs a real native OS window (`winit` Wayland/X11/Win32/AppKit) backed by `wgpu::Surface` GPU presentation
/// and live `accesskit_winit` OS accessibility (AT-SPI / UIA / NSAccessibility).
#[uniffi::export]
pub fn run_cross_desktop_window(
    engine: Arc<WgpuEngine>,
    config: CrossWindowConfig,
    callbacks: Box<dyn CrossWindowCallbacks>,
) -> Result<CrossWindowRunSummary, CrossError> {
    let event_loop = EventLoop::<CrossUserEvent>::with_user_event()
        .build()
        .map_err(|e| CrossError::PlatformError {
            msg: format!("EventLoop::build failed: {e}"),
        })?;
    let proxy = event_loop.create_proxy();
    let mut app = LiveWinitApp {
        config,
        engine,
        callbacks,
        proxy,
        window: None,
        accesskit: None,
        surface: None,
        surface_config: None,
        render_view_format: wgpu::TextureFormat::Bgra8Unorm,
        surface_pipes: None,
        cursor_pos: (0.0, 0.0),
        pressed_button: -1,
        last_click_time: None,
        last_click_pos: (0.0, 0.0),
        click_count: 0,
        modifiers: winit::keyboard::ModifiersState::empty(),
        last_cursor_style: 0,
        last_ime_enabled: false,
        last_ime_rect: (0.0, 0.0, 0.0, 0.0),
        last_ax_nodes: Vec::new(),
        last_ax_focus: 0,
        frames_presented: 0,
        error: None,
    };
    event_loop.run_app(&mut app).map_err(|e| CrossError::PlatformError {
        msg: format!("EventLoop::run_app failed: {e}"),
    })?;
    if let Some(err) = app.error {
        return Err(CrossError::PlatformError { msg: err });
    }
    Ok(CrossWindowRunSummary {
        backend_name: app.engine.info().backend_name,
        frames_presented: app.frames_presented,
    })
}
