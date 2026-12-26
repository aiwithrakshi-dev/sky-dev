# Records the voices of Windows calling Sky-Dev, for crates/wake/tests/real.rs.
#
#   record-names.ps1 FOLDER
param([Parameter(Mandatory)] [string] $Folder)
$ErrorActionPreference = 'Stop'

New-Item $Folder -ItemType Directory -Force | Out-Null
$folder = (Resolve-Path $Folder).Path
# What is said, what is listened for, and whether that is in it.
$sentences = @(
  @('Hey Jarvis.', 'Hey Jarvis', 'yes'),
  @('Hey Jarvis, open the calculator.', 'Hey Jarvis', 'yes'),
  @('Open Jarvis.', 'open Jarvis', 'yes'),
  @('Nexus, what time is it?', 'Nexus', 'yes'),
  @('Hey Lakshmi, please play some music.', 'Hey Lakshmi', 'yes'),
  @('Hey there, how are you today?', 'Hey Jarvis', 'no'),
  @('The service was slow, and everybody was nervous about the harvest.', 'Hey Jarvis', 'no'),
  @('Please save this text, and then send it to the next person.', 'Nexus', 'no')
)
$voice = New-Object -ComObject SAPI.SpVoice
$list = foreach ($who in $voice.GetVoices()) {
  $voice.Voice = $who
  $name = $who.GetDescription().Split(' ')[1]
  foreach ($number in 0..($sentences.Count - 1)) {
    $text, $word, $there = $sentences[$number]
    $wav = "$name-$number.wav"
    $file = New-Object -ComObject SAPI.SpFileStream
    # One channel of 16 bits at 16 kHz
    $file.Format.Type = 18
    # Creates the file
    $file.Open("$folder/$wav", 3)
    $voice.AudioOutputStream = $file
    $voice.Speak($text) | Out-Null
    $file.Close()
    "$wav`t$word`t$there"
  }
}
[IO.File]::WriteAllLines("$folder/list.tsv", $list)
"$($list.Count) recordings"
