const YEMEKSEPETI_URL_AUTH: &str = "https://bff-api.eu.prd.portal.restaurant/auth/v4/oneweb/login";
const YEMEKSEPETI_URL_MENU_ID: &str =
    "https://eu-vss.deliveryhero.com/client-api/v1/client-api/entities/menus";
const YEMEKSEPETI_URL_MENU: &str =
    "https://eu-vss.deliveryhero.com/client-api/v1/client-api/entities/menus?menu_id={}";
const YEMEKSEPETI_URL_MODIFIERS: &str =
    "https://eu-vss.deliveryhero.com/client-api/v1/client-api/entities/choice-groups";
const YEMEKSEPETI_URL_TOPPINGS: &str =
    "https://eu-vss.deliveryhero.com/client-api/v1/client-api/entities/products";
const YEMEKSEPETI_URL_STATUS: &str =
    "https://eu-vss.deliveryhero.com/client-api/v1/client-api/cases";

use crate::config::constant::{DIRECTORY_BRANCH_NAMES_JSON, KEYS_SHEET_ID, YEMEKSEPETI_KEYS_RANGE};
use crate::schemas::struct_yemeksepeti::{
    YemeksepetiActiveMenu, YemeksepetiKeysRow, YemeksepetiPayloadAuthorization,
    YemeksepetiPayloadStatus, YemeksepetiPayloadStatusChange,
    YemeksepetiPayloadStatusChangeNewValue, YemeksepetiPayloadStatusChangeOldValue,
    YemeksepetiResponseAuthorization, YemeksepetiResponseMenu, YemeksepetiResponseMenuId,
    YemeksepetiResponseModifiers, YemeksepetiResponseToppings,
};

use crate::config::constant::{ACMA_KAPAMA_SHEET_ID, RECIPES_RANGE};
use crate::schemas::struct_enums::ModifierGroupIdsEnum;
use avane_ck_rust_lib::services::google_api_sheet::{get_sheet_values};
use avane_ck_rust_lib::utils::http::{http_request_get, http_request_post};
use avane_ck_rust_lib::utils::input::find_value_by_key_in_json;
use anyhow::anyhow;
use anyhow::{Context, Result, bail};
use futures::future::join_all;
use futures::stream::FuturesUnordered;
use futures::stream::StreamExt;
use log::{error, info, warn};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::string::String;
use std::sync::Arc;
use tokio::fs;
use tokio::fs::{File, OpenOptions};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Mutex;
use tokio::time::{Duration, sleep};

pub fn parse_yemeksepeti_keys(row: &[String]) -> Result<YemeksepetiKeysRow> {
    if row.len() < 8 {
        bail!(
            "❌ Satırda beklenen en az 8 sütun var, ama {} bulundu.",
            row.len()
        );
    }

    Ok(YemeksepetiKeysRow {
        brand_platform_name: row[0].clone(),
        branch_name: row[1].clone(),
        vendor_id: row[2].clone(),
        brand_name: row[3].clone(),
        user_name: row[4].clone(),
        password: row[5].clone(),
        latitude: row[6]
            .parse::<f64>()
            .with_context(|| format!("Float Parse Hatası: '{}'", row[6]))?,
        longitude: row[7]
            .parse::<f64>()
            .with_context(|| format!("Float Parse Hatası: '{}'", row[7]))?,
    })
}

