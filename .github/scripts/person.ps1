# What a person does at a computer: looks, clicks, types and speaks. test-app.ps1
# uses Sky-Dev with it.
#
# The windows of Sky-Dev come and go, so they are found anew each time. Whatever
# waits here says in the end what there was instead. $app is the app that runs.

Add-Type -AssemblyName WindowsBase, System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type -Namespace Win32 -Name User -MemberDefinition @'
  [StructLayout(LayoutKind.Sequential)] public struct Area { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct Place { public int X, Y; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string kind, string title);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr window, uint which);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(Place place);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Area area);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr window, System.Text.StringBuilder text, int most);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr window, System.Text.StringBuilder text, int most);
  [DllImport("user32.dll", EntryPoint = "SendMessageW", CharSet = CharSet.Unicode)] public static extern IntPtr SendForText(IntPtr window, uint message, IntPtr most, System.Text.StringBuilder text);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr first, IntPtr second);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr first, IntPtr second);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern IntPtr GetMenu(IntPtr window);
  [DllImport("user32.dll")] public static extern IntPtr GetSubMenu(IntPtr menu, int index);
  [DllImport("user32.dll")] public static extern int GetMenuItemCount(IntPtr menu);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetMenuStringW(IntPtr menu, uint item, System.Text.StringBuilder text, int most, uint flags);
  [DllImport("user32.dll")] public static extern bool GetMenuItemRect(IntPtr window, IntPtr menu, uint item, out Area area);
'@

$nothing = [IntPtr]::Zero
$tree = [System.Windows.Automation.AutomationElement]
$anything = [System.Windows.Automation.Condition]::TrueCondition
$logs = "$env:LOCALAPPDATA\com.aiwithrakshi.Sky-Dev\logs"

# What the windows of Sky-Dev are called.
$theAgent = 'Sky-Dev'
$theCard = 'Ask Sky-Dev'
$theSettings = 'Sky-Dev Settings'
$theDrawings = 'Sky-Dev Overlay'
$theMarks = 'Sky-Dev Marks'
$theMenu = 'Sky-Dev Menu'

# --- Waiting

# $instead says what there is, for whoever reads why it failed. If $isSo finds a text, it
# is printed as well. Both blocks see the variables of the function that they are written
# in, but not one with a name from here.
function Wait-Until($claim, [scriptblock] $isSo, $limit, [scriptblock] $instead) {
  $end = (Get-Date).AddSeconds($limit)
  do {
    # Something on a page may be gone while it is looked at.
    $found = try { & $isSo } catch [System.Windows.Automation.ElementNotAvailableException] { $null }
    if ($found) {
      Write-Host $(if ($found -is [string]) { "$claim`: $found" } else { $claim })
      return
    }
    Start-Sleep -Milliseconds 300
  } while ((Get-Date) -lt $end)
  throw "Not within $limit seconds: $($claim.TrimEnd('.')). Instead: $((& $instead) -join ' | ')"
}

# --- Looking

# One of Sky-Dev's windows. Those of other programs may have the same title.
function Find-Window($title) {
  $found = $nothing
  do {
    $found = [Win32.User]::FindWindowExW($nothing, $found, [NullString]::Value, $title)
    $owner = [uint32]0
    $null = [Win32.User]::GetWindowThreadProcessId($found, [ref] $owner)
  } until ($found -eq $nothing -or $owner -eq $app.Id)
  $found
}

function Test-Seen($title) { [Win32.User]::IsWindowVisible((Find-Window $title)) }

function Get-Area([IntPtr] $window) {
  $area = [Win32.User+Area]::new()
  if (-not [Win32.User]::GetWindowRect($window, [ref] $area)) { return [System.Windows.Rect]::Empty }
  [System.Windows.Rect]::new($area.Left, $area.Top, $area.Right - $area.Left, $area.Bottom - $area.Top)
}

# What a window is, also one of another program.
function Get-Title([IntPtr] $window) {
  $title, $kind = [System.Text.StringBuilder]::new(200), [System.Text.StringBuilder]::new(200)
  $null = [Win32.User]::GetWindowTextW($window, $title, 200)
  $null = [Win32.User]::GetClassNameW($window, $kind, 200)
  "'$title' of the kind $kind"
}
function Get-Front { [Win32.User]::GetForegroundWindow() }

