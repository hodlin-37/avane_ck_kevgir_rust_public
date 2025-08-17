use avane_ck_rust_lib::utils::encrypt::encrypt_migros;
use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use futures::stream::{FuturesUnordered, StreamExt};
use log::{error, info, warn};
use serde_json::{Value, json};
use tokio::{
    fs,
    fs::File,
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::Mutex,
    time::{Duration, sleep},
};

use crate::config::constant::{
    BRANCH_JSON_DRIVE_ID, BRANCH_JSON_FILE_RANGE_MIGROS, DIRECTORY_BRANCH_NAMES_JSON,
    MIGROS_SECRET_KEY,
};
use crate::schemas::struct_enums::ModifierGroupIdsEnum;
use crate::schemas::struct_migros::{
    MigrosActivateResponse, MigrosActiveMenu, MigrosBranchJsonResponse, MigrosBranchJsonRow,
    MigrosEncryptedPayload, MigrosPayloadMenuDetails, MigrosPayloadOptions,
    MigrosPayloadStatusOptions, MigrosPayloadStatusProduct, MigrosResponseMenuDetails,
    MigrosResponseOptionsDetails,
};
use avane_ck_rust_lib::schemas::struct_migros::MigrosKeysRow;
use avane_ck_rust_lib::services::google_api_sheet::{get_sheet_values, get_spreadsheet_by_name};
use avane_ck_rust_lib::services::migros::parse_migros_keys;
use avane_ck_rust_lib::utils::{http::http_request_post, input::find_value_by_key_in_json};

const URL_MIGROS_MENU: &str =
    "https://gourmet.migrosonline.com/Menu/GetMenuDetailsByStoreAndStoreGroupId";
const URL_MIGROS_OPTIONS: &str = "https://gourmet.migrosonline.com/Menu/GetAllOptionsByMenuId";
const MIGROS_PRODUCT_STATUS_URL: &str =
    "https://gourmet.migrosonline.com/Menu/UpdateProductStatusByStoreId";
const MIGROS_OPTION_ACTIVATE_URL: &str =
    "https://gourmet.migrosonline.com/OptionItem/ActivateOptionItemStatusByStore";
const MIGROS_OPTION_DEACTIVATE_URL: &str =
    "https://gourmet.migrosonline.com/OptionItem/DeActivateOptionItemStatusByStore";

