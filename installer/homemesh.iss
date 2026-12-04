; Installer of the Windows client, built with Inno Setup 6. See README.md.

#define Version ReadIni(SourcePath + "..\Cargo.toml", "package", "version")

[Setup]
AppId={{B0D3B1B4-6C0E-4C0B-9C55-2E6A0F7D41C8}
AppName=HomeMesh
AppVersion={#Version}
AppPublisher=HomeMesh
DefaultDirName={autopf}\HomeMesh
; The client runs as administrator, so its files must stay in a protected directory.
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\target
OutputBaseFilename=HomeMesh-Setup
ShowLanguageDialog=no
WizardStyle=modern

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[Files]
Source: "..\target\release\client.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\third_party\wintun\wintun.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\third_party\wintun\LICENSE.txt"; DestDir: "{app}"; DestName: "wintun-license.txt"; Flags: ignoreversion

[Icons]
; The window stays open after the client exits, so that its last message can be read.
Name: "{autoprograms}\HomeMesh"; Filename: "{cmd}"; Parameters: "/d /c """"{app}\client.exe"" & pause"""; WorkingDir: "{app}"; IconFilename: "{app}\client.exe"; AfterInstall: RunAsAdministrator

[Code]
// Inno Setup has no option for this. The flag is bit 5 of byte 21 in the shortcut file.
procedure RunAsAdministrator;
var
  Stream: TFileStream;
  Buffer: String;
begin
  Stream := TFileStream.Create(ExpandConstant('{autoprograms}\HomeMesh.lnk'), fmOpenReadWrite);
  try
    Stream.Seek(21, soFromBeginning);
    SetLength(Buffer, 1);
    Stream.ReadBuffer(Buffer, 1);
    Buffer[1] := Chr(Ord(Buffer[1]) or $20);
    Stream.Seek(-1, soFromCurrent);
    Stream.WriteBuffer(Buffer, 1);
  finally
    Stream.Free;
  end;
end;