# What belongs to a window itself. The agent, the drawings and the button for the
# marks belong to the card, and so UI Automation has them inside of it. The same
# goes for tooltips.
function Get-Parts($title) {
  $window = Find-Window $title
  if (-not [Win32.User]::IsWindowVisible($window)) { return }
  foreach ($part in $tree::FromHandle($window).FindAll('Children', $anything)) {
    $own = [IntPtr] $part.Current.NativeWindowHandle
    if ($own -eq $nothing -or [Win32.User]::GetAncestor($own, 2) -eq $window) { $part }
  }
}

# Every text in a window. A page may change while it is read. Then the next look
# has to do, and what went wrong is told with everything else if a part fails.
function Read-Window($title) {
  try {
    Get-Parts $title | ForEach-Object { $_.FindAll('Subtree', $anything) } |
      ForEach-Object { $_.Current.Name } | Where-Object { $_ }
  } catch { $script:lookFailed = "$_" }
}
function Read-Card { Read-Window $theCard }
function Read-Page { Read-Window $theSettings }

# A sentence can be in several pieces, so they are put together.
function Test-Says($pieces, $text) { (($pieces -join ' ') -replace '\s+', ' ').Contains($text) }

function Wait-ForText($title, $text, $limit = 20) {
  Wait-Until "In '$title': $text" { Test-Says (Read-Window $title) $text } $limit {
    if (Test-Seen $title) { Read-Window $title } else { 'that window cannot be seen' }
    if ($title -ne $theAgent) { "the agent says: $(Read-Agent)" }
  }
}
function Wait-ForCard($text, $limit = 20) { Wait-ForText $theCard $text $limit }
function Wait-ForPage($text, $limit = 20) { Wait-ForText $theSettings $text $limit }
function Wait-ForDrawing($text, $limit = 20) { Wait-ForText $theDrawings $text $limit }
function Wait-ForNoCard { Wait-Until 'The card is gone' { -not (Test-Seen $theCard) } 20 { Read-Card } }

# Something in a window by its name, which may be a pattern, and its kind.
function Find-Named($name, $title, $kind) {
  try {
    foreach ($one in Get-Parts $title | ForEach-Object { $_.FindAll('Subtree', $anything) }) {
      $is = $one.Current
      # A tooltip has the same name as its button, and is somewhere else.
      if ($is.Name -clike $name -and $is.ControlType -ne [System.Windows.Automation.ControlType]::ToolTip -and
        (-not $kind -or $is.ControlType -eq [System.Windows.Automation.ControlType]::$kind)) { return $one }
    }
  } catch { $script:lookFailed = "$_" }
}

function Find-ToUse($name, $title, $kind, $limit = 10) {
  $end = (Get-Date).AddSeconds($limit)
  do {
    # The page describes itself only after something asks.
    $found = Find-Named $name $title $kind
    if ($found -and $found.Current.IsEnabled) { return $found }
    Start-Sleep -Milliseconds 300
  } while ((Get-Date) -lt $end)
  $what = if ($kind) { "The $kind '$name'" } else { "'$name'" }
  $why = if ($found) { 'cannot be used' } else { 'is not there' }
  throw "$what $why in '$title', only: $((Read-Window $title) -join ' | ')"
}

function Photograph($file) {
  $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = [System.Drawing.Bitmap]::new($screen.Width, $screen.Height)
  [System.Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $image.Size)
  $image.Save("$PWD\$file")
  $image.Dispose()
}

# The agent and its card keep themselves out of every picture of the screen, so that
# they are never in what Sky-Dev sends to a provider. A photograph would show what is
# behind them. What they say is written down instead.
function Write-Card($moment) {
  $card = @(Read-Card)
  $lines = @($moment, "  The agent: $(Read-Agent)")
  $lines += if ($card) { '  The card:'; $card | ForEach-Object { "    $_" } } else { '  There is no card.' }
  if (Test-Seen $theDrawings) {
    $lines += '  On the screen:'
    $lines += Read-Window $theDrawings | ForEach-Object { "    $_" }
  }
  Add-Content windows-card.txt ($lines + '') -Encoding utf8
}