pub async fn filter_yemeksepeti_keys_by_branch(
    auth_token: &str,
    branch_name: &str,
) -> Result<Vec<YemeksepetiKeysRow>> {
    let sheet_values = get_sheet_values(KEYS_SHEET_ID, YEMEKSEPETI_KEYS_RANGE, auth_token)
        .await
        .with_context(|| "❌ Yemeksepeti key sheet verileri alınamadı")?;

    let mut parsed_keys = vec![];
    let mut skipped_count = 0;

    for (i, row) in sheet_values.values.iter().enumerate() {
        match parse_yemeksepeti_keys(row) {
            Ok(parsed) => parsed_keys.push(parsed),
            Err(e) => {
                skipped_count += 1;
                warn!("⚠️ Satır {} parse edilemedi → Hata: {:?}", i + 1, e);
            }
        }
    }

    let filtered_keys: Vec<YemeksepetiKeysRow> = parsed_keys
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

pub async fn get_token_yemeksepeti(user_name: &str, password: &str) -> Result<String> {
    let payload = YemeksepetiPayloadAuthorization {
        user_name: user_name.to_string(),
        password: password.to_string(),
    };

    let yemeksepeti_auth_headers = Some(HashMap::from([
        (
            "Referer".to_string(),
            "https://www.yemeksepeti.com/".to_string(),
        ),
        (
            "Origin".to_string(),
            "https://www.yemeksepeti.com".to_string(),
        ),
        (
            "Accept".to_string(),
            "text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,*/*;q=0.8"
                .to_string(),
        ),
        ("Upgrade-Insecure-Requests".to_string(), "1".to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
    ]));

    let raw_response = http_request_post(YEMEKSEPETI_URL_AUTH, &payload, yemeksepeti_auth_headers)
        .await
        .with_context(|| "❌ Yemeksepeti authorization isteği başarısız (POST)")?
        .text()
        .await
        .with_context(|| "❌ Token yanıtı düz metne çevrilemedi")?;

    println!("Raw Response: {}", raw_response);

    let response: YemeksepetiResponseAuthorization = serde_json::from_str(&raw_response)
        .with_context(|| "❌ Yemeksepeti authorization yanıtı JSON'a çevrilemedi")?;

    let access_token = response.keymaker.access_token.clone();

    Ok(access_token)
}

async fn get_yemeksepeti_menu_id(bearer_token: &str, vendor_id: &str) -> Result<i64> {
    let authorization_token: String = format!("Bearer {}", bearer_token);
    let yemeksepeti_menu_headers = Some(HashMap::from([
        ("Referer".to_string(),"https://www.yemeksepeti.com/".to_string(),),
        ("Authorization".to_string(),authorization_token.to_string(),),
        ("Origin".to_string(), "https://www.yemeksepeti.com".to_string(),),
        ("Accept".to_string(),"text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,*/*;q=0.8".to_string(),),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("x-global-entity-id".to_string(), "YS_TR".to_string()),
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
        ("x-vendor-id".to_string(), vendor_id.to_string()),
    ]));

    let raw_response = http_request_get(YEMEKSEPETI_URL_MENU_ID, yemeksepeti_menu_headers)
        .await
        .with_context(|| "❌ Yemeksepeti menu_id isteği başarısız (GET)")?
        .text()
        .await
        .with_context(|| "❌ menu_id yanıtı düz metne çevrilemedi")?;

    let response: YemeksepetiResponseMenuId = serde_json::from_str(&raw_response)
        .with_context(|| "❌ Yemeksepeti menu_id yanıtı JSON'a çevrilemedi")?;

    let menu_id = response
        .data
        .get(0)
        .and_then(|data| Some(data.menu_id.clone()))
        .ok_or_else(|| {
            anyhow::anyhow!("❌ Menü ID'si alınamadı, yanıt verisi boş veya beklenmeyen formatta")
        })?;

    Ok(menu_id)
}

pub async fn get_yemeksepeti_menu(
    bearer_token: &str,
    vendor_id: &str,
    menu_id: i64,
) -> Result<YemeksepetiResponseMenu> {
    let yemeksepeti_menu_url = YEMEKSEPETI_URL_MENU.replacen("{}", &menu_id.to_string(), 1);

    let authorization_token: String = format!("Bearer {}", bearer_token);

    let yemeksepeti_menu_headers = Some(HashMap::from([
        ("Referer".to_string(),"https://www.yemeksepeti.com/".to_string()),
        ("Authorization".to_string(), authorization_token),
        ("Origin".to_string(), "https://www.yemeksepeti.com".to_string()),
        ("Accept".to_string(),"text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,*/*;q=0.8".to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("x-global-entity-id".to_string(), "YS_TR".to_string()),
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
        ("x-vendor-id".to_string(), vendor_id.to_string()),
    ]));

    let raw_response = http_request_get(&yemeksepeti_menu_url, yemeksepeti_menu_headers)
        .await
        .with_context(|| "❌ Yemeksepeti menü isteği başarısız (GET)")?
        .text()
        .await
        .with_context(|| "❌ Yemeksepeti menü yanıtı düz metne çevrilemedi")?;

    let mut response: YemeksepetiResponseMenu = serde_json::from_str(&raw_response)
        .with_context(|| format!("❌ Menü yanıtı parse edilemedi → raw:\n{}", raw_response))?;

    // 🎯 İstenmeyen kategorileri filtrele
    let filtered_products: Vec<_> = response
        .data
        .products
        .into_iter()
        .filter(|product| {
            let cat_tr = &product.category.title.tr;
            let master_tr = &product.category.master_category.title;

            !(cat_tr == "Diğer_Ürünler"
                || cat_tr == "Menüler (Gizli)"
                || master_tr == "Diğer_Ürünler"
                || master_tr == "Menüler (Gizli)")
        })
        .collect();

    response.data.products = filtered_products;

    info!(
        "✅ Yemeksepeti menü başarıyla alındı → vendor_id: {}",
        vendor_id
    );

    Ok(response)
}

pub async fn get_yemeksepeti_modifiers(
    bearer_token: &str,
    vendor_id: &str,
) -> Result<YemeksepetiResponseModifiers> {
    let yemeksepeti_url_modifiers = YEMEKSEPETI_URL_MODIFIERS;

    let authorization_token: String = format!("Bearer {}", bearer_token);

    let yemeksepeti_menu_headers = Some(HashMap::from([
        ("Referer".to_string(),"https://www.yemeksepeti.com/".to_string()),
        ("Authorization".to_string(), authorization_token),
        ("Origin".to_string(), "https://www.yemeksepeti.com".to_string()),
        ("Accept".to_string(),"text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,*/*;q=0.8".to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("x-global-entity-id".to_string(), "YS_TR".to_string()),
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
        ("x-vendor-id".to_string(), vendor_id.to_string()),
    ]));

    let raw_response = http_request_get(&yemeksepeti_url_modifiers, yemeksepeti_menu_headers)
        .await
        .with_context(|| "❌ Yemeksepeti opsiyonlar isteği başarısız (GET)")?
        .text()
        .await
        .with_context(|| "❌ Yemeksepeti opsiyonlar yanıtı düz metne çevrilemedi")?;

    let response: YemeksepetiResponseModifiers = serde_json::from_str(&raw_response)
        .with_context(|| format!("❌ Menü yanıtı parse edilemedi → raw:\n{}", raw_response))?;

    info!(
        "✅ Yemeksepeti menü başarıyla alındı → vendor_id: {}",
        vendor_id
    );

    Ok(response)
}

pub async fn get_yemeksepeti_toppings(
    bearer_token: &str,
    vendor_id: &str,
) -> Result<YemeksepetiResponseToppings> {
    let yemeksepeti_url_toppings = YEMEKSEPETI_URL_TOPPINGS;

    let authorization_token: String = format!("Bearer {}", bearer_token);

    let yemeksepeti_menu_headers = Some(HashMap::from([
        ("Referer".to_string(),"https://www.yemeksepeti.com/".to_string()),
        ("Authorization".to_string(), authorization_token),
        ("Origin".to_string(), "https://www.yemeksepeti.com".to_string()),
        ("Accept".to_string(),"text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,*/*;q=0.8".to_string()),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("x-global-entity-id".to_string(), "YS_TR".to_string()),
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
        ("x-vendor-id".to_string(), vendor_id.to_string()),
    ]));

    let raw_response = http_request_get(&yemeksepeti_url_toppings, yemeksepeti_menu_headers)
        .await
        .with_context(|| "❌ Yemeksepeti toppings isteği başarısız (GET)")?
        .text()
        .await
        .with_context(|| "❌ Yemeksepeti topppings yanıtı düz metne çevrilemedi")?;

    let response: YemeksepetiResponseToppings = serde_json::from_str(&raw_response)
        .with_context(|| format!("❌ Menü yanıtı parse edilemedi → raw:\n{}", raw_response))?;

    info!(
        "✅ Yemeksepeti menü başarıyla alındı → vendor_id: {}",
        vendor_id
    );

    Ok(response)
}

pub fn parse_yemeksepeti_active_menu(
    vendor_id: &str,
    response_menu: &YemeksepetiResponseMenu,
    repsonse_modifiers: &YemeksepetiResponseModifiers,
    repsonse_toppings: &YemeksepetiResponseToppings,
    bearer_token: &str,
    urun_remote_map: Option<HashMap<i64, i64>>,
) -> Result<Vec<YemeksepetiActiveMenu>> {
    let mut active_menu = Vec::new();

    let mut product_count = 0;
    let mut option_count = 0;

    for product in &response_menu.data.products {
        let product_id = product.product_id;
        let status = product.status.unwrap_or(false);
        let category_id = product.category.category_id;
        for variant in &product.variants {
            let price = variant.price;
            let modifier_group_ids = match &variant.modifier_groups_ids {
                Some(ids) if !ids.is_empty() => ModifierGroupIdsEnum::Ids(ids.clone()),
                _ => ModifierGroupIdsEnum::None("-".to_string()),
            };
            let remote_code = variant.remote_code;

            let urun_id = if let Some(map) = &urun_remote_map {
                if let Some(code) = remote_code {
                    map.get(&code).cloned()
                } else {
                    None
                }
            } else {
                None
            };

            active_menu.push(YemeksepetiActiveMenu {
                r#type: "Product".to_string(),
                vendor_id: vendor_id.to_string(),
                category_id,
                product_id,
                modifier_group_ids,
                status,
                price,
                urun_id,
                flag: None,
                bearer_token: bearer_token.to_string(),
            });

            product_count += 1;
        }
    }

    let used_modifier_group_ids: Vec<i64> = active_menu
        .iter()
        .flat_map(|item| match &item.modifier_group_ids {
            ModifierGroupIdsEnum::Ids(ids) => ids.clone(),
            ModifierGroupIdsEnum::None(_) => vec![],
        })
        .collect();

    for modifier_group in &repsonse_modifiers.data {
        if used_modifier_group_ids.contains(&modifier_group.modifier_group_id) {
            let modifier_group_id = modifier_group.modifier_group_id;

            for choice in &modifier_group.choices {
                let choice_id = choice.choice_id;
                let status = choice.status.unwrap_or(false);

                let choice_product_match = repsonse_toppings
                    .data
                    .iter()
                    .find(|topping| topping.topping_id == choice_id);

                let price: f64;

                if modifier_group.r#type == "product-group" && choice.variation_prices.is_some() {
                    price = choice
                        .variation_prices
                        .as_ref()
                        .and_then(|prices| prices.first())
                        .map_or(0.0, |p| p.price);
                } else if modifier_group.r#type == "product-group"
                    && !choice.variation_prices.is_some()
                {
                    price = choice_product_match
                        .and_then(|v| v.variants.first())
                        .map_or(0.0, |v| v.price);
                } else if choice.price == 0.0 {
                    price = 0.0;
                } else {
                    price = choice.price;
                }

                let remote_code = choice_product_match
                    .and_then(|v| v.variants.first())
                    .and_then(|v| v.remote_code);

                let urun_id = if let Some(map) = &urun_remote_map {
                    if let Some(code) = remote_code {
                        map.get(&code).cloned()
                    } else {
                        None
                    }
                } else {
                    None
                };

                active_menu.push(YemeksepetiActiveMenu {
                    r#type: "Option".to_string(),
                    vendor_id: vendor_id.to_string(),
                    category_id: modifier_group_id,
                    product_id: choice_id,
                    modifier_group_ids: ModifierGroupIdsEnum::None("-".to_string()),
                    status,
                    price,
                    urun_id,
                    flag: None,
                    bearer_token: bearer_token.to_string(),
                });

                option_count += 1;
            }
        } else {
            continue;
        }
    }

    info!(
        "✅ Menü başarıyla parse edildi → Product: {}, Option: {}, Vendor ID: {}",
        product_count, option_count, vendor_id
    );

    Ok(active_menu)
}

pub async fn get_yemeksepeti_active_menu(
    bearer_token: &str,
    vendor_id: &str,
    menu_id: i64,
    urun_remote_map: Option<HashMap<i64, i64>>,
) -> Result<Vec<YemeksepetiActiveMenu>> {
    let yemeksepeti_menu = get_yemeksepeti_menu(bearer_token, vendor_id, menu_id)
        .await
        .with_context(|| {
            format!(
                "❌ Yemeksepeti menü bilgileri alınamadı → bearer_token: {}, vendor_id {}",
                bearer_token, vendor_id,
            )
        })?;

    let yemeksepeti_modifiers = get_yemeksepeti_modifiers(bearer_token, vendor_id)
        .await
        .with_context(|| {
            format!(
                "❌ Yemeksepeti opsiyon bilgileri alınamadı → bearer_token: {}, vendor_id {}",
                bearer_token, vendor_id,
            )
        })?;

    let yemeksepeti_toppings = get_yemeksepeti_toppings(bearer_token, vendor_id)
        .await
        .with_context(|| {
            format!(
                "❌ Yemeksepeti topping bilgileri alınamadı → bearer_token: {}, vendor_id {}",
                bearer_token, vendor_id,
            )
        })?;

    let active_menu = parse_yemeksepeti_active_menu(
        vendor_id,
        &yemeksepeti_menu,
        &yemeksepeti_modifiers,
        &yemeksepeti_toppings,
        bearer_token,
        urun_remote_map,
    )
    .with_context(|| {
        format!(
            "❌ YEmeksepeti menü detayları parse edilemedi → bearer_token: {}, vendor_id: {}",
            bearer_token, vendor_id,
        )
    })?;

    info!(
        "✅ Aktif menü üretildi → Ürün sayısı: {}, vendor_id: {}",
        active_menu.len(),
        vendor_id,
    );

    Ok(active_menu)
}

pub async fn get_yemeksepeti_active_menu_by_branch(
    branch_name: &str,
    keys_by_branch: Vec<YemeksepetiKeysRow>,
    access_token: &str,
) -> Result<()> {
    let branch_name_mapped = find_value_by_key_in_json(DIRECTORY_BRANCH_NAMES_JSON, &branch_name)
        .context("❌ Şube adı eşleşmesi bulunamadı")?;

    // Ürün remote map'i oluştur
    let urun_remote_map =
        match get_sheet_values(ACMA_KAPAMA_SHEET_ID, RECIPES_RANGE, access_token).await {
            Ok(values) => {
                let mut map = HashMap::new();
                for row in values.values {
                    if row.len() >= 2 {
                        if let (Ok(urun_id), Ok(remote_code)) =
                            (row[0].parse::<i64>(), row[1].parse::<i64>())
                        {
                            map.insert(remote_code, urun_id);
                        }
                    }
                }
                Some(map)
            }
            Err(e) => {
                warn!("⚠️ Acma kapama sheet okunamadı: {:?}", e);
                None
            }
        };

    let folder_path = "src/storage";
    // Klasör yoksa oluştur
    if !Path::new(folder_path).exists() {
        fs::create_dir_all(folder_path)
            .await
            .context("❌ storage klasörü async olarak oluşturulamadı")?;
    }

    let file_path = format!("src/storage/yemeksepeti_{}.jsonl", branch_name_mapped);
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&file_path)
        .await
        .with_context(|| format!("❌ Dosya oluşturulamadı: {}", file_path))?;
    let file = Arc::new(Mutex::new(file));

    let rows = keys_by_branch.clone();
    let user_name = rows[0].user_name.clone();
    let password = rows[0].password.clone();

    let bearer_token = get_token_yemeksepeti(&user_name, &password)
        .await
        .map_err(|e| anyhow::anyhow!("Bearer Token alma hatası: {}", e))?;

    info!(
        "✅ Bearer Token başarıyla alındı → bearer_token: {}, branch: {}",
        bearer_token, branch_name_mapped
    );

    for chunk in rows.chunks(5) {
        let mut tasks = FuturesUnordered::new();

        for row in chunk {
            let row = row.clone();
            let file = file.clone();
            let urun_remote_map = urun_remote_map.clone();
            let bearer_token = bearer_token.clone();

            tasks.push(tokio::spawn(async move {
                let row_as_strings = vec![
                    row.brand_platform_name.clone(),
                    row.branch_name.clone(),
                    row.vendor_id.clone(),
                    row.brand_name.clone(),
                    row.user_name.clone(),
                    row.password.clone(),
                    row.latitude.to_string(),
                    row.longitude.to_string(),
                ];

                let key_row = parse_yemeksepeti_keys(&row_as_strings)
                    .map_err(|e| anyhow::anyhow!("Key parse hatası: {}", e))?;

                let menu_id = get_yemeksepeti_menu_id(&bearer_token, &key_row.vendor_id)
                    .await
                    .map_err(|e| anyhow::anyhow!("Menu ID alma hatası: {}", e))?;

                let items = get_yemeksepeti_active_menu(
                    &bearer_token,
                    &key_row.vendor_id,
                    menu_id,
                    urun_remote_map,
                )
                .await
                .map_err(|e| anyhow::anyhow!("API hatası: {}", e))?;

                let mut file = file.lock().await;
                for item in items {
                    let json_string = serde_json::to_string(&item)
                        .map_err(|e| anyhow::anyhow!("Serileştirme hatası: {}", e))?;
                    file.write_all(json_string.as_bytes())
                        .await
                        .map_err(|e| anyhow::anyhow!("Dosya yazma hatası: {}", e))?;
                    file.write_all(b"\n")
                        .await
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

        info!("⏳ 5'li grup tamamlandı, 1 saniye bekleniyor...");
        sleep(Duration::from_secs(1)).await;
    }

    info!(
        "✅ Şube için tüm görevler tamamlandı → branch: {}",
        branch_name_mapped
    );

    Ok(())
}

pub async fn yemeksepeti_additional_flagger(file_path: &str) -> Result<()> {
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
        if let Some(vendor_id) = row["vendor_id"].as_str() {
            grouped.entry(vendor_id.to_string()).or_default().push(row);
        }
    }

    info!("✅ {} farklı vendor_id bulundu.", grouped.len());

    let mut updated_rows_by_store: HashMap<String, Vec<Value>> = HashMap::new();

    for (vendor_id, rows) in grouped.iter() {
        let mut category_flags: HashMap<i64, Vec<bool>> = HashMap::new();

        for row in rows {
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
        updated_rows_by_store.insert(vendor_id.clone(), updated);
        info!(
            "📝 vendor_id {} için {} satır işlendi.",
            vendor_id, row_count
        );
    }

    // Grup bazlı sıralama
    let sorted_all: Vec<Value> = updated_rows_by_store
        .into_iter()
        .flat_map(|(_vendor_id, rows)| {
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

pub async fn send_yemeksepeti_activate_request(
    vendor_id: &str,
    product_id: i64,
    bearer_token: &str,
) -> Result<()> {
    let authorization_token = "Bearer ".to_string() + bearer_token;

    let yemeksepeti_status_headers = Some(HashMap::from([
        ("Accept".to_string(), "*/*".to_string()),
        ("Authorization".to_string(), authorization_token.clone()),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
        ("x-vendor-id".to_string(), vendor_id.to_string()),
        ("x-global-entity-id".to_string(), "YS_TR".to_string()),
    ]));

    let yemeksepeti_status_payload = YemeksepetiPayloadStatus {
        item_id: product_id.to_string(),
        cancelled_changes: Vec::new(),
        entity: "product".to_string(),
        changes: vec![YemeksepetiPayloadStatusChange {
            item_id: product_id.to_string(),
            type_of_change: "ProductAvailabilityChange".to_string(),
            new_value: YemeksepetiPayloadStatusChangeNewValue { available: true },
            old_value: YemeksepetiPayloadStatusChangeOldValue { available: false },
        }],
    };

    let response = http_request_post(
        &YEMEKSEPETI_URL_STATUS,
        &yemeksepeti_status_payload,
        yemeksepeti_status_headers,
    )
    .await
    .with_context(|| "❌ Ürün aktivasyon isteği başarısız")?;

    if matches!(response.status().as_u16(), 200 | 204) {
        info!(
            "✅ Ürün aktivasyonu başarılı (vendor_id {}, product_id: {}, status: {})",
            vendor_id,
            product_id,
            response.status()
        );
    } else {
        warn!(
            "❌ Ürün aktivasyonu başarısız (vendor_id {}, product_id: {}, status: {})",
            vendor_id,
            product_id,
            response.status()
        );
    }

    Ok(())
}

pub async fn send_yemeksepeti_deactivate_request(
    vendor_id: &str,
    product_id: i64,
    bearer_token: &str,
) -> Result<()> {
    let authorization_token = "Bearer ".to_string() + bearer_token;

    let yemeksepeti_status_headers = Some(HashMap::from([
        ("Accept".to_string(), "*/*".to_string()),
        ("Authorization".to_string(), authorization_token.clone()),
        ("Connection".to_string(), "keep-alive".to_string()),
        ("User-Agent".to_string(), "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string()),
        ("x-vendor-id".to_string(), vendor_id.to_string()),
        ("x-global-entity-id".to_string(), "YS_TR".to_string()),
    ]));

    let yemeksepeti_status_payload = YemeksepetiPayloadStatus {
        item_id: product_id.to_string(),
        cancelled_changes: Vec::new(),
        entity: "product".to_string(),
        changes: vec![YemeksepetiPayloadStatusChange {
            item_id: product_id.to_string(),
            type_of_change: "ProductAvailabilityChange".to_string(),
            new_value: YemeksepetiPayloadStatusChangeNewValue { available: false },
            old_value: YemeksepetiPayloadStatusChangeOldValue { available: true },
        }],
    };

    let response = http_request_post(
        &YEMEKSEPETI_URL_STATUS,
        &yemeksepeti_status_payload,
        yemeksepeti_status_headers,
    )
    .await
    .with_context(|| "❌ Ürün deaktivasyon isteği başarısız")?;

    if matches!(response.status().as_u16(), 200 | 204) {
        info!(
            "✅ Ürün deaktivasyonu başarılı (vendor_id {}, product_id: {}, status: {})",
            vendor_id,
            product_id,
            response.status()
        );
    } else {
        warn!(
            "❌ Ürün deaktivasyonu başarısız (vendor_id {}, product_id: {}, status: {})",
            vendor_id,
            product_id,
            response.status()
        );
    }

    Ok(())
}

pub async fn yemeksepeti_flag_requester(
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
                let parsed: YemeksepetiActiveMenu = serde_json::from_value(item.clone())
                    .map_err(|e| anyhow!("❌ JSON yapısı beklenmedik: {}", e))?;

                let vendor_id = parsed.vendor_id.clone();
                let product_id = parsed.product_id;
                let bearer_token = parsed.bearer_token.clone().to_string();

                {
                    let mut progress_map = progress.lock().await;
                    progress_map.insert(
                        platform_name.to_lowercase(),
                        Some((global_index + 1, total)),
                    );
                }

                match parsed.flag {
                    Some(true) => {
                        send_yemeksepeti_activate_request(&vendor_id, product_id, &bearer_token)
                            .await
                            .with_context(|| {
                                format!("❌ Aktivasyon isteği başarısız: product_id={}", product_id)
                            })?;
                    }
                    Some(false) => {
                        send_yemeksepeti_deactivate_request(&vendor_id, product_id, &bearer_token)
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
