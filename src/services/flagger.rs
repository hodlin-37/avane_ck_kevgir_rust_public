use std::fs::OpenOptions;
use std::io::Write;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use log::{error, info};
use serde_json::{Value, json};
use tokio::{
    fs::File,
    io::{AsyncBufReadExt, BufReader},
    sync::Mutex,
};

use crate::config::constant::{
    ACMA_KAPAMA_SHEET_ID, DIRECTORY_BRANCH_NAMES_JSON, MISSING_INGREDIENTS_RANGE,
    MISSING_RECIPES_RANGE, RECIPES_RANGE, REMOVABLE_60CC_ARRAY, REMOVABLE_BASMATI_ARRAY,
    REMOVABLE_COLESLAW_ARRAY, REMOVABLE_JALAPENO_ARRAY, REMOVABLE_KRUTON_ARRAY,
    REMOVABLE_POTATO_ARRAY, REMOVABLE_POTATO_SPICE_ARRAY,
};
use crate::schemas::struct_flagger::{RecipesData, RecipesRow};
use crate::services::getir::getir_additional_flagger;
use crate::services::migros::migros_additional_flagger;
use crate::services::trendyol::trendyol_additional_flagger;
use crate::services::yemeksepeti::yemeksepeti_additional_flagger;
use avane_ck_rust_lib::utils::http::http_request_get;
use avane_ck_rust_lib::utils::input::find_value_by_key_in_json;

pub async fn get_missing_ingredients_by_branch_name(
    branch_name: &str,
    access_token: &str,
) -> Result<Vec<String>> {

    let removable_array = vec![
        "Küp Salatalık Turşusu (Brüt 17 KG) AD",
        "Kıtır Soğan (1 KG x 6 AD) KOLİ",
        "Mısır Sote 1 KG (Avane) AD",
        "Vinigret Sos 2 KG (Avane) AD",
        "Pancar Sos 250 GR (Avane) AD",
        "Tavuk Marinasyon Sıvısı 1 KG (Donuk, Avane) AD",
        "1100 CC Salata Kase Kapağı AD",
        "1100 CC Kraft Salata Kasesi AD",
        "750 CC Kraft Kase AD",
        "750 CC Kraft Kase Kapağı AD",
        "Beyaz Şerit Sticker AD",
    ];

    let url = format!(
        "https://sheets.googleapis.com/v4/spreadsheets/{}/values/{}?access_token={}",
        ACMA_KAPAMA_SHEET_ID, MISSING_INGREDIENTS_RANGE, access_token
    );

    let response = http_request_get(&url, None)
        .await
        .with_context(|| format!("❌ GET isteği başarısız: {}", url))?;

    let json_response: Value = response
        .json()
        .await
        .context("❌ JSON parse işlemi başarısız oldu")?;

    let rows = json_response["values"]
        .as_array()
        .context("❌ 'values' alanı beklenen JSON dizisi değil")?
        .iter()
        .map(|row| {
            row.as_array()
                .unwrap_or(&vec![])
                .iter()
                .map(|v| v.as_str().unwrap_or("").to_string())
                .collect::<Vec<String>>()
        })
        .collect::<Vec<Vec<String>>>();

    let col_count = rows.iter().map(|row| row.len()).max().unwrap_or(0);
    let mut columns: Vec<Vec<String>> = vec![vec![]; col_count];

    for row in &rows {
        for i in 0..col_count {
            let val = row.get(i).cloned().unwrap_or_default();
            columns[i].push(val);
        }
    }

    for col in &columns {
        if col.get(0).map(|v| v == branch_name).unwrap_or(false) {
            let mut results = vec![];

            let cc_situation = !col
                .iter()
                .skip(1)
                .any(|cell| cell.as_str() == "Coca-Cola (1 LT x 12 AD) KOLİ");

            let cc_zero_situation = !col
                .iter()
                .skip(1)
                .any(|cell| cell.as_str() == "Coca-Cola Zero (1 LT x 12 AD) KOLİ");

            for cell in col.iter().skip(1) {
                if cell.trim().is_empty() {
                    break;
                }
                if !removable_array.contains(&cell.as_str()) {
                    if cell.as_str() == "Coca-Cola (330 ML x 24 AD) KOLİ" && cc_situation {
                        continue;
                    } else if cell.as_str() == "Coca-Cola Zero (330 ML x 24 AD) KOLİ"
                        && cc_zero_situation
                    {
                        continue;
                    } else {
                        results.push(cell.clone());
                    }
                }
            }

            info!(
                "✅ Şube '{}' için {} eksik malzeme bulundu (filtrelenmiş).",
                branch_name,
                results.len()
            );
            return Ok(results);
        }
    }

    info!(
        "ℹ️ Şube '{}' için eşleşen malzeme sütunu bulunamadı.",
        branch_name
    );
    Ok(vec![])
}