# The part of the display that windows can use.
function Get-Room {
  $room = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  [System.Windows.Rect]::new($room.X, $room.Y, $room.Width, $room.Height)
}

# --- The mouse and the keyboard

function Get-Pointer { [System.Windows.Forms.Cursor]::Position }
function Move-To($x, $y) { [System.Windows.Forms.Cursor]::Position = [System.Drawing.Point]::new($x, $y) }

# As a hand moves the mouse, and not all at once.
function Move-Down {
  foreach ($step in 1..20) {
    [Win32.User]::mouse_event(1, 0, 10, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 20
  }
}

# A real click. Whatever lies over the place would get it instead.
function Click-At($x, $y, $title, [switch] $Right) {
  Move-To $x $y
  Start-Sleep -Milliseconds 200
  if ($title) {
    $place = [Win32.User+Place]::new()
    $place.X, $place.Y = [int] $x, [int] $y
    $there = [Win32.User]::GetAncestor([Win32.User]::WindowFromPoint($place), 2)
    if ($there -ne (Find-Window $title)) { throw "At $x, $y is $(Get-Title $there), and not '$title'" }
  }
  $down, $up = if ($Right) { 8, 16 } else { 2, 4 }
  [Win32.User]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 50
  [Win32.User]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero)
}

function Press($name, $title = $theSettings, $kind, $limit = 10) {
  $button = Find-ToUse $name $title $kind $limit
  # Buttons further down the page have to be scrolled to.
  $scroll = $null
  if ($button.TryGetCurrentPattern([System.Windows.Automation.ScrollItemPattern]::Pattern, [ref] $scroll)) {
    $scroll.ScrollIntoView()
    Start-Sleep -Milliseconds 500
  }
  $place = Get-Resting { $button.Current.BoundingRectangle }
  Click-At ($place.X + $place.Width / 2) ($place.Y + $place.Height / 2) $title
  Write-Host "Pressed: $name"
}

# Where something is, once it does not move any more: the agent flies, and the card grows
# and shrinks with what it says.
function Get-Resting([scriptblock] $place) {
  foreach ($look in 1..20) {
    $before = & $place
    Start-Sleep -Milliseconds 150
    if ((& $place) -eq $before) { break }
  }
  $before
}

function Send-Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys) }

function Send-Text($text) { Send-Keys ($text -replace '[+^%~(){}\[\]]', '{$0}') }

# Where an item of a classic menu is. Windows itself knows best.
function Click-MenuItem([IntPtr] $window, [IntPtr] $menu, $name) {
  $count = [Win32.User]::GetMenuItemCount($menu)
  $items = @(for ($index = 0; $index -lt $count; $index++) {
    $text = [System.Text.StringBuilder]::new(100)
    # By its place, and not by its number.
    $null = [Win32.User]::GetMenuStringW($menu, $index, $text, 100, 0x400)
    $text.ToString().Replace('&', '')
  })
  $index = 0
  while ($index -lt $count -and $items[$index] -notlike $name) { $index++ }
  if ($index -ge $count) { throw "The menu has no '$name', only: $($items -join ' | ')" }
  $area = [Win32.User+Area]::new()
  if (-not [Win32.User]::GetMenuItemRect($window, $menu, $index, [ref] $area)) { throw "'$name' has no place in the menu" }
  $x, $y = (($area.Left + $area.Right) / 2), (($area.Top + $area.Bottom) / 2)
  Write-Host "In the menu: $name, at $x, $y"
  Click-At $x $y
}

# The menu that is open, if there is one.
function Find-Menu {
  $menu = $nothing
  do {
    $menu = [Win32.User]::FindWindowExW($nothing, $menu, '#32768', [NullString]::Value)
  } until ($menu -eq $nothing -or [Win32.User]::IsWindowVisible($menu))
  $menu
}

# --- The agent

# The name of its one button says what it does, and what a click does then.
function Read-Agent {
  $button = Find-Named '*' $theAgent 'Button'
  try { if ($button) { $button.Current.Name } } catch { $script:lookFailed = "$_" }
}

