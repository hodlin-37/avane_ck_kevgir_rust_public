$ErrorActionPreference = "Stop"

# 🔧 Ayarlar
$versionLine = Get-Content "Cargo.toml" | Where-Object { $_ -match '^version' }
$version = ($versionLine -split '"')[1]
$binaryName = "kevgir"
$installerName = "installer"
$archName = "x86_64-pc-windows-msvc"
$repo = "hodlin-37/kevgir"
$zipName = "${binaryName}-$archName.zip"
$buildDir = "release_build"

# 🔄 Temizle & hazırla
Remove-Item -Recurse -Force $buildDir -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path "$buildDir\src\assets" | Out-Null

# 🧱 Build
Write-Host "🚧 Building $binaryName v$version..."
cargo build --release --bin $binaryName
cargo build --release --bin $installerName

# 📦 Dosyaları kopyala (EXE'ler ve src/assets)
Copy-Item "target\release\$binaryName.exe" "$buildDir\" -Force
Copy-Item "target\release\$installerName.exe" "$buildDir\" -Force
Copy-Item -Recurse -Force "src\assets\*" "$buildDir\src\assets\" -ErrorAction SilentlyContinue

# 📂 Mevcut konumda arşivlemeye hazırlık
Set-Location $buildDir

# 🗜️ ZIP → sadece içerikler (release_build klasörü olmadan)
Write-Host "📦 Zipping contents to $zipName..."
Compress-Archive -Path "kevgir.exe", "installer.exe", "src" -DestinationPath "../$zipName" -Force

# 📁 Geri dön
Set-Location ..

# 🚀 GitHub Release
Write-Host "🚀 Uploading to GitHub Releases as tag v$version..."
gh release create "v$version" "$zipName" `
  --repo $repo `
  --title "$binaryName v$version" `
  --notes "$binaryName v$version yayınlandı. Otomatik güncelleme destekleniyor."

Write-Host "✅ Tamamlandı: $zipName -> GitHub release olarak yüklendi."
