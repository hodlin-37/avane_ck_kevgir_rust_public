pub const MIGROS_SECRET_KEY: &str = "*******"; // Buraya kendi Migros secret key'inizi girin

pub const KEYS_SHEET_ID: &str = "***************"; // Buraya kendi Google Sheet ID'inizi girin
pub const TRENDYOL_KEYS_RANGE: &str = "TRENDYOL!A2:J";
pub const YEMEKSEPETI_KEYS_RANGE: &str = "YEMEKSEPETİ!A2:H";
pub const GETIR_KEYS_RANGE: &str = "GETİR!A2:K";

pub const ACMA_KAPAMA_SHEET_ID: &str = "***************"; // Buraya kendi Google Sheet ID'inizi girin
pub const MISSING_INGREDIENTS_RANGE: &str = "PANEL - ŞUBE EKSİKLERİ!B3:R103";
pub const MISSING_RECIPES_RANGE: &str = "PANEL - ŞUBE EKSİKLERİ!B104:R154";
pub const RECIPES_RANGE: &str = "MM - REMOTE - ÜRÜN İÇERİĞİ!A2:D";

pub const BRANCH_JSON_DRIVE_ID: &str = "****************"; // Buraya kendi Google Drive ID'inizi girin
pub const BRANCH_JSON_FILE_RANGE_MIGROS: &str = "Migros!A2:J";
pub const BRANCH_JSON_FILE_RANGE_TRENDYOL: &str = "Trendyol!A2:J";
pub const BRANCH_JSON_FILE_RANGE_GETIR: &str = "Getir!A2:J";

pub const PLATFORM_NAMES: [&str; 4] = ["Migros", "Trendyol", "Yemeksepeti", "Getir"];

pub const DIRECTORY_BRANCH_NAMES_JSON: &str = "src/assets/branch_names_mapping.json";
pub const DIRECTORY_GOOGLE_API_JSON: &str = "src/assets/**********.json"; // Buraya kendi Google API JSON dosyanızın yolunu girin

pub const STEP_LABELS: [&str; 5] = [
    "Google Token Al",
    "Key Filtreleme",
    "Menüleri Çek",
    "Açma Kapama Etiketleme",
    "Açma Kapama İstekleri",
];

pub const REMOVABLE_POTATO_ARRAY: [i64; 11] = [
    345225, 345223, 345215, 345220, 345214, 345250, 345249, 345255, 345252, 345253, 345254,
];

pub const REMOVABLE_POTATO_SPICE_ARRAY: [i64; 36] = [
    343307, 343404, 344812, 344920, 344927, 345611, 345612, 345615, 345618, 345619, 344504, 345009,
    345010, 345013, 345016, 345017, 345225, 343506, 376301, 381901, 381905, 381912, 381917, 345625,
    345626, 345627, 344929, 344930, 345020, 345021, 345629, 345023, 344932, 345631, 344933, 345024,
];

pub const REMOVABLE_BASMATI_ARRAY: [i64; 4] = [345502, 345509, 345516, 345508];

pub const REMOVABLE_60CC_ARRAY: [i64; 19] = [
    345401, 345403, 345405, 345406, 345407, 345409, 345411, 345412, 345413, 345414, 345415, 343807, 345418, 345419, 345424, 345425, 345426, 345427, 343816,
];

pub const REMOVABLE_JALAPENO_ARRAY: [i64; 9] = [
    343318, 343319, 343325, 343326, 345502, 345508, 345509, 345516, 343333,
];

pub const REMOVABLE_KRUTON_ARRAY: [i64; 10] = [
    344910, 344916, 345601, 345602, 345604, 345607, 345608, 345620, 345632, 344934,
];

pub const REMOVABLE_COLESLAW_ARRAY: [i64; 8] = [
    344916, 345608, 345006, 345022, 344931, 345632, 344934, 344908,
];