function Wait-ForAgent($like, $limit = 20) {
  Wait-Until "The agent $like" {
    $says = Read-Agent
    if ($says -like $like) { $says }
  } $limit {
    "it says '$(Read-Agent)' and can be seen: $(Test-Seen $theAgent)"
    "the card says: $((Read-Card) -join ' | ')"
    Read-LogEnd 4
  }
}

# It sleeps and works in the corner, small, and talks from the middle, large. $unit is
# how large one unit of its page is, in pixels.
function Wait-ForAgentIn($seat, $unit = 1) {
  $room = Get-Room
  $isLarge = $seat -eq 'the middle'
  $side = $unit * $(if ($isLarge) { 168 } else { 72 })
  $edge = 16 * $unit
  $x = if ($isLarge) { $room.X + ($room.Width - $side) / 2 } else { $room.Right - $edge - $side }
  $wanted = [System.Windows.Rect]::new($x, $room.Bottom - $edge - $side, $side, $side)
  Wait-Until "The agent is in $seat, at $wanted" {
    $is = Get-Area (Find-Window $theAgent)
    $far = ($is.X - $wanted.X), ($is.Y - $wanted.Y), ($is.Width - $wanted.Width), ($is.Height - $wanted.Height)
    (Test-Seen $theAgent) -and -not ($far | Where-Object { [Math]::Abs($_) -gt 3 })
  } 10 { "it is at $(Get-Area (Find-Window $theAgent)) and can be seen: $(Test-Seen $theAgent)" }
}

$lastClick = Get-Date
function Click-Agent([switch] $Right) {
  # Two clicks right after each other are a double click, and the agent leaves out
  # the second one.
  $rest = 900 - ((Get-Date) - $script:lastClick).TotalMilliseconds
  if ($rest -gt 0) { Start-Sleep -Milliseconds $rest }
  $null = Get-Resting { Get-Area (Find-Window $theAgent) }
  $place = (Find-ToUse '*' $theAgent 'Button').Current.BoundingRectangle
  Click-At ($place.X + $place.Width / 2) ($place.Y + $place.Height / 2) $theAgent -Right:$Right
  $script:lastClick = Get-Date
}

# Something in the menu that a right click opens.
function Choose-FromAgent($item) {
  Click-Agent -Right
  Wait-Until 'The menu of the agent is open' { (Find-Menu) -ne $nothing } 10 { "no menu, and the agent says '$(Read-Agent)'" }
  # It still fades in.
  Start-Sleep -Milliseconds 300
  # MN_GETHMENU
  $menu = [Win32.User]::SendMessageW((Find-Menu), 0x01E1, $nothing, $nothing)
  Click-MenuItem (Find-Window $theAgent) $menu $item
}

# A right click on the icon next to the clock. Windows may hide the icon behind an arrow, so
# the click comes as Windows tells the app of it.
function Open-IconMenu {
  $icon = $nothing
  do {
    $icon = [Win32.User]::FindWindowExW($nothing, $icon, 'tray_icon_app', [NullString]::Value)
    $owner = [uint32]0
    $null = [Win32.User]::GetWindowThreadProcessId($icon, [ref] $owner)
  } until ($icon -eq $nothing -or $owner -eq $app.Id)
  if ($icon -eq $nothing) { throw 'It has no icon next to the clock' }
  foreach ($message in 0x0204, 0x0205) { $null = [Win32.User]::PostMessageW($icon, 6002, $nothing, [IntPtr] $message) }
  Wait-Until 'The menu of the icon is open' { Test-Seen $theMenu } 10 { "in front is $(Get-Title (Get-Front))" }
  Start-Sleep -Milliseconds 500
}

function Wake-Agent {
  if ((Read-Agent) -like '*is asleep*') { Click-Agent }
  Wait-ForAgent '*is listening*'
}

# --- The line to type in

function Send-TalkKeys([switch] $Up) {
  # Ctrl and Space go down, and come up in the other order.
  $keys = if ($Up) { 0x20, 0x11 } else { 0x11, 0x20 }
  foreach ($key in $keys) { [Win32.User]::keybd_event($key, 0, $(if ($Up) { 2 } else { 0 }), [UIntPtr]::Zero) }
}

