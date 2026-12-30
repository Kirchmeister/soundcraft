[Setup]
AppId=SoundCraftMidiTestCli
AppName=SoundCraft MIDI Test CLI
AppVersion=0.21.0
DefaultDirName={localappdata}\Programs\SoundCraftMidiTest
UsePreviousAppDir=no
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=dist
OutputBaseFilename=SoundCraft-MIDI-CLI-Setup
Uninstallable=no
Compression=lzma2
[Files]
Source: "target\release\soundcraft-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if (CompareText(ExpandConstant('{app}'), ExpandConstant('{localappdata}\Programs\SoundCraftMidiTest')) <> 0) or
     not FileExists(ExpandConstant('{app}\soundcraft.exe')) then
    Result := 'SoundCraft MIDI Test not found in the expected folder. Install the full MIDI Test package first.';
end;
