use serde::{Deserialize, Serialize};
use avane_ck_rust_lib::utils::input::{string_to_i64, split_pipe_string};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct RecipesRow{
    #[serde(deserialize_with = "string_to_i64")]
    pub urun_id: i64,
    #[serde(deserialize_with = "string_to_i64")]
    pub remote_code: i64,
    pub recipe_name: String,
    #[serde(default, deserialize_with = "split_pipe_string")]
    pub recipe_ingredients: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct RecipesData {
    pub recipes: Vec<RecipesRow>,
}