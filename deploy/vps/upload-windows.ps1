# Puts the Windows zip the website offers on helpmesid.com/downloads/, from a Windows computer:
#
#   powershell -File deploy\vps\upload-windows.ps1 -Zip <path to SID-windows-x86_64.zip>
#
# The zip must be the one web\content\downloads.json describes (its SHA-256 is checked here and again on the server).
# Only the zip and latest-windows.json are written: the Mac release, latest.json and the signed SHA256SUMS are left
# as they are. ssh asks for the password itself; this script never reads or keeps one. The host and user come from
# .env (VPS_IP, VPS_USER) and are not printed.
param(
  [Parameter(Mandatory = $true)][string]$Zip
)
$ErrorActionPreference = 'Stop'

$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$known = (Get-Content (Join-Path $root 'web\content\downloads.json') -Raw | ConvertFrom-Json).windows
$sha = (Get-FileHash -Algorithm SHA256 $Zip).Hash.ToLower()
if ($sha -ne $known.sha256) {
  throw "This zip is not the one the website describes (its SHA-256 differs from web\content\downloads.json)."
}

$settings = @{}
foreach ($line in Get-Content (Join-Path $root '.env')) {
  if ($line -match '^\s*(VPS_IP|VPS_USER)\s*=\s*(.*?)\s*$') { $settings[$Matches[1]] = $Matches[2].Trim('"', "'") }
}
if (-not $settings.VPS_IP) { throw 'VPS_IP is not in .env' }
$user = if ($settings.VPS_USER) { $settings.VPS_USER } else { 'acorn' }
$login = "$user@$($settings.VPS_IP)"
$remote = '/var/www/helpmesid.com/downloads'

$name = 'SID-windows-x86_64.zip'
$work = Join-Path ([IO.Path]::GetTempPath()) "sid-upload-$PID"
New-Item -ItemType Directory -Force $work | Out-Null
try {
  Copy-Item $Zip (Join-Path $work "$name.part")
  $latest = [ordered]@{ version = $known.version; file = $name; size = (Get-Item $Zip).Length; sha256 = $sha; date = $known.date }
  [IO.File]::WriteAllText((Join-Path $work 'latest-windows.json.part'), ($latest | ConvertTo-Json) + "`n")

  Write-Host 'Uploading (the password is asked twice: once to upload, once to check and publish)...'
  scp (Join-Path $work "$name.part") (Join-Path $work 'latest-windows.json.part') "${login}:$remote/"
  if ($LASTEXITCODE -ne 0) { throw 'The upload failed; nothing was published.' }

  # latest-windows.json goes last: it is what makes the page offer the file.
  $publish = "cd $remote && [ `"`$(sha256sum $name.part | cut -d' ' -f1)`" = $sha ] && mv $name.part $name && mv latest-windows.json.part latest-windows.json && chmod 644 $name latest-windows.json"
  ssh $login $publish
  if ($LASTEXITCODE -ne 0) { throw 'The file did not arrive intact or could not be renamed; check the server.' }
  Write-Host "Sid $($known.version) for Windows is on helpmesid.com/downloads/."
}
finally {
  Remove-Item -Recurse -Force $work
}
