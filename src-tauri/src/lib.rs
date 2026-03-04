use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::WebviewWindowBuilder,
    Emitter, Manager, Runtime,
};
use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[allow(dead_code)]
struct TrayState {
    tray_id: String,
}

const CLAUDE_WEBVIEW_LABEL: &str = "claude-session";

#[derive(Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UsageData {
    pub session_percent: Option<i32>,
    pub session_reset_time: Option<String>,
    pub weekly_all_models_percent: Option<i32>,
    pub weekly_all_models_reset: Option<String>,
    pub weekly_sonnet_percent: Option<i32>,
    pub weekly_sonnet_reset: Option<String>,
    pub extra_spent: Option<f64>,
    pub extra_limit: Option<f64>,
    pub extra_balance: Option<f64>,
    pub extra_percent: Option<i32>,
    pub extra_reset: Option<String>,
    pub is_logged_in: bool,
    pub error: Option<String>,
}

// --- Dynamic tray icon rendering ---

static SYSTEM_FONT: OnceLock<FontVec> = OnceLock::new();

fn load_system_font() -> Result<Vec<u8>, String> {
    let candidates = if cfg!(target_os = "windows") {
        vec![
            "C:/Windows/Fonts/segoeuib.ttf",
            "C:/Windows/Fonts/arialbd.ttf",
            "C:/Windows/Fonts/arial.ttf",
            "C:/Windows/Fonts/segoeui.ttf",
        ]
    } else if cfg!(target_os = "macos") {
        vec![
            "/System/Library/Fonts/Helvetica.ttc",
            "/Library/Fonts/Arial Bold.ttf",
            "/Library/Fonts/Arial.ttf",
        ]
    } else {
        vec![
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        ]
    };

    for path in candidates {
        if let Ok(data) = std::fs::read(path) {
            return Ok(data);
        }
    }
    Err("No system font found".to_string())
}

fn get_font() -> Result<&'static FontVec, String> {
    if let Some(font) = SYSTEM_FONT.get() {
        return Ok(font);
    }
    let data = load_system_font()?;
    let font = FontVec::try_from_vec(data).map_err(|_| "Failed to parse font".to_string())?;
    // Another thread may have initialized it; that's fine, just return whichever won
    let _ = SYSTEM_FONT.set(font);
    SYSTEM_FONT.get().ok_or_else(|| "Font init failed".to_string())
}

fn render_tray_icon(text: &str, color: [u8; 3]) -> Result<Image<'static>, String> {
    let font = get_font()?;
    let size: u32 = 64;
    let mut rgba = vec![0u8; (size * size * 4) as usize];

    // Scale font based on digit count
    let font_size = match text.len() {
        1 => 62.0,
        2 => 56.0,
        _ => 42.0,
    };
    let scale = PxScale::from(font_size);
    let scaled = font.as_scaled(scale);

    // Measure text width
    let glyph_ids: Vec<_> = text.chars().map(|c| font.glyph_id(c)).collect();
    let mut total_width = 0.0f32;
    for (i, &gid) in glyph_ids.iter().enumerate() {
        if i > 0 {
            total_width += scaled.kern(glyph_ids[i - 1], gid);
        }
        total_width += scaled.h_advance(gid);
    }

    // Center text in icon
    let x_start = ((size as f32 - total_width) / 2.0).max(0.0);
    let ascent = scaled.ascent();
    let descent = scaled.descent();
    let y_pos = ((size as f32 - (ascent - descent)) / 2.0 + ascent).max(0.0);

    // Render glyphs with anti-aliasing
    let mut x = x_start;
    for (i, &gid) in glyph_ids.iter().enumerate() {
        if i > 0 {
            x += scaled.kern(glyph_ids[i - 1], gid);
        }
        let glyph = gid.with_scale_and_position(scale, point(x, y_pos));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|px, py, coverage| {
                let ix = bounds.min.x as i32 + px as i32;
                let iy = bounds.min.y as i32 + py as i32;
                if ix >= 0 && iy >= 0 && (ix as u32) < size && (iy as u32) < size {
                    let idx = ((iy as u32 * size + ix as u32) * 4) as usize;
                    let alpha = (coverage * 255.0) as u8;
                    // Blend: keep highest alpha
                    if alpha > rgba[idx + 3] {
                        rgba[idx] = color[0];
                        rgba[idx + 1] = color[1];
                        rgba[idx + 2] = color[2];
                        rgba[idx + 3] = alpha;
                    }
                }
            });
        }
        x += scaled.h_advance(gid);
    }

    Ok(Image::new_owned(rgba, size, size))
}

// --- Webview management ---

