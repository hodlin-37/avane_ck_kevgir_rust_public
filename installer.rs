use std::{
    fs,
    io::{self, Cursor, Write},
    process::Command,
};

use reqwest::blocking::Client;
use serde::Deserialize;
use zip_extract::extract;

const REPO: &str = "hodlin-37/kevgir";
const ARCHIVE_NAME: &str = "kevgir-x86_64-pc-windows-msvc.zip";
const EXE_NAME: &str = "kevgir.exe";
const AUTH_TOKEN: &str = "ghp_*********"; //Buraya kendi GitHub tokeninizi girin

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    id: u64,
    name: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("📡 GitHub’dan son sürüm bilgisi alınıyor...");

    let client = Client::new();

    let release: Release = client
        .get(&format!("https://api.github.com/repos/{}/releases/latest", REPO))
        .header("User-Agent", "kevgir-installer")
        .bearer_auth(AUTH_TOKEN)
        .send()?
        .json()?;

    let asset = release
        .assets
        .iter()
        .find(|a| a.name == ARCHIVE_NAME)
        .expect("❌ Uygun ZIP arşivi bulunamadı");

    println!("📦 {} sürümü indiriliyor...", release.tag_name);

    let download_url = format!(
        "https://api.github.com/repos/{}/releases/assets/{}",
        REPO, asset.id
    );

    println!("🔗 İndirme bağlantısı: {}", download_url);

    let response = client
        .get(&download_url)
        .header("User-Agent", "kevgir-installer")
        .header("Accept", "application/octet-stream")
        .bearer_auth(AUTH_TOKEN)
        .send()?;

    println!("📥 İndirme tamamlandı: {:?}", response);
    let bytes = response.bytes()?;
    println!("📦 ZIP boyutu: {} bytes", bytes.len());

    let tmp_dir = std::env::temp_dir().join("kevgir_update");
    if tmp_dir.exists() {
        fs::remove_dir_all(&tmp_dir)?;
    }
    fs::create_dir_all(&tmp_dir)?;
    println!("📂 ZIP çıkartılıyor...");
    extract(Cursor::new(bytes), &tmp_dir, true)?;

    println!("📁 Güncellenen dosyalar mevcut klasöre taşınıyor...");

    let current_dir = std::env::current_dir()?;

    for entry in fs::read_dir(&tmp_dir)? {
        let entry = entry?;
        let src_path = entry.path();
        let file_name = entry.file_name();
        let dest_path = current_dir.join(&file_name);

        // installer.exe kendisini overwrite etmesin
        if let Some(name) = file_name.to_str() {
            if name == "installer.exe" {
                println!("⚠️ installer.exe kendini overwrite etmiyor, atlanıyor.");
                continue;
            }
        }

        if dest_path.exists() {
            fs::remove_file(&dest_path)?;
        }

        fs::rename(&src_path, &dest_path)?;
    }

    println!("🚀 Yeni sürüm başlatılıyor...");
    let exe_path = current_dir.join(EXE_NAME);
    Command::new(exe_path)
        .spawn()
        .expect("❌ Yeni sürüm başlatılamadı");

    Ok(())
}