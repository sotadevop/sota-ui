# Writes the pictures into the log as text, for readers who can only open the log.
# scripts/pictures-from-log.py turns them back into files.
param([string]$Folder)
Add-Type -AssemblyName System.Drawing
$jpeg = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq 'image/jpeg'
$how = New-Object System.Drawing.Imaging.EncoderParameters 1
$how.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter ([System.Drawing.Imaging.Encoder]::Quality), ([long]82)
foreach ($file in Get-ChildItem $Folder -Filter *.png | Sort-Object Name) {
  $picture = [System.Drawing.Image]::FromFile($file.FullName)
  $memory = New-Object System.IO.MemoryStream
  $picture.Save($memory, $jpeg, $how)
  $picture.Dispose()
  $text = [Convert]::ToBase64String($memory.ToArray())
  Write-Host "PICTURE $($file.BaseName) $($text.Length)"
  for ($i = 0; $i -lt $text.Length; $i += 4000) {
    Write-Host "DATA $($text.Substring($i, [Math]::Min(4000, $text.Length - $i)))"
  }
}