pub async fn get_missing_recipes_by_branch_name(
    branch_name: &str,
    access_token: &str,
) -> Result<Vec<String>> {
    let kurtkoy_array: Vec<String> = vec![
        "Yeşillik Tavuk Bowl".to_string(),
        "Yeşillik Falafel Bowl".to_string(),
        "Yeşillik Çıtır Tavuk Bowl".to_string(),
        "Premium Fresh Ton Balık Bowl".to_string(),
        "Yeşillik Nugget Bowl".to_string(),
        "Premium M-Kuskus Köfte Bowl".to_string(),
        "Premium Makarna Köfte Bowl".to_string(),
        "Vegan Köfte Salata".to_string(),
        "Tavuk Salata".to_string(),
        "Falafel Salata".to_string(),
        "Çıtır Tavuk Salata".to_string(),
        "Premium Vegan Schnitzel Salata".to_string(),
        "Premium Fresh Salata".to_string(),
        "Mevsim Salata".to_string(),
        "Premium Ton Balık Salata".to_string(),
        "Nugget Salata".to_string(),
    ];

    let url = format!(
        "https://sheets.googleapis.com/v4/spreadsheets/{}/values/{}?access_token={}",
        ACMA_KAPAMA_SHEET_ID, MISSING_RECIPES_RANGE, access_token
    );

    let response = http_request_get(&url, None)
        .await
        .with_context(|| format!("❌ GET isteği başarısız: {}", url))?;

    let json_response: Value = response
        .json()
        .await
        .context("❌ JSON parse işlemi başarısız oldu")?;

    let rows = json_response["values"]
        .as_array()
        .context("❌ 'values' alanı beklenen JSON dizisi değil")?
        .iter()
        .map(|row| {
            row.as_array()
                .unwrap_or(&vec![])
                .iter()
                .map(|v| v.as_str().unwrap_or("").to_string())
                .collect::<Vec<String>>()
        })
        .collect::<Vec<Vec<String>>>();

    let col_count = rows.iter().map(|row| row.len()).max().unwrap_or(0);
    let mut columns: Vec<Vec<String>> = vec![vec![]; col_count];

    for row in &rows {
        for i in 0..col_count {
            let val = row.get(i).cloned().unwrap_or_default();
            columns[i].push(val);
        }
    }

    for col in &columns {
        if col.get(0).map(|v| v == branch_name).unwrap_or(false) {
            let mut results = vec![];

            if branch_name == "Kurtköy-İstanbul" {
                results.extend(kurtkoy_array.iter().cloned());
            }

            for cell in col.iter().skip(1) {
                if cell.trim().is_empty() {
                    break;
                }
                results.push(cell.clone());
            }

            info!(
                "✅ Şube '{}' için {} eksik reçete bulundu.",
                branch_name,
                results.len()
            );
            return Ok(results);
        }
    }

    info!(
        "ℹ️ Şube '{}' için eşleşen reçete sütunu bulunamadı.",
        branch_name
    );
    Ok(vec![]) // hiç bir şey bulunmazsa boş liste
}

pub async fn get_recipes(access_token: &str) -> Result<Vec<RecipesRow>> {
    let url = format!(
        "https://sheets.googleapis.com/v4/spreadsheets/{}/values/{}?access_token={}",
        ACMA_KAPAMA_SHEET_ID, RECIPES_RANGE, access_token
    );

    let response_recipes = http_request_get(&url, None)
        .await
        .with_context(|| format!("❌ Tarif verisi alınamadı: {}", url))?;

    let json_recipes: Value = response_recipes
        .json()
        .await
        .context("❌ Tarif verisinin JSON parse işlemi başarısız")?;

    let recipes = Arc::new(Mutex::new(RecipesData {
        recipes: Vec::new(),
    }));

    let values_array = json_recipes["values"]
        .as_array()
        .context("❌ Tarif verisi beklenen formatta değil ('values' alanı dizi değil)")?;

    for (i, row) in values_array.iter().enumerate() {
        let empty_vec = vec![];
        let raw_row = row.as_array().unwrap_or(&empty_vec);

        let json_array = raw_row
            .iter()
            .map(|v| {
                if v.is_string() {
                    Value::String(v.as_str().unwrap_or("").to_string())
                } else {
                    v.clone()
                }
            })
            .collect::<Vec<Value>>();

        match serde_json::from_value::<RecipesRow>(Value::Array(json_array)) {
            Ok(parsed) => recipes.lock().await.recipes.push(parsed),
            Err(e) => error!(
                "❌ Parse hatası (satır {}): {:?} | Row: {:?}",
                i + 1,
                e,
                row
            ),
        }
    }

    let final_list = recipes.lock().await.recipes.clone();
    info!("✅ Toplam {} tarif başarıyla alındı.", final_list.len());

    Ok(final_list)
}

