[Setup]
SetupIconFile=ut.ico
UninstallDisplayIcon={app}\urbanthat-native.exe
AppId=UrbanThatPreview
AppName=Urban That Preview
#ifndef UTVersion
#define UTVersion "0.14.8"
#endif
AppVersion={#UTVersion}
DefaultDirName={localappdata}\Programs\UrbanThat
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=UrbanThat-Setup
ArchitecturesAllowed=x64compatible
DisableProgramGroupPage=yes
[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
[Files]
Source: "..\target\release\urbanthat-native.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"
[Icons]
Name: "{userprograms}\Urban That Preview"; Filename: "{app}\urbanthat-native.exe"; WorkingDir: "{app}"
