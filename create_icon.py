"""
Zero-dependency Windows ICO generator.
Uses built-in Windows .NET System.Drawing to create multi-resolution app_icon.ico.
"""

import os
import sys
import subprocess

def create_ico():
    # Find any image in the directory
    candidates = [
        "icon.png",
        "icon.jpg"
    ]
    
    source_img = None
    for c in candidates:
        if os.path.exists(c):
            source_img = os.path.abspath(c)
            break

    if not source_img:
        # Check for any .png or .jpg
        for f in os.listdir("."):
            if f.lower().endswith((".png", ".jpg", ".jpeg")):
                source_img = os.path.abspath(f)
                break

    if not source_img:
        print("Error: Place your icon image (PNG or JPG) in this folder first.")
        return

    print(f"Converting '{os.path.basename(source_img)}' to 'app_icon.ico' using Windows native engine...")

    # PowerShell script using native System.Drawing (preinstalled on all Windows PCs)
    ps_script = f'''
    Add-Type -AssemblyName System.Drawing
    $srcPath = "{source_img.replace('\\', '\\\\')}"
    $bmp = [System.Drawing.Bitmap]::FromFile($srcPath)
    
    # Generate 256x256 icon
    $resized = New-Object System.Drawing.Bitmap 256, 256
    $g = [System.Drawing.Graphics]::FromImage($resized)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.DrawImage($bmp, 0, 0, 256, 256)
    $g.Dispose()
    
    $hIcon = $resized.GetHicon()
    $ico = [System.Drawing.Icon]::FromHandle($hIcon)
    $outPath = [System.IO.Path]::Combine((Get-Location).Path, "app_icon.ico")
    $stream = [System.IO.File]::OpenWrite($outPath)
    $ico.Save($stream)
    $stream.Close()
    $resized.Dispose()
    $bmp.Dispose()
    '''

    try:
        cmd = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps_script]
        subprocess.run(cmd, check=True)
        if os.path.exists("app_icon.ico"):
            print(">> SUCCESS: 'app_icon.ico' generated successfully!")
            print(">> When running 'python neow_cleaner.py', the feather logo will now be replaced by your custom icon.")
    except Exception as e:
        print(f"Error during conversion: {e}")

if __name__ == "__main__":
    create_ico()