# Makes the installer and the portable zip from target\release\velina.exe.
$ErrorActionPreference = "Stop"
$v = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches[0].Groups[1].Value
New-Item -ItemType Directory -Force dist | Out-Null
python packaging\licences.py target\THIRD-PARTY.txt x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Compress-Archive -Force -Path target\release\velina.exe, LICENSE-MIT, LICENSE-APACHE, NOTICE, target\THIRD-PARTY.txt, README.md -DestinationPath "dist\Velina-$v-windows-x64.zip"
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
if (-not (Test-Path $iscc)) { choco install innosetup -y --no-progress }
& $iscc "/DAppVersion=$v" packaging\windows\velina.iss
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
