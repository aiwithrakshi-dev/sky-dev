# Whether everything that hears Sky-Dev's name was installed, byte for byte as it is in
# the repository. The app refuses files that are not.
param([Parameter(Mandatory)] [string] $Folder)
$ErrorActionPreference = 'Stop'

$files = @(Get-ChildItem "$PSScriptRoot\..\..\crates\wake\model" -File | Where-Object Extension -ne '.md')
if (-not $files) { throw 'There are no files in crates\wake\model' }
foreach ($file in $files) {
  $installed = Join-Path $Folder $file.Name
  if (-not (Test-Path $installed)) {
    $there = (Get-ChildItem $Folder -ErrorAction SilentlyContinue).Name -join ', '
    throw "$($file.Name) is not in $Folder, only: $there"
  }
  if ((Get-FileHash $installed).Hash -ne (Get-FileHash $file.FullName).Hash) { throw "$installed is another file than the one in the repository" }
}
"$($files.Count) files that hear its name are in $Folder"
