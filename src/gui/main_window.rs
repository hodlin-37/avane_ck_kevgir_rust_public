use crate::config::constant::{DIRECTORY_BRANCH_NAMES_JSON, PLATFORM_NAMES, STEP_LABELS, DIRECTORY_GOOGLE_API_JSON};
use crate::schemas::struct_enums::RoofStep;
use crate::services::roof::roof_service;
use chrono::Local;
use eframe::egui;
use image;
use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex};
use tokio::sync::Mutex as tokio_Mutex;
use avane_ck_rust_lib::services::google_api_auth::get_access_token;

pub struct MyApp {
    logo_texture: Option<egui::TextureHandle>,
    selected_branch: usize,
    branch_keys: Vec<String>,
    step_statuses: Arc<Mutex<HashMap<String, Vec<StepStatus>>>>,
    is_running: Arc<Mutex<bool>>,
    platform_selected: Vec<bool>,
    progress: Arc<tokio_Mutex<HashMap<String, Option<(usize, usize)>>>>,
}

#[derive(Clone)]
pub enum StepStatus {
    Pending,
    Success,
    Error(String),
}

impl Default for MyApp {
    fn default() -> Self {
        let branch_keys = load_branch_keys();
        let mut status_map = HashMap::new();
        let mut progress_map = HashMap::new();
        for platform in PLATFORM_NAMES {
            status_map.insert(platform.to_string(), vec![StepStatus::Pending; 5]);
            progress_map.insert(platform.to_string(), None);
        }
        Self {
            logo_texture: None,
            selected_branch: 0,
            branch_keys,
            step_statuses: Arc::new(Mutex::new(status_map)),
            is_running: Arc::new(Mutex::new(false)),
            platform_selected: vec![false; PLATFORM_NAMES.len()],
            progress: Arc::new(tokio_Mutex::new(progress_map)),
        }
    }
}

fn load_branch_keys() -> Vec<String> {
    let json = fs::read_to_string(DIRECTORY_BRANCH_NAMES_JSON)
        .expect("branch_names_mapping.json okunamadı");
    let parsed: HashMap<String, serde_json::Value> =
        serde_json::from_str(&json).expect("JSON parse hatası");

    let mut keys: Vec<String> = parsed.keys().cloned().collect();
    keys.sort();
    keys
}

