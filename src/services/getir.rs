const GETIR_URL_AUTH: &str = "https://food-panel-backend.getirapi.com/users/login";
const GETIR_URL_MENU: &str = "https://food-panel-backend.getirapi.com/v2/menus/{}";
const GETIR_URL_PRODUCTS: &str =
    "https://food-panel-backend.getirapi.com/v2/restaurants/{}/products";
const GETIR_URL_MODIFIERS: &str =
    "https://food-panel-backend.getirapi.com/v2/restaurants/{}/option-categories";
const GETIR_URL_STATUS: &str = "https://food-panel-backend.getirapi.com/v2/products/{}/status";

use crate::config::constant::{
    BRANCH_JSON_DRIVE_ID, BRANCH_JSON_FILE_RANGE_GETIR, DIRECTORY_BRANCH_NAMES_JSON,
    GETIR_KEYS_RANGE, KEYS_SHEET_ID,
};
use crate::schemas::struct_getir::{
    GetirActiveMenu, GetirBranchJsonResponse, GetirBranchJsonRow, GetirKeysRow,
    GetirPayloadAuthorization, GetirPayloadStatusProduct, GetirResponseAuthorization,
    GetirResponseMenu, GetirResponseMenuCategory, GetirResponseMenuCategoryProduct,
    GetirResponseModifierGroup, GetirResponseProduct, GetirResponseProductsModifierGroup,
};

use crate::config::constant::{ACMA_KAPAMA_SHEET_ID, RECIPES_RANGE};
use crate::schemas::struct_enums::ModifierGroupIdsEnumString;
use crate::services::getir;
use anyhow::anyhow;
use anyhow::{Context, Result, bail};
use avane_ck_rust_lib::services::google_api_sheet::{get_sheet_values, get_spreadsheet_by_name};
use avane_ck_rust_lib::utils::http::{http_request_get, http_request_patch, http_request_post};
use avane_ck_rust_lib::utils::input::find_value_by_key_in_json;
use futures::future::join_all;
use futures::stream::FuturesUnordered;
use futures::stream::StreamExt;
use log::{error, info, warn};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::string::String;
use std::sync::Arc;
use tokio::{
    fs,
    fs::File,
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::Mutex,
    time::{Duration, sleep},
};

pub fn parse_getir_keys(row: &[String]) -> Result<GetirKeysRow> {
    if row.len() < 8 {
        bail!(
            "❌ Satırda beklenen en az 8 sütun var, ama {} bulundu.",
            row.len()
        );
    }

    Ok(GetirKeysRow {
        brand_name: row[0].clone(),
        branch_name: row[1].clone(),
        platform_brand_name: row[2].clone(),
        platform_branch_name: row[3].clone(),
        restaurant_id: row[4].clone(),
        menu_oid: row[5].clone(),
        orion_secret_key: row[6].clone(),
        user_name: row[7].clone(),
        password: row[8].clone(),
        latitude: row[9]
            .parse::<f64>()
            .with_context(|| format!("Float Parse Hatası: '{}'", row[9]))?,
        longitude: row[10]
            .parse::<f64>()
            .with_context(|| format!("Float Parse Hatası: '{}'", row[10]))?,
    })
}

pub async fn filter_getir_keys_by_branch(
    auth_token: &str,
    branch_name: &str,
) -> Result<Vec<GetirKeysRow>> {
    let sheet_values = get_sheet_values(KEYS_SHEET_ID, GETIR_KEYS_RANGE, auth_token)
        .await
        .with_context(|| "❌ Getir key sheet verileri alınamadı")?;

    let mut parsed_keys = vec![];
    let mut skipped_count = 0;

    for (i, row) in sheet_values.values.iter().enumerate() {
        match parse_getir_keys(row) {
            Ok(parsed) => parsed_keys.push(parsed),
            Err(e) => {
                skipped_count += 1;
                warn!("⚠️ Satır {} parse edilemedi → Hata: {:?}", i + 1, e);
            }
        }
    }

    let filtered_keys: Vec<GetirKeysRow> = parsed_keys
        .into_iter()
        .filter(|key| key.branch_name == branch_name)
        .collect();

    info!(
        "✅ '{}' şubesi için {} anahtar bulundu. Atlanan satır sayısı: {}",
        branch_name,
        filtered_keys.len(),
        skipped_count
    );

    Ok(filtered_keys)
}

