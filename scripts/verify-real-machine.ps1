param(
    [string]$ExePath = "$PSScriptRoot\..\target\release\taskbar-cat.exe",
    [int]$SampleSeconds = 5
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path $ExePath)) {
    Write-Host "Khong tim thay file exe tai: $ExePath" -ForegroundColor Red
    Write-Host "Hay chay: cargo build --release trong thu muc taskbar-cat truoc."
    exit 1
}

$exeFull = (Resolve-Path $ExePath).Path
$exeDir = Split-Path -Parent $exeFull
$sizeMb = [Math]::Round((Get-Item $exeFull).Length / 1MB, 2)
Write-Host "=== Kiem tra Con Meo Taskbar ===" -ForegroundColor Cyan
Write-Host "File exe : $exeFull ($sizeMb MB)"

$existing = Get-Process -Name 'taskbar-cat' -ErrorAction SilentlyContinue
if (-not $existing) {
    Write-Host "Dang khoi dong taskbar-cat.exe..." -ForegroundColor Yellow
    Start-Process -FilePath $exeFull -WorkingDirectory $exeDir
    Start-Sleep -Seconds 2
}

$proc = Get-Process -Name 'taskbar-cat' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $proc) {
    Write-Host "KHONG thay tien trinh taskbar-cat dang chay!" -ForegroundColor Red
    exit 1
}

$cpu0 = $proc.CPU
Start-Sleep -Seconds $SampleSeconds
$proc.Refresh()
$cpu1 = $proc.CPU
$ramMb = [Math]::Round($proc.WorkingSet64 / 1MB, 2)
$cpuPct = [Math]::Round((($cpu1 - $cpu0) / ($SampleSeconds * [Environment]::ProcessorCount)) * 100, 2)

Write-Host "PID      : $($proc.Id)"
Write-Host "RAM thuc : $ramMb MB (muc tieu 5-20 MB)"
Write-Host "CPU TB   : $cpuPct % trong ${SampleSeconds}s (muc tieu < 1.5%)"

$portableCfg = Join-Path $exeDir 'config.json'
$appDataCfg = Join-Path $env:APPDATA 'TaskbarCat\config.json'
Write-Host "Config portable: $(Test-Path $portableCfg) ($portableCfg)"
Write-Host "Config du phong: $(Test-Path $appDataCfg) ($appDataCfg)"

$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$runVal = (Get-ItemProperty -Path $runKey -Name 'TaskbarCat' -ErrorAction SilentlyContinue).TaskbarCat
Write-Host "Autostart HKCU : $(if ($runVal) { $runVal } else { 'Chua bat' })"

Write-Host ""
Write-Host "=== Danh sach kiem tra tay tren may that ===" -ForegroundColor Green
Write-Host "1. Meo chay muot trong vung trong taskbar, khong de len icon Start / App."
Write-Host "2. Di xuyen app giua muot (mo mo, khong giat, khong nhay 2 con)."
Write-Host "3. Click meo: nhay 1 nhip trong taskbar (khong cong don, khong bien mat)."
Write-Host "4. Chuot giua vao meo/overlay: tha ca/len; cuon len cham vat can bat nguoc lai."
Write-Host "5. Thu cac mua/le trong bang (tuyet roi, nen dat, phu kien khit ca 25 mau meo)."
Write-Host "6. Tab Nhac viec: dem nguoc gio/phut + can gat bat/tat + am bao (Chuong / Meo / Bao thuc)."
Write-Host "7. Go tieng Viet trong o noi dung nhac (kiem tra EVKey/UniKey)."
Write-Host "8. Nhan Ctrl+Alt+M: an/hien nhanh che do Hop (CPU ve gan 0%)."
Write-Host "9. Thu bat Tu an taskbar, doi DPI 100%-200%, va cam man hinh phu (neu co)."
