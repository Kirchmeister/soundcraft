[Setup]
AppId=SoundCraftMidiTest021
AppName=SoundCraft MIDI Test
AppVersion=0.21.0
DefaultDirName={localappdata}\Programs\SoundCraftMidiTest
PrivilegesRequired=lowest
UsePreviousAppDir=no
DisableDirPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=dist
OutputBaseFilename=SoundCraft-MIDI-Setup
UninstallDisplayIcon={app}\soundcraft.exe
Compression=lzma2
[Files]
Source: "target\release\soundcraft.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\soundcraft-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
[Icons]
Name: "{userprograms}\SoundCraft MIDI Test"; Filename: "{app}\soundcraft.exe"
