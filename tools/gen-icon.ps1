# Generates the multi-size app icon + two theme-aware tray icons.
# App icon: deep rounded plate with a blue→cyan gradient pulse. Small frames
# (16/24/32) drop the glow, thicken the line and (<=24) simplify the pulse so
# it stays legible at Explorer/taskbar sizes; 48+ keep the glow and end dots.
# Tray icons: transparent background, bold glyph; one for a dark taskbar
# (light glyph) and one for a light taskbar (dark glyph).
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$dir = Join-Path $PSScriptRoot '..\src-tauri\icons'
New-Item -ItemType Directory -Force -Path $dir | Out-Null

function New-RoundedPath([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = [single]([math]::Min($r * 2, [math]::Min($w, $h)))
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return $p
}

function Lerp-Color($c1, $c2, [double]$t) {
    return [System.Drawing.Color]::FromArgb(
        255,
        [int]($c1[0] + ($c2[0] - $c1[0]) * $t),
        [int]($c1[1] + ($c2[1] - $c1[1]) * $t),
        [int]($c1[2] + ($c2[2] - $c1[2]) * $t))
}

function Draw-Icon([int]$s) {
    $bmp = New-Object System.Drawing.Bitmap($s, $s)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)

    $m = [single]($s * 0.045)
    $plate = New-RoundedPath $m $m ($s - 2 * $m) ($s - 2 * $m) ($s * 0.205)
    $small = $s -le 32

    # deep vertical gradient plate
    $bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        [System.Drawing.PointF]::new(0, $m),
        [System.Drawing.PointF]::new(0, ($s - $m)),
        [System.Drawing.Color]::FromArgb(255, 27, 30, 43),
        [System.Drawing.Color]::FromArgb(255, 9, 10, 15))
    $g.FillPath($bg, $plate)
    $bg.Dispose()
    $rimA = if ($small) { 10 } else { 24 }
    $rim = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb($rimA, 255, 255, 255), [single]([math]::Max(1, $s / 130)))
    $g.DrawPath($rim, $plate)
    $rim.Dispose()

    # soft glow behind the pulse — large frames only; at 16-32 px it only muddies
    if (-not $small) {
        $gc = New-Object System.Drawing.Drawing2D.GraphicsPath
        $gr = [single]($s * 0.34)
        $ccx = [single]($s * 0.5); $ccy = [single]($s * 0.52)
        $gc.AddEllipse([single]($ccx - $gr), [single]($ccy - $gr), [single]($gr * 2), [single]($gr * 2))
        $cg = New-Object System.Drawing.Drawing2D.PathGradientBrush($gc)
        $cg.CenterColor = [System.Drawing.Color]::FromArgb(44, 56, 189, 248)
        $trans = [System.Drawing.Color]::FromArgb(0, 56, 189, 248)
        $sc2 = New-Object 'System.Drawing.Color[]' ($cg.SurroundColors.Length)
        for ($i = 0; $i -lt $sc2.Length; $i++) { $sc2[$i] = $trans }
        $cg.SurroundColors = $sc2
        $g.FillPath($cg, $gc)
        $cg.Dispose(); $gc.Dispose()
    }

    if ($s -le 24) {
        # simplified pulse: one dip + one peak survives 16 px cleanly
        $px = @(0.120, 0.300, 0.400, 0.520, 0.640, 0.880)
        $py = @(0.550, 0.550, 0.740, 0.280, 0.550, 0.550)
    } else {
        $px = @(0.115, 0.275, 0.350, 0.425, 0.505, 0.600, 0.700, 0.885)
        $py = @(0.545, 0.545, 0.360, 0.760, 0.270, 0.625, 0.495, 0.495)
    }
    $pts = New-Object System.Collections.ArrayList
    $sub = if ($s -le 24) { 3 } else { 6 }
    for ($i = 0; $i -lt $px.Count - 1; $i++) {
        $ax = [double]$px[$i]; $ay = [double]$py[$i]
        $bx = [double]$px[$i + 1]; $by = [double]$py[$i + 1]
        $steps = if ($i -eq 0) { 0 } else { 1 }
        for ($k = $steps; $k -le $sub; $k++) {
            $t = $k / [double]$sub
            [void]$pts.Add(@([single](($ax + ($bx - $ax) * $t) * $s), [single](($ay + ($by - $ay) * $t) * $s)))
        }
    }
    $n = $pts.Count
    $cBlue = @(59, 130, 246)
    $cCyan = @(34, 211, 238)

    if ($small) {
        $cw = if ($s -le 24) { 0.082 } else { 0.062 }
        $passes = @(, @($cw, 255))
    } else {
        $passes = @(@(0.105, 16), @(0.068, 34), @(0.040, 255))
    }
    foreach ($ps in $passes) {
        $w = [single][math]::Max($s * $ps[0], 1.2)
        $alpha = [int]$ps[1]
        for ($i = 1; $i -lt $n; $i++) {
            $t = $i / [double]($n - 1)
            $col = Lerp-Color $cBlue $cCyan $t
            $pen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb($alpha, $col.R, $col.G, $col.B), $w)
            $pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
            $pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
            $pen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
            $g.DrawLine($pen, [single]$pts[$i - 1][0], [single]$pts[$i - 1][1], [single]$pts[$i][0], [single]$pts[$i][1])
            $pen.Dispose()
        }
    }

    if ($s -ge 32) {
        foreach ($idx in @(0, ($n - 1))) {
            $t = $idx / [double]($n - 1)
            $col = Lerp-Color $cBlue $cCyan $t
            $r = [single]($s * 0.020)
            $br = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(235, $col.R, $col.G, $col.B))
            $g.FillEllipse($br, [single]($pts[$idx][0] - $r), [single]($pts[$idx][1] - $r), [single]($r * 2), [single]($r * 2))
            $br.Dispose()
        }
    }

    $g.Dispose()
    return $bmp
}

