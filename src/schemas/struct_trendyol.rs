use avane_ck_rust_lib::utils::input::{string_to_f64, string_to_i64, string_to_option_i64};
use serde::{Deserialize, Serialize};
use crate::schemas::struct_enums::ModifierGroupIdsEnum;

#[derive(Clone, Deserialize, Debug)]
pub struct TrendyolKeysRow {
    pub seller_id: i64,
    pub brand_name: String,
    pub branch_name: String,
    pub store_id: i64,
    pub basic_token: String,
    pub user_name: String,
    pub password: String,
    pub api_key: String,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Clone, Serialize, Debug, Deserialize)]
pub struct TrendyolActiveMenu {
    pub r#type: String,
    pub store_id: i64,
    pub seller_id: i64,
    pub category_id: i64,
    pub product_id: i64,
    pub modifier_group_ids: ModifierGroupIdsEnum,
    pub status: bool,
    pub urun_id: Option<i64>,
    pub flag: Option<bool>,
    pub basic_token: String,
}

#[derive(Debug, Deserialize)]
pub struct TrendyolResponseMenuDetails {
    pub sections: Vec<TrendyolResponseSection>,
    pub products: Vec<TrendyolResponseProduct>,
    #[serde(rename = "modifierGroups")]
    pub modifier_groups: Vec<TrendyolResponseModifierGroup>,
}

#[derive(Debug, Deserialize)]
pub struct TrendyolResponseSection {
    #[serde(rename = "id")]
    pub category_id: i64,
    pub products: Vec<TrendyolResponseSectionProduct>,
}

#[derive(Debug, Deserialize)]
pub struct TrendyolResponseSectionProduct {
    #[serde(rename = "id")]
    pub product_id: i64,
}

#[derive(Debug, Deserialize)]
pub struct TrendyolResponseProduct {
    #[serde(rename = "id")]
    pub product_id: i64,
    #[serde(rename = "status")]
    pub product_status: String,
    #[serde(rename = "modifierGroups")]
    pub modifier_groups: Vec<Option<TrendyolResponseProductModifierGroup>>,
}

#[derive(Debug, Deserialize)]
pub struct TrendyolResponseProductModifierGroup {
    #[serde(rename = "id")]
    pub modifier_group_id: i64,
}

#[derive(Debug, Deserialize)]
pub struct TrendyolResponseModifierGroup {
    #[serde(rename = "id")]
    pub modifier_group_id: i64,
    #[serde(rename = "modifierProducts")]
    pub modifier_products: Vec<TrendyolResponseModifierGroupModifierProduct>,
}

#[derive(Debug, Deserialize)]
pub struct TrendyolResponseModifierGroupModifierProduct {
    #[serde(rename = "id")]
    pub modifier_product_id: i64,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct TrendyolBranchJsonResponse {
    pub data: Vec<TrendyolBranchJsonRow>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct TrendyolBranchJsonRow {
    pub restaurant_key: String,
    pub integration_name: String,
    pub r#type: String,
    #[serde(deserialize_with = "string_to_i64")]
    pub store_id: i64,
    #[serde(deserialize_with = "string_to_i64")]
    pub product_id: i64,
    pub product_name: String,
    pub category_name: String,
    #[serde(deserialize_with = "string_to_f64")]
    pub price: f64,
    pub description: Option<String>,
    #[serde(default, deserialize_with = "string_to_option_i64")]
    pub urun_id: Option<i64>,
}

#[derive(Serialize, Debug)]
pub struct TrendyolPayloadStatusProduct {
    pub status: String,
}