pub async fn post_migros_menu(
    restaurant_api_key: &str,
    store_id: i64,
    chain_id: i64,
) -> Result<MigrosResponseMenuDetails> {
    let migros_menu_payload = MigrosPayloadMenuDetails {
        store_id,
        store_group_id: chain_id,
    };

    let encrypted_payload_value = encrypt_migros(&migros_menu_payload, MIGROS_SECRET_KEY)
        .with_context(|| format!("❌ Payload şifreleme başarısız → store_id: {}", store_id))?;

    let encrypted_payload = MigrosEncryptedPayload {
        value: encrypted_payload_value,
    };

    let migros_menu_headers = Some(HashMap::from([
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Accept".to_string(), "application/json".to_string()),
        ("XApiKey".to_string(), restaurant_api_key.to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
    ]));

    let raw_response = http_request_post(URL_MIGROS_MENU, &encrypted_payload, migros_menu_headers)
        .await
        .with_context(|| "❌ Migros menü isteği başarısız (POST)")?
        .text()
        .await
        .with_context(|| "❌ Migros menü yanıtı düz metne çevrilemedi")?;

    let response: MigrosResponseMenuDetails = serde_json::from_str(&raw_response)
        .with_context(|| format!("❌ Menü yanıtı parse edilemedi → raw:\n{}", raw_response))?;

    info!(
        "✅ Migros menü başarıyla alındı → store_id: {}, chain_id: {}",
        store_id, chain_id
    );

    Ok(response)
}

pub async fn post_migros_options(
    restaurant_api_key: &str,
    menu_id: i64,
) -> Result<MigrosResponseOptionsDetails> {
    let migros_options_payload = MigrosPayloadOptions { menu_id };

    let encrypted_payload_value = encrypt_migros(&migros_options_payload, MIGROS_SECRET_KEY)
        .with_context(|| {
            format!(
                "❌ Options payload şifreleme başarısız → menu_id: {}",
                menu_id
            )
        })?;

    let encrypted_payload = MigrosEncryptedPayload {
        value: encrypted_payload_value,
    };

    let migros_menu_headers = Some(HashMap::from([
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Accept".to_string(), "application/json".to_string()),
        ("XApiKey".to_string(), restaurant_api_key.to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
    ]));

    let raw_response =
        http_request_post(URL_MIGROS_OPTIONS, &encrypted_payload, migros_menu_headers)
            .await
            .with_context(|| "❌ Migros opsiyon isteği başarısız (POST)")?
            .text()
            .await
            .with_context(|| "❌ Opsiyon yanıtı düz metne çevrilemedi")?;

    let response: MigrosResponseOptionsDetails = serde_json::from_str(&raw_response)
        .with_context(|| format!("❌ Opsiyon yanıtı parse edilemedi → raw:\n{}", raw_response))?;

    info!(
        "✅ Migros opsiyon verisi başarıyla alındı → menu_id: {}",
        menu_id
    );

    Ok(response)
}

pub fn parse_migros_active_menu(
    restaurant_id: i64,
    response_menu: &MigrosResponseMenuDetails,
    response_options: &MigrosResponseOptionsDetails,
    branch_json: Option<&MigrosBranchJsonResponse>,
    restaurant_key: &str,
) -> Result<Vec<MigrosActiveMenu>> {
    let mut active_menu = Vec::new();

    let mut product_count = 0;
    let mut option_count = 0;

    for menu_header_info in &response_menu.data.menu_header_infos {
        for food_menu_item in &menu_header_info.food_menu_item_details_dtos {
            let product_id = food_menu_item.product_id;
            let status = food_menu_item.status == "ACTIVE";
            let header_info_id = food_menu_item.id;
            let mut modifier_group_ids = vec![];

            let urun_id = branch_json.and_then(|json| {
                json.data
                    .iter()
                    .find(|x| x.product_id == product_id)
                    .map(|x| x.urun_id)
            });

            for option in &response_options.data {
                for option_info in &option.options_info.object_option_header_infos_v2 {
                    if product_id == option_info.owner_id {
                        modifier_group_ids.push(option_info.option_header_dto.id);
                    }
                }
            }

            let modifier_group_ids_enum = if modifier_group_ids.is_empty() {
                ModifierGroupIdsEnum::None("-".to_string())
            } else {
                ModifierGroupIdsEnum::Ids(modifier_group_ids)
            };

            active_menu.push(MigrosActiveMenu {
                r#type: "Product".to_string(),
                restaurant_id,
                category_id: menu_header_info.id,
                header_info_id,
                product_id,
                modifier_group_ids: modifier_group_ids_enum,
                status,
                urun_id: urun_id
                    .flatten()
                    .and_then(|id| if id == 0 { None } else { Some(id) }),
                flag: None,
                x_api_key: restaurant_key.to_string(),
            });

            product_count += 1;
        }
    }

    for option_header_info in &response_options.data {
        for option_info in &option_header_info
            .options_info
            .object_option_header_infos_v2
        {
            for option_item_info in &option_info.object_option_item_infos_v2 {
                let header_info_id = option_item_info.id;
                let product_id = option_item_info.option_item_dto.id;
                let category_id = option_info.option_header_dto.id;
                let status = option_item_info.option_item_dto.status == "ACTIVE";

                let urun_id = branch_json.and_then(|json| {
                    json.data
                        .iter()
                        .find(|x| x.product_id == header_info_id)
                        .map(|x| x.urun_id)
                });

                active_menu.push(MigrosActiveMenu {
                    r#type: "Option".to_string(),
                    restaurant_id,
                    category_id,
                    header_info_id,
                    product_id,
                    modifier_group_ids: ModifierGroupIdsEnum::None("-".to_string()),
                    status,
                    urun_id: urun_id
                        .flatten()
                        .and_then(|id| if id == 0 { None } else { Some(id) }),
                    flag: None,
                    x_api_key: restaurant_key.to_string(),
                });

                option_count += 1;
            }
        }
    }

    info!(
        "✅ Menü başarıyla parse edildi → Product: {}, Option: {}, Restoran ID: {}",
        product_count, option_count, restaurant_id
    );

    Ok(active_menu)
}

pub async fn get_migros_active_menu(
    restaurant_key: &str,
    store_id: i64,
    menu_id: i64,
    chain_id: i64,
    restaurant_id: i64,
    branch_json: Option<&MigrosBranchJsonResponse>,
) -> Result<Vec<MigrosActiveMenu>> {
    let migros_menu = post_migros_menu(restaurant_key, store_id, chain_id)
        .await
        .with_context(|| {
            format!(
                "❌ Migros menü bilgileri alınamadı → restaurant_key: {}, store_id: {}, chain_id: {}",
                restaurant_key, store_id, chain_id
            )
        })?;

    let migros_options = post_migros_options(restaurant_key, menu_id)
        .await
        .with_context(|| {
            format!(
                "❌ Migros opsiyon bilgileri alınamadı → restaurant_key: {}, menu_id: {}",
                restaurant_key, menu_id
            )
        })?;

    let active_menu = parse_migros_active_menu(
        restaurant_id,
        &migros_menu,
        &migros_options,
        branch_json,
        restaurant_key,
    )
    .with_context(|| {
        format!(
            "❌ Migros menü detayları parse edilemedi → restaurant_key: {}, menu_id: {}, chain_id: {}",
            restaurant_key, menu_id, chain_id
        )
    })?;

    info!(
        "✅ Aktif menü üretildi → Ürün sayısı: {}, restaurant_id: {}, menu_id: {}",
        active_menu.len(),
        restaurant_id,
        menu_id
    );

    Ok(active_menu)
}

pub async fn get_migros_active_menu_by_branch(
    branch_name: &str,
    keys_by_branch: Vec<MigrosKeysRow>,
    access_token: &str,
) -> Result<()> {
    let branch_name_mapped = find_value_by_key_in_json(DIRECTORY_BRANCH_NAMES_JSON, &branch_name)
        .context("❌ Şube adı eşleşmesi bulunamadı")?;

    let branch_integration_spreadsheet_id =
        get_spreadsheet_by_name(&branch_name_mapped, access_token, BRANCH_JSON_DRIVE_ID)
            .await
            .context("❌ Şubeye ait entegrasyon dosyası bulunamadı")?;

    let branch_integration_sheet_values = get_sheet_values(
        &branch_integration_spreadsheet_id,
        BRANCH_JSON_FILE_RANGE_MIGROS,
        access_token,
    )
    .await
    .context("❌ Entegrasyon sheet verileri okunamadı")?;

    let branch_json = Arc::new(Mutex::new(MigrosBranchJsonResponse { data: Vec::new() }));

    for (i, row) in branch_integration_sheet_values.values.iter().enumerate() {
        let value = serde_json::Value::Array(
            row.iter()
                .map(|s| serde_json::Value::String(s.clone()))
                .collect(),
        );
        match serde_json::from_value::<MigrosBranchJsonRow>(value) {
            Ok(parsed) => branch_json.lock().await.data.push(parsed),
            Err(e) => warn!("⚠️ Satır {} parse edilemedi → {:?}", i + 1, e),
        }
    }

    let folder_path = "src/storage";

    // Klasör yoksa oluştur
    if !Path::new(folder_path).exists() {
        fs::create_dir_all(folder_path)
            .await
            .context("❌ storage klasörü async olarak oluşturulamadı")?;
    }

    let file_path = format!("src/storage/migros_{}.jsonl", branch_name_mapped);
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&file_path)
        .with_context(|| format!("❌ Dosya oluşturulamadı: {}", file_path))?;
    let file = Arc::new(Mutex::new(file));

    let rows = keys_by_branch.clone();

    for chunk in rows.chunks(10) {
        let mut tasks = FuturesUnordered::new();

        for row in chunk {
            let row = row.clone();
            let file = file.clone();
            let branch_json = branch_json.clone();

            tasks.push(tokio::spawn(async move {
                let row_as_strings = vec![
                    row.chain_id.to_string(),
                    row.store_id.to_string(),
                    row.menu_id.to_string(),
                    row.brand_name.clone(),
                    row.brand_name_platform.clone(),
                    row.branch_name.clone(),
                    row.branch_brand_name.clone(),
                    row.branch_name_platform.clone(),
                    row.restaurant_key.clone(),
                ];

                let key_row = parse_migros_keys(&row_as_strings)
                    .map_err(|e| anyhow::anyhow!("Key parse hatası: {}", e))?;

                let items = get_migros_active_menu(
                    &key_row.restaurant_key,
                    key_row.store_id,
                    key_row.menu_id,
                    key_row.chain_id,
                    key_row.store_id,
                    Some(&*branch_json.lock().await),
                )
                .await
                .map_err(|e| anyhow::anyhow!("API hatası: {}", e))?;

                let mut file = file.lock().await;
                for item in items {
                    let json_string = serde_json::to_string(&item)
                        .map_err(|e| anyhow::anyhow!("Serileştirme hatası: {}", e))?;
                    writeln!(file, "{}", json_string)
                        .map_err(|e| anyhow::anyhow!("Dosya yazma hatası: {}", e))?;
                }

                Ok::<(), anyhow::Error>(())
            }));
        }

        while let Some(result) = tasks.next().await {
            match result {
                Ok(Ok(())) => {
                    info!("✅ Bir görev başarıyla tamamlandı");
                }
                Ok(Err(e)) => {
                    warn!("⚠️ Görev hatası: {}", e);
                }
                Err(e) => {
                    error!("💥 Görev çöktü (panic?): {}", e);
                }
            }
        }

        info!("⏳ 10'lu grup tamamlandı, 3 saniye bekleniyor...");
        sleep(Duration::from_secs(3)).await;
    }

    info!(
        "✅ Şube için tüm görevler tamamlandı → branch: {}",
        branch_name_mapped
    );

    Ok(())
}

pub async fn send_migros_activate_request(
    store_id: i64,
    is_product: bool,
    product_id: i64,
    restaurant_api_key: String,
) -> Result<()> {
    let migros_menu_headers = Some(HashMap::from([
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Accept".to_string(), "application/json".to_string()),
        ("XApiKey".to_string(), restaurant_api_key.clone()),
        ("Connection".to_string(), "keep-alive".to_string()),
    ]));

    if is_product {
        let payload = MigrosPayloadStatusProduct {
            store_id,
            product_id,
            status: "ACTIVE".to_string(),
        };

        let encrypted_payload_value = encrypt_migros(&payload, MIGROS_SECRET_KEY)
            .with_context(|| format!("❌ Ürün şifreleme başarısız → product_id: {}", product_id))?;
        let encrypted_payload = MigrosEncryptedPayload {
            value: encrypted_payload_value,
        };

        let raw_response = http_request_post(
            MIGROS_PRODUCT_STATUS_URL,
            &encrypted_payload,
            migros_menu_headers,
        )
        .await
        .with_context(|| "❌ Ürün aktivasyon isteği başarısız")?
        .text()
        .await
        .with_context(|| "❌ Aktivasyon yanıtı düz metne çevrilemedi")?;

        let response: MigrosActivateResponse = serde_json::from_str(&raw_response)
            .with_context(|| format!("❌ Aktivasyon yanıtı parse edilemedi → {}", raw_response))?;

        if !response.success {
            warn!(
                "⚠️ Ürün aktif edilemedi → product_id: {}, store_id: {}, Hata: {:?}",
                product_id, store_id, response.error_message
            );
        } else {
            info!(
                "✅ Ürün aktive edildi → product_id: {}, store_id: {}",
                product_id, store_id
            );
        }

        Ok(())
    } else {
        let payload = MigrosPayloadStatusOptions {
            store_id,
            option_item_id: product_id,
        };

        let encrypted_payload_value =
            encrypt_migros(&payload, MIGROS_SECRET_KEY).with_context(|| {
                format!(
                    "❌ Opsiyon şifreleme başarısız → option_item_id: {}",
                    product_id
                )
            })?;
        let encrypted_payload = MigrosEncryptedPayload {
            value: encrypted_payload_value,
        };

        let raw_response = http_request_post(
            MIGROS_OPTION_ACTIVATE_URL,
            &encrypted_payload,
            migros_menu_headers,
        )
        .await
        .with_context(|| "❌ Opsiyon aktivasyon isteği başarısız")?
        .text()
        .await
        .with_context(|| "❌ Opsiyon yanıtı düz metne çevrilemedi")?;

        let response: MigrosActivateResponse = serde_json::from_str(&raw_response)
            .with_context(|| format!("❌ Opsiyon yanıtı parse edilemedi → {}", raw_response))?;

        if !response.success {
            error!(
                "⚠️ Opsiyon aktif edilemedi → option_item_id: {}, store_id: {}, Hata: {:?}",
                product_id, store_id, response.error_message
            );
        } else {
            info!(
                "✅ Opsiyon aktive edildi → option_item_id: {}, store_id: {}",
                product_id, store_id
            );
        }

        Ok(())
    }
}

pub async fn send_migros_deactivate_request(
    store_id: i64,
    is_product: bool,
    product_id: i64,
    restaurant_api_key: String,
) -> Result<()> {
    let migros_menu_headers = Some(HashMap::from([
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Accept".to_string(), "application/json".to_string()),
        ("XApiKey".to_string(), restaurant_api_key.clone()),
        ("Connection".to_string(), "keep-alive".to_string()),
    ]));

    if is_product {
        let payload = MigrosPayloadStatusProduct {
            store_id,
            product_id,
            status: "PASSIVE".to_string(),
        };

        let encrypted_payload_value = encrypt_migros(&payload, MIGROS_SECRET_KEY)
            .with_context(|| format!("❌ Ürün şifreleme başarısız → product_id: {}", product_id))?;
        let encrypted_payload = MigrosEncryptedPayload {
            value: encrypted_payload_value,
        };

        let raw_response = http_request_post(
            MIGROS_PRODUCT_STATUS_URL,
            &encrypted_payload,
            migros_menu_headers,
        )
        .await
        .with_context(|| "❌ Ürün pasif etme isteği başarısız (POST)")?
        .text()
        .await
        .with_context(|| "❌ Ürün pasif yanıtı düz metne çevrilemedi")?;

        let response: MigrosActivateResponse = serde_json::from_str(&raw_response)
            .with_context(|| format!("❌ Ürün pasif yanıtı parse edilemedi → {}", raw_response))?;

        if !response.success {
            error!(
                "⚠️ Ürün pasifleştirilemedi → product_id: {}, store_id: {}, Hata: {:?}",
                product_id, store_id, response.error_message
            );
        } else {
            info!(
                "✅ Ürün pasif edildi → product_id: {}, store_id: {}",
                product_id, store_id
            );
        }

        Ok(())
    } else {
        let payload = MigrosPayloadStatusOptions {
            store_id,
            option_item_id: product_id,
        };

        let encrypted_payload_value =
            encrypt_migros(&payload, MIGROS_SECRET_KEY).with_context(|| {
                format!(
                    "❌ Opsiyon şifreleme başarısız → option_item_id: {}",
                    product_id
                )
            })?;
        let encrypted_payload = MigrosEncryptedPayload {
            value: encrypted_payload_value,
        };

        let raw_response = http_request_post(
            MIGROS_OPTION_DEACTIVATE_URL,
            &encrypted_payload,
            migros_menu_headers,
        )
        .await
        .with_context(|| "❌ Opsiyon pasif etme isteği başarısız (POST)")?
        .text()
        .await
        .with_context(|| "❌ Opsiyon pasif yanıtı düz metne çevrilemedi")?;

        let response: MigrosActivateResponse =
            serde_json::from_str(&raw_response).with_context(|| {
                format!("❌ Opsiyon pasif yanıtı parse edilemedi → {}", raw_response)
            })?;

        if !response.success {
            warn!(
                "⚠️ Opsiyon pasifleştirilemedi → option_item_id: {}, store_id: {}, Hata: {:?}",
                product_id, store_id, response.error_message
            );
        } else {
            info!(
                "✅ Opsiyon pasif edildi → option_item_id: {}, store_id: {}",
                product_id, store_id
            );
        }

        Ok(())
    }
}

pub async fn migros_additional_flagger(file_path: &str) -> Result<()> {
    let file = File::open(file_path)
        .await
        .with_context(|| format!("❌ '{}' dosyası açılamadı", file_path))?;
    let reader = BufReader::new(file);
    let mut lines = reader.lines();

    let mut all_rows: Vec<Value> = vec![];
    let mut line_index = 0;

    while let Some(line) = lines.next_line().await? {
        line_index += 1;
        match serde_json::from_str::<Value>(&line) {
            Ok(json) => all_rows.push(json),
            Err(e) => error!("❌ Satır {} JSON parse hatası: {:?}", line_index, e),
        }
    }

    info!("✅ Toplam {} satır okundu.", all_rows.len());

    let mut grouped: HashMap<i64, Vec<Value>> = HashMap::new();
    for row in all_rows.into_iter() {
        if let Some(restaurant_id) = row["restaurant_id"].as_i64() {
            grouped.entry(restaurant_id).or_default().push(row);
        }
    }

    info!("✅ {} farklı restaurant_id bulundu.", grouped.len());

    let mut updated_rows = vec![];

    for (rest_id, rows) in grouped.into_iter() {
        let mut category_flags: HashMap<i64, Vec<bool>> = HashMap::new();

        for row in &rows {
            if row["type"] == "Option" {
                if let Some(cat_id) = row["category_id"].as_i64() {
                    let val = row["flag"].as_bool().unwrap_or(false);
                    category_flags.entry(cat_id).or_default().push(val);
                }
            }
        }

        let mut updated = rows.clone();

        'product_loop: for row in updated.iter_mut() {
            if row["type"] == "Product" {
                if let Some(modifiers) = row["modifier_group_ids"].as_array() {
                    let modifiers_cloned = modifiers.clone();

                    for modifier in modifiers_cloned {
                        if let Some(cat_id) = modifier.as_i64() {
                            if let Some(flag_list) = category_flags.get(&cat_id) {
                                let has_true = flag_list.iter().any(|&f| f);

                                match (has_true, row.get("flag"), row.get("status")) {
                                    (true, Some(Value::Bool(true)), Some(Value::Bool(true))) => {
                                        row["flag"] = Value::Null;
                                    }
                                    (true, Some(Value::Bool(true)), _) => {
                                        row["flag"] = json!(true);
                                    }
                                    (true, Some(Value::Bool(false)), Some(Value::Bool(false))) => {
                                        row["flag"] = Value::Null;
                                        continue 'product_loop;
                                    }
                                    (true, Some(Value::Bool(false)), _) => {
                                        row["flag"] = json!(false);
                                        continue 'product_loop;
                                    }
                                    (true, Some(Value::Null), Some(Value::Null)) => {
                                        row["flag"] = json!(true);
                                    }
                                    (true, Some(Value::Null), _) => {
                                        row["flag"] = Value::Null;
                                    }
                                    (true, _, _) => {
                                        row["flag"] = json!(true);
                                    }
                                    (false, _, Some(Value::Bool(false))) => {
                                        row["flag"] = Value::Null;
                                        continue 'product_loop;
                                    }
                                    (false, _, _) => {
                                        row["flag"] = json!(false);
                                        continue 'product_loop;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let row_count = updated.len();
        updated_rows.extend(updated);
        info!(
            "📝 restaurant_id {} için {} satır işlendi.",
            rest_id, row_count
        );
    }

    let mut out_file = File::create(file_path)
        .await
        .with_context(|| format!("❌ '{}' dosyası yazmak için oluşturulamadı", file_path))?;

    for row in updated_rows {
        let line = serde_json::to_string(&row)?;
        out_file.write_all(line.as_bytes()).await?;
        out_file.write_all(b"\n").await?;
    }

    info!("✅ Güncellenmiş veri dosyaya yazıldı: '{}'", file_path);
    Ok(())
}

pub async fn migros_flag_requester(
    branch_name: &str,
    platform_name: &str,
    progress: Arc<
        tokio::sync::Mutex<HashMap<std::string::String, std::option::Option<(usize, usize)>>>,
    >,
) -> Result<()> {
    let branch_name_mapped = find_value_by_key_in_json(DIRECTORY_BRANCH_NAMES_JSON, branch_name)
        .ok_or_else(|| anyhow!("❌ Şube adı eşleşmesi bulunamadı: {}", branch_name))?;

    let input_path = format!("src/storage/{}_{}.jsonl", platform_name, branch_name_mapped);
    let file = File::open(&input_path)
        .await
        .with_context(|| format!("❌ Girdi dosyası açılamadı: {}", input_path))?;
    let reader = BufReader::new(file);
    let mut lines = reader.lines();

    let mut seen_product_ids = HashSet::new();
    let mut unique_items = Vec::new();
    let mut line_index = 0;

    while let Some(line) = lines.next_line().await? {
        line_index += 1;
        match serde_json::from_str::<Value>(&line) {
            Ok(json) => {
                if let Some(product_id) = json.get("product_id").and_then(|v| v.as_i64()) {
                    if seen_product_ids.insert(product_id) {
                        unique_items.push(json);
                    }
                }
            }
            Err(e) => {
                warn!("⚠️ Satır {} JSON parse hatası: {}", line_index, e);
            }
        }
    }

    let total = unique_items.len();
    info!(
        "✅ '{}' şubesi için toplam {} benzersiz ürün işlenecek.",
        branch_name, total
    );

    for (idx, item) in unique_items.iter().enumerate() {
        {
            let mut progress_map = progress.lock().await;
            progress_map.insert(platform_name.to_lowercase(), Some((idx + 1, total)));
        }
        let parsed: MigrosActiveMenu = serde_json::from_value(item.clone())
            .map_err(|e| anyhow!("❌ JSON yapısı beklenmedik: {}", e))?;

        let store_id = parsed.restaurant_id;
        let product_id = parsed.product_id;
        let restaurant_api_key = item
            .get("x_api_key")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        match parsed.flag {
            Some(true) => {
                send_migros_activate_request(
                    store_id,
                    parsed.r#type == "Product",
                    product_id,
                    restaurant_api_key,
                )
                .await
                .with_context(|| {
                    format!("❌ Aktivasyon isteği başarısız: product_id={}", product_id)
                })?;
            }
            Some(false) => {
                send_migros_deactivate_request(
                    store_id,
                    parsed.r#type == "Product",
                    product_id,
                    restaurant_api_key,
                )
                .await
                .with_context(|| {
                    format!(
                        "❌ Deaktivasyon isteği başarısız: product_id={}",
                        product_id
                    )
                })?;
            }
            None => {
                // flag tanımsız → işlem yapılmaz
            }
        }
    }

    {
        let mut progress_map = progress.lock().await;
        progress_map.insert(platform_name.to_lowercase(), None);
    }

    info!(
        "✅ '{}' şubesine ait tüm flag işlemleri tamamlandı ({} ürün).",
        branch_name, total
    );

    Ok(())
}