pub async fn get_token_getir(user_name: &str, password: &str) -> Result<String> {
    let payload = GetirPayloadAuthorization {
        user_name: user_name.to_string(),
        password: password.to_string(),
    };

    let getir_auth_headers = Some(HashMap::from([
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
    ]));

    let raw_response = http_request_post(GETIR_URL_AUTH, &payload, getir_auth_headers)
        .await
        .with_context(|| "❌ Getir authorization isteği başarısız (POST)")?
        .text()
        .await
        .with_context(|| "❌ Token yanıtı düz metne çevrilemedi")?;

    let response: GetirResponseAuthorization = serde_json::from_str(&raw_response)
        .with_context(|| "❌ Getir authorization yanıtı JSON'a çevrilemedi")?;

    let access_token = response.token.clone();

    Ok(access_token)
}

pub async fn get_getir_menu(
    token: &str,
    restaurant_id: &str,
    menu_oid: &str,
) -> Result<GetirResponseMenu> {
    let getir_menu_headers = Some(HashMap::from([
        ("Accept".to_string(), "application/json".to_string()),
        ("token".to_string(), token.to_string()),
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("restaurantid".to_string(), restaurant_id.to_string()),
    ]));

    let getir_url_menu = GETIR_URL_MENU.replacen("{}", menu_oid, 1);

    let raw_response = http_request_get(&getir_url_menu, getir_menu_headers)
        .await
        .with_context(|| "❌ Getir menü isteği başarısız (GET)")?
        .text()
        .await
        .with_context(|| "❌ Getir menü yanıtı düz metne çevrilemedi")?;

    let response: GetirResponseMenu = serde_json::from_str(&raw_response)
        .with_context(|| format!("❌ Menü yanıtı parse edilemedi → raw:\n{}", raw_response))?;

    info!(
        "✅ Getir menü başarıyla alındı → restaurant_id: {}, menu_oid: {}",
        restaurant_id, menu_oid
    );

    Ok(response)
}

pub async fn get_getir_products(
    token: &str,
    restaurant_id: &str,
) -> Result<Vec<GetirResponseProduct>> {
    let getir_menu_headers = Some(HashMap::from([
        ("Accept".to_string(), "application/json".to_string()),
        ("token".to_string(), token.to_string()),
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("restaurantid".to_string(), restaurant_id.to_string()),
        ("Accept-Encoding".to_string(), "gzip, deflate, br".to_string()),
    ]));

    let getir_url_products = GETIR_URL_PRODUCTS.replacen("{}", restaurant_id, 1);

    let raw_response = http_request_get(&getir_url_products, getir_menu_headers)
        .await
        .with_context(|| "❌ Getir products isteği başarısız (GET)")?
        .text()
        .await
        .with_context(|| "❌ Getir products yanıtı düz metne çevrilemedi")?;

    let response: Vec<GetirResponseProduct> = serde_json::from_str(&raw_response)
        .with_context(|| format!("❌ Products yanıtı parse edilemedi."))?;

    info!(
        "✅ Getir products başarıyla alındı → restaurant_id: {}",
        restaurant_id,
    );

    Ok(response)
}

pub async fn get_getir_modifiers(
    token: &str,
    restaurant_id: &str,
) -> Result<Vec<GetirResponseModifierGroup>> {
    let getir_menu_headers = Some(HashMap::from([
        ("Accept".to_string(), "application/json".to_string()),
        ("token".to_string(), token.to_string()),
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("restaurantid".to_string(), restaurant_id.to_string()),
    ]));

    let getir_url_modifiers = GETIR_URL_MODIFIERS.replacen("{}", restaurant_id, 1);

    let raw_response = http_request_get(&getir_url_modifiers, getir_menu_headers)
        .await
        .with_context(|| "❌ Getir products isteği başarısız (GET)")?
        .text()
        .await
        .with_context(|| "❌ Getir products yanıtı düz metne çevrilemedi")?;

    let response: Vec<GetirResponseModifierGroup> = serde_json::from_str(&raw_response)
        .with_context(|| format!("❌ Menü yanıtı parse edilemedi."))?;

    info!(
        "✅ Getir products başarıyla alındı → restaurant_id: {}",
        restaurant_id,
    );

    Ok(response)
}

