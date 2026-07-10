# Generates assets/cindershift.ico from the same mountain-and-sun design the
# tray icon draws in src/tray.rs, at several resolutions packed into one .ico.
# Small sizes are stored as uncompressed BMP/DIB frames and 256px as PNG, which
# is the layout Windows itself uses and the most widely compatible.
# Run from the repo root:  powershell -ExecutionPolicy Bypass -File scripts/make_icon.ps1
Add-Type -AssemblyName System.Drawing

# The 32-wide mountain profile from src/tray.rs make_icon(). For each column the
# y (in 32px space) where the mountain silhouette begins.
$profile32 = @(28,26,23,20,18,15,12,9,10,12,15,18,21,18,13,8,5,8,12,15,18,19,18,15,12,15,19,22,25,28,31,32)

# Returns a Color for pixel (x,y) at render size S, matching src/tray.rs.
function Get-Pixel([int]$x, [int]$y, [int]$S) {
    $scale = $S / 32.0
    $sunCx = 16.0 * $scale; $sunCy = 4.5 * $scale; $sunR = 5.8 * $scale
    $glowR = $sunR * 2.6

    $fx = ($x / [double]$S) * 32.0
    $i0 = [int][Math]::Floor($fx); $i1 = [Math]::Min($i0 + 1, 31)
    $frac = $fx - $i0
    $mtn = ($profile32[$i0] * (1 - $frac) + $profile32[$i1] * $frac) * $scale

    $dx = $x + 0.5 - $sunCx; $dy = $y + 0.5 - $sunCy
    $dist = [Math]::Sqrt($dx * $dx + $dy * $dy)

    if ($y -ge $mtn) {
        $r = 18; $g = 20; $b = 34
    } elseif ($dist -le $sunR) {
        $e = $dist / $sunR
        $r = [int](255 - $e * 22); $g = [int](172 - $e * 52); $b = [int](48 - $e * 32)
    } else {
        $t = [Math]::Min([Math]::Max($y / [double]$S, 0.0), 1.0)
        $br = 14 + $t * 66; $bg = 16 + $t * 25; $bb = 36 - $t * 14
        $gb = 1.0 - $dist / $glowR; if ($gb -lt 0) { $gb = 0 }
        $glow = $gb * $gb
        $r = [int]($br * (1 - $glow * 0.55) + 175 * $glow * 0.55)
        $g = [int]($bg * (1 - $glow * 0.38) + 95 * $glow * 0.38)
        $b = [int]($bb * (1 - $glow * 0.22) + 32 * $glow * 0.22)
    }
    $r = [Math]::Min([Math]::Max($r, 0), 255)
    $g = [Math]::Min([Math]::Max($g, 0), 255)
    $b = [Math]::Min([Math]::Max($b, 0), 255)
    return @($r, $g, $b)
}

# Build an uncompressed DIB frame (BITMAPINFOHEADER + BGRA pixels bottom-up +
# all-zero AND mask) for the given size.
function Build-Dib([int]$S) {
    $ms = New-Object System.IO.MemoryStream
    $bw = New-Object System.IO.BinaryWriter($ms)
    # BITMAPINFOHEADER: height is doubled (color plane + mask plane).
    $bw.Write([UInt32]40)      # biSize
    $bw.Write([Int32]$S)       # biWidth
    $bw.Write([Int32]($S * 2)) # biHeight (color + mask)
    $bw.Write([UInt16]1)       # biPlanes
    $bw.Write([UInt16]32)      # biBitCount
    $bw.Write([UInt32]0)       # biCompression = BI_RGB
    $bw.Write([UInt32]0)       # biSizeImage
    $bw.Write([Int32]0); $bw.Write([Int32]0)   # resolution
    $bw.Write([UInt32]0); $bw.Write([UInt32]0) # palette
    # Color pixels, bottom-up rows, BGRA (alpha 255).
    for ($y = $S - 1; $y -ge 0; $y--) {
        for ($x = 0; $x -lt $S; $x++) {
            $p = Get-Pixel $x $y $S
            $bw.Write([Byte]$p[2]); $bw.Write([Byte]$p[1]); $bw.Write([Byte]$p[0]); $bw.Write([Byte]255)
        }
    }
    # AND mask: 1 bpp, rows padded to 4 bytes, all zero = fully opaque.
    $maskRow = [Math]::Floor(($S + 31) / 32) * 4
    $zeros = New-Object Byte[] ($maskRow * $S)
    $bw.Write($zeros)
    $bw.Flush()
    return $ms.ToArray()
}

function Build-Png([int]$S) {
    $bmp = New-Object System.Drawing.Bitmap $S, $S, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    for ($y = 0; $y -lt $S; $y++) {
        for ($x = 0; $x -lt $S; $x++) {
            $p = Get-Pixel $x $y $S
            $bmp.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(255, $p[0], $p[1], $p[2]))
        }
    }
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    return $ms.ToArray()
}

# PNG frames at every size. Windows 10/11 render PNG-compressed icon frames
# natively for embedded app icons, the taskbar, Explorer, and search.
$sizes = @(16, 24, 32, 48, 64, 128, 256)
$frames = New-Object System.Collections.ArrayList
foreach ($s in $sizes) { [void]$frames.Add([byte[]](Build-Png $s)) }

$outDir = Join-Path (Split-Path $PSScriptRoot -Parent) "assets"
if (-not (Test-Path $outDir)) { New-Item -ItemType Directory -Path $outDir | Out-Null }
$outPath = Join-Path $outDir "cindershift.ico"

$fs = [System.IO.File]::Create($outPath)
$bw = New-Object System.IO.BinaryWriter($fs)
$count = $sizes.Count
$bw.Write([UInt16]0); $bw.Write([UInt16]1); $bw.Write([UInt16]$count)
$offset = 6 + 16 * $count
for ($i = 0; $i -lt $count; $i++) {
    $s = $sizes[$i]; $len = ([byte[]]$frames[$i]).Length
    $dim = if ($s -ge 256) { 0 } else { $s }
    $bw.Write([Byte]$dim); $bw.Write([Byte]$dim); $bw.Write([Byte]0); $bw.Write([Byte]0)
    $bw.Write([UInt16]1); $bw.Write([UInt16]32)
    $bw.Write([UInt32]$len); $bw.Write([UInt32]$offset)
    $offset += $len
}
foreach ($f in $frames) { $bw.Write([byte[]]$f) }
$bw.Flush(); $fs.Close()
Write-Host "Wrote $outPath ($count sizes)"

# Also drop a standalone 256px PNG next to it for a quick visual check.
$preview = New-Object System.Drawing.Bitmap 256, 256, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
for ($y = 0; $y -lt 256; $y++) {
    for ($x = 0; $x -lt 256; $x++) {
        $p = Get-Pixel $x $y 256
        $preview.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(255, $p[0], $p[1], $p[2]))
    }
}
$preview.Save((Join-Path $outDir "icon_preview.png"))
$preview.Dispose()
