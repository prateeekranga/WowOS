<#
.SYNOPSIS
  Saves a PNG of every visible top-level window that belongs to one process.

.DESCRIPTION
  Development aid for checking what the shell surfaces draw. It asks each
  window to paint itself (PrintWindow with PW_RENDERFULLCONTENT), so it
  captures only the windows of the given process and never the rest of the
  desktop. Transparent areas come out black.

.EXAMPLE
  .\tools\capture-windows.ps1 -ProcessId 1234 -OutDir .\target\shots
#>
param(
    [Parameter(Mandatory = $true)][int]$ProcessId,
    [Parameter(Mandatory = $true)][string]$OutDir,
    [switch]$IncludeHidden
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public static class WowOSCapture
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    delegate bool EnumProc(IntPtr hwnd, IntPtr lParam);

    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out RECT rc);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr hwnd, StringBuilder sb, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr hwnd, StringBuilder sb, int max);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] static extern IntPtr GetWindowLongPtrW(IntPtr hwnd, int index);
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);

    public class Info
    {
        public IntPtr Hwnd; public string Class; public string Title;
        public int X, Y, W, H; public bool Visible; public long Style; public long ExStyle; public string File;
    }

    public static void MakeDpiAware()
    {
        // Per-monitor v2, so rectangles are physical pixels.
        try { SetProcessDpiAwarenessContext(new IntPtr(-4)); } catch { }
    }

    public static List<Info> List(uint pid, bool includeHidden)
    {
        var found = new List<Info>();
        EnumWindows(delegate (IntPtr h, IntPtr l)
        {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p != pid) return true;
            bool vis = IsWindowVisible(h);
            if (!vis && !includeHidden) return true;
            RECT r; GetWindowRect(h, out r);
            var cls = new StringBuilder(256); GetClassNameW(h, cls, 256);
            var ttl = new StringBuilder(256); GetWindowTextW(h, ttl, 256);
            found.Add(new Info {
                Hwnd = h, Class = cls.ToString(), Title = ttl.ToString(),
                X = r.Left, Y = r.Top, W = r.Right - r.Left, H = r.Bottom - r.Top,
                Visible = vis, Style = GetWindowLongPtrW(h, -16).ToInt64(), ExStyle = GetWindowLongPtrW(h, -20).ToInt64()
            });
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static bool Save(Info w, string path)
    {
        if (w.W <= 0 || w.H <= 0) return false;
        using (var bmp = new Bitmap(w.W, w.H, PixelFormat.Format32bppArgb))
        {
            bool ok;
            using (var g = Graphics.FromImage(bmp))
            {
                IntPtr hdc = g.GetHdc();
                ok = PrintWindow(w.Hwnd, hdc, 2); // PW_RENDERFULLCONTENT
                g.ReleaseHdc(hdc);
            }
            bmp.Save(path, ImageFormat.Png);
            return ok;
        }
    }
}
'@

[WowOSCapture]::MakeDpiAware()
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path

$i = 0
foreach ($w in [WowOSCapture]::List([uint32]$ProcessId, [bool]$IncludeHidden)) {
    $i++
    $safe = ($w.Title -replace '[^A-Za-z0-9_-]', '_')
    if ($safe.Length -gt 40) { $safe = $safe.Substring(0, 40) }
    $file = Join-Path $OutDir ('{0:D2}-{1}-{2}.png' -f $i, ($w.Class -replace '[^A-Za-z0-9_-]', '_'), $safe)
    $ok = $false
    if ($w.Visible) { $ok = [WowOSCapture]::Save($w, $file) } else { $file = '' }
    [pscustomobject]@{
        Hwnd = ('0x{0:X}' -f $w.Hwnd.ToInt64()); Class = $w.Class; Title = $w.Title
        X = $w.X; Y = $w.Y; W = $w.W; H = $w.H; Visible = $w.Visible
        Style = ('0x{0:X}' -f $w.Style); ExStyle = ('0x{0:X}' -f $w.ExStyle); Captured = $ok; File = $file
    }
}
