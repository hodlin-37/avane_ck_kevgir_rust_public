use serde::{Deserialize, Serialize};
use avane_ck_rust_lib::utils::input::{string_to_f64, string_to_option_i64};
use crate::schemas::struct_enums::ModifierGroupIdsEnumString;

#[derive(Clone, Serialize, Debug)]
pub struct GetirPayloadAuthorization {
    #[serde(rename = "email")]
    pub user_name: String,
    pub password: String,
}

#[derive(Clone, Deserialize, Debug)]
pub struct GetirResponseAuthorization {
    #[serde(rename = "tokenCode")]
    pub token: String,
}

#[derive(Clone, Deserialize, Debug)]
pub struct GetirKeysRow {
    pub brand_name: String,
    pub branch_name: String,
    pub platform_brand_name: String,
    pub platform_branch_name: String,
    pub restaurant_id: String,
    pub menu_oid: String,
    pub orion_secret_key: String,
    pub user_name: String,
    pub password: String,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Clone, Deserialize, Debug)]
pub struct GetirResponseMenu {
    #[serde(rename = "productCategories")]
    pub categories: Vec<GetirResponseMenuCategory>,
}

#[derive(Clone, Deserialize, Debug)]
pub struct GetirResponseMenuCategory {
    #[serde(rename = "oid")]
    pub category_id: String,
    pub status: i64,
    pub products: Vec<GetirResponseMenuCategoryProduct>,
}

#[derive(Clone, Deserialize, Debug)]
pub struct GetirResponseMenuCategoryProduct {
    #[serde(rename = "oid")]
    pub product_id: String,
    pub status: i64,
}

#[derive(Clone, Deserialize, Debug)]
pub struct GetirResponseProduct {
    #[serde(rename = "oid")]
    pub product_id: String,
    pub status: i64,
    pub price: Option<f64>,
    #[serde(rename = "optionCategories")]
    pub modifier_groups: Vec<Option<GetirResponseProductsModifierGroup>>,
}

#[derive(Clone, Deserialize, Debug)]
pub struct GetirResponseProductsModifierGroup {
    #[serde(rename = "oid")]
    pub modifier_group_id: String,
    pub status: i64,
}

#[derive(Clone, Deserialize, Debug)]
pub struct GetirResponseModifierGroup {
    #[serde(rename = "oid")]
    pub modifier_group_id: String,
    pub status: i64,
    #[serde(rename = "options")] 
    pub modifiers: Vec<GetirResponseModifierGroupModifier>,
}

#[derive(Clone, Deserialize, Debug)]
pub struct GetirResponseModifierGroupModifier {
    #[serde(rename = "oid")]
    pub modifier_id: String,
    #[serde(rename = "productOID")]
    pub modifier_product_id: String,
    pub price: f64,
}

#[derive(Clone, Serialize, Debug, Deserialize)]
pub struct GetirActiveMenu {
    pub r#type: String,
    pub restaurant_id: String,
    pub menu_oid: String,
    pub category_id: String,
    pub product_id: String,
    pub option_id: Option<String>,
    pub modifier_group_ids: ModifierGroupIdsEnumString,
    pub status: Option<bool>,
    pub price: f64,
    pub urun_id: Option<i64>,
    pub flag: Option<bool>,
    pub token: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct GetirBranchJsonResponse {
    pub data: Vec<GetirBranchJsonRow>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct GetirBranchJsonRow {
    pub restaurant_key: String,
    pub integration_name: String,
    pub r#type: String,
    pub restaurant_name: String,
    pub product_id: String,
    pub product_name: String,
    pub category_name: String,
    #[serde(deserialize_with = "string_to_f64")]
    pub price: f64,
    pub description: Option<String>,
    #[serde(default, deserialize_with = "string_to_option_i64")]
    pub urun_id: Option<i64>,
}

#[derive(Debug, Serialize, Clone)]
pub struct GetirPayloadStatusProduct {
    pub status: i64,
}