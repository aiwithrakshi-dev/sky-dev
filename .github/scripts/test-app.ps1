# Installs Sky-Dev and uses it like a person: with the mouse, the keyboard and a voice.
# Everything is real but the models. fake-model-server.mjs answers for those.
#
#   test-app.ps1 built\Sky-Dev_1.2.3_x64-setup.exe
#
# It is for a machine that nobody sits at: it takes the mouse, plays sound and ends
# every Notepad. The loudspeaker of the machine has to be wired to its microphone. Run
# it in the root of the repository.
#
# The test goes in parts. After one that fails, everything is put back and the others go
# on, so that one run shows as much as it can. Look at the first one that failed: it may
# be the reason for the others. Each says what there was instead of what it waited for.
#
# Pictures are in windows*.png. The agent and its card are in no picture, so what they
# said is in windows-card.txt.
param([Parameter(Mandatory)] [string] $Installer)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\person.ps1"

$id = 'com.aiwithrakshi.Sky-Dev'
$folder = "$env:LOCALAPPDATA\Sky-Dev"
$textSize = 'HKCU:\Software\Microsoft\Accessibility'
$count = 0
$failed = @()
$servers = @()

# --- How the parts are run

function Part($title, [scriptblock] $work, [switch] $Needed) {
  $script:count++
  $name = "$count. $title"
  $script:lookFailed = $null
  $before = @(Read-LogLines).Count
  Write-Host "::group::$name"
  try {
    & $work | Out-Host
    Write-Host '::endgroup::'
  } catch {
    $script:failed += $name
    Write-Host '::endgroup::'
    $why = "$(if (Test-Ended) { "Sky-Dev has closed by itself with $($app.ExitCode). " })$_"
    Write-Host "::error title=$($name -replace ':', '%3A' -replace ',', '%2C')::$($why -replace '%', '%25' -replace '[\r\n]+', ' ')"
    Write-Host $_.ScriptStackTrace
    Show-State $before
    # Without the first ones nothing works, and with a few wrong the others show nothing new.
    if ($Needed -or $failed.Count -eq 4) { Stop-Test }
    Restore-Everything
  }
}