pub fn parse_getir_active_menu(
    restaurant_id: &str,
    menu_oid: &str,
    response_menu: &GetirResponseMenu,
    response_products: Vec<&GetirResponseProduct>,
    response_modifiers: Vec<&GetirResponseModifierGroup>,
    branch_json: Vec<&GetirBranchJsonRow>,
    token: &str,
) -> Result<Vec<GetirActiveMenu>> {
    let mut active_menu = Vec::new();
    let mut product_id_status_map: HashMap<String, Option<bool>> = HashMap::new();

    for p in response_products.clone() {
        let p_status = if p.status == 100 {
            Some(true)
        } else if p.status == 200 {
            Some(false)
        } else {
            None
        }; // 100: Aktif, 200 Pasif
        product_id_status_map.insert(p.product_id.to_string(), p_status);
    }

    let mut product_count = 0;
    let mut option_count = 0;

    for category in &response_menu.categories {
        let category_id = &category.category_id;
        for category_products in &category.products {
            let category_product_id = &category_products.product_id;
            for product in &response_products {
                if &product.product_id == category_product_id {
                    let product_id = &product.product_id;
                    let product_status = if product.status == 100 {
                        Some(true)
                    } else if product.status == 200 {
                        Some(false)
                    } else {
                        None
                    }; // 100: Aktif, 200 Pasif
                    let product_price = product.price;
                    let mut product_modifier_group_ids: Vec<String> = Vec::new();

                    for product_modifier_group in &product.modifier_groups {
                        if let Some(product_modifier_group) = product_modifier_group {
                            let modifier_group_id = &product_modifier_group.modifier_group_id;
                            product_modifier_group_ids.push(modifier_group_id.clone());
                        }
                    }

                    let modifier_group_ids_enum = if product_modifier_group_ids.is_empty() {
                        ModifierGroupIdsEnumString::None("-".to_string())
                    } else {
                        ModifierGroupIdsEnumString::Ids(product_modifier_group_ids)
                    };

                    let urun_id = branch_json.iter().find_map(|row| {
                        if row.product_id == *product_id {
                            Some(row.urun_id)
                        } else {
                            None
                        }
                    });

                    active_menu.push(GetirActiveMenu {
                        r#type: "Product".to_string(),
                        restaurant_id: restaurant_id.to_string(),
                        menu_oid: menu_oid.to_string(),
                        category_id: category_id.clone(),
                        product_id: product_id.clone(),
                        option_id: None,
                        modifier_group_ids: modifier_group_ids_enum,
                        status: product_status,
                        price: product_price.unwrap_or(0.0),
                        urun_id: urun_id
                            .flatten()
                            .and_then(|id| if id == 0 { None } else { Some(id) }),
                        flag: None,
                        token: token.to_string(),
                    });

                    product_count += 1;
                }
            }
        }
    }

    let used_modifier_group_ids: HashSet<String> = active_menu
        .iter()
        .filter_map(|item| {
            if let ModifierGroupIdsEnumString::Ids(ids) = &item.modifier_group_ids {
                Some(ids.clone())
            } else {
                None
            }
        })
        .flatten()
        .collect();

    for modifier_group in &response_modifiers {
        if used_modifier_group_ids.contains(&modifier_group.modifier_group_id) {
            for modifier in &modifier_group.modifiers {
                let modifier_group_id = &modifier_group.modifier_group_id;
                let modifier_id = &modifier.modifier_product_id;
                let modifier_option_id = &modifier.modifier_id;
                let modifier_price = modifier.price;
                let modifier_status = product_id_status_map
                    .get(modifier_id)
                    .cloned()
                    .unwrap_or(None);

                let urun_id = branch_json.iter().find_map(|row| {
                    if row.product_id == *modifier_option_id {
                        Some(row.urun_id)
                    } else {
                        None
                    }
                });

                active_menu.push(GetirActiveMenu {
                    r#type: "Option".to_string(),
                    restaurant_id: restaurant_id.to_string(),
                    menu_oid: menu_oid.to_string(),
                    category_id: modifier_group_id.clone(),
                    product_id: modifier_id.clone(),
                    option_id: Some(modifier_option_id.clone()),
                    modifier_group_ids: ModifierGroupIdsEnumString::None("-".to_string()),
                    status: modifier_status,
                    price: modifier_price,
                    urun_id: urun_id
                        .flatten()
                        .and_then(|id| if id == 0 { None } else { Some(id) }),
                    flag: None,
                    token: token.to_string(),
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

pub async fn get_getir_active_menu(
    token: &str,
    restaurant_id: &str,
    menu_oid: &str,
    branch_json: Vec<&GetirBranchJsonRow>,
) -> Result<Vec<GetirActiveMenu>> {
    let getir_menu = get_getir_menu(token, restaurant_id, menu_oid)
        .await
        .with_context(|| {
            format!(
                "❌ Getir menü bilgileri alınamadı → token: {}, restaurant_id: {}, menu_oid: {}",
                token, restaurant_id, menu_oid
            )
        })?;

    let getir_products = get_getir_products(token, restaurant_id)
        .await
        .map_err(|e| anyhow::anyhow!("Getir products bilgileri alınamadı: {}", e))?;

    let getir_modifiers = get_getir_modifiers(token, restaurant_id)
        .await
        .map_err(|e| anyhow::anyhow!("Getir modifiers bilgileri alınamadı: {}", e))?;

    let active_menu = parse_getir_active_menu(
        restaurant_id,
        menu_oid,
        &getir_menu,
        getir_products.iter().collect(),
        getir_modifiers.iter().collect(),
        branch_json,
        token,
    )
    .with_context(|| {
        format!(
            "❌ Getir menü detayları parse edilemedi → token: {}, restaurant_id: {}, menu_oid: {}",
            token, restaurant_id, menu_oid
        )
    })?;

    info!(
        "✅ Aktif menü üretildi → Ürün sayısı: {}, restaurant_id: {}, menu_oid: {}",
        active_menu.len(),
        restaurant_id,
        menu_oid
    );

    Ok(active_menu)
}

pub async fn get_getir_active_menu_by_branch(
    branch_name: &str,
    keys_by_branch: Vec<GetirKeysRow>,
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
        BRANCH_JSON_FILE_RANGE_GETIR,
        access_token,
    )
    .await
    .context("❌ Entegrasyon sheet verileri okunamadı")?;

    let branch_json = Arc::new(Mutex::new(GetirBranchJsonResponse { data: Vec::new() }));

    for (i, row) in branch_integration_sheet_values.values.iter().enumerate() {
        let value = serde_json::Value::Array(
            row.iter()
                .map(|s| serde_json::Value::String(s.clone()))
                .collect(),
        );
        match serde_json::from_value::<GetirBranchJsonRow>(value) {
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

    let file_path = format!("src/storage/getir_{}.jsonl", branch_name_mapped);
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&file_path)
        .with_context(|| format!("❌ Dosya oluşturulamadı: {}", file_path))?;
    let file = Arc::new(Mutex::new(file));

    let rows = keys_by_branch.clone();

    let token = get_token_getir(&rows[0].user_name, &rows[0].password).await?;
    let branch_json_data = Arc::new(branch_json.lock().await.data.clone());

    for chunk in rows.chunks(10) {
        let mut tasks = FuturesUnordered::new();

        for row in chunk {
            let row = row.clone();
            let file = file.clone();
            let token_cloned = token.clone();
            let branch_json_data_cloned = branch_json_data.clone();

            tasks.push(tokio::spawn(async move {
                let row_as_strings = vec![
                    row.brand_name.clone(),
                    row.branch_name.clone(),
                    row.platform_brand_name.clone(),
                    row.platform_branch_name.clone(),
                    row.restaurant_id.clone(),
                    row.menu_oid.clone(),
                    row.orion_secret_key.clone(),
                    row.user_name.clone(),
                    row.password.clone(),
                    row.latitude.to_string(),
                    row.longitude.to_string(),
                ];

                let key_row = parse_getir_keys(&row_as_strings)
                    .map_err(|e| anyhow::anyhow!("Key parse hatası: {}", e))?;

                let items = get_getir_active_menu(
                    &token_cloned,
                    &key_row.restaurant_id,
                    &key_row.menu_oid,
                    branch_json_data_cloned.iter().collect(),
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
        sleep(Duration::from_secs(5)).await;
    }

    info!(
        "✅ Şube için tüm görevler tamamlandı → branch: {}",
        branch_name_mapped
    );

    Ok(())
}

pub async fn getir_additional_flagger(file_path: &str) -> Result<()> {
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

    let mut grouped: HashMap<String, Vec<Value>> = HashMap::new();
    for row in all_rows.into_iter() {
        if let Some(restaurant_id) = row["restaurant_id"].as_str() {
            grouped
                .entry(restaurant_id.to_string())
                .or_default()
                .push(row);
        }
    }

    info!("✅ {} farklı restaurant_id bulundu.", grouped.len());

    let mut updated_rows_by_store: HashMap<String, Vec<Value>> = HashMap::new();

    for (rest_id, rows) in grouped.iter() {
        let mut category_flags: HashMap<String, Vec<bool>> = HashMap::new();

        for row in rows {
            if row["type"] == "Option" {
                if let Some(cat_id) = row["category_id"].as_str() {
                    let flag_val = match row.get("flag") {
                        Some(Value::Bool(b)) => *b,
                        Some(Value::Null) | None => {
                            // flag null ise status kontrol edilir
                            match row.get("status") {
                                Some(Value::Bool(b)) => *b,
                                _ => false, // status da uygun değilse default olarak false
                            }
                        }
                        _ => false,
                    };

                    category_flags
                        .entry(cat_id.to_string())
                        .or_default()
                        .push(flag_val);
                }
            }
        }

        let mut updated = rows.clone();

        'product_loop: for row in updated.iter_mut() {
            if row["type"] == "Product" {
                if let Some(modifiers) = row["modifier_group_ids"].as_array() {
                    let modifiers_cloned = modifiers.clone();

                    for modifier in modifiers_cloned {
                        if let Some(cat_id) = modifier.as_str() {
                            if let Some(flag_list) = category_flags.get(cat_id) {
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
        updated_rows_by_store.insert(rest_id.clone(), updated);
        info!(
            "📝 restaurant_id {} için {} satır işlendi.",
            rest_id, row_count
        );
    }

    // Grup bazlı sıralama
    let sorted_all: Vec<Value> = updated_rows_by_store
        .into_iter()
        .flat_map(|(_store_id, rows)| {
            // Tüm Product ID'leri çıkar
            let product_ids: std::collections::HashSet<String> = rows
                .iter()
                .filter(|r| r["type"] == "Product")
                .filter_map(|r| r["product_id"].as_str().map(|id| id.to_string()))
                .collect();

            // Sıralama fonksiyonu
            let sort_key = |r: &Value| {
                let flag = r.get("flag");
                let type_ = r["type"].as_str().unwrap_or("");
                let pid = r["product_id"].as_str().map(|id| id.to_string());
                let is_linked = pid.as_ref().map_or(false, |id| product_ids.contains(id));

                match flag {
                    Some(val) if val == &json!(false) => match type_ {
                        "Product" => (0, 0),
                        "Option" => (1, if is_linked { 0 } else { 1 }),
                        _ => (2, 0),
                    },
                    Some(val) if val == &json!(true) => match type_ {
                        "Option" => (3, if is_linked { 1 } else { 0 }),
                        "Product" => (4, 0),
                        _ => (4, 1),
                    },
                    _ => (5, 0), // flag null veya eksik
                }
            };

            let mut all = rows.clone();
            all.sort_by_key(|r| sort_key(r));
            all
        })
        .collect();

    info!(
        "✅ Toplam {} satır sıralandı ve yazıma hazırlandı.",
        sorted_all.len()
    );

    // Dosyaya yaz
    let mut out_file = File::create(file_path)
        .await
        .with_context(|| format!("❌ '{}' dosyası yazmak için oluşturulamadı", file_path))?;

    for row in sorted_all {
        let line = serde_json::to_string(&row)?;
        out_file.write_all(line.as_bytes()).await?;
        out_file.write_all(b"\n").await?;
    }

    info!("✅ Güncellenmiş veri dosyaya yazıldı: '{}'", file_path);
    Ok(())
}

pub async fn send_getir_activate_request(
    restaurant_id: &str,
    token: &str,
    product_id: &str,
) -> Result<()> {
    let getir_status_headers = Some(HashMap::from([
        ("Accept".to_string(), "application/json".to_string()),
        ("token".to_string(), token.to_string()),
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("restaurantid".to_string(), restaurant_id.to_string()),
    ]));

    let trendyol_status_payload = GetirPayloadStatusProduct { status: 100 };

    let response = http_request_patch(
        &GETIR_URL_STATUS.replacen("{}", &product_id.to_string(), 1),
        &trendyol_status_payload,
        getir_status_headers,
    )
    .await
    .with_context(|| "❌ Ürün aktivasyon isteği başarısız")?;

    if response.status().as_u16() == 200 {
        info!(
            "✅ Ürün aktivasyonu başarılı (restaurant_id {}, product_id: {})",
            restaurant_id, product_id
        );
    } else {
        warn!(
            "❌ Ürün aktivasyonu başarısız (restaurant_id {}, product_id: {}, status: {}, e: {:?})",
            restaurant_id,
            product_id,
            response.status(),
            response.text().await
        );
    }

    Ok(())
}

pub async fn send_getir_deactivate_request(
    restaurant_id: &str,
    token: &str,
    product_id: &str,
) -> Result<()> {
    let getir_status_headers = Some(HashMap::from([
        ("Accept".to_string(), "application/json".to_string()),
        ("token".to_string(), token.to_string()),
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("restaurantid".to_string(), restaurant_id.to_string()),
    ]));

    let trendyol_status_payload = GetirPayloadStatusProduct { status: 200 };

    let response = http_request_patch(
        &GETIR_URL_STATUS.replacen("{}", &product_id.to_string(), 1),
        &trendyol_status_payload,
        getir_status_headers,
    )
    .await
    .with_context(|| "❌ Ürün deaktivasyon isteği başarısız")?;

    if response.status().as_u16() == 200 {
        info!(
            "✅ Ürün deaktivasyonu başarılı (restaurant_id {}, product_id: {})",
            restaurant_id, product_id
        );
    } else {
        warn!(
            "❌ Ürün deaktivasyonu başarısız (restaurant_id {}, product_id: {}, status: {}, e: {:?})",
            restaurant_id,
            product_id,
            response.status(),
            response.text().await
        );
    }

    Ok(())
}

pub async fn getir_flag_requester(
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
        match serde_json::from_str::<GetirActiveMenu>(&line) {
            Ok(json) => {
                let product_id = &json.product_id;
                let product_type = &json.r#type;
                let key = (product_id.clone(), product_type.clone());
                if seen_product_ids.insert(key) {
                    unique_items.push(json);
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

    for (chunk_start, chunk) in unique_items.chunks(2).enumerate() {
        let mut tasks = vec![];

        for (offset, item) in chunk.iter().enumerate() {
            let item = item.clone();
            let platform_name = platform_name.to_string();
            let progress = Arc::clone(&progress);
            let global_index = chunk_start * 2 + offset;

            let fut = async move {
                let parsed: GetirActiveMenu = item.clone();

                let restaurant_id = parsed.restaurant_id;
                let product_id = parsed.product_id;
                let token = parsed.token.to_string();

                {
                    let mut progress_map = progress.lock().await;
                    progress_map.insert(
                        platform_name.to_lowercase(),
                        Some((global_index + 1, total)),
                    );
                }

                match parsed.flag {
                    Some(true) => {
                        send_getir_activate_request(&restaurant_id, &token, &product_id)
                            .await
                            .with_context(|| {
                                format!("❌ Aktivasyon isteği başarısız: product_id={}", product_id)
                            })?;
                    }
                    Some(false) => {
                        send_getir_deactivate_request(&restaurant_id, &token, &product_id)
                            .await
                            .with_context(|| {
                                format!(
                                    "❌ Deaktivasyon isteği başarısız: product_id={}",
                                    product_id
                                )
                            })?;
                    }
                    None => {
                        // işlem yapılmaz
                    }
                }

                Ok::<(), anyhow::Error>(())
            };

            tasks.push(fut);
        }

        let _ = join_all(tasks).await;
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
