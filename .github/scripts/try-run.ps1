$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type -Namespace Win32 -Name W -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string kind, string title);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint x, uint y, uint data, UIntPtr extra);
[StructLayout(LayoutKind.Sequential)] public struct R { public int Left, Top, Right, Bottom; }
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out R area);
'@
New-Item pictures -ItemType Directory -Force | Out-Null
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
"Display $screen, usable $([System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea)"
$script:count = 0
function Shot($name) {
  $image = [System.Drawing.Bitmap]::new($screen.Width, $screen.Height)
  [System.Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $image.Size)
  $script:count++
  $image.Save("$PWD/pictures/$('{0:d2}' -f $script:count)-$name.png")
}
function State($moment) {
  "--- $moment"
  foreach ($title in 'Sky-Dev', 'Ask Sky-Dev', 'Sky-Dev Settings', 'Sky-Dev Overlay') {
    $handle = [Win32.W]::FindWindowW([NullString]::Value, $title)
    if ($handle -eq [IntPtr]::Zero) { "$title : none"; continue }
    $r = [Win32.W+R]::new(); $null = [Win32.W]::GetWindowRect($handle, [ref]$r)
    $names = @()
    if ([Win32.W]::IsWindowVisible($handle) -and $title -ne 'Sky-Dev Settings') {
      $names = [System.Windows.Automation.AutomationElement]::FromHandle($handle).FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }
    }
    "$title : visible $([Win32.W]::IsWindowVisible($handle)), $($r.Left),$($r.Top) $($r.Right - $r.Left)x$($r.Bottom - $r.Top): $($names -join ' | ')"
  }
}
function Tap {
  foreach ($key in 0x11, 0x20) { [Win32.W]::keybd_event($key, 0, 0, [UIntPtr]::Zero) }
  Start-Sleep -Milliseconds 100
  foreach ($key in 0x20, 0x11) { [Win32.W]::keybd_event($key, 0, 2, [UIntPtr]::Zero) }
}
$exe = 'target\debug\sky-dev.exe'
$app = Start-Process $exe -PassThru
Start-Sleep 20
State 'The first start, with nothing set up'
Shot 'first-start'
$app.Kill(); $app.WaitForExit()
node .github/scripts/try-settings.mjs
$server = Start-Process node '.github/scripts/try-server.mjs' -PassThru -NoNewWindow
Set-Content said.txt ''
$app = Start-Process $exe -PassThru
foreach ($n in 1..40) { Start-Sleep -Milliseconds 250; $h = [Win32.W]::FindWindowW([NullString]::Value, 'Sky-Dev'); if ($h -ne [IntPtr]::Zero -and [Win32.W]::IsWindowVisible($h)) { break } }
foreach ($n in 1..8) { Shot "appears"; Start-Sleep -Milliseconds 60 }
Start-Sleep 6
State 'Started, set up'
Shot 'awake'
$front = [Win32.W]::GetForegroundWindow()
Tap
Start-Sleep 2
State 'Tapped the talk shortcut'
Shot 'line'
[System.Windows.Forms.SendKeys]::SendWait('What is the capital of India?')
Start-Sleep -Milliseconds 300
Shot 'typed'
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep -Milliseconds 500
State 'Sent a question'
Shot 'thinks'
Start-Sleep 3
State 'Three seconds later'
Shot 'answer'
Tap
Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait('Write a note about lunch{ENTER}')
foreach ($n in 1..24) { Start-Sleep -Milliseconds 200; Shot 'task' }
State 'The task'
Start-Sleep 10
State 'Ten seconds later'
Shot 'asks'
Start-Sleep 25
State 'After the question has run out'
Shot 'over'
Start-Sleep 45
State 'Quiet for a while'
Shot 'asleep'
# a click on the agent
$handle = [Win32.W]::FindWindowW([NullString]::Value, 'Sky-Dev')
$r = [Win32.W+R]::new(); $null = [Win32.W]::GetWindowRect($handle, [ref]$r)
[System.Windows.Forms.Cursor]::Position = [System.Drawing.Point]::new(($r.Left + $r.Right) / 2, ($r.Top + $r.Bottom) / 2)
Start-Sleep -Milliseconds 300
[Win32.W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Win32.W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
Start-Sleep 2
State 'Clicked while it slept'
Shot 'clicked'
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process
"CPU of the app: $($app.CPU)"
Get-Content "$env:LOCALAPPDATA\com.aiwithrakshi.Sky-Dev\logs\*.log"
$app.Kill(); $server.Kill()
