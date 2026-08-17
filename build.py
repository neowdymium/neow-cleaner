import os
import subprocess
import sys

def build():
    print("Installing PyInstaller if needed...")
    subprocess.run([sys.executable, "-m", "pip", "install", "pyinstaller"], check=True)
    
    cmd = [
        sys.executable,
        "-m",
        "PyInstaller",
        "--noconsole",
        "--onefile",
        "--name=NeowCleaner_v3.1",
        "neow_cleaner.py"
    ]
    print("Building standalone single .exe...")
    subprocess.run(cmd, check=True)
    print("Build complete! Your standalone executable is located in: dist/NeowCleaner_v3.1.exe")

if __name__ == "__main__":
    build()