impl eframe::App for MyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint();

        // Load logo texture if not loaded
        if self.logo_texture.is_none() {
            let bytes = include_bytes!("../assets/logo.png");
            if let Ok(image) = image::load_from_memory(bytes) {
                let image = image.to_rgba8();
                let size = [image.width() as usize, image.height() as usize];
                let pixels = image.as_flat_samples();
                let color_image = egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_slice());
                self.logo_texture = Some(ctx.load_texture("logo", color_image, Default::default()));
            }
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical(|ui| {
                // Logo area
                ui.vertical_centered(|ui| {
                    if let Some(texture) = &self.logo_texture {
                        ui.image(texture);
                    }
                });

                ui.separator();

                let space_for_bottom_panels = ui.available_size();

                ui.allocate_ui_with_layout(
                    space_for_bottom_panels,
                    egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(false),
                    |ui| {
                        // Left panel: Log
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width() / 2.0, ui.available_height()),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.heading("Log Dosyası");

                                let today = Local::now().format("%Y-%m-%d").to_string();
                                let log_path = format!("logs/output-{}.log", today);

                                let log_content = fs::read_to_string(&log_path)
                                    .map(|content| {
                                        const MAX_LINES: usize = 200;
                                        let lines: Vec<&str> = content
                                            .lines()
                                            .filter(|line| !line.contains("[TRACE]"))
                                            .rev()
                                            .take(MAX_LINES)
                                            .collect();
                                        lines.into_iter().rev().collect::<Vec<&str>>().join("\n")
                                    })
                                    .unwrap_or_else(|_| {
                                        "Log dosyası bulunamadı veya açılamadı.".to_string()
                                    });

                                egui::ScrollArea::vertical()
                                    .auto_shrink([true; 2])
                                    .max_height(ui.available_height())
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::TextEdit::multiline(&mut log_content.clone())
                                                .font(egui::TextStyle::Monospace)
                                                .desired_width(f32::INFINITY)
                                                .lock_focus(true)
                                                .code_editor(),
                                        );
                                    });
                            },
                        );

                        ui.separator();

                        // Right panel: Control Panel
                        ui.vertical(|ui| {
                            ui.heading("Kontrol Paneli");
                            // 🔒 Şube Seçimi
                            ui.add_enabled_ui(!*self.is_running.lock().unwrap(), |ui| {
                                ui.label("Şube Seçimi:");
                                egui::ComboBox::new("branch_selector", "")
                                    .selected_text(&self.branch_keys[self.selected_branch])
                                    .show_ui(ui, |ui| {
                                        for (i, key) in self.branch_keys.iter().enumerate() {
                                            ui.selectable_value(&mut self.selected_branch, i, key);
                                        }
                                    });
                            });

                            // 🔒 Platform Seçimi
                            ui.add_enabled_ui(!*self.is_running.lock().unwrap(), |ui| {
                                ui.label("Platform Seçimi:");
                                for (i, platform) in PLATFORM_NAMES.iter().enumerate() {
                                    ui.checkbox(&mut self.platform_selected[i], *platform);
                                }
                            });
                            
                            if *self.is_running.lock().unwrap() {
                                ui.add_enabled(false, egui::Button::new("İşlem Devam Ediyor..."));
                            } else if ui.button("Çalıştır").clicked() {
                                let branch_name = self.branch_keys[self.selected_branch].clone();
                                let selected_platforms: Vec<String> = self
                                    .platform_selected
                                    .iter()
                                    .enumerate()
                                    .filter_map(|(i, &selected)| {
                                        if selected {
                                            Some(PLATFORM_NAMES[i].to_string())
                                        } else {
                                            None
                                        }
                                    })
                                    .collect();

                                if selected_platforms.is_empty() {
                                    ui.label("Lütfen en az bir platform seçin.");
                                    return;
                                }

                                let statuses = self.step_statuses.clone();
                                let is_running = self.is_running.clone();

                                *is_running.lock().unwrap() = true;

                                for platform in selected_platforms.clone() {
                                    let statuses_cloned = statuses.clone();
                                    let is_running_cloned = is_running.clone();
                                    let branch_name_cloned = branch_name.clone();
                                    let ctx_cloned = ctx.clone();
                                    let platform_cloned = platform.clone();
                                    let progress = self.progress.clone(); // Arc<tokio::sync::Mutex<HashMap<...>>>

                                    {
                                        let mut map = statuses_cloned.lock().unwrap();
                                        map.insert(
                                            platform_cloned.clone(),
                                            vec![StepStatus::Pending; 5],
                                        );
                                    }

                                    {
                                        // Use a temporary runtime to block on the async mutex in sync context
                                        let rt = tokio::runtime::Runtime::new().unwrap();
                                        rt.block_on(async {
                                            let mut map = progress.lock().await;
                                            map.insert(platform_cloned.clone(), Some((0, 0))); // başlat
                                        });
                                    }

                                    std::thread::spawn(move || {
                                        let rt = tokio::runtime::Runtime::new().unwrap();
                                        rt.block_on(async move {
                                            // 1. Token
                                            let access_token = match get_access_token(DIRECTORY_GOOGLE_API_JSON).await {
                                                Ok(token) => {
                                                    statuses_cloned
                                                        .lock()
                                                        .unwrap()
                                                        .get_mut(&platform_cloned)
                                                        .unwrap()[0] = StepStatus::Success;
                                                    ctx_cloned.request_repaint();
                                                    token
                                                }
                                                Err(e) => {
                                                    statuses_cloned
                                                        .lock()
                                                        .unwrap()
                                                        .get_mut(&platform_cloned)
                                                        .unwrap()[0] = StepStatus::Error(format!(
                                                        "Token alınamadı: {}",
                                                        e
                                                    ));
                                                    *is_running_cloned.lock().unwrap() = false;
                                                    ctx_cloned.request_repaint();
                                                    return;
                                                }
                                            };

                                            // 2–5: Adım adım ilerleme
                                            let _ = roof_service(
                                                &access_token,
                                                &branch_name_cloned,
                                                &platform_cloned,
                                                Some({
                                                    let platform_cloned_inner =
                                                        platform_cloned.clone();
                                                    let ctx_cloned_inner = ctx_cloned.clone();
                                                    move |step, result| {
                                                        let mut statuses =
                                                            statuses_cloned.lock().unwrap();
                                                        let list = statuses
                                                            .get_mut(&platform_cloned_inner)
                                                            .unwrap();

                                                        let index = match step {
                                                            RoofStep::KeyFiltrele => 1,
                                                            RoofStep::MenuGetir => 2,
                                                            RoofStep::Flagger => 3,
                                                            RoofStep::IstekAt => 4,
                                                        };

                                                        list[index] = match result {
                                                            Ok(_) => StepStatus::Success,
                                                            Err(e) => StepStatus::Error(e),
                                                        };

                                                        ctx_cloned_inner.request_repaint();
                                                    }
                                                }),
                                                progress.clone(), // 👈 roof_service'e bu platform map'i gönder
                                            )
                                            .await;

                                            let mut map = progress.lock().await;
                                            // Try to keep the last known progress value, or set to (0, 0) if not found
                                            map.insert(platform_cloned.to_string(), None); // ✅ bar'ı temizle

                                            *is_running_cloned.lock().unwrap() = false;
                                            ctx_cloned.request_repaint();
                                        });
                                    });
                                }
                            }
                            ui.separator();
                            ui.heading("Çalışma Durumları:");

                            // ⬇️ Platform bazlı adım durumlarını göster
                            let step_statuses = self.step_statuses.lock().unwrap();
                            for (platform, steps) in step_statuses.iter() {
                                ui.group(|ui| {
                                    ui.label(format!("🔹 Platform: {}", platform));
                                    for (i, status) in steps.iter().enumerate() {
                                        let label = match status {
                                            StepStatus::Pending => "⏳ Beklemede",
                                            StepStatus::Success => "✅ Başarılı",
                                            StepStatus::Error(e) => &format!("❌ Hata: {}", e),
                                        };
                                        ui.label(format!("{}: {}", STEP_LABELS[i], label));
                                    }

                                    if let Ok(progress_map) = self.progress.try_lock() {
                                        if let Some(Some((current, total))) =
                                            progress_map.get(&platform.to_lowercase())
                                        {
                                            if *total > 0 {
                                                ui.add(
                                                    egui::ProgressBar::new(
                                                        *current as f32 / *total as f32,
                                                    )
                                                    .text(format!(
                                                        "Flag işlemi: {}/{}",
                                                        current, total
                                                    ))
                                                    .show_percentage(),
                                                );
                                            }
                                        }
                                    }
                                });
                            }
                        });
                    },
                );
            });
        });
        if *self.is_running.lock().unwrap() {
            ctx.request_repaint(); // arayüz adım adım ilerlesin
        }
    }
}