# 32 px tray glyph: bold two-peak pulse on a transparent canvas so it reads on
# the Windows taskbar. Tauri/Windows scales it to 16/20/24 px per DPI.
function Draw-Tray([System.Drawing.Color]$color) {
    $s = 32
    $bmp = New-Object System.Drawing.Bitmap($s, $s)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)
    $px = @(4.0, 10.0, 13.5, 18.5, 22.5, 28.0)
    $py = @(16.5, 16.5, 8.5, 23.5, 16.5, 16.5)
    $pen = New-Object System.Drawing.Pen($color, 3.2)
    $pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
    $arr = New-Object 'System.Drawing.PointF[]' $px.Count
    for ($i = 0; $i -lt $px.Count; $i++) { $arr[$i] = [System.Drawing.PointF]::new([single]$px[$i], [single]$py[$i]) }
    $g.DrawLines($pen, $arr)
    $pen.Dispose()
    $g.Dispose()
    return $bmp
}

$sizes = @(16, 24, 32, 48, 64, 128, 256)
$pngs = @()
foreach ($s in $sizes) {
    $bmp = Draw-Icon $s
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $pngs += , $ms.ToArray()
    if ($s -eq 256) { $bmp.Save((Join-Path $dir 'icon.png'), [System.Drawing.Imaging.ImageFormat]::Png) }
    $bmp.Dispose()
}

# pack a proper multi-size ICO (PNG-compressed entries)
$out = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter($out)
$bw.Write([uint16]0)
$bw.Write([uint16]1)
$bw.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $s = $sizes[$i]
    $dim = if ($s -ge 256) { 0 } else { $s }
    $bw.Write([byte]$dim)
    $bw.Write([byte]$dim)
    $bw.Write([byte]0)
    $bw.Write([byte]0)
    $bw.Write([uint16]1)
    $bw.Write([uint16]32)
    $bw.Write([uint32]$pngs[$i].Length)
    $bw.Write([uint32]$offset)
    $offset += $pngs[$i].Length
}
foreach ($p in $pngs) { $bw.Write($p) }
$bw.Flush()
[System.IO.File]::WriteAllBytes((Join-Path $dir 'icon.ico'), $out.ToArray())
$bw.Dispose(); $out.Dispose()

# tray icons: light glyph for a dark taskbar, dark glyph for a light taskbar
$trayLight = Draw-Tray ([System.Drawing.Color]::FromArgb(255, 255, 255, 255))
$trayLight.Save((Join-Path $dir 'tray-dark-bg.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$trayLight.Dispose()
$trayDark = Draw-Tray ([System.Drawing.Color]::FromArgb(255, 15, 23, 42))
$trayDark.Save((Join-Path $dir 'tray-light-bg.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$trayDark.Dispose()

Write-Output "icons generated: $dir"