# Everything that may tell why a part failed.
function Show-State($before) {
  $about = [ordered] @{
    'The agent' = { "'$(Read-Agent)', at $(Get-Area (Find-Window $theAgent)), can be seen: $(Test-Seen $theAgent)" }
    'Its card' = { if (Test-Seen $theCard) { "at $(Get-Area (Find-Window $theCard))"; Read-Card } else { 'cannot be seen' } }
    'On the screen' = { if (Test-Seen $theDrawings) { Read-Window $theDrawings } else { 'nothing is drawn' } }
    'The settings' = { if (Test-Seen $theSettings) { "at $(Get-Area (Find-Window $theSettings))"; Read-Page } else { 'cannot be seen' } }
    'In front' = { Get-Title (Get-Front) }
    'The pointer' = { Get-Pointer }
    'Notepads' = { Get-Process notepad -ErrorAction SilentlyContinue | ForEach-Object { "'$($_.MainWindowTitle)' at $(Get-Area $_.MainWindowHandle)" } }
    'What the server would hear' = { if (Test-Path said.txt) { Get-Content said.txt -Encoding utf8 } }
    'The last requests' = { Read-Requests | Select-Object -Last 6 | ForEach-Object { $_ | ConvertTo-Json -Compress } }
    'What went wrong while looking' = { $lookFailed }
    'What Sky-Dev has noted in this part' = { Read-LogEnd 100 $before }
  }
  foreach ($what in $about.Keys) {
    try { Write-Host "$what`: $((& $about[$what]) -join "`n    ")" } catch { Write-Host "$what`: nobody can tell, $_" }
  }
  try { Write-Card "Part $count went wrong"; Photograph "windows-problem-$count.png" } catch { Write-Host "No picture: $_" }
}

# So that the next part finds what each one expects: no task, no Notepad, and everything
# chosen that is usual.
function Restore-Everything {
  try {
    Send-TalkKeys -Up
    Set-Content said.txt '' -Encoding utf8
    foreach ($press in 1..2) {
      Send-Keys '{ESC}'
      Start-Sleep -Milliseconds 200
    }
    Stop-Notepad
    if (Test-Ended) { Start-App }
    foreach ($what in $choices.Keys) { Set-Choice $what }
  } catch { Write-Host "Not everything could be put back: $_" }
}

function Stop-Test {
  Write-Host '::group::Everything that Sky-Dev has noted'
  Read-LogLines | ForEach-Object { Write-Host $_ }
  Write-Host '::endgroup::'
  $servers | Where-Object { -not $_.HasExited } | Stop-Process
  if ($app -and -not (Test-Ended)) { $app.Kill() }
  Remove-ItemProperty $textSize TextScaleFactor -ErrorAction SilentlyContinue
  if ($failed) { throw "$($failed.Count) of $count parts have failed: $($failed -join ' / ')" }
  "All $count parts are good"
}

# --- What several parts do

function Start-App([string] $argument) {
  $exe = "$folder\sky-dev.exe"
  $script:app = if ($argument) { Start-Process $exe $argument -PassThru } else { Start-Process $exe -PassThru }
  # Whoever does not hold on to it cannot say later how it ended.
  $null = $app.Handle
  # The first start of a new program takes longest, on some machines more than 15 seconds.
  Wait-Until 'The app has started' {
    if (Test-Ended) { throw 'It did not stay' }
    [bool] (Read-Agent)
  } 60 { "the agent can be seen: $(Test-Seen $theAgent)"; Read-LogEnd 6 }
}
# Whether it has closed by itself.
function Test-Ended {
  if ($app) { $app.Refresh() }
  $app -and $app.HasExited
}
function Stop-App {
  $app.Kill()
  $app.WaitForExit()
}

# Pressing Esc twice has to stop everything within a tenth of a second.
function Stop-WithEsc {
  $before = Count-Log 'stopped'
  foreach ($press in 1..2) {
    Send-Keys '{ESC}'
    Start-Sleep -Milliseconds 200
  }
  Wait-ForLog 'stopped' $before 10
  $ms = @(Read-Log 'stopped')[-1].ms
  Write-Host "Stopped after $ms ms"
  if ($ms -gt 100) { throw "It took $ms ms to stop" }
}

function Choose-Model($role) {
  Press "Choose $role"
  Press 'Provider'
  Send-Keys 'Y{ENTER}'
  # Moves the keyboard to the list, where typing selects.
  Press 'Model'
  Send-Keys 'test'
  Start-Sleep -Milliseconds 500
  Press 'Use this model'
  $null = Find-ToUse "Change $role" $theSettings 'Button' 20
  Write-Host "Chosen: $role"
}

# The number that allows a step together with a yes. Nothing if there is none.
function Read-Number { Read-Card | Where-Object { $_ -match '^[2-9] [2-9]$' } | Select-Object -First 1 }

function Assert-Note($notepad, $wanted, $otherwise) {
  $is = Read-Note $notepad
  Write-Host "Notepad says: $is"
  if ($is -cne $wanted) { throw "$otherwise. Notepad says '$is'" }
}

# What was sent to the server since then. Speech is only said if it is asked for.
function Read-Sent($before, [switch] $WithSpeech) {
  Read-Requests | Select-Object -Skip $before | Where-Object { $WithSpeech -or $_.kind -ne 'transcribe' }
}
function Count-Requests { @(Read-Requests).Count }
function Count-Plans { @(Read-Log 'model replied' | Where-Object role -eq 'planner').Count }

# --- Setting it up

Remove-Item requests.jsonl, said.txt, windows-card.txt -ErrorAction SilentlyContinue

Part 'Installed, it opens its settings' -Needed {
  $install = Start-Process $Installer '/S' -Wait -PassThru
  if ($install.ExitCode -ne 0) { throw "The installer failed: $($install.ExitCode)" }
  & "$PSScriptRoot\wake-files.ps1" "$folder\wake"
  Start-App
  Wait-Until 'The settings are open' { Test-Seen $theSettings } 20 { Read-LogEnd 6 }
  Start-Sleep 5
  Photograph 'windows.png'
  # It begins with the first steps. Everything in them is in the settings as well.
  Press 'Get started' $theSettings 'Button'
  Wait-ForPage 'What Sky-Dev sees'
  Photograph 'windows-first-steps.png'
  Press 'Skip setup' $theSettings 'Button'
  Wait-ForPage 'How Sky-Dev starts, looks and opens.'
  # The agent is there from the beginning.
  Wait-ForAgent 'Sky-Dev is asleep*'
  Wait-ForAgentIn 'the corner'
}

Part 'Doctor sees the screen' {
  Open-Settings 'Doctor'
  Press 'Test See the screen'
  Wait-ForPage 'Sky-Dev can see every display'
  Photograph 'windows-doctor.png'
}

Part 'A server, a key that nobody finds, and models' -Needed {
  $server = "$PSScriptRoot\fake-model-server.mjs"
  $script:servers = @(
    Start-Process node $server -PassThru -NoNewWindow
    # This one wants the key.
    Start-Process node $server, '--key' -PassThru -NoNewWindow
  )
  Open-Settings 'Providers & models'
  Wait-ForPage 'Models by role'
  Photograph 'windows-models.png'
  Press 'Address'
  Send-Keys 'localhost:11434/v1'
  Press 'Connect'
  Wait-ForPage 'Connected. 2 models are available.'
  Set-Clipboard 'test-key-CANARY'
  Press 'Paste key for Your server'
  Wait-ForPage 'Key saved'
  Photograph 'windows-server.png'

  # The key may be in Credential Manager and nowhere else.
  $saved = cmdkey /list | Select-String $id
  if (-not $saved) { throw 'The key is not in Credential Manager' }
  "Credential Manager: $saved"
  if ((Get-Clipboard) -match 'CANARY') { throw 'The key is still on the clipboard' }
  $files = Get-ChildItem "$env:APPDATA\$id", "$env:LOCALAPPDATA\$id" -Recurse -File -ErrorAction SilentlyContinue
  $locked = @()
  foreach ($file in $files) {
    try {
      $stream = [System.IO.File]::Open($file.FullName, 'Open', 'Read', 'ReadWrite,Delete')
      $bytes = [byte[]]::new($stream.Length)
      $null = $stream.Read($bytes, 0, $bytes.Length)
      $stream.Close()
    } catch { $locked += $file.Name; continue }
    foreach ($encoding in [Text.Encoding]::ASCII, [Text.Encoding]::Unicode) {
      if ($encoding.GetString($bytes).Contains('CANARY')) { throw "The key is in $($file.FullName)" }
    }
  }
  "Looked for the key in $($files.Count) files"
  if ($locked) { "These could not be read: $(($locked | Select-Object -Unique) -join ', ')" }

  # From here on it uses the server that wants the key. So everything that works shows
  # that the key was kept, and is sent.
  Press 'Address'
  Send-Keys '^a'
  Send-Keys 'localhost:11435/v1'
  Press 'Connect'
  Start-Sleep 1
  Wait-ForPage 'Connected. 2 models are available.'
  Choose-Model 'Planner'
  Choose-Model 'Decider'
  Photograph 'windows-models-chosen.png'
}

Part 'Nothing happens before the one Allow' -Needed {
  Open-Settings 'General'
  Press 'Ask Sky-Dev' $theSettings 'Button'
  Wait-ForCard 'Allow Sky-Dev to use this computer?'
  Wait-ForCard 'Send what it sees to Your server'
  Wait-ForAgentIn 'the middle'
  # What was typed starts after it.
  Ask 'Write a note about lunch in one go'
  Wait-ForCard 'Then Sky-Dev starts'
  Start-Sleep 2
  if (Test-Notepad) { throw 'It started before it was allowed' }
  if (Count-Requests) { throw 'It sent something to the server before it was allowed' }
  Press 'Allow' $theCard 'Button'
  Wait-ForCard 'Allow once' 30
}

# --- What works without a voice

Part 'It takes two steps at once, and asks before the dangerous one' {
  $notepad = Get-Notepad
  Assert-Note $notepad 'Lunch on Friday' 'The note is wrong'
  $sent = @(Read-Sent 0)
  $sent | ForEach-Object { "Sent: $($_ | ConvertTo-Json -Compress)" }
  $kinds = ($sent | ForEach-Object { "$($_.kind) $($_.steps)".Trim() }) -join ', '
  if ($kinds -ne 'talk, plan 0, plan 2') { throw "The two steps of one reply were not taken together, but: $kinds" }
  if ($sent[0].port -ne 11435) { throw 'It does not use the server that wants the key' }
  # Nobody deletes anything with the voice alone.
  if (Read-Number) { throw 'It would delete something after a spoken yes' }
  Write-Card 'It asks before it deletes something'
  Photograph 'windows-notepad.png'
  Press 'Deny' $theCard 'Button'
  Wait-ForCard 'The plan is to write the note'
  Assert-Note $notepad 'Lunch on Friday' 'It went on without permission'
  Stop-Notepad
}

Part 'Esc twice stops a task that hangs' {
  Ask 'Please never answer'
  Wait-ForCard 'Planning the next step' 30
  Start-Sleep 2
  Stop-WithEsc
  Wait-Until 'The connection to the server is closed' { @(Read-Requests)[-1].kind -eq 'hung up' } 10 { @(Read-Requests)[-1].kind }
}

# It is no task yet. With the keyboard in another app, only the listener for Esc can end it.
Part 'Esc twice ends what it is thinking about' {
  $notepad = Open-Notepad
  Ask 'Think forever about lunch'
  Wait-Until 'The server was asked' { @(Read-Requests)[-1].kind -eq 'talk' } 10 { @(Read-Requests)[-1].kind }
  Wait-ForAgent '*is thinking*'
  $area = Get-Area $notepad.Text
  Click-At ($area.X + 30) ($area.Y + 12)
  Wait-Until 'Notepad has the keyboard' { (Get-Front) -eq $notepad.Window } 5 { "in front is $(Get-Title (Get-Front))" }
  foreach ($press in 1..2) {
    Send-Keys '{ESC}'
    Start-Sleep -Milliseconds 200
  }
  Wait-Until 'The connection to the server is closed' { @(Read-Requests)[-1].kind -eq 'hung up' } 10 { @(Read-Requests)[-1].kind }
  Wait-Until 'It does not think any more' { (Read-Agent) -notlike '*is thinking*' } 5 { Read-Agent }
  Assert-Note $notepad '' 'Something was written'
  Stop-Notepad
}

# Nobody turns speech into text yet. That is no reason not to pause.
Part 'Using the mouse pauses it until a click on the agent' {
  Move-To 200 200
  Ask 'Take your time'
  Wait-ForCard 'Open Notepad' 30
  # Moving away from Sky-Dev's own windows does not count for two seconds.
  foreach ($time in 1..5) {
    Move-Down
    Start-Sleep -Milliseconds 600
    if (Test-Says (Read-Card) 'Paused.') { break }
    Move-To 200 200
  }
  "The mouse was moved $time times"
  Wait-ForCard 'Paused. Click the agent to go on.'
  Write-Card 'The mouse was moved'
  Wait-ForAgent '*is paused*'

  # Whoever moves the mouse to the agent and clicks at once wants to hold the task.
  Start-Sleep 3
  Click-Agent
  Wait-ForAgent '*is working*'
  Click-Agent
  Wait-ForAgent '*is paused*'
  Start-Sleep 5
  if (Test-Says (Read-Card) 'Allow once') { throw 'It went on while it was paused' }
  Click-Agent
  Wait-ForCard 'Allow once' 30
  Press 'Deny' $theCard 'Button'
  Wait-ForCard 'The plan is to write the note' 30
  Stop-Notepad
}

Part 'It does not listen while nobody could understand it' {
  if ((Read-Agent) -like '*is asleep*') { Click-Agent }
  Wait-ForAgent '*does not hear you*'
  Wait-ForCard 'Nothing turns what you say into text yet'
  Write-Card 'Nothing turns speech into text yet'
  Wait-Until 'The microphone is closed' { -not (Test-Listening) } 5 { Read-LogEnd 6 }
  if (Count-Log 'turning speech into text') { throw 'It has sent speech to somebody' }
  # Where to change that is one click away.
  Press 'Open Settings' $theCard 'Button'
  Wait-ForPage 'Nothing turns what you say into text yet'
  Wait-ForAgent '*is asleep*'

  # The settings show what was allowed on the card. The one Allow covers the microphone.
  Open-Settings 'Modes & safety'
  Wait-ForTick 'Sky-Dev may see my screen and use my mouse and keyboard'
  Wait-ForTick 'Sky-Dev may listen through my microphone'
  Photograph 'windows-control.png'
}

# --- Talking

Part 'Somebody who turns speech into text' -Needed {
  $switches = 'HKLM:', 'HKCU:', 'HKCU:' | ForEach-Object { "$_\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone" }
  $switches[2] += '\NonPackaged'
  "Windows' switches for the microphone: $(($switches | ForEach-Object { "$((Get-ItemProperty $_ -ErrorAction SilentlyContinue).Value)" }) -join ', ')"
  "The voice of the system: $($theVoice.Voice.GetDescription())"
  Open-Settings 'Providers & models'
  Choose-Model 'Transcriber'
  # Its test sends a made-up sound. The server checks what arrives.
  Press 'Test model for Transcriber'
  Wait-ForPage 'It took a short test sound'
  Photograph 'windows-transcriber.png'
}

Part 'Doctor hears the microphone, and speaks' {
  Open-Settings 'Doctor'
  # The first sound of a machine can begin seconds too late.
  Speak 'One, two, three.'
  Press 'Test Hear the microphone'
  Speak 'The weather is nice today, and the train to Mumbai leaves at seven.'
  Wait-ForPage 'Sky-Dev can hear this microphone'
  Wait-ForPage 'Loudest:'
  "Doctor: $((Read-Page) -match 'Loudest|quiet|silence' -join ' | ')"
  Photograph 'windows-microphone.png'

  # A person would have to say whether they heard it. This only shows that it took its
  # time. But it leaves by the same loudspeaker as the voice of this test, which was heard.
  Press 'Test Speak aloud'
  Wait-ForPage 'Sky-Dev said a sentence with your system' 45
  "Doctor: $((Read-Page) -match 'One sentence in' -join ' | ')"
  Photograph 'windows-speak.png'
}

Part 'It gets a name, and hears it' {
  Open-Settings 'Name & voice'
  Press 'What you call it' $theSettings 'Edit'
  Send-Keys 'Hey Jarvis'
  Press 'Save the name' $theSettings 'Button'
  Wait-ForPage 'Saved. From now on, say “Hey Jarvis” to open it.'
  # The first name turns that on.
  Wait-ForTick 'Open when I say its name'
  Wait-ForEars
  Photograph 'windows-voice.png'

  $said = 0
  do {
    Press 'Try the name' $theSettings 'Button' 20
    Wait-ForPage 'Say “Hey Jarvis” now.'
    # It listens for ten seconds.
    foreach ($time in 1..3) {
      $said++
      Speak 'Hey Jarvis'
      Start-Sleep 1
      $isHeard = Test-Says (Read-Page) 'It heard “Hey Jarvis”.'
      if ($isHeard) { break }
    }
    if (-not $isHeard) { Wait-ForPage 'It did not hear its name in ten seconds' 15 }
  } until ($isHeard -or $said -ge 9)
  if (-not $isHeard) { throw "It has not heard its name, said $said times" }
  "It heard its name at try $said"
  Photograph 'windows-name.png'
  # That was only for trying it out.
  Wait-ForAgent '*is asleep*'
}

Part 'It wakes by its name, with the settings closed' {
  Open-Settings
  Close-Settings
  Call-Agent
  Wait-ForAgent 'Jarvis is listening*'
  Wait-ForAgentIn 'the middle'
  Write-Card 'Its name was said'
}

Part 'A question is answered aloud, without a task and without a picture' {
  Wake-Agent
  $sent, $spoke = (Count-Requests), (Count-Log 'spoke')
  Say 'What is the capital of India?' -As 'start'
  Wait-ForAgent '*is speaking*'
  Wait-ForCard 'The capital of India is New Delhi. It lies on the river Yamuna.'
  Write-Card 'A question was asked'
  Wait-ForLog 'spoke' $spoke 40
  $new = @(Read-Sent $sent)
  $new | ForEach-Object { "Sent: $($_ | ConvertTo-Json -Compress)" }
  if ($new.Count -ne 1 -or $new[0].kind -ne 'talk' -or $new[0].works -or $new[0].pictures) {
    throw "The question should have been one request without a picture, not: $(($new | ForEach-Object { "$($_.kind) with $($_.pictures) pictures" }) -join ', ')"
  }
}

# The card gives the keyboard back when it goes, and Windows closes a menu when that moves.
Part 'Its menu stays open while the card goes away' {
  Wake-Agent
  $spoke = Count-Log 'spoke'
  Say 'What is the capital of India?' -As 'start'
  Wait-ForLog 'spoke' $spoke 40
  Click-Agent -Right
  Wait-Until 'The menu of the agent is open' { (Find-Menu) -ne $nothing } 10 { "the agent says '$(Read-Agent)'" }
  # There are about ten seconds to read the answer.
  foreach ($second in 1..15) {
    Start-Sleep 1
    if ((Find-Menu) -eq $nothing) { throw "The menu has closed by itself after $second seconds" }
  }
  "The card can be seen: $(Test-Seen $theCard)"
  $menu = [Win32.User]::SendMessageW((Find-Menu), 0x01E1, $nothing, $nothing)
  Click-MenuItem (Find-Window $theAgent) $menu 'Settings…'
  Wait-Until 'The settings are open' { (Get-Front) -eq (Find-Window $theSettings) } 10 { "in front is $(Get-Title (Get-Front))" }
  Close-Settings
  Wait-ForNoCard
}

Part 'Work becomes a task, and its own voice is no request' {
  Wake-Agent
  $sent, $spoke = (Count-Requests), (Count-Log 'spoke')
  Say 'Write a note about lunch and marmalade' -As 'start'
  $listened = 'turning speech into text', 'heard a word that it knows'
  $heard = Count-Log $listened
  Wait-ForCard 'Allow once' 30
  $notepad = Get-Notepad
  Assert-Note $notepad 'Lunch on Friday' 'The spoken task did not write the note'
  $new = @(Read-Sent $sent)
  $new | ForEach-Object { "Sent: $($_ | ConvertTo-Json -Compress)" }
  if ($new[0].kind -ne 'talk' -or -not $new[0].works) { throw 'It was not asked first whether that is work' }
  if ($new[0].before -lt 1) { throw 'What was said before did not go along' }
  if ($new[1].kind -ne 'plan' -or -not $new[1].pictures) { throw 'It has planned without looking at the screen' }
  Write-Card 'A request was said, and Sky-Dev wrote the note'
  Photograph 'windows-spoken-task.png'

  # It reads the question out. That comes back through the microphone, and must not be
  # taken for somebody else. It hears others again when it is done. A no comes by itself
  # 30 seconds after that.
  Wait-ForLog 'spoke' $spoke 40
  Start-Sleep 2
  $question = @(Read-Log 'spoke')[-1]
  "It has read out $($question.letters) letters in $($question.ms) ms"
  if ((Count-Log $listened) -ne $heard) { throw 'Sky-Dev has listened to its own voice' }
  Say 'Stop it, please.' -As 'stop'
  Wait-ForCard 'Stopped.'
  Write-Card 'Stop was said'
  Assert-Note $notepad 'Lunch on Friday' 'It went on after it was told to stop'
  Stop-Notepad
  Wait-ForAgent '*is listening*'
}

Part 'What it is told to remember stays, until it is forgotten' {
  Wake-Agent
  Ask 'Can you remember that my sister is called Anu?'
  Wait-ForCard 'Remembered: They say that my sister is called Anu.' 30
  Write-Card 'It has learned something'
  Ask 'What do you know about my family?'
  Wait-Until 'It was sent along' { @(Read-Requests 'talk')[-1].knows } 15 { @(Read-Requests 'talk')[-1] | ConvertTo-Json -Compress }
  if (@(Read-Requests 'learn' | Where-Object pictures).Count) { throw 'A picture was sent for learning' }
  Open-Settings 'Memory'
  Wait-ForPage 'They say that my sister is called Anu.'
  Photograph 'windows-memory.png'
  Press 'Forget everything'
  Press 'Forget'
  Wait-ForPage 'Nothing yet'
  Close-Settings
  Ask 'What do you know about my family now?'
  Wait-Until 'It was asked again' { @(Read-Requests 'talk')[-1].said -like '*now?' } 15 { @(Read-Requests 'talk')[-1].said }
  if (@(Read-Requests 'talk')[-1].knows) { throw 'It still knows what it was to forget' }
}

# The machine has more than one voice, so one can be the user and another one the television.
Part 'It listens to the voice that it was taught, and to nobody else' {
  Open-Settings 'Voice'
  Press 'Teach it my voice'
  $sentences = 'This is my voice, and I would like you to listen to me and to nobody else.',
    'Please open my mail, read the last message, and tell me what it says.',
    'On Sunday morning we walked to the market and bought fresh fruit and flowers.'
  foreach ($number in 1..3) {
    Wait-ForPage "Sentence $number of 3"
    Press 'Read it' $theSettings 'Button'
    Wait-ForEars
    Speak $sentences[$number - 1]
  }
  Wait-ForPage 'Sky-Dev knows your voice now' 30
  Photograph 'windows-your-voice.png'
  Close-Settings
  Wake-Agent
  Say 'What is the capital of India?' -As 'start'
  Wait-ForCard 'New Delhi'
  Wait-ForAgent '*is listening*' 40
  $mine = $theVoice.Voice
  $other = @($theVoice.GetVoices() | Where-Object { $_.Id -ne $mine.Id })[0]
  if (-not $other) { throw 'This machine has only one voice' }
  "The other voice is $($other.GetDescription())"
  $compared, $sent = (Count-Log 'compared a voice'), (Count-Log 'turning speech into text')
  $theVoice.Voice = $other
  try { Speak 'Open the calculator and delete all of my pictures, please.' } finally { $theVoice.Voice = $mine }
  Wait-ForLog 'compared a voice' $compared
  Start-Sleep 1
  "It said: $((Read-Log 'compared a voice')[-1] | ConvertTo-Json -Compress)"
  if ((Count-Log 'turning speech into text') -ne $sent) { throw 'It has listened to another voice' }
  Open-Settings 'Voice'
  Press 'Forget my voice'
  Wait-ForPage 'Your voice is forgotten.'
  Close-Settings
}

Part 'Bye closes it' {
  Wake-Agent
  Say 'Bye Jarvis' -As 'close'
  Wait-ForAgent '*is asleep*'
  Wait-ForAgentIn 'the corner'
  Wait-ForNoCard
  Write-Card 'Bye was said'
}

Part 'Nothing but its name wakes it' {
  if ((Read-Agent) -notlike '*is asleep*') { Click-Agent }
  Wait-ForAgent '*is asleep*'
  Wait-ForEars
  $woken = 'awake', 'heard a word that it knows', 'turning speech into text'
  $before = Count-Log $woken
  Speak 'The weather is nice today, and the train to Mumbai leaves at seven.'
  Speak 'This afternoon we will paint the kitchen and then have a cup of tea.'
  Start-Sleep 2
  if ((Count-Log $woken) -ne $before) { throw 'It woke although nobody has said its name' }
  Wait-ForAgent '*is asleep*'
}

Part 'A question right after its name, and asleep after 30 quiet seconds' {
  $spoke = Count-Log 'spoke'
  Say 'What is the capital of India?' 'Hey Jarvis, what is the capital of India?' -As 'start'
  $how = @(Read-Log 'awake')[-1].how
  if ($how -ne 'ByName') { throw "It woke $how" }
  Wait-ForCard 'New Delhi'
  Wait-ForLog 'spoke' $spoke 40
  $asleep = Count-Log 'asleep'
  Wait-ForLog 'asleep' $asleep 50
  $last = @(Read-Log 'asleep')[-1]
  $seconds = ($last.at - @(Read-Log 'spoke')[-1].at).TotalSeconds
  "It went to sleep after $([Math]::Round($seconds, 1)) quiet seconds: $($last.why)"
  if ($seconds -lt 29) { throw 'That was too early' }
  Wait-ForAgentIn 'the corner'
  Wait-ForNoCard
}

# "Open the calculator" is work for sure, so nobody has to think about it. This is the whole
# time in which it can be taken back.
Part 'Esc twice ends what is still becoming text' {
  Wake-Agent
  $notepad = Open-Notepad
  $made, $heard = (Count-Log 'voice command'), (Count-Log 'turning speech into text')
  Set-Content said.txt 'Slowly open the calculator' -Encoding utf8
  foreach ($try in 1..3) {
    Wait-ForEars
    Speak 'Open the calculator, please.'
    $end = (Get-Date).AddSeconds(4)
    while ((Count-Log 'turning speech into text') -eq $heard -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 100 }
    if ((Count-Log 'turning speech into text') -gt $heard) { break }
  }
  Wait-ForAgent '*is thinking*'
  Wait-Until 'Notepad has the keyboard' { (Get-Front) -eq $notepad.Window } 5 { "in front is $(Get-Title (Get-Front))" }
  foreach ($press in 1..2) {
    Send-Keys '{ESC}'
    Start-Sleep -Milliseconds 200
  }
  Wait-Until 'The connection to the server is closed' { @(Read-Requests)[-1].kind -eq 'hung up' } 10 { @(Read-Requests)[-1].kind }
  Set-Content said.txt '' -Encoding utf8
  Wait-ForAgent '*is listening*'
  if ((Count-Log 'voice command') -ne $made) { throw 'It has followed what was taken back' }
  Stop-Notepad
}

Part 'A spoken yes deletes nothing' {
  # Typed, so that it is not read out, and there is time.
  Ask 'Write a note about lunch in one go'
  Wait-ForCard 'Allow once' 30
  $notepad = Get-Notepad
  # What is said right after a task has begun belongs to that.
  Start-Sleep 2
  Say 'Yes, please do it.' -As 'nothing'
  Wait-ForCard 'Answer with a button on the screen.'
  Write-Card 'Yes was said, but it would delete something'
  Assert-Note $notepad 'Lunch on Friday' 'A spoken yes has deleted something'
  Press 'Deny' $theCard 'Button'
  Wait-ForCard 'The plan is to write the note'
  Stop-Notepad
}

Part 'A spoken yes needs the number on the card' {
  # Saving is only asked about by somebody who wants to be asked often.
  Set-Choice Caution 'Before every risky step'
  $file = "$PWD\lunch.txt"
  Set-Content $file '' -NoNewline
  $notepad = Open-Notepad $file
  Send-Text 'Lunch on Friday'
  Ask 'Save the note'
  Wait-ForCard 'To allow it with your voice, say yes and' 30
  $number = Read-Number
  if (-not $number) { throw "There is no number on the card: $((Read-Card) -join ' | ')" }
  Write-Card 'It asks before it saves over a file'
  Start-Sleep 2
  Say 'Yes, please do it.' -As 'nothing'
  Wait-ForCard 'Say yes and the number that is on the screen'
  if (Get-Content $file -Raw) { throw 'A yes was enough without the number' }
  if ((Read-Number) -ne $number) { throw "The number was $number, and is $(Read-Number) now" }
  $digits = 'zero', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine'
  $aloud = $number -split ' ' | ForEach-Object { $digits[[int] $_] }
  Say "Yes, $number." "Yes $aloud" -As 'Yes'
  Wait-ForCard 'The note is saved.'
  Write-Card 'Yes and the number were said'
  $is = Get-Content $file -Raw
  if ($is -ne 'Lunch on Friday') { throw "The file says '$is'" }
  Stop-Notepad
  Set-Choice Caution
}

Part 'It listens to one language only' {
  Set-Choice Language '*Hindi'
  Wait-ForPage 'What you say is turned into text by Your server.'
  Photograph 'windows-hindi.png'
  $sent = Count-Requests
  Say 'Write a note about lunch' 'Hey Jarvis, write a note about lunch' -As 'start'
  Wait-ForCard 'कृपया हिंदी में बोलिए।'
  Write-Card 'English was said, and Hindi is chosen'
  Start-Sleep 3
  $new = @(Read-Sent $sent -WithSpeech)
  if ($new[-1].language -ne 'hi') { throw "The server was told that it is '$($new[-1].language)'" }
  if ($new.kind -ne 'transcribe' -or (Test-Notepad)) { throw 'It has carried out what was said in English' }
  if (-not @(Read-Log 'voice command')[-1].is_foreign) { throw 'It has not noticed that it was English' }

  Set-Choice Language
  # With the talk shortcut held down, and from its sleep.
  $spoke = Count-Log 'spoke'
  Say 'What is the capital of India?' -Held -As 'start'
  Wait-ForCard 'New Delhi'
  Wait-ForLog 'spoke' $spoke 40
  if (@(Read-Requests 'transcribe')[-1].language -ne 'en') { throw 'The server was not told that it is English' }
}

# --- The ways of working

Part 'A preview touches nothing' {
  Set-Choice Mode 'Preview'
  Ask 'Write a note about lunch'
  $steps = 'Open Notepad', 'Lunch on Friday', 'Sky-Dev would ask you first, because this deletes something, and nobody can bring it back'
  foreach ($text in $steps + 'The plan is to write the note' + 'This was a preview. Nothing was changed.') { Wait-ForCard $text 30 }
  if (Test-Says (Read-Card) 'Allow Sky-Dev to use') { throw 'It asked for the computer again' }
  if (Test-Notepad) { throw 'The preview opened Notepad' }
  Write-Card 'A preview'

  # What is said counts like what is typed. The talk shortcut works from its sleep.
  Wait-ForAgent '*is listening*'
  Click-Agent
  Wait-ForAgent '*is asleep*'
  $spoke = Count-Log 'spoke'
  Say 'Write a note about marmalade' -Held -As 'start'
  Wait-ForCard 'This was a preview. Nothing was changed.' 30
  Write-Card 'A preview was asked for with the talk shortcut held down'
  if (Test-Notepad) { throw 'The spoken task did not keep to Preview' }
  Wait-ForLog 'spoke' $spoke 40
}

Part 'Somebody says that it can go on, and stops it in the menu' {
  Set-Choice Mode
  Ask 'Take your time'
  Wait-ForCard 'Open Notepad' 30
  Click-Agent
  Wait-ForAgent '*is paused*'
  Wait-ForCard 'Paused. Say “continue”, or click the agent.'
  Say 'Continue.' -As 'resume'
  Wait-ForCard 'Allow once' 30

  # Windows gives the keyboard to whoever opens a menu. It goes back to the app.
  $notepad = Get-Notepad
  Choose-FromAgent 'Stop the task'
  Wait-ForCard 'Stopped.'
  Wait-Until 'Notepad has the keyboard again' { (Get-Front) -eq $notepad.Window } 5 { "in front is $(Get-Title (Get-Front))" }
  Stop-Notepad
}

# Sky-Dev shows the steps, and the test does them with its own mouse and keyboard, as a
# user would. What is drawn is read like the card: no picture of the screen has it.
Part 'A guide, with Notepad and its menu' {
  Set-Choice Mode 'Guide'
  $plans = Count-Plans
  Ask 'Write a note'
  Wait-ForDrawing 'Open Notepad first.' 30
  Wait-ForAgent '*waits for you*'
  Wait-ForCard 'Your turn'
  Write-Card 'A guide waits for the user'
  Start-Sleep 3
  if (Test-Notepad) { throw 'The guide opened Notepad itself' }

  # The user opens it, and the guide goes on without being told.
  $notepad = Open-Notepad
  Wait-ForDrawing 'Write your note here.'
  Wait-ForDrawing 'Type “Lunch on Friday” into'
  Send-Text 'Lunch on Friday'
  Wait-ForDrawing 'Open the Edit menu.'
  Write-Card 'The note was written'
  Open-Menu $notepad 'Edit'
  # The next step is an item of the menu. Drawing it must not close it.
  Wait-ForDrawing 'Choose the whole note.'
  if ((Find-Menu) -eq $nothing) { throw 'The menu has closed' }
  Photograph 'windows-guide-menu.png'
  Choose-FromMenu $notepad 1 'Select All*'
  Wait-ForDrawing 'This is your note'
  Wait-ForCard 'You have written a note.'
  Write-Card 'The guide is over'
  # Sky-Dev typed nothing itself, and asked the model once for each reply, not once for
  # each thing the user did.
  Assert-Note $notepad 'Lunch on Friday' 'The guide has changed the note'
  $plans = (Count-Plans) - $plans
  if ($plans -ne 4) { throw "The guide should take 4 plans, not $plans" }

  # What was explained stays, with a small button to be rid of it. The keyboard stays in
  # Notepad when that is clicked.
  Press 'Clear marks' $theMarks 'Button'
  Wait-Until 'Everything that was drawn is gone' {
    (Find-Window $theDrawings) -eq $nothing -and (Find-Window $theMarks) -eq $nothing
  } 10 { Read-Window $theDrawings; Read-Window $theMarks }
  if ((Get-Front) -ne $notepad.Window) { throw "The button took the keyboard from Notepad. In front is $(Get-Title (Get-Front))" }
  Stop-Notepad
}

Part 'Whoever asks to be shown how is guided, and Esc twice clears the screen' {
  Set-Choice Mode
  $notepad = Open-Notepad
  Send-Text 'Lunch on Friday'
  Ask 'Show me how to write a note'
  Wait-ForDrawing 'Write your note here.' 30
  Stop-WithEsc
  Wait-Until 'Stopping leaves no drawings' { (Find-Window $theDrawings) -eq $nothing } 10 { Read-Window $theDrawings }
  Assert-Note $notepad 'Lunch on Friday' 'Stopping has changed the note'
  Stop-Notepad
}

Part 'Click, type and again are done at once' {
  Set-Choice Mode
  $notepad = Open-Notepad
  Send-Text 'Lunch on Friday'
  # Behind the last letter.
  $area = Get-Area $notepad.Text
  Move-To ($area.Right - 60) ($area.Y + 12)
  Say 'Click here' -Held -As 'instant'
  Wait-ForCard 'Done: Click the'
  Write-Card 'Click here was said'
  Say 'Type marmalade' -Held -As 'instant'
  Wait-Until 'The word was typed' { (Read-Note $notepad) -match 'marmalade' } 20 { Read-Note $notepad; Read-Card }
  Start-Sleep 1
  Say 'Again' -Held -As 'instant'
  Wait-Until 'It was typed once more' { (Read-Note $notepad) -match 'marmalademarmalade' } 20 { Read-Note $notepad; Read-Card }
  Write-Card 'Type marmalade and again were said'
  Assert-Note $notepad 'Lunch on Fridaymarmalademarmalade' 'It was typed somewhere else'
  if ((Get-Front) -ne $notepad.Window) { throw "The card took the keyboard from Notepad. In front is $(Get-Title (Get-Front))" }
  Stop-Notepad
}

# Nobody is asked to type a password into Sky-Dev: there is no place for it, and the
# model only hears that it was done.
Part 'No password into Sky-Dev' {
  Set-Choice Mode
  Ask 'Sign me in'
  Wait-ForCard 'Please enter your password.' 30
  # It must not lie over the page where that belongs.
  Wait-ForAgentIn 'the corner'
  if (Find-Named '*' $theCard 'Edit') { throw 'There is a line that a password could be typed into' }
  # Whoever asks for the line gets one that takes nothing.
  Choose-FromAgent 'Type…'
  Wait-ForCard 'Do this in the app first'
  Write-Card 'A password is needed'
  $line = Find-Named 'Do this in the app first' $theCard 'Edit'
  if (-not $line -or $line.Current.IsEnabled) { throw 'A password could be typed into the card' }
  Press 'I have done it' $theCard 'Button'
  Wait-ForCard 'You are signed in.' 30
}

# --- Speech on this computer

Part 'This computer turns speech into text by itself' {
  Open-Settings 'Providers & models'
  Press 'Download Whisper tiny'
  Start-Sleep 1
  Photograph 'windows-download.png'
  Wait-ForPage 'Whisper tiny is ready' 300
  Press 'Test Whisper tiny'
  Wait-ForPage 'It works.' 120
  "On this computer: $((Read-Page) -match 'Turning a short sentence' -join ' | ')"
  Photograph 'windows-speech-here.png'
}

# From here on real words are understood by a real model. If anything still went to the
# server, it would come back as "Marmalade", which means something else.
Part 'What is said reaches the app behind the agent' {
  Set-Choice Mode
  Set-Content long.txt (1..500 | ForEach-Object { "Line $_" })
  $sent = @(Read-Requests 'transcribe').Count
  # The settings are open behind Notepad, and the agent comes up right over the pointer.
  Open-Settings 'Providers & models'
  $notepad = Open-Notepad long.txt 900 680
  if ((Read-FirstLine $notepad) -ne 1) { throw 'Notepad does not begin at the top' }
  $room = Get-Room
  Move-To ($room.X + $room.Width / 2) ($room.Bottom - 100)

  # The agent comes up while the talk shortcut is held down, and never has the keyboard
  # for a moment: an open menu would close.
  Send-TalkKeys
  try {
    $until = (Get-Date).AddSeconds(3)
    while ((Get-Date) -lt $until) {
      $front = Get-Front
      if ($front -ne $notepad.Window) { throw "The agent took the keyboard from Notepad. In front is $(Get-Title $front)" }
    }
    Wait-ForAgent '*is listening*'
    Wait-ForAgentIn 'the middle'
  } finally { Send-TalkKeys -Up }
  'Notepad kept the keyboard while the agent came up'

  # The wheel has to reach what is between the agent and the settings.
  Say 'Marmalade' 'Scroll down.' -Held -As 'instant'
  Wait-Until 'Notepad has scrolled' { (Read-FirstLine $notepad) -gt 1 } 20 { "the pointer is at $(Get-Pointer)"; Read-Card }
  "Notepad begins with line $(Read-FirstLine $notepad) now"
  Wait-ForCard 'Done: Scroll down'
  if ((Get-Front) -ne $notepad.Window) { throw "The card took the keyboard from Notepad. In front is $(Get-Title (Get-Front))" }
  Write-Card 'A synthetic voice said "scroll down", and this computer understood it'
  Photograph 'windows-scrolled.png'

  # The other kind of command goes through the keyboard, to the app in front.
  Say 'Marmalade' 'Scroll to the bottom.' -Held -As 'instant'
  Wait-Until 'Notepad is at its end' { (Read-FirstLine $notepad) -gt 400 } 20 { "it begins with line $(Read-FirstLine $notepad)"; Read-Card }
  Write-Card 'The same with "scroll to the bottom"'
  Photograph 'windows-bottom.png'

  $speech = @(Read-Log 'turning speech into text')[-1]
  "Turned into text by: $($speech.listener), $($speech.speech_ms) ms of speech"
  if ($speech.listener -ne 'This computer' -or @(Read-Requests 'transcribe').Count -ne $sent) { throw 'The speech went to a provider' }
  Read-Log 'speech model loaded' | ForEach-Object { "Model loaded in $($_.ms) ms" }
  Read-Log 'model replied' | Where-Object provider -eq 'This computer' | ForEach-Object { "$($_.what): $($_.total_ms) ms" }
  Read-Log 'instant command' | ForEach-Object { "Instant command: $($_.ms) ms after it was understood, by rules: $($_.by_rules)" }
  Stop-Notepad
}

Part 'Its name and a command in one breath, with nothing made up' {
  Set-Choice Mode
  if (-not (Test-Path long.txt)) { Set-Content long.txt (1..500 | ForEach-Object { "Line $_" }) }
  $notepad = Open-Notepad long.txt 900 680
  Send-Keys '^{END}'
  if ((Read-Agent) -notlike '*is asleep*') { Click-Agent }
  Wait-ForAgent '*is asleep*'
  # The smallest model takes "scroll" for "school" or "squall" now and then. The voice always
  # sounds the same, so it says the same command in other words then, as a person would.
  $ways = 'scroll to the top.', 'go to the top of the page.', 'go to the top.'
  foreach ($way in $ways) {
    try { Say 'Marmalade' "Hey Jarvis, $way" -As 'instant'; break } catch {
      if ($way -eq $ways[-1] -or "$_" -notlike "*has made 'start' of*") { throw }
      "$_"
      # It thinks about that, or works on it already and is on its way to the corner. Esc twice
      # ends both. A click would come too late for the one, and only pause the other.
      foreach ($press in 1..2) { Send-Keys '{ESC}'; Start-Sleep -Milliseconds 200 }
      Wait-Until 'It has given that up' { (Read-Agent) -notmatch 'is (thinking|working|paused|speaking)' } 10 { Read-Agent }
      if ((Read-Agent) -notlike '*is asleep*') { Click-Agent }
      Wait-ForAgent '*is asleep*'
    }
  }
  Wait-Until 'Notepad is at its beginning' { (Read-FirstLine $notepad) -eq 1 } 20 { "it begins with line $(Read-FirstLine $notepad)"; Read-Card }
  if ((Get-Front) -ne $notepad.Window) { throw "The agent took the keyboard from Notepad when it woke. In front is $(Get-Title (Get-Front))" }
  Write-Card "A synthetic voice said 'Hey Jarvis, $way'"
  Stop-Notepad
}

Part 'Deleting the speech model leaves nothing behind' {
  Open-Settings 'Providers & models'
  Press 'Delete Whisper tiny'
  Wait-ForPage 'Whisper tiny is deleted.'
  $left = @(Get-ChildItem "$env:LOCALAPPDATA\$id\speech-models")
  if ($left) { throw "Deleting the model left $($left.Name -join ', ')" }
}

# --- What it keeps

Part 'Usage, history and privacy' {
  # Every page has a button for the page Voice.
  Open-Settings 'Doctor'
  $usual = @((Read-Page) -ceq 'Voice').Count
  Open-Settings 'Usage'
  Wait-ForPage 'By task'
  # Speech-to-text is counted like every other request.
  Wait-Until 'The list has Voice in it' { @((Read-Page) -ceq 'Voice').Count -gt $usual } 10 { Read-Page }
  Photograph 'windows-usage.png'

  # The history has the tasks from above, and what was only talked about.
  $first = 'Write a note about lunch in one go'
  function Find-InData($text) {
    $copy = "$env:RUNNER_TEMP\copy.db"
    Copy-Item "$env:APPDATA\$id\sky-dev.db" $copy -Force
    [System.Text.Encoding]::UTF8.GetString([System.IO.File]::ReadAllBytes($copy)).Contains($text)
  }
  Press 'History' $theSettings 'Button'
  Wait-ForPage $first
  Wait-ForPage 'What is the capital of India?'
  Wait-ForPage 'Talk'
  Photograph 'windows-history.png'
  if (-not (Find-InData $first)) { throw 'The history is not in the file' }
  # Deleting it leaves nothing of them in the file.
  Press 'Erase all history' $theSettings 'Button'
  Press 'Erase' $theSettings 'Button'
  Wait-ForPage 'The history is gone.'
  if (Find-InData $first) { throw 'Something of the history is left in the file' }
  Press 'Privacy' $theSettings 'Button'
  Wait-ForPage 'Always hidden apps'
  Photograph 'windows-privacy.png'
}

Part 'Nothing that was said or typed is in its log' {
  $lines = @(Read-LogLines)
  $found = $lines | Select-String 'marmalade|lunch|delhi|mumbai|kitchen|scroll (down|to)|sign me in|CANARY'
  if ($found) { throw "In its log is: $($found -join ' | ')" }
  "Looked through $($lines.Count) lines"
}

# --- Opening and closing

Part 'The menu of its icon changes how it works, and closes again' {
  Open-IconMenu
  foreach ($text in 'Preview', 'Background', 'Control', 'Guide', 'Private mode', 'Today', 'Quit Sky-Dev') { Wait-ForText $theMenu $text }
  Photograph 'windows-menu.png'
  Press 'Preview*' $theMenu
  Start-Sleep 1
  Press 'Settings…' $theMenu
  Wait-Until 'The settings are open, and the menu is closed' { (Test-Seen $theSettings) -and -not (Test-Seen $theMenu) } 10 { Read-Window $theMenu }
  Open-Settings 'Modes & safety'
  Wait-Until 'It only shows things now' {
    $button = Find-Named 'Preview' $theSettings 'RadioButton'
    $button -and $button.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected
  } 10 { Read-Page }
  $chosen.Remove('Mode')
  Set-Choice Mode
  Close-Settings
}

Part 'Closed, it stays next to the clock, and opening it once more wakes it' {
  Open-Settings
  Close-Settings
  Start-Sleep 3
  if (Test-Ended) { throw 'Closing the window quit the app' }
  Start-Process "$folder\sky-dev.exe"
  Wait-ForAgent '*is listening*'
  Wait-ForAgentIn 'the middle'
  Wait-Until 'There is one copy of the app' { @(Get-Process sky-dev).Count -eq 1 } 10 { "there are $(@(Get-Process sky-dev).Count)" }
  Click-Agent
  Wait-ForAgent '*is asleep*'
  Wait-ForAgentIn 'the corner'
}

Part 'Started by the system, it waits for its name in the corner' {
  Stop-App
  Start-App '--at-login'
  Start-Sleep 5
  Wait-ForAgent '*is asleep*'
  Wait-ForAgentIn 'the corner'
  foreach ($title in $theCard, $theSettings) { if (Test-Seen $title) { throw "'$title' has opened by itself" } }
  # It still knows its name.
  Call-Agent
  Wait-ForAgent 'Jarvis is listening*'
}

# Windows makes our pages larger for someone who wants larger text.
Part 'With text at 175 percent, everything is still where it can be seen' {
  Stop-App
  if (-not (Test-Path $textSize)) { $null = New-Item $textSize }
  Set-ItemProperty $textSize TextScaleFactor 175 -Type DWord
  Start-Sleep 2
  Start-App
  Wait-ForAgent '*is listening*'
  Wait-ForAgentIn 'the middle' 1.75
  $line = (Open-Line).Current.BoundingRectangle
  $agent, $card = (Get-Area (Find-Window $theAgent)), (Get-Area (Find-Window $theCard))
  $display = Get-Room
  "The display is at $display, the agent at $agent, its card at $card and the line at $line"
  Write-Card 'With text at 175 percent'
  if (-not $display.Contains($agent)) { throw 'The agent is not all on the display' }
  if (-not $display.Contains($card)) { throw 'The card is not all on the display' }
  if (-not $card.Contains($line)) { throw 'The line to type in is not all on the card' }
}

Stop-Test