fn get_or_create_claude_webview<R: Runtime>(
    app: &tauri::AppHandle<R>,
    url: &str,
) -> Result<tauri::WebviewWindow<R>, String> {
    if let Some(existing) = app.get_webview_window(CLAUDE_WEBVIEW_LABEL) {
        existing
            .eval(&format!("window.location.href = '{}';", url))
            .map_err(|e| format!("Failed to navigate: {}", e))?;
        Ok(existing)
    } else {
        WebviewWindowBuilder::new(
            app,
            CLAUDE_WEBVIEW_LABEL,
            tauri::WebviewUrl::External(url.parse().unwrap()),
        )
        .title("Claude")
        .inner_size(500.0, 700.0)
        .center()
        .visible(false)
        .skip_taskbar(true)
        .build()
        .map_err(|e| format!("Failed to create webview: {}", e))
    }
}

#[tauri::command]
async fn fetch_usage<R: Runtime>(app: tauri::AppHandle<R>) -> Result<UsageData, String> {
    let webview = get_or_create_claude_webview(&app, "https://claude.ai/settings/usage")?;

    let _ = webview.hide();

    tokio::time::sleep(Duration::from_secs(4)).await;

    let url = webview.url().map_err(|e| format!("Failed to get URL: {}", e))?;
    let url_str = url.as_str();

    if url_str.contains("/login") || url_str.contains("accounts.google") {
        return Ok(UsageData {
            is_logged_in: false,
            error: Some("Not logged in to Claude.".to_string()),
            ..Default::default()
        });
    }

    let extraction_script = r#"
        (function() {
            function extractUsageData() {
                const data = {
                    sessionPercent: null,
                    sessionResetTime: null,
                    weeklyAllModelsPercent: null,
                    weeklyAllModelsReset: null,
                    weeklySonnetPercent: null,
                    weeklySonnetReset: null,
                    extraSpent: null,
                    extraLimit: null,
                    extraBalance: null,
                    extraPercent: null,
                    extraReset: null,
                    isLoggedIn: true,
                    error: null
                };

                function findSectionByText(text) {
                    const allElements = document.querySelectorAll('*');
                    for (const el of allElements) {
                        if (el.childNodes.length === 1 &&
                            el.textContent &&
                            el.textContent.trim() === text) {
                            let parent = el.parentElement;
                            for (let i = 0; i < 5 && parent; i++) {
                                if (parent.textContent && parent.textContent.includes('%')) {
                                    return parent;
                                }
                                parent = parent.parentElement;
                            }
                            return el.parentElement?.parentElement;
                        }
                    }
                    return null;
                }

                function extractPercent(container) {
                    if (!container) return null;
                    const text = container.textContent || '';
                    const match = text.match(/(\d+)%\s*used/);
                    return match ? parseInt(match[1], 10) : null;
                }

                function extractResetTime(container) {
                    if (!container) return null;
                    const text = container.textContent || '';
                    const match = text.match(/Resets?\s+(?:in\s+)?([^\n]+)/i);
                    if (match) {
                        let time = match[1].trim();
                        time = time.replace(/\s*(\d+%|used|Learn more).*$/i, '').trim();
                        return time;
                    }
                    return null;
                }

                const sessionSection = findSectionByText('Current session');
                if (sessionSection) {
                    data.sessionPercent = extractPercent(sessionSection);
                    data.sessionResetTime = extractResetTime(sessionSection);
                }

                const allModelsSection = findSectionByText('All models');
                if (allModelsSection) {
                    data.weeklyAllModelsPercent = extractPercent(allModelsSection);
                    data.weeklyAllModelsReset = extractResetTime(allModelsSection);
                }

                const sonnetSection = findSectionByText('Sonnet only');
                if (sonnetSection) {
                    data.weeklySonnetPercent = extractPercent(sonnetSection);
                    data.weeklySonnetReset = extractResetTime(sonnetSection);
                }

                const extraSection = findSectionByText('Extra usage');
                if (extraSection) {
                    const extraText = extraSection.textContent || '';
                    data.extraPercent = extractPercent(extraSection);
                    data.extraReset = extractResetTime(extraSection);
                    const spentMatch = extraText.match(/[€$£]([\d.]+)\s*spent/);
                    data.extraSpent = spentMatch ? parseFloat(spentMatch[1]) : null;
                    const limitMatch = extraText.match(/[€$£](\d+).*Monthly spending limit/);
                    data.extraLimit = limitMatch ? parseFloat(limitMatch[1]) : null;
                    const balanceMatch = extraText.match(/[€$£]([\d.]+).*Current balance/);
                    data.extraBalance = balanceMatch ? parseFloat(balanceMatch[1]) : null;
                }

                return data;
            }

            const extractedData = extractUsageData();
            window.location.hash = 'TAURI_RESULT:' + encodeURIComponent(JSON.stringify(extractedData));
        })();
    "#;

    webview.eval(extraction_script).map_err(|e| format!("Failed to execute JS: {}", e))?;

    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(500)).await;

        if let Ok(url) = webview.url() {
            let url_str = url.as_str();
            if let Some(hash_pos) = url_str.find("#TAURI_RESULT:") {
                let encoded = &url_str[hash_pos + 14..];
                if let Ok(decoded) = urlencoding::decode(encoded) {
                    match serde_json::from_str::<UsageData>(&decoded) {
                        Ok(data) => {
                            let _ = webview.eval("window.location.hash = '';");
                            return Ok(data);
                        }
                        Err(e) => {
                            return Ok(UsageData {
                                error: Some(format!("Failed to parse result: {}", e)),
                                is_logged_in: true,
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }
    }

    Err("Timeout waiting for extraction result".to_string())
}

// --- Tray commands ---

#[tauri::command]
fn update_tray_label<R: Runtime>(app: tauri::AppHandle<R>, label: String) -> Result<(), String> {
    let tray = app.tray_by_id("main-tray").ok_or("Tray not found")?;
    tray.set_title(Some(&label)).map_err(|e| e.to_string())?;
    tray.set_tooltip(Some(&format!("Claude: {}", label))).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn update_tray_icon<R: Runtime>(app: tauri::AppHandle<R>, percent: i32, color: String) -> Result<(), String> {
    let tray = app.tray_by_id("main-tray").ok_or("Tray not found")?;

    let rgb = match color.as_str() {
        "green" => [74, 222, 128],   // #4ade80
        "orange" => [251, 146, 60],  // #fb923c
        "red" => [248, 113, 113],    // #f87171
        _ => [212, 212, 216],
    };

    let text = percent.to_string();
    let icon = render_tray_icon(&text, rgb)?;
    tray.set_icon(Some(icon)).map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
async fn open_login_window<R: Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    let webview = get_or_create_claude_webview(&app, "https://claude.ai/login")?;

    webview.show().map_err(|e| format!("Failed to show window: {}", e))?;
    webview.set_focus().map_err(|e| format!("Failed to focus window: {}", e))?;

    let app_handle = app.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;

            if let Some(wv) = app_handle.get_webview_window(CLAUDE_WEBVIEW_LABEL) {
                if let Ok(url) = wv.url() {
                    let url_str = url.as_str();
                    if url_str.contains("claude.ai") && !url_str.contains("/login") && !url_str.contains("accounts.google") {
                        let _ = wv.hide();
                        if let Some(main_window) = app_handle.get_webview_window("main") {
                            let _ = main_window.emit("login-success", ());
                        }
                        break;
                    }
                }
                if !wv.is_visible().unwrap_or(false) {
                    break;
                }
            } else {
                break;
            }
        }
    });

    Ok(())
}

// --- Window positioning ---

fn show_window_at_tray<R: Runtime>(app: &tauri::AppHandle<R>, tray_x: f64, tray_y: f64, tray_width: f64, tray_height: f64) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            let scale_factor = window.scale_factor().unwrap_or(1.0);

            let tray_x_logical = tray_x / scale_factor;
            let tray_y_logical = tray_y / scale_factor;
            let tray_width_logical = tray_width / scale_factor;
            let tray_height_logical = tray_height / scale_factor;

            let window_width = 400.0;
            let window_height = window.outer_size().map(|s| s.height as f64 / scale_factor).unwrap_or(580.0);

            let monitor = window.current_monitor().ok().flatten();
            let screen_height = monitor.as_ref().map(|m| m.size().height as f64 / scale_factor).unwrap_or(1080.0);

            let pos_x = tray_x_logical + (tray_width_logical / 2.0) - (window_width / 2.0);

            let pos_y = if tray_y_logical + tray_height_logical + window_height + 5.0 > screen_height {
                tray_y_logical - window_height - 5.0
            } else {
                tray_y_logical + tray_height_logical + 5.0
            };

            let _ = window.set_position(tauri::Position::Logical(tauri::LogicalPosition::new(pos_x, pos_y)));
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

// --- App entry ---

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![]),
        ))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let refresh_item = MenuItem::with_id(app, "refresh", "Refresh", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&refresh_item, &quit_item])?;

            // Render initial "--" icon
            let icon = render_tray_icon("--", [120, 120, 125])
                .map(|img| img)
                .unwrap_or_else(|_| {
                    // Fallback to static icon
                    let resource_path = app.path().resource_dir().expect("Failed to get resource dir");
                    Image::from_path(resource_path.join("icons/tray-green.png"))
                        .unwrap_or_else(|_| app.default_window_icon().unwrap().clone())
                });

            let _tray = TrayIconBuilder::with_id("main-tray")
                .icon(icon)
                .tooltip("Claude Usage")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    match event.id.as_ref() {
                        "refresh" => {
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.emit("refresh-requested", ());
                            }
                        }
                        "quit" => {
                            app.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        let (pos_x, pos_y) = match rect.position {
                            tauri::Position::Physical(p) => (p.x as f64, p.y as f64),
                            tauri::Position::Logical(p) => (p.x, p.y),
                        };
                        let (width, height) = match rect.size {
                            tauri::Size::Physical(s) => (s.width as f64, s.height as f64),
                            tauri::Size::Logical(s) => (s.width, s.height),
                        };
                        show_window_at_tray(app, pos_x, pos_y, width, height);
                    }
                })
                .build(app)?;

            app.manage(Mutex::new(TrayState {
                tray_id: "main-tray".to_string(),
            }));

            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![update_tray_label, update_tray_icon, fetch_usage, open_login_window])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