# The talk shortcut opens the line if it is pressed for a moment only. On a slow machine
# the moment may get too long, so there is a second and a third one.
function Open-Line {
  foreach ($try in 1..3) {
    Send-TalkKeys
    [System.Threading.Thread]::Sleep(120)
    Send-TalkKeys -Up
    $end = (Get-Date).AddSeconds(4)
    $looks = 0
    while ((Get-Date) -lt $end) {
      $line = Find-Named 'What should Sky-Dev do?' $theCard 'Edit'
      if ($line -and (Get-Front) -eq (Find-Window $theCard)) {
        # If the page does not say that the line has the keyboard, a second is enough.
        # What is typed is looked at before it is sent.
        $looks++
        if ($line.Current.HasKeyboardFocus -or $looks -gt 5) { return $line }
      }
      Start-Sleep -Milliseconds 200
    }
  }
  $what = if ($line) { 'The line to type in has not got the keyboard' } else { 'There is no line to type in' }
  throw "$what. In front is $(Get-Title (Get-Front)). The agent says '$(Read-Agent)', and the card: $((Read-Card) -join ' | ')"
}

function Read-Line {
  try {
    $line = Find-Named '*' $theCard 'Edit'
    if ($line) { $line.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value }
  } catch { $script:lookFailed = "$_" }
}

# Types something for Sky-Dev, and sends it.
function Ask($text) {
  $null = Open-Line
  Send-Keys '^a'
  Send-Text $text
  Wait-Until "Typed: $text" { (Read-Line) -ceq $text } 5 { "the line has '$(Read-Line)'" }
  Send-Keys '{ENTER}'
}

# --- The settings

# Opening them puts the agent to sleep, so it does not lie over them.
function Open-Settings($page) {
  if ((Get-Front) -ne (Find-Window $theSettings) -or (Read-Agent) -notlike '*is asleep*') {
    Choose-FromAgent 'Settings…'
    Wait-Until 'The settings are open' { (Get-Front) -eq (Find-Window $theSettings) } 10 {
      "in front is $(Get-Title (Get-Front)), and the settings can be seen: $(Test-Seen $theSettings)"
    }
    Wait-ForAgent '*is asleep*'
    Wait-ForAgentIn 'the corner'
  }
  if ($page) { Press $page $theSettings 'Button' }
}

function Close-Settings {
  # WM_CLOSE, which is what the X in the corner sends.
  $null = [Win32.User]::PostMessageW((Find-Window $theSettings), 0x0010, $nothing, $nothing)
  Wait-Until 'The settings are closed' { -not (Test-Seen $theSettings) } 10 { 'they can still be seen' }
}

function Wait-ForTick($name, $state = 'On') {
  Wait-Until "$state`: $name" {
    $box = Find-Named $name $theSettings 'CheckBox'
    $box -and $box.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -eq $state
  } 10 { 'the page has:'; Read-Page }
}

# What the parts of a test may change, each with its page and what it is without that.
$choices = @{
  Mode = @{ Page = 'Modes & safety'; Usual = 'Control' }
  Caution = @{ Page = 'Modes & safety'; Usual = 'Before dangerous steps' }
  Language = @{ Page = 'Voice'; Usual = 'English' }
}
$chosen = @{}
foreach ($what in $choices.Keys) { $chosen[$what] = $choices[$what].Usual }
function Set-Choice($what, $name = $choices[$what].Usual) {
  if ($chosen[$what] -eq $name) { return }
  $chosen.Remove($what)
  Open-Settings $choices[$what].Page
  Press $name $theSettings 'RadioButton'
  Wait-Until "Chosen: $name" {
    $button = Find-Named $name $theSettings 'RadioButton'
    $button -and $button.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected
  } 10 { 'the page has:'; Read-Page }
  $chosen[$what] = $name
}

# --- Notepad

