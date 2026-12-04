# Makes the program's icons from assets/logo-source.png (the DXCC Explorer badge):
# cuts the badge from its navy background (transparent around it) and writes
#   assets/icon.png  256 px, window icon and README logo
#   assets/icon.ico  16 to 256 px, the Windows program file's icon (build.rs)
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools/make_icon.ps1
$root = Split-Path -Parent $PSScriptRoot
$Src = Join-Path $root "assets\logo-source.png"
$OutDir = Join-Path $root "assets"
$RingR = 133.0   # outer edge of the gold ring, in source pixels
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class Logo {
    static byte[] Read(Bitmap b, out int stride) {
        var d = b.LockBits(new Rectangle(0,0,b.Width,b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        stride = d.Stride; var buf = new byte[stride*b.Height];
        Marshal.Copy(d.Scan0, buf, 0, buf.Length); b.UnlockBits(d); return buf;
    }
    // bounding box of bright (gold/orange/white) pixels
    public static int[] Box(Bitmap b) {
        int s; var p = Read(b, out s); int x0=9999,y0=9999,x1=-1,y1=-1;
        for (int y=0;y<b.Height;y++) for (int x=0;x<b.Width;x++) {
            int i=y*s+x*4; int m=Math.Max(p[i],Math.Max(p[i+1],p[i+2]));
            if (m>110) { x0=Math.Min(x0,x); y0=Math.Min(y0,y); x1=Math.Max(x1,x); y1=Math.Max(y1,y); }
        }
        return new[]{x0,y0,x1,y1};
    }
    // keeps the disc (cx,cy,r) and, outside it, only bright pixels (the compass points);
    // the navy background becomes transparent
    public static Bitmap Cut(Bitmap b, float cx, float cy, float r) {
        int s; var p = Read(b, out s);
        var o = new Bitmap(b.Width, b.Height, PixelFormat.Format32bppArgb);
        var d = o.LockBits(new Rectangle(0,0,b.Width,b.Height), ImageLockMode.WriteOnly, PixelFormat.Format32bppArgb);
        var q = new byte[d.Stride*b.Height];
        for (int y=0;y<b.Height;y++) for (int x=0;x<b.Width;x++) {
            int i=y*s+x*4; int j=y*d.Stride+x*4;
            double dist=Math.Sqrt((x-cx)*(x-cx)+(y-cy)*(y-cy));
            double a;
            if (dist <= r) a = 1; else if (dist <= r+1.5) a = (r+1.5-dist)/1.5; else a = 0;
            int m=Math.Max(p[i],Math.Max(p[i+1],p[i+2]));
            double bright = Math.Min(1.0, Math.Max(0.0, (m-60)/60.0));
            a = Math.Max(a, bright);
            q[j]=p[i]; q[j+1]=p[i+1]; q[j+2]=p[i+2]; q[j+3]=(byte)(a*255);
        }
        Marshal.Copy(q,0,d.Scan0,q.Length); o.UnlockBits(d); return o;
    }
    public static Bitmap Square(Bitmap b, Rectangle crop, int size) {
        var o = new Bitmap(size,size,PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(o)) {
            g.InterpolationMode = System.Drawing.Drawing2D.InterpolationMode.HighQualityBicubic;
            g.PixelOffsetMode = System.Drawing.Drawing2D.PixelOffsetMode.HighQuality;
            g.Clear(Color.Transparent);
            g.DrawImage(b, new Rectangle(0,0,size,size), crop, GraphicsUnit.Pixel);
        }
        return o;
    }
}
"@
$b = [System.Drawing.Bitmap]::FromFile($Src)
$box = [Logo]::Box($b)
$cx = ($box[0] + $box[2]) / 2.0; $cy = ($box[1] + $box[3]) / 2.0
$side = [Math]::Max($box[2] - $box[0], $box[3] - $box[1]) + 4
$r = $RingR
$cut = [Logo]::Cut($b, $cx, $cy, $r)
$crop = New-Object System.Drawing.Rectangle ([int]($cx - $side/2)), ([int]($cy - $side/2)), ([int]$side), ([int]$side)
$sizes = 16, 24, 32, 48, 64, 128, 256
$images = @()
foreach ($n in $sizes) {
    $sq = [Logo]::Square($cut, $crop, $n)
    if ($n -eq 256) { $sq.Save((Join-Path $OutDir "icon.png"), [System.Drawing.Imaging.ImageFormat]::Png) }
    $ms = New-Object System.IO.MemoryStream
    $sq.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $images += ,$ms.ToArray()
    $sq.Dispose()
}
# ICO: header, one directory entry per size, then the PNG images
$out = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter $out
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $dim = if ($sizes[$i] -ge 256) { 0 } else { $sizes[$i] }
    $w.Write([byte]$dim); $w.Write([byte]$dim)
    $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$images[$i].Length); $w.Write([uint32]$offset)
    $offset += $images[$i].Length
}
foreach ($img in $images) { $w.Write($img) }
[System.IO.File]::WriteAllBytes((Join-Path $OutDir "icon.ico"), $out.ToArray())
$b.Dispose(); $cut.Dispose()
"icon.png + icon.ico written"
