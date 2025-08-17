use std::{
    collections::{HashMap, HashSet},
    fs::OpenOptions,
    io::Write,
    path::Path,
    sync::Arc,
};

use anyhow::{Context, Result, anyhow, bail};
use futures::future::join_all;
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

use crate::{
    config::constant::{
        BRANCH_JSON_DRIVE_ID, BRANCH_JSON_FILE_RANGE_TRENDYOL, DIRECTORY_BRANCH_NAMES_JSON,
        KEYS_SHEET_ID, TRENDYOL_KEYS_RANGE,
    },
    schemas::{
        struct_enums::ModifierGroupIdsEnum,
        struct_trendyol::{
            TrendyolActiveMenu, TrendyolBranchJsonResponse, TrendyolBranchJsonRow, TrendyolKeysRow,
            TrendyolPayloadStatusProduct, TrendyolResponseMenuDetails,
        },
    },
};
use avane_ck_rust_lib::services::google_api_sheet::{get_sheet_values, get_spreadsheet_by_name};
use avane_ck_rust_lib::utils::http::{http_request_get, http_request_put};
use avane_ck_rust_lib::utils::input::find_value_by_key_in_json;

const URL_TRENDYOL_MENU: &str =
    "https://api.tgoapis.com/integrator/product/meal/suppliers/{}/stores/{}/products";

const URL_TRENDYOL_STATUS: &str =
    "https://api.tgoapis.com/integrator/product/meal/suppliers/{}/stores/{}/products/{}/status";

fn parse_trendyol_keys(row: &[String]) -> Result<TrendyolKeysRow> {
    if row.len() < 8 {
        bail!(
            "❌ Satırda beklenen en az 8 sütun var, ama {} bulundu.",
            row.len()
        );
    }

    Ok(TrendyolKeysRow {
        seller_id: row[0].parse().context("Satıcı ID'si dönüştürülemedi")?,
        brand_name: row[1].clone(),
        branch_name: row[2].clone(),
        store_id: row[3].parse().context("Mağaza ID'si dönüştürülemedi")?,
        basic_token: row[4].clone(),
        user_name: row[5].clone(),
        password: row[6].clone(),
        api_key: row[7].clone(),
        longitude: row[8].parse().context("Boylam dönüştürülemedi")?,
        latitude: row[9].parse().context("Enlem dönüştürülemedi")?,
    })
}

