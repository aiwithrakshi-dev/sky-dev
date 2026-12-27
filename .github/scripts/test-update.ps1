# An older Sky-Dev, as somebody has it, becomes the one that was just built. Comes
# after the test of the installed app, and first removes that one together with
# everything it has saved.
param(
  [Parameter(Mandatory)] [string] $Older,
  [Parameter(Mandatory)] [string] $Newer,
  [Parameter(Mandatory)] [string] $Version,
  # From "updates.mjs pretend".
  [Parameter(Mandatory)] [string] $Folder
)
$ErrorActionPreference = 'Stop'
$id = 'com.aiwithrakshi.Sky-Dev'
$place = "$env:LOCALAPPDATA\Sky-Dev"
$exe = "$place\sky-dev.exe"
trap {
  Get-Content "$env:LOCALAPPDATA\$id\logs\*.log" -ErrorAction SilentlyContinue | Select-Object -Last 40
  break
}

function Wait-Until($what, [scriptblock] $is, $seconds = 60) {
  foreach ($second in 0..$seconds) {
    if (& $is) { "$what ($second seconds)"; return }
    Start-Sleep 1
  }
  throw "Not in $seconds seconds: $what"
}
function Get-Version {
  # The installer may be replacing it right now.
  (Get-Item $exe -ErrorAction SilentlyContinue).VersionInfo.ProductVersion
}

# Removing it takes away everything, also the keys and also while it runs.
function Remove-App {
  if (-not (Get-Process sky-dev -ErrorAction SilentlyContinue)) { Start-Process $exe; Start-Sleep 3 }
  Start-Process "$place\uninstall.exe" '/S', '/DELETEAPPDATA'
  Wait-Until 'The app is removed' { -not (Test-Path $place) }
  foreach ($data in "$env:APPDATA\$id", "$env:LOCALAPPDATA\$id") {
    Wait-Until "Nothing is left in $data" { -not (Test-Path $data) } 15
  }
  if (cmdkey /list | Select-String -SimpleMatch $id) { throw 'Removing the app has left a key' }
  $run = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
  if ($run.'Sky-Dev') { throw 'Removing the app has left it among those that start by themselves' }
}
if (-not (cmdkey /list | Select-String -SimpleMatch $id)) { throw 'The test before has saved no key' }
Remove-App

# --- An older version, signed like a real one.
$null = Start-Process $Older '/S' -Wait
foreach ($file in $Older, $exe, "$place\uninstall.exe") {
  $signature = Get-AuthenticodeSignature $file
  if ($signature.Status -ne 'Valid' -or -not $signature.TimeStamperCertificate) {
    throw "$file is not signed: $($signature.StatusMessage)"
  }
  "Signed: $file"
}
if ((Get-Version) -ne '0.0.1') { throw "The older version is $(Get-Version)" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$tree = [System.Windows.Automation.AutomationElement]
function Open-Settings {
  # Nothing is set up, so opening the app shows the settings.
  $app = Get-Process sky-dev -ErrorAction SilentlyContinue | Select-Object -First 1
  if (-not $app) { $app = Start-Process $exe -PassThru }
  Wait-Until 'The settings are open' { $app.Refresh(); $app.MainWindowTitle -eq 'Sky-Dev Settings' }
  $script:window = $tree::FromHandle($app.MainWindowHandle)
}
function Read-Window {
  $window.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) |
    ForEach-Object { $_.Current.Name } | Where-Object { $_ }
}
function Wait-For($text, $seconds = 40) {
  foreach ($attempt in 1..(2 * $seconds)) {
    if ((Read-Window) -match [regex]::Escape($text)) { "Seen: $text"; return }
    Start-Sleep -Milliseconds 500
  }
  throw "The page does not say '$text', only: $((Read-Window) -join ' | ')"
}
function Find($name, $type) {
  $wanted = [System.Windows.Automation.PropertyCondition]::new($tree::NameProperty, $name)
  if ($type) {
    $ofType = [System.Windows.Automation.PropertyCondition]::new($tree::ControlTypeProperty, $type)
    $wanted = [System.Windows.Automation.AndCondition]::new($wanted, $ofType)
  }
  foreach ($attempt in 1..40) {
    $found = $window.FindFirst('Descendants', $wanted)
    if ($found -and $found.Current.IsEnabled) { return $found }
    Start-Sleep -Milliseconds 500
  }
  throw "There is nothing called '$name', only: $((Read-Window) -join ' | ')"
}
function Press($name) {
  (Find $name).GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
  "Pressed: $name"
}
function Get-Switch($name) {
  (Find $name ([System.Windows.Automation.ControlType]::CheckBox)).GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
}