# Its window and the text in it. There has to be one Notepad only.
function Get-Notepad {
  foreach ($attempt in 1..40) {
    $all = @(Get-Process notepad -ErrorAction SilentlyContinue)
    if ($all.Count -eq 1 -and $all[0].MainWindowHandle -ne $nothing) {
      $window = $all[0].MainWindowHandle
      $text = [Win32.User]::FindWindowExW($window, $nothing, 'Edit', [NullString]::Value)
      if ($text -ne $nothing) { return [pscustomobject] @{ Window = $window; Text = $text } }
    }
    Start-Sleep -Milliseconds 500
  }
  throw "There are $($all.Count) Notepads and not one, or it has no text"
}

# At the top on the left. The agent and its card do not get there, and neither do the
# settings with their left edge, so a click there brings it to the front.
function Open-Notepad($file, $width = 620, $height = 340) {
  if ($file) { Start-Process notepad $file } else { Start-Process notepad }
  Start-Sleep 2
  $notepad = Get-Notepad
  # Without changing which window is in front of which.
  $null = [Win32.User]::SetWindowPos($notepad.Window, $nothing, 20, 20, $width, $height, 0x14)
  Start-Sleep -Milliseconds 300
  $area = Get-Area $notepad.Text
  Click-At ($area.X + 30) ($area.Y + 12)
  Wait-Until 'Notepad is in front' { (Get-Front) -eq $notepad.Window } 5 { Get-Title (Get-Front) }
  $notepad
}

function Read-Note($notepad) {
  $written = [System.Text.StringBuilder]::new(500)
  # WM_GETTEXT
  $null = [Win32.User]::SendForText($notepad.Text, 0x000D, [IntPtr] 500, $written)
  $written.ToString()
}
# EM_GETFIRSTVISIBLELINE, from 1
function Read-FirstLine($notepad) { [Win32.User]::SendMessageW($notepad.Text, 0x00CE, $nothing, $nothing).ToInt64() + 1 }

# Something in its menu bar, which opens a menu, and then something in that.
function Open-Menu($notepad, $name) { Click-MenuItem $notepad.Window ([Win32.User]::GetMenu($notepad.Window)) $name }
function Choose-FromMenu($notepad, $place, $name) {
  Click-MenuItem $notepad.Window ([Win32.User]::GetSubMenu([Win32.User]::GetMenu($notepad.Window), $place)) $name
}

function Stop-Notepad { Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process }
function Test-Notepad { [bool] (Get-Process notepad -ErrorAction SilentlyContinue) }

# --- What Sky-Dev and the server have noted

# Another program may be writing to the file.
function Read-Lines($file) {
  $stream = [System.IO.File]::Open($file, 'Open', 'Read', 'ReadWrite,Delete')
  try { [System.IO.StreamReader]::new($stream).ReadToEnd() -split "`r?`n" | Where-Object { $_ } } finally { $stream.Close() }
}
# The last line may not be whole yet.
function ConvertFrom-Lines { process { try { $_ | ConvertFrom-Json } catch { Write-Verbose "Not whole: $_" } } }

