# Installs Velina from its installer, opens a PDF, prints it and fails if any of it does not work. The pictures go in opened\.
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force opened | Out-Null
$setup = (Get-Item dist\*-setup.exe).FullName
Start-Process -Wait $setup "/VERYSILENT", "/SUPPRESSMSGBOXES", "/CURRENTUSER", "/LOG=opened\setup.txt"
$exe = "$env:LOCALAPPDATA\Programs\Velina\velina.exe"
$env:VELINA_HOME = "$env:TEMP\velina-home"

# A printer that writes a PDF where it is told, without asking.
New-Item -ItemType Directory -Force C:\printed | Out-Null
$printed = "C:\printed\printed.pdf"
Get-WindowsOptionalFeature -Online -FeatureName Printing-PrintToPDFServices-Features | Format-List State
Enable-WindowsOptionalFeature -Online -NoRestart -FeatureName Printing-PrintToPDFServices-Features | Out-Null
Add-PrinterPort -Name $printed
Add-Printer -Name "Velina test" -DriverName "Microsoft Print To PDF" -PortName $printed
Get-Printer | Format-Table Name, DriverName, PortName
(New-Object -ComObject WScript.Network).SetDefaultPrinter("Velina test")

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Picture($name) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  [System.Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $i.Save("$PWD\opened\$name.png")
}
function Keys($keys, $wait) { [System.Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep $wait }

# As from Explorer: by the command the installer wrote for a PDF.
$command = (Get-ItemProperty "HKCU:\Software\Classes\Velina.pdf\shell\open\command")."(default)"
if ($command -ne "`"$exe`" `"%1`"") { throw "PDF files are opened with $command" }
Copy-Item tests\data\sample.pdf "$env:TEMP\a sample.pdf"
$p = Start-Process -PassThru $exe "`"$env:TEMP\a sample.pdf`"" -RedirectStandardError opened\log.txt
Start-Sleep 20
Picture "1-window"
$p.Refresh()
if ($p.HasExited) { Get-Content opened\log.txt; throw "Velina is not running" }
if ($p.MainWindowTitle -eq "") { throw "Velina has no window" }
(New-Object -ComObject WScript.Shell).AppActivate($p.Id) | Out-Null
Start-Sleep 1
Keys "^f" 1; Keys "line 7" 4; Picture "2-found"; Keys "{ESC}" 1
Keys "{F9}" 3; Picture "3-column"; Keys "{F9}" 1
Keys "^p" 15; Picture "4-print"
Keys "{ENTER}" 4; Picture "5-printed"
Get-PrintJob -PrinterName "Velina test" | Format-List
Start-Sleep 20
Get-PrintJob -PrinterName "Velina test" | Format-List
Get-ChildItem C:\printed
Keys "{F11}" 4; Picture "6-full-screen"; Keys "{F11}" 4; Keys "{RIGHT}" 3; Picture "7-page-alone"; Keys "{ESC}" 4
Keys "^{+}" 3; Picture "8-back"
Keys "^q" 4
$p.Refresh()
Get-Content opened\log.txt
if (-not $p.HasExited) { Stop-Process $p; throw "Velina does not close" }
Get-Content "$env:VELINA_HOME\places.json"

# Back where it was left, from the files read lately.
$p = Start-Process -PassThru $exe -RedirectStandardError opened\log2.txt
Start-Sleep 8
Picture "9-recent"
Stop-Process $p

if (-not (Test-Path $printed)) {
  Get-WinEvent -LogName Microsoft-Windows-PrintService/Admin -MaxEvents 10 -ErrorAction SilentlyContinue | Format-List TimeCreated, Message
  throw "Nothing was printed"
}
Copy-Item $printed opened\printed.pdf
pip install --quiet pypdf
$text = python -c "import sys, pypdf; r = pypdf.PdfReader(sys.argv[1]); print(len(r.pages), [round(float(v)) for v in r.pages[0].mediabox[2:]], 'line 7' in r.pages[0].extract_text())" $printed
$text
if ($text -notlike "3 *") { throw "Not all the pages were printed" }