pub async fn filter_trendyol_keys_by_branch(
    auth_token: &str,
    branch_name: &str,
) -> Result<Vec<TrendyolKeysRow>> {
    let sheet_values = get_sheet_values(KEYS_SHEET_ID, TRENDYOL_KEYS_RANGE, auth_token)
        .await
        .with_context(|| "❌ Trendyol key sheet verileri alınamadı")?;

    let mut parsed_keys = vec![];
    let mut skipped_count = 0;

    for (i, row) in sheet_values.values.iter().enumerate() {
        match parse_trendyol_keys(row) {
            Ok(parsed) => parsed_keys.push(parsed),
            Err(e) => {
                skipped_count += 1;
                warn!("⚠️ Satır {} parse edilemedi → Hata: {:?}", i + 1, e);
            }
        }
    }

    let filtered_keys: Vec<TrendyolKeysRow> = parsed_keys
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

pub async fn get_trendyol_menu(
    basic_token: &str,
    store_id: i64,
    seller_id: i64,
) -> Result<TrendyolResponseMenuDetails> {
    let trendyol_menu_url = URL_TRENDYOL_MENU
        .replacen("{}", &seller_id.to_string(), 1)
        .replacen("{}", &store_id.to_string(), 1);

    let authorization_token = "Basic ".to_string() + basic_token;

    let trendyol_menu_headers = Some(HashMap::from([
        ("Content-Type".to_string(), "application/json".to_string()),
        ("Accept".to_string(), "application/json".to_string()),
        ("Authorization".to_string(), authorization_token.to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
    ]));

    let raw_response = http_request_get(&trendyol_menu_url, trendyol_menu_headers)
        .await
        .with_context(|| "❌ Trendyol menü isteği başarısız (GET)")?
        .text()
        .await
        .with_context(|| "❌ Trendyol menü yanıtı düz metne çevrilemedi")?;

    let response: TrendyolResponseMenuDetails = serde_json::from_str(&raw_response)
        .with_context(|| format!("❌ Menü yanıtı parse edilemedi → raw:\n{}", raw_response))?;

    info!(
        "✅ Trendyol menü başarıyla alındı → store_id: {}, seller_id: {}",
        store_id, seller_id
    );

    Ok(response)
}

pub fn parse_trendyol_active_menu(
    store_id: i64,
    seller_id: i64,
    response_menu: &TrendyolResponseMenuDetails,
    branch_json: Option<&TrendyolBranchJsonResponse>,
    restaurant_key: &str,
) -> Result<Vec<TrendyolActiveMenu>> {
    let mut active_menu = Vec::new();

    let mut product_count = 0;
    let mut option_count = 0;

    for section in &response_menu.sections {
        for section_product in &section.products {
            let section_product_id = section_product.product_id;
            for product in &response_menu.products {
                if product.product_id == section_product_id {
                    let product_id = product.product_id;
                    let status = product.product_status == "ACTIVE";

                    let mut modifier_group_ids = vec![];
                    for modifier_group in &product.modifier_groups {
                        if let Some(modifier_group) = modifier_group {
                            modifier_group_ids.push(modifier_group.modifier_group_id);
                        }
                    }
                    let modifier_group_ids_enum = if modifier_group_ids.is_empty() {
                        ModifierGroupIdsEnum::None("-".to_string())
                    } else {
                        ModifierGroupIdsEnum::Ids(modifier_group_ids)
                    };

                    let urun_id = branch_json.and_then(|json| {
                        json.data
                            .iter()
                            .find(|x| x.product_id == product_id)
                            .map(|x| x.urun_id)
                    });

                    active_menu.push(TrendyolActiveMenu {
                        r#type: "Product".to_string(),
                        store_id,
                        seller_id,
                        category_id: section.category_id,
                        product_id,
                        modifier_group_ids: modifier_group_ids_enum,
                        status,
                        urun_id: urun_id
                            .flatten()
                            .and_then(|id| if id == 0 { None } else { Some(id) }),
                        flag: None,
                        basic_token: restaurant_key.to_string(),
                    });

                    product_count += 1;
                }
            }
        }
    }

    for modifier_group in &response_menu.modifier_groups {
        for modifier_product in &modifier_group.modifier_products {
            let category_id = modifier_group.modifier_group_id;
            let product_id = modifier_product.modifier_product_id;
            for product in &response_menu.products {
                if product.product_id == product_id {
                    let status = product.product_status == "ACTIVE";

                    let urun_id = branch_json.and_then(|json| {
                        json.data
                            .iter()
                            .find(|x| x.product_id == product_id)
                            .map(|x| x.urun_id)
                    });

                    active_menu.push(TrendyolActiveMenu {
                        r#type: "Option".to_string(),
                        store_id,
                        seller_id,
                        category_id,
                        product_id,
                        modifier_group_ids: ModifierGroupIdsEnum::None("-".to_string()),
                        status,
                        urun_id: urun_id
                            .flatten()
                            .and_then(|id| if id == 0 { None } else { Some(id) }),
                        flag: None,
                        basic_token: restaurant_key.to_string(),
                    });

                    option_count += 1;
                }
            }
        }
    }

    info!(
        "✅ Menü başarıyla parse edildi → Product: {}, Option: {}, Restoran ID: {}",
        product_count, option_count, store_id
    );

    Ok(active_menu)
}

pub async fn get_trendyol_active_menu(
    basic_token: &str,
    store_id: i64,
    seller_id: i64,
    branch_json: Option<&TrendyolBranchJsonResponse>,
) -> Result<Vec<TrendyolActiveMenu>> {
    let trendyol_menu = get_trendyol_menu(basic_token, store_id, seller_id)
        .await
        .with_context(|| {
            format!(
                "❌ Trendyol menü bilgileri alınamadı → basic_token: {}, store_id: {}, seller_id: {}",
                basic_token, store_id, seller_id
            )
        })?;

    let active_menu = parse_trendyol_active_menu(
        store_id,
        seller_id,
        &trendyol_menu,
        branch_json,
        basic_token,
    )
    .with_context(|| {
        format!(
            "❌ Trendyol menü detayları parse edilemedi → basic_token: {}, seller_id: {}, store_id: {}",
            basic_token,
            seller_id,
            store_id
        )
    })?;

    info!(
        "✅ Aktif menü üretildi → Ürün sayısı: {}, seller_id: {}, store_id: {}",
        active_menu.len(),
        seller_id,
        store_id,
    );

    Ok(active_menu)
}

pub async fn get_trendyol_active_menu_by_branch(
    branch_name: &str,
    keys_by_branch: Vec<TrendyolKeysRow>,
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
        BRANCH_JSON_FILE_RANGE_TRENDYOL,
        access_token,
    )
    .await
    .context("❌ Entegrasyon sheet verileri okunamadı")?;

    let branch_json = Arc::new(Mutex::new(TrendyolBranchJsonResponse { data: Vec::new() }));

    for (i, row) in branch_integration_sheet_values.values.iter().enumerate() {
        let value = serde_json::Value::Array(
            row.iter()
                .map(|s| serde_json::Value::String(s.clone()))
                .collect(),
        );
        match serde_json::from_value::<TrendyolBranchJsonRow>(value) {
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

    let file_path = format!("src/storage/trendyol_{}.jsonl", branch_name_mapped);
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
                    row.seller_id.to_string(),
                    row.brand_name.to_string(),
                    row.branch_name.to_string(),
                    row.store_id.to_string(),
                    row.basic_token.clone(),
                    row.user_name.clone(),
                    row.password.clone(),
                    row.api_key.clone(),
                    row.longitude.to_string(),
                    row.latitude.to_string(),
                ];

                let key_row = parse_trendyol_keys(&row_as_strings)
                    .map_err(|e| anyhow::anyhow!("Key parse hatası: {}", e))?;

                let items = get_trendyol_active_menu(
                    &key_row.basic_token,
                    key_row.store_id,
                    key_row.seller_id,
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

        info!("⏳ 10'lu grup tamamlandı, 1 saniye bekleniyor...");
        sleep(Duration::from_secs(1)).await;
    }

    info!(
        "✅ Şube için tüm görevler tamamlandı → branch: {}",
        branch_name_mapped
    );

    Ok(())
}

pub async fn trendyol_additional_flagger(file_path: &str) -> Result<()> {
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
        if let Some(store_id) = row["store_id"].as_i64() {
            grouped.entry(store_id).or_default().push(row);
        }
    }

    info!("✅ {} farklı store_id bulundu.", grouped.len());

    let mut updated_rows_by_store: HashMap<i64, Vec<Value>> = HashMap::new();

    for (rest_id, rows) in grouped.iter_mut() {
        let mut category_flags: HashMap<i64, Vec<bool>> = HashMap::new();
        let mut category_rows: HashMap<i64, Vec<&mut Value>> = HashMap::new();

        for row in rows.iter_mut() {
            if row["type"] == "Option" {
                if let Some(cat_id) = row["category_id"].as_i64() {
                    let val = row["flag"].as_bool().unwrap_or(false);
                    category_flags.entry(cat_id).or_default().push(val);
                    category_rows.entry(cat_id).or_default().push(row);
                }
            }
        }

        // Düzeltmeleri yap
        for (cat_id, mut group) in category_rows {
            let mut true_flag_index: Option<usize> = None;

            for (i, item) in group.iter().enumerate() {
                if item["flag"].as_bool().unwrap_or(false) {
                    if true_flag_index.is_some() {
                        // Birden fazla true varsa çık
                        true_flag_index = None;
                        break;
                    } else {
                        true_flag_index = Some(i);
                    }
                }
            }

            if group.len() > 2 {
                if let Some(i) = true_flag_index {
                    if group[i]["urun_id"] == json!(58579) {
                        group[i]["flag"] = json!(false);

                        // Aynı şekilde category_flags'ı da güncelle (isteğe bağlı)
                        if let Some(flag_vec) = category_flags.get_mut(&cat_id) {
                            let mut seen = 0;
                            for val in flag_vec.iter_mut() {
                                if *val {
                                    seen += 1;
                                    if seen == 1 {
                                        *val = false;
                                        break;
                                    }
                                }
                            }
                        }
                    }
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
        updated_rows_by_store.insert(*rest_id, updated);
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
                .filter_map(|r| r["product_id"].as_i64().map(|id| id.to_string()))
                .collect();

            // Sıralama fonksiyonu
            let sort_key = |r: &Value| {
                let flag = r.get("flag");
                let type_ = r["type"].as_str().unwrap_or("");
                let pid = r["product_id"].as_i64().map(|id| id.to_string());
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

pub async fn send_trendyol_activate_request(
    store_id: i64,
    seller_id: i64,
    product_id: i64,
    basic_token: &str,
) -> Result<()> {
    let authorization_token = "Basic ".to_string() + basic_token;

    let trendyol_status_headers = Some(HashMap::from([
        ("Accept".to_string(), "*/*".to_string()),
        ("Authorization".to_string(), authorization_token.clone()),
        ("Connection".to_string(), "keep-alive".to_string()),
    ]));

    let trendyol_status_payload = TrendyolPayloadStatusProduct {
        status: "ACTIVE".to_string(),
    };

    let response = http_request_put(
        &URL_TRENDYOL_STATUS
            .replacen("{}", &seller_id.to_string(), 1)
            .replacen("{}", &store_id.to_string(), 1)
            .replacen("{}", &product_id.to_string(), 1),
        &trendyol_status_payload,
        trendyol_status_headers,
    )
    .await
    .with_context(|| "❌ Ürün aktivasyon isteği başarısız")?;

    if response.status().as_u16() == 200 {
        info!(
            "✅ Ürün aktivasyonu başarılı (seller_id {}, store_id: {}, product_id: {})",
            seller_id, store_id, product_id
        );
    } else {
        warn!(
            "❌ Ürün aktivasyonu başarısız (seller_id {}, store_id: {}, product_id: {}, status: {})",
            seller_id,
            store_id,
            product_id,
            response.status()
        );
    }

    Ok(())
}

pub async fn send_trendyol_deactivate_request(
    store_id: i64,
    seller_id: i64,
    product_id: i64,
    basic_token: &str,
) -> Result<()> {
    let authorization_token = "Basic ".to_string() + basic_token;

    let trendyol_status_headers = Some(HashMap::from([
        ("Accept".to_string(), "*/*".to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("Authorization".to_string(), authorization_token.clone()),
    ]));

    let trendyol_status_payload = TrendyolPayloadStatusProduct {
        status: "PASSIVE".to_string(),
    };

    let response = http_request_put(
        &URL_TRENDYOL_STATUS
            .replacen("{}", &seller_id.to_string(), 1)
            .replacen("{}", &store_id.to_string(), 1)
            .replacen("{}", &product_id.to_string(), 1),
        &trendyol_status_payload,
        trendyol_status_headers,
    )
    .await
    .with_context(|| "❌ Ürün deaktivasyon isteği başarısız")?;

    let status = response.status().as_u16();

    if status == 200 {
        info!(
            "✅ Ürün deaktivasyonu başarılı (seller_id {}, store_id: {}, product_id: {})",
            seller_id, store_id, product_id
        );
    } else {
        warn!(
            "❌ Ürün deaktivasyonu başarısız (seller_id {}, store_id: {}, product_id: {}, status: {})",
            seller_id, store_id, product_id, status
        );
    }

    Ok(())
}

pub async fn trendyol_flag_requester(
    branch_name: &str,
    platform_name: &str,
    progress: Arc<Mutex<HashMap<String, Option<(usize, usize)>>>>,
) -> Result<()> {
    let branch_name_mapped = find_value_by_key_in_json(DIRECTORY_BRANCH_NAMES_JSON, branch_name)
        .ok_or_else(|| anyhow!("❌ Şube adı eşleşmesi bulunamadı: {}", branch_name))?;

    let input_path = format!("src/storage/{}_{}.jsonl", platform_name, branch_name_mapped);
    let file = File::open(&input_path)
        .await
        .with_context(|| format!("❌ Girdi dosyası açılamadı: {}", input_path))?;
    let reader = BufReader::new(file);
    let mut lines = reader.lines();

    let mut seen_product_keys = HashSet::new();
    let mut unique_items = Vec::new();
    let mut line_index = 0;

    while let Some(line) = lines.next_line().await? {
        line_index += 1;
        match serde_json::from_str::<Value>(&line) {
            Ok(json) => {
                if let (Some(product_id), Some(product_type)) = (
                    json.get("product_id").and_then(|v| v.as_i64()),
                    json.get("type").and_then(|v| v.as_str()),
                ) {
                    let key = (product_id, product_type.to_string());
                    if seen_product_keys.insert(key) {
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

    for (chunk_start, chunk) in unique_items.chunks(10).enumerate() {
        let mut tasks = vec![];

        for (offset, item) in chunk.iter().enumerate() {
            let item = item.clone();
            let platform_name = platform_name.to_string();
            let progress = Arc::clone(&progress);
            let global_index = chunk_start * 10 + offset;

            let fut = async move {
                let parsed: TrendyolActiveMenu = serde_json::from_value(item.clone())
                    .map_err(|e| anyhow!("❌ JSON yapısı beklenmedik: {}", e))?;

                let seller_id = parsed.seller_id;
                let store_id = parsed.store_id;
                let product_id = parsed.product_id;
                let basic_token = parsed.basic_token.clone().to_string();

                {
                    let mut progress_map = progress.lock().await;
                    progress_map.insert(
                        platform_name.to_lowercase(),
                        Some((global_index + 1, total)),
                    );
                }

                match parsed.flag {
                    Some(true) => {
                        send_trendyol_activate_request(
                            store_id,
                            seller_id,
                            product_id,
                            &basic_token,
                        )
                        .await
                        .with_context(|| {
                            format!("❌ Aktivasyon isteği başarısız: product_id={}", product_id)
                        })?;
                    }
                    Some(false) => {
                        send_trendyol_deactivate_request(
                            store_id,
                            seller_id,
                            product_id,
                            &basic_token,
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
