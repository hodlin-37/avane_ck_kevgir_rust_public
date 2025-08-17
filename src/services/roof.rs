use log::{error, info};
use std::sync::Arc;
use std::collections::HashMap;
use avane_ck_rust_lib::services::migros::{filter_migros_keys_by_branch};
use crate::services::flagger::flagger;
use crate::services::migros as migros_service;
use crate::services::trendyol as trendyol_service;
use crate::services::yemeksepeti as yemeksepeti_service;
use crate::services::getir as getir_service;
use crate::schemas::struct_enums::{RoofStep, RoofStepResult};

pub async fn roof_service_trendyol(
    access_token: &str,
    branch_name: &str,
    on_step: Option<impl Fn(RoofStep, Result<(), String>) + Send + Sync + 'static>,
    progress: Arc<tokio::sync::Mutex<HashMap<std::string::String, std::option::Option<(usize, usize)>>>>,
) -> Vec<RoofStepResult> {
    let mut results = vec![];
    let platform_name = "trendyol";

    info!("[{}][{}] ▶️ Adım 1: Key filtreleme başlatılıyor", platform_name, branch_name);
    match trendyol_service::filter_trendyol_keys_by_branch(access_token, branch_name, ).await {
        Ok(filtered_keys) => {
            info!("[{}][{}] ✅ Adım 1: Key filtreleme tamam", platform_name, branch_name);
            results.push(RoofStepResult {
                step: RoofStep::KeyFiltrele,
                result: Ok(()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::KeyFiltrele, Ok(()));
            }

            info!("[{}][{}] ▶️ Adım 2: Menü getiriliyor", platform_name, branch_name);
            match trendyol_service::get_trendyol_active_menu_by_branch(
                branch_name,
                filtered_keys,
                access_token,
            ).await {
                Ok(_) => {
                    info!("[{}][{}] ✅ Adım 2: Menü getirildi", platform_name, branch_name);
                    results.push(RoofStepResult {
                        step: RoofStep::MenuGetir,
                        result: Ok(()),
                    });
                    if let Some(f) = &on_step {
                        f(RoofStep::MenuGetir, Ok(()));
                    }
                },
                Err(e) => {
                    error!("[{}][{}] ❌ Adım 2: Menü getirilemedi → {}", platform_name, branch_name, e);
                    results.push(RoofStepResult {
                        step: RoofStep::MenuGetir,
                        result: Err(e.to_string()),
                    });
                    if let Some(f) = &on_step {
                        f(RoofStep::MenuGetir, Err(e.to_string()));
                    }
                    return results;
                }
            }
        },
        Err(e) => {
            error!("[{}][{}] ❌ Adım 1: Key filtreleme hatası → {}", platform_name, branch_name, e);
            results.push(RoofStepResult {
                step: RoofStep::KeyFiltrele,
                result: Err(e.to_string()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::KeyFiltrele, Err(e.to_string()));
            }
            return results;
        }
    }

    info!("[{}][{}] ▶️ Adım 3: Flagger çağrılıyor", platform_name, branch_name);
    match flagger(branch_name, access_token, platform_name).await {
        Ok(_) => {
            info!("[{}][{}] ✅ Adım 3: Flagger başarılı", platform_name, branch_name);
            results.push(RoofStepResult {
                step: RoofStep::Flagger,
                result: Ok(()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::Flagger, Ok(()));
            }
        },
        Err(e) => {
            error!("[{}][{}] ❌ Adım 3: Flagger hatası → {}", platform_name, branch_name, e);
            results.push(RoofStepResult {
                step: RoofStep::Flagger,
                result: Err(e.to_string()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::Flagger, Err(e.to_string()));
            }
            return results;
        }
    }

    info!("[{}][{}] ▶️ Adım 4: Flag isteği atılıyor", platform_name, branch_name);
    match trendyol_service::trendyol_flag_requester(branch_name, platform_name, progress.clone()).await {
        Ok(_) => {
            info!("[{}][{}] ✅ Adım 4: Flag isteği başarılı", platform_name, branch_name);
            results.push(RoofStepResult {
                step: RoofStep::IstekAt,
                result: Ok(()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::IstekAt, Ok(()));
            }
        },
        Err(e) => {
            error!("[{}][{}] ❌ Adım 4: Flag isteği hatası → {}", platform_name, branch_name, e);
            results.push(RoofStepResult {
                step: RoofStep::IstekAt,
                result: Err(e.to_string()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::IstekAt, Err(e.to_string()));
            }
        }
    }

    results
}

pub async fn roof_service_migros(
    access_token: &str,
    branch_name: &str,
    on_step: Option<impl Fn(RoofStep, Result<(), String>) + Send + Sync + 'static>,
    progress: Arc<tokio::sync::Mutex<HashMap<std::string::String, std::option::Option<(usize, usize)>>>>,
) -> Vec<RoofStepResult> {
    let mut results = vec![];
    let platform_name = "migros";

    info!("[{}][{}] ▶️ Adım 1: Key filtreleme başlatılıyor", platform_name, branch_name);
    match filter_migros_keys_by_branch(access_token, branch_name).await {
        Ok(filtered_keys) => {
            info!("[{}][{}] ✅ Adım 1: Key filtreleme tamam", platform_name, branch_name);
            results.push(RoofStepResult {
                step: RoofStep::KeyFiltrele,
                result: Ok(()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::KeyFiltrele, Ok(()));
            }

            info!("[{}][{}] ▶️ Adım 2: Menü getiriliyor", platform_name, branch_name);
            match migros_service::get_migros_active_menu_by_branch(
                branch_name,
                filtered_keys,
                access_token,
            ).await {
                Ok(_) => {
                    info!("[{}][{}] ✅ Adım 2: Menü getirildi", platform_name, branch_name);
                    results.push(RoofStepResult {
                        step: RoofStep::MenuGetir,
                        result: Ok(()),
                    });
                    if let Some(f) = &on_step {
                        f(RoofStep::MenuGetir, Ok(()));
                    }
                },
                Err(e) => {
                    error!("[{}][{}] ❌ Adım 2: Menü getirilemedi → {}", platform_name, branch_name, e);
                    results.push(RoofStepResult {
                        step: RoofStep::MenuGetir,
                        result: Err(e.to_string()),
                    });
                    if let Some(f) = &on_step {
                        f(RoofStep::MenuGetir, Err(e.to_string()));
                    }
                    return results;
                }
            }
        },
        Err(e) => {
            error!("[{}][{}] ❌ Adım 1: Key filtreleme hatası → {}", platform_name, branch_name, e);
            results.push(RoofStepResult {
                step: RoofStep::KeyFiltrele,
                result: Err(e.to_string()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::KeyFiltrele, Err(e.to_string()));
            }
            return results;
        }
    }

    info!("[{}][{}] ▶️ Adım 3: Flagger çağrılıyor", platform_name, branch_name);
    match flagger(branch_name, access_token, platform_name).await {
        Ok(_) => {
            info!("[{}][{}] ✅ Adım 3: Flagger başarılı", platform_name, branch_name);
            results.push(RoofStepResult {
                step: RoofStep::Flagger,
                result: Ok(()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::Flagger, Ok(()));
            }
        },
        Err(e) => {
            error!("[{}][{}] ❌ Adım 3: Flagger hatası → {}", platform_name, branch_name, e);
            results.push(RoofStepResult {
                step: RoofStep::Flagger,
                result: Err(e.to_string()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::Flagger, Err(e.to_string()));
            }
            return results;
        }
    }

    info!("[{}][{}] ▶️ Adım 4: Flag isteği atılıyor", platform_name, branch_name);
    match migros_service::migros_flag_requester(branch_name, platform_name, progress.clone()).await {
        Ok(_) => {
            info!("[{}][{}] ✅ Adım 4: Flag isteği başarılı", platform_name, branch_name);
            results.push(RoofStepResult {
                step: RoofStep::IstekAt,
                result: Ok(()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::IstekAt, Ok(()));
            }
        },
        Err(e) => {
            error!("[{}][{}] ❌ Adım 4: Flag isteği hatası → {}", platform_name, branch_name, e);
            results.push(RoofStepResult {
                step: RoofStep::IstekAt,
                result: Err(e.to_string()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::IstekAt, Err(e.to_string()));
            }
        }
    }

    results
}

pub async fn roof_service_yemeksepeti(
    access_token: &str,
    branch_name: &str,
    on_step: Option<impl Fn(RoofStep, Result<(), String>) + Send + Sync + 'static>,
    progress: Arc<tokio::sync::Mutex<HashMap<std::string::String, std::option::Option<(usize, usize)>>>>,
) -> Vec<RoofStepResult> {
    let mut results = vec![];
    let platform_name = "yemeksepeti";

    info!("[{}][{}] ▶️ Adım 1: Key filtreleme başlatılıyor", platform_name, branch_name);
    match yemeksepeti_service::filter_yemeksepeti_keys_by_branch(access_token, branch_name).await {
        Ok(filtered_keys) => {
            info!("[{}][{}] ✅ Adım 1: Key filtreleme tamam", platform_name, branch_name);
            results.push(RoofStepResult {
                step: RoofStep::KeyFiltrele,
                result: Ok(()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::KeyFiltrele, Ok(()));
            }

            info!("[{}][{}] ▶️ Adım 2: Menü getiriliyor", platform_name, branch_name);
            match yemeksepeti_service::get_yemeksepeti_active_menu_by_branch(
                branch_name,
                filtered_keys,
                access_token,
            ).await {
                Ok(_) => {
                    info!("[{}][{}] ✅ Adım 2: Menü getirildi", platform_name, branch_name);
                    results.push(RoofStepResult {
                        step: RoofStep::MenuGetir,
                        result: Ok(()),
                    });
                    if let Some(f) = &on_step {
                        f(RoofStep::MenuGetir, Ok(()));
                    }
                },
                Err(e) => {
                    error!("[{}][{}] ❌ Adım 2: Menü getirilemedi → {}", platform_name, branch_name, e);
                    results.push(RoofStepResult {
                        step: RoofStep::MenuGetir,
                        result: Err(e.to_string()),
                    });
                    if let Some(f) = &on_step {
                        f(RoofStep::MenuGetir, Err(e.to_string()));
                    }
                    return results;
                }
            }
        },
        Err(e) => {
            error!("[{}][{}] ❌ Adım 1: Key filtreleme hatası → {}", platform_name, branch_name, e);
            results.push(RoofStepResult {
                step: RoofStep::KeyFiltrele,
                result: Err(e.to_string()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::KeyFiltrele, Err(e.to_string()));
            }
            return results;
        }
    }

    info!("[{}][{}] ▶️ Adım 3: Flagger çağrılıyor", platform_name, branch_name);
    match flagger(branch_name, access_token, platform_name).await {
        Ok(_) => {
            info!("[{}][{}] ✅ Adım 3: Flagger başarılı", platform_name, branch_name);
            results.push(RoofStepResult {
                step: RoofStep::Flagger,
                result: Ok(()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::Flagger, Ok(()));
            }
        },
        Err(e) => {
            error!("[{}][{}] ❌ Adım 3: Flagger hatası → {}", platform_name, branch_name, e);
            results.push(RoofStepResult {
                step: RoofStep::Flagger,
                result: Err(e.to_string()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::Flagger, Err(e.to_string()));
            }
            return results;
        }
    }

    info!("[{}][{}] ▶️ Adım 4: Flag isteği atılıyor", platform_name, branch_name);
    match yemeksepeti_service::yemeksepeti_flag_requester(branch_name, platform_name, progress.clone()).await {
        Ok(_) => {
            info!("[{}][{}] ✅ Adım 4: Flag isteği başarılı", platform_name, branch_name);
            results.push(RoofStepResult {
                step: RoofStep::IstekAt,
                result: Ok(()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::IstekAt, Ok(()));
            }
        },
        Err(e) => {
            error!("[{}][{}] ❌ Adım 4: Flag isteği hatası → {}", platform_name, branch_name, e);
            results.push(RoofStepResult {
                step: RoofStep::IstekAt,
                result: Err(e.to_string()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::IstekAt, Err(e.to_string()));
            }
        }
    }

    results
}

pub async fn roof_service_getir(
    access_token: &str,
    branch_name: &str,
    on_step: Option<impl Fn(RoofStep, Result<(), String>) + Send + Sync + 'static>,
    progress: Arc<tokio::sync::Mutex<HashMap<std::string::String, std::option::Option<(usize, usize)>>>>,
) -> Vec<RoofStepResult> {
    let mut results = vec![];
    let platform_name = "getir";

    info!("[{}][{}] ▶️ Adım 1: Key filtreleme başlatılıyor", platform_name, branch_name);
    match getir_service::filter_getir_keys_by_branch(access_token, branch_name).await {
        Ok(filtered_keys) => {
            info!("[{}][{}] ✅ Adım 1: Key filtreleme tamam", platform_name, branch_name);
            results.push(RoofStepResult {
                step: RoofStep::KeyFiltrele,
                result: Ok(()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::KeyFiltrele, Ok(()));
            }

            info!("[{}][{}] ▶️ Adım 2: Menü getiriliyor", platform_name, branch_name);
            match getir_service::get_getir_active_menu_by_branch(
                branch_name,
                filtered_keys,
                access_token,
            ).await {
                Ok(_) => {
                    info!("[{}][{}] ✅ Adım 2: Menü getirildi", platform_name, branch_name);
                    results.push(RoofStepResult {
                        step: RoofStep::MenuGetir,
                        result: Ok(()),
                    });
                    if let Some(f) = &on_step {
                        f(RoofStep::MenuGetir, Ok(()));
                    }
                },
                Err(e) => {
                    error!("[{}][{}] ❌ Adım 2: Menü getirilemedi → {}", platform_name, branch_name, e);
                    results.push(RoofStepResult {
                        step: RoofStep::MenuGetir,
                        result: Err(e.to_string()),
                    });
                    if let Some(f) = &on_step {
                        f(RoofStep::MenuGetir, Err(e.to_string()));
                    }
                    return results;
                }
            }
        },
        Err(e) => {
            error!("[{}][{}] ❌ Adım 1: Key filtreleme hatası → {}", platform_name, branch_name, e);
            results.push(RoofStepResult {
                step: RoofStep::KeyFiltrele,
                result: Err(e.to_string()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::KeyFiltrele, Err(e.to_string()));
            }
            return results;
        }
    }

    info!("[{}][{}] ▶️ Adım 3: Flagger çağrılıyor", platform_name, branch_name);
    match flagger(branch_name, access_token, platform_name).await {
        Ok(_) => {
            info!("[{}][{}] ✅ Adım 3: Flagger başarılı", platform_name, branch_name);
            results.push(RoofStepResult {
                step: RoofStep::Flagger,
                result: Ok(()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::Flagger, Ok(()));
            }
        },
        Err(e) => {
            error!("[{}][{}] ❌ Adım 3: Flagger hatası → {}", platform_name, branch_name, e);
            results.push(RoofStepResult {
                step: RoofStep::Flagger,
                result: Err(e.to_string()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::Flagger, Err(e.to_string()));
            }
            return results;
        }
    }

    info!("[{}][{}] ▶️ Adım 4: Flag isteği atılıyor", platform_name, branch_name);
    match getir_service::getir_flag_requester(branch_name, platform_name, progress.clone()).await {
        Ok(_) => {
            info!("[{}][{}] ✅ Adım 4: Flag isteği başarılı", platform_name, branch_name);
            results.push(RoofStepResult {
                step: RoofStep::IstekAt,
                result: Ok(()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::IstekAt, Ok(()));
            }
        },
        Err(e) => {
            error!("[{}][{}] ❌ Adım 4: Flag isteği hatası → {}", platform_name, branch_name, e);
            results.push(RoofStepResult {
                step: RoofStep::IstekAt,
                result: Err(e.to_string()),
            });
            if let Some(f) = &on_step {
                f(RoofStep::IstekAt, Err(e.to_string()));
            }
        }
    }

    results
}

pub async fn roof_service(
    access_token: &str,
    branch_name: &str,
    platform_name: &str,
    on_step: Option<impl Fn(RoofStep, Result<(), String>) + Send + Sync + 'static>,
    progress: Arc<tokio::sync::Mutex<HashMap<std::string::String, std::option::Option<(usize, usize)>>>>,
) -> Result<Vec<RoofStepResult>, Box<dyn std::error::Error>> {
    info!("[{}][{}] 🚀 roof_service başlatıldı", platform_name, branch_name);

    match platform_name {
        "Migros" => {
            let result = roof_service_migros(access_token, branch_name, on_step, progress).await;
            info!("[{}][{}] ✅ roof_service tamamlandı (Migros)", platform_name, branch_name);
            Ok(result)
        },
        "Trendyol" => {
            let result = roof_service_trendyol(access_token, branch_name, on_step, progress).await;
            info!("[{}][{}] ✅ roof_service tamamlandı (Trendyol)", platform_name, branch_name);
            Ok(result)
        },
        "Yemeksepeti" => {
            let result = roof_service_yemeksepeti(access_token, branch_name, on_step, progress).await;
            info!("[{}][{}] ✅ roof_service tamamlandı (Yemeksepeti)", platform_name, branch_name);
            Ok(result)
        },
        "Getir" => {
            let result = roof_service_getir(access_token, branch_name, on_step, progress).await;
            info!("[{}][{}] ✅ roof_service tamamlandı (Getir)", platform_name, branch_name);
            Ok(result)
        },
        other => {
            error!("❌ Geçersiz platform adı: '{}'", other);
            Err(Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Geçersiz platform adı: {}", other),
            )))
        }
    }
}