// Eksik malzeme içeren tariflerin urun_id'lerini belirle
pub async fn flagger(branch_name: &str, access_token: &str, platform_name: &str) -> Result<()> {
    let branch_name_mapped = find_value_by_key_in_json(DIRECTORY_BRANCH_NAMES_JSON, branch_name)
        .ok_or_else(|| anyhow!("❌ Şube eşlemesi bulunamadı: {}", branch_name))?;

    let missing_ingredients = get_missing_ingredients_by_branch_name(branch_name, access_token)
        .await
        .with_context(|| {
            format!(
                "❌ '{}' şubesi için eksik malzemeler alınamadı",
                branch_name
            )
        })?;

    let missing_recipes = get_missing_recipes_by_branch_name(branch_name, access_token)
        .await
        .with_context(|| format!("❌ '{}' şubesi için eksik reçeteler alınamadı", branch_name))?;

    let recipes = get_recipes(access_token)
        .await
        .context("❌ Tarifler alınırken hata oluştu")?;

    let flagged_ids: Vec<i64> = recipes
        .iter()
        .filter(|r| {
            let joint_ingredient_0 = "Tırtıklı Patates 9*9 (Donuk, 2,5 KG X 6 AD)";
            let joint_ingredient_1 = "Patates Baharatı (1 KG) AD";
            let joint_ingredient_2 = "Pirinç Basmati KG";
            let joint_ingredient_3 = "60 CC Sos Kabı AD";
            let joint_ingredient_4 = "Jalapeno Biber (Brüt 2,27 KG) AD";
            let joint_ingredient_5 = "Kruton Ekmeği 1,25 KG (Avane) AD";
            let joint_ingredient_6 = "Coleslaw 750 GR (Avane) AD";

            let missing_matches: Vec<_> = r
                .recipe_ingredients
                .iter()
                .filter(|ing| missing_ingredients.contains(ing))
                .collect();

            let has_only_joint_missing_0 =
                missing_matches.len() == 1 && missing_matches[0] == joint_ingredient_0;

            let has_only_joint_missing_1: bool =
                missing_matches.len() == 1 && missing_matches[0] == joint_ingredient_1;

            let has_only_joint_missing_2: bool =
                missing_matches.len() == 1 && missing_matches[0] == joint_ingredient_2;

            let has_only_joint_missing_3: bool =
                missing_matches.len() == 1 && missing_matches[0] == joint_ingredient_3;

            let has_only_joint_missing_4: bool =
                missing_matches.len() == 1 && missing_matches[0] == joint_ingredient_4;

            let has_only_joint_missing_5: bool =
                missing_matches.len() == 1 && missing_matches[0] == joint_ingredient_5;

            let has_only_joint_missing_6: bool =
                missing_matches.len() == 1 && missing_matches[0] == joint_ingredient_6;

            if has_only_joint_missing_0 && REMOVABLE_POTATO_ARRAY.contains(&r.remote_code) {
                return false;
            }

            if has_only_joint_missing_1 && REMOVABLE_POTATO_SPICE_ARRAY.contains(&r.remote_code) {
                return false;
            }

            if has_only_joint_missing_2 && REMOVABLE_BASMATI_ARRAY.contains(&r.remote_code) {
                return false;
            }

            if has_only_joint_missing_3 && REMOVABLE_60CC_ARRAY.contains(&r.remote_code) {
                return false;
            }

            if has_only_joint_missing_4 && REMOVABLE_JALAPENO_ARRAY.contains(&r.remote_code) {
                return false;
            }

            if has_only_joint_missing_5 && REMOVABLE_KRUTON_ARRAY.contains(&r.remote_code) {
                return false;
            }

            if has_only_joint_missing_6 && REMOVABLE_COLESLAW_ARRAY.contains(&r.remote_code) {
                return false;
            }

            let has_missing = !missing_matches.is_empty();
            let starts_with_d = r.recipe_name.starts_with("D-");
            let has_recipe_missing = missing_recipes.contains(&r.recipe_name);

            has_missing || starts_with_d || has_recipe_missing
        })
        .map(|r| r.urun_id)
        .collect();

    info!(
        "✅ Şube: '{}' | Tarif sayısı: {} | Flagged ürün sayısı: {}",
        branch_name,
        recipes.len(),
        flagged_ids.len()
    );

    // 2. JSONL dosyasını oku
    let input_path = format!("src/storage/{}_{}.jsonl", platform_name, branch_name_mapped);
    let file = File::open(&input_path)
        .await
        .with_context(|| format!("❌ JSONL dosyası açılamadı: {}", input_path))?;
    let reader = BufReader::new(file);
    let mut lines = reader.lines();

    let mut updated_lines = vec![];
    let mut line_index = 0;

    while let Some(line) = lines.next_line().await? {
        line_index += 1;

        let mut json: Value = serde_json::from_str(&line)
            .with_context(|| format!("❌ JSON parse hatası (satır {}): {}", line_index, line))?;

        let line_type = json["type"].as_str().unwrap_or("");

        if line_type == "Option" {
            if platform_name == "getir" {
                let line_status = json["status"].as_bool().unwrap_or(true);

                let flag_value = match json["urun_id"].as_i64() {
                    Some(id) => {
                        if flagged_ids.contains(&id) {
                            if line_status { Some(false) } else { None }
                        } else {
                            if line_status { None } else { Some(true) }
                        }
                    }
                    None => {
                        if line_status {
                            Some(false)
                        } else {
                            None
                        }
                    }
                };

                match flag_value {
                    Some(val) => json["flag"] = json!(val),
                    None => json["flag"] = Value::Null,
                }
            } else {
                let flag = match json["urun_id"].as_i64() {
                    Some(id) => !flagged_ids.contains(&id),
                    None => false,
                };
                json["flag"] = json!(flag);
            }
        } else if line_type == "Product" {
            let line_status = json["status"].as_bool().unwrap_or(true);

            let flag_value = match json["urun_id"].as_i64() {
                Some(id) => {
                    if flagged_ids.contains(&id) {
                        if line_status { Some(false) } else { None }
                    } else {
                        if line_status { None } else { Some(true) }
                    }
                }
                None => {
                    if line_status {
                        Some(false)
                    } else {
                        None
                    }
                }
            };

            match flag_value {
                Some(val) => json["flag"] = json!(val),
                None => json["flag"] = Value::Null,
            }
        }

        updated_lines.push(json.to_string());
    }

    info!(
        "📝 {} satır flag işleminden geçti. Dosya güncelleniyor...",
        updated_lines.len()
    );

    let mut file = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&input_path)
        .with_context(|| format!("❌ JSONL dosyasına yazılamıyor: {}", input_path))?;

    for line in updated_lines {
        writeln!(file, "{}", line)?;
    }

    info!("✅ Güncel flag'li veriler dosyaya yazıldı: {}", input_path);

    // Ek flagleme adımı
    if platform_name == "migros" {
        migros_additional_flagger(&input_path)
            .await
            .with_context(|| "❌ migros_additional_flagger çalıştırılamadı")?;

        info!("✅ Ek flagleme tamamlandı (migros_additional_flagger).");
    } else if platform_name == "trendyol" {
        trendyol_additional_flagger(&input_path)
            .await
            .with_context(|| "❌ trendyol_additional_flagger çalıştırılamadı")?;

        info!("✅ Ek flagleme tamamlandı (trendyol_additional_flagger).");
    } else if platform_name == "yemeksepeti" {
        yemeksepeti_additional_flagger(&input_path)
            .await
            .with_context(|| "❌ yemeksepeti_additional_flagger çalıştırılamadı")?;
        info!("✅ Ek flagleme tamamlandı (yemeksepeti_additional_flagger).");
    } else if platform_name == "getir" {
        getir_additional_flagger(&input_path)
            .await
            .with_context(|| "❌ getir_additional_flagger çalıştırılamadı")?;
        info!("✅ Ek flagleme tamamlandı (getir_additional_flagger).");
    }

    Ok(())
}
