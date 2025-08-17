use serde::{Deserialize, Serialize};
use avane_ck_rust_lib::utils::input::{string_to_f64, string_to_i64, string_to_option_i64, string_to_option_vec_i64};
use crate::schemas::struct_enums::ModifierGroupIdsEnum;

#[derive(Clone, Serialize, Debug)]
pub struct YemeksepetiPayloadAuthorization {
    #[serde(rename = "username")]
    pub user_name: String,
    pub password: String,
}

#[derive(Clone, Deserialize, Debug)]
pub struct YemeksepetiResponseAuthorization {
    pub keymaker: YemeksepetiAuthorizationKeymaker,
}

#[derive(Clone, Deserialize, Debug)]
pub struct YemeksepetiAuthorizationKeymaker {
    pub access_token: String,
}

#[derive(Clone, Deserialize, Debug)]
pub struct YemeksepetiKeysRow {
    pub brand_platform_name: String,
    pub branch_name: String,
    pub vendor_id: String,
    pub brand_name: String,
    pub user_name: String,
    pub password: String,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YemeksepetiResponseMenuId {
    pub data: Vec<YemeksepetiResponseMenuIdData>,
}

#[derive(Clone, Debug, Deserialize)] 
pub struct YemeksepetiResponseMenuIdData {
    #[serde(rename = "id")]
    #[serde(deserialize_with = "string_to_i64")]
    pub menu_id: i64,
}

#[derive(Clone, Debug, Deserialize)] 
pub struct YemeksepetiResponseMenu {
    pub data: YemeksepetiResponseMenuData,
}

#[derive(Clone, Debug, Deserialize)] 
pub struct YemeksepetiResponseMenuData {
    pub products: Vec<YemeksepetiResponseMenuDataProduct>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YemeksepetiResponseMenuDataProduct {
    #[serde(rename = "active")]
    pub status: Option<bool>,
    #[serde(rename = "id")]
    #[serde(deserialize_with = "string_to_i64")]
    pub product_id: i64,
    pub category: YemeksepetiResponseMenuDataProductCategory,
    pub variants: Vec<YemeksepetiResponseMenuDataProductVariant>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YemeksepetiResponseMenuDataProductCategory {
    #[serde(rename = "id")]
    #[serde(deserialize_with = "string_to_i64")]
    pub category_id: i64,
    pub title: YemeksepetiResponseMenuDataProductCategoryTitle,
    pub master_category: YemeksepetiResponseMenuDataProductCategoryMasterCategory,
} 

#[derive(Clone, Debug, Deserialize)]
pub struct YemeksepetiResponseMenuDataProductCategoryTitle {
    #[serde(rename = "tr_TR")]
    pub tr: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YemeksepetiResponseMenuDataProductCategoryMasterCategory {
    pub title: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YemeksepetiResponseMenuDataProductVariant {
    #[serde(rename = "unit_price")]
    pub price: f64,
    #[serde(rename = "choice_group_ids")]
    #[serde(deserialize_with = "string_to_option_vec_i64")]
    pub modifier_groups_ids: Option<Vec<i64>>,
    #[serde(deserialize_with = "string_to_option_i64")]
    pub remote_code: Option<i64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YemeksepetiResponseModifiers {
    pub data: Vec<YemeksepetiResponseModifiersDataModifierGroup>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YemeksepetiResponseModifiersDataModifierGroup {
    #[serde(rename = "id")]
    #[serde(deserialize_with = "string_to_i64")]
    pub modifier_group_id: i64,
    pub choices: Vec<YemeksepetiResponseModifiersDataModifierGroupChoice>,
    pub r#type: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YemeksepetiResponseModifiersDataModifierGroupChoice {
    #[serde(rename = "id")]
    #[serde(deserialize_with = "string_to_i64")]
    pub choice_id: i64,
    #[serde(rename = "active")]
    pub status: Option<bool>,
    pub price: f64,
    pub variation_prices: Option<Vec<YemeksepetiResponseModifiersDataModifierGroupChoiceVariationPrice>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YemeksepetiResponseModifiersDataModifierGroupChoiceVariationPrice {
    pub price: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YemeksepetiResponseToppings {
    pub data: Vec<YemeksepetiResponseToppingsData>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YemeksepetiResponseToppingsData {
    #[serde(rename = "id")]
    #[serde(deserialize_with = "string_to_i64")]
    pub topping_id: i64,
    pub variants: Vec<YemeksepetiResponseMenuDataProductVariant>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct YemeksepetiBranchJsonResponse {
    pub data: Vec<YemeksepetiBranchJsonRow>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct YemeksepetiBranchJsonRow {
    pub vendor_id: String,
    pub integration_name: String,
    pub r#type: String,
    pub brand_name: String,
    #[serde(deserialize_with = "string_to_i64")]
    pub product_id: i64,
    pub product_name: String,
    pub category_name: String,
    #[serde(deserialize_with = "string_to_f64")]
    pub price: f64,
    pub description: Option<String>,
    #[serde(default, deserialize_with = "string_to_option_i64")]
    pub remote_code: Option<i64>,
    #[serde(default, deserialize_with = "string_to_option_i64")]
    pub urun_id: Option<i64>,
}

#[derive(Clone, Serialize, Debug, Deserialize)]
pub struct YemeksepetiActiveMenu {
    pub r#type: String,
    pub vendor_id: String,
    pub category_id: i64,
    pub product_id: i64,
    pub modifier_group_ids: ModifierGroupIdsEnum,
    pub status: bool,
    pub price: f64,
    pub urun_id: Option<i64>,
    pub flag: Option<bool>,
    pub bearer_token: String,
}

#[derive(Clone, Serialize, Debug)]
pub struct YemeksepetiPayloadStatus {
    pub item_id: String,
    pub cancelled_changes: Vec<String>,
    pub entity: String,
    pub changes: Vec<YemeksepetiPayloadStatusChange>,
}

#[derive(Clone, Serialize, Debug)]
pub struct YemeksepetiPayloadStatusChange {
    pub item_id: String,
    pub type_of_change: String,
    pub new_value: YemeksepetiPayloadStatusChangeNewValue,
    pub old_value: YemeksepetiPayloadStatusChangeOldValue,
}

#[derive(Clone, Serialize, Debug)]
pub struct YemeksepetiPayloadStatusChangeNewValue {
    pub available: bool,
}

#[derive(Clone, Serialize, Debug)]
pub struct YemeksepetiPayloadStatusChangeOldValue {
    pub available: bool,
}