function Read-LogLines {
  Get-ChildItem "$logs\*.log" -ErrorAction SilentlyContinue | Sort-Object Name | ForEach-Object { Read-Lines $_.FullName }
}
function Read-Log([string[]] $messages) {
  $wanted = $messages | ForEach-Object { "`"message`":`"$_`"" }
  Read-LogLines | Where-Object { $line = $_; $wanted | Where-Object { $line.Contains($_) } } |
    ConvertFrom-Lines | ForEach-Object { $_.fields | Add-Member at ([datetime] $_.timestamp) -PassThru }
}
function Count-Log([string[]] $messages) { @(Read-Log $messages).Count }

# The last lines, without what is the same in all of them.
function Read-LogEnd($count, $after = 0) {
  Read-LogLines | Select-Object -Skip $after | Select-Object -Last $count | ConvertFrom-Lines | ForEach-Object {
    "$(([datetime] $_.timestamp).ToUniversalTime().ToString('HH:mm:ss.fff')) $($_.level) $($_.fields | ConvertTo-Json -Compress)"
  }
}

function Wait-ForLog($message, $before, $limit = 20) {
  Wait-Until "Sky-Dev notes: $message" { (Count-Log $message) -gt $before } $limit {
    "the agent says '$(Read-Agent)'"
    Read-LogEnd 6
  }
}

# Looking back at a task comes some time after it, so it is only told if it is asked for.
function Read-Requests([string[]] $kinds) {
  if (-not (Test-Path requests.jsonl)) { return }
  Read-Lines "$PWD\requests.jsonl" | ConvertFrom-Lines | Where-Object { if ($kinds) { $_.kind -in $kinds } else { $_.kind -ne 'learn' } }
}

# --- Speaking

# The voice of the system. The loudspeaker of the machine is wired to its microphone, so
# this is what Sky-Dev hears.
$theVoice = New-Object -ComObject SAPI.SpVoice
function Speak($words) {
  $null = $theVoice.Speak($words)
  # The last of it is still on its way.
  Start-Sleep -Milliseconds 300
}

# Whether the microphone is open. What was noted last about it says so.
function Test-Listening {
  $last = @(Read-Log 'started', 'listening', 'stopped listening')[-1]
  $last.message -eq 'listening'
}
function Wait-ForEars {
  Wait-Until 'The microphone is open' { Test-Listening } 30 { Read-LogEnd 6 }
  # It takes a moment until it can tell voices from other sound.
  Start-Sleep -Milliseconds 700
}

function Hold-TalkShortcut([scriptblock] $talk) {
  Send-TalkKeys
  try {
    Wait-ForAgent '*is listening*'
    & $talk
  } finally {
    Send-TalkKeys -Up
  }
}

# Says something, and waits until Sky-Dev has made something of it, which is $As. The
# server understands no speech, and says that it was $words, whatever it hears. Nobody is
# heard the first time every time, so it is said again if nothing arrives. "Stop" alone is
# so short from this voice that it could be a cough, so better say a little more.
function Say($words, $aloud = $words, $As, [switch] $Held, $tries = 3) {
  Set-Content said.txt $words -Encoding utf8
  foreach ($try in 1..$tries) {
    if (-not $Held) { Wait-ForEars }
    $heard = Count-Log 'turning speech into text'
    $made = Count-Log 'voice command', 'a question was answered aloud'
    if ($Held) { Hold-TalkShortcut { Speak $aloud } } else { Speak $aloud }
    $end = (Get-Date).AddSeconds(4)
    while ((Count-Log 'turning speech into text') -eq $heard -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 200 }
    if ((Count-Log 'turning speech into text') -eq $heard) { continue }
    Wait-Until "Said: $aloud" { (Count-Log 'voice command', 'a question was answered aloud') -gt $made } 30 { Read-LogEnd 6 }
    # Any other sound would mean the same otherwise.
    Set-Content said.txt '' -Encoding utf8
    $last = @(Read-Log 'voice command', 'a question was answered aloud')[-1]
    $action = if ($last.action) { $last.action } else { $last.button }
    $after = if ($last.since_speech_ms) { ", $($last.since_speech_ms) ms after it was said" }
    Write-Host "Heard at try $try. Sky-Dev made '$action' of it$after"
    if ($As -and $action -ne $As) {
      throw "Sky-Dev has made '$action' of '$aloud', and not '$As'. The card says: $((Read-Card) -join ' | ')"
    }
    return
  }
  throw "Sky-Dev has not heard '$aloud', said $tries times. The agent says '$(Read-Agent)'. $((Read-LogEnd 6) -join ' | ')"
}

# Says its name until it wakes. Prints how often that took.
function Call-Agent($name = 'Hey Jarvis', $tries = 5) {
  foreach ($try in 1..$tries) {
    Wait-ForEars
    $before = Count-Log 'awake'
    Speak $name
    $end = (Get-Date).AddSeconds(4)
    while ((Count-Log 'awake') -eq $before -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 200 }
    if ((Count-Log 'awake') -eq $before) { continue }
    $how = @(Read-Log 'awake')[-1].how
    Write-Host "It heard '$name' at try $try, and woke $how"
    if ($how -ne 'ByName') { throw "It did not wake by its name, but $how" }
    return
  }
  throw "It has not heard '$name', said $tries times. The agent says '$(Read-Agent)'. $((Read-LogEnd 6) -join ' | ')"
}