Open-Settings
# It is new here, so it begins with the first steps.
Press 'Skip setup'
Press 'About'
Wait-For 'Sky-Dev has not looked for a newer version yet.'
if ((Get-Switch 'Look for updates once a day').Current.ToggleState -ne 'On') {
  throw 'It does not look for updates by itself'
}
# Every copy has this one, also a copy that cannot update itself.
$setting = 'Say answers aloud'
Press 'Name & voice'
if ((Get-Switch $setting).Current.ToggleState -ne 'On') { throw 'There are old settings left' }
(Get-Switch $setting).Toggle()
Press 'About'

$tools = "$PSScriptRoot\updates.mjs"
$offered = Join-Path $Folder 'offered'
$server = Start-Process node $tools, 'serve', $offered -PassThru -NoNewWindow
function Sign($file, $for, $to) {
  Push-Location "$PSScriptRoot\..\..\apps\desktop"
  npx --no-install tauri signer sign -f (Join-Path $Folder 'test.key') --app-version $for $file | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "Could not sign $file" }
  Pop-Location
  Move-Item "$file.sig" $to -Force
}

# --- What was not signed for this version is refused.
$wrong = Join-Path $Folder 'wrong.sig'
foreach ($case in @(
    @{ about = 'the signature of another file'; file = $Older; for = $Version },
    @{ about = 'an old file that says it is new'; file = $Newer; for = '0.0.2' })) {
  Sign $case.file $case.for $wrong
  node $tools offer $offered $Version $Newer $wrong
  Press 'Look for updates'
  Wait-For "Sky-Dev $Version is ready."
  Wait-For 'It has two lines.'
  Press 'Update and restart'
  Wait-For 'The signature of the update is wrong'
  if ((Get-Version) -ne '0.0.1') { throw "It has installed $($case.about)" }
  "Refused: $($case.about)"
}

# --- The right one is installed, and the app comes back with its settings.
$right = Join-Path $Folder 'right.sig'
Sign $Newer $Version $right
node $tools offer $offered $Version $Newer $right
Press 'Look for updates'
Wait-For "Sky-Dev $Version is ready."
Press 'Update and restart'
Wait-Until "Sky-Dev is $Version" { (Get-Version) -eq $Version } 120
Wait-Until 'It has opened again' { Get-Process sky-dev -ErrorAction SilentlyContinue }
Open-Settings
Wait-For $Version
Press 'Name & voice'
if ((Get-Switch $setting).Current.ToggleState -ne 'Off') { throw 'The update has lost a setting' }
'The settings have stayed'

# --- If Windows does not start the installer, Sky-Dev is still there and says so.
$null = Start-Process $Older '/S' -Wait
$broken = Join-Path $Folder 'broken-setup.exe'
[System.IO.File]::WriteAllBytes($broken, [byte[]](@(77, 90) + @(0) * 1000))
Sign $broken $Version $right
node $tools offer $offered $Version $broken $right
Open-Settings
Press 'About'
Press 'Look for updates'
Wait-For "Sky-Dev $Version is ready."
Press 'Update and restart'
# Windows explains by itself what is wrong with it, and waits for an answer.
$mine = [System.Windows.Automation.PropertyCondition]::new($tree::ProcessIdProperty, (Get-Process sky-dev).Id)
Wait-Until 'Windows has not started the installer' {
  $others = $tree::RootElement.FindAll('Children', $mine) | Where-Object { $_.Current.ClassName -eq '#32770' }
  foreach ($other in $others) {
    "Windows says: $($other.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition).Current.Name -join ' | ')" | Out-Host
    $other.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern).Close()
  }
  (Read-Window) -match 'Windows did not start the installer'
}
if ((Get-Version) -ne '0.0.1') { throw 'It has installed something broken' }
Stop-Process $server
Remove-App
