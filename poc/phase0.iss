; Isolated POC only. Compile manually with ISCC; never install automatically.
[Setup]
AppId=CareerTrackerPhase0
AppName=Career Tracker Phase 0
AppVersion=0.0.1
DefaultDirName={localappdata}\CareerTrackerPhase0
DefaultGroupName=Career Tracker Phase 0
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\poc-installer
OutputBaseFilename=CareerTrackerPhase0-Setup
UninstallDisplayName=Career Tracker Phase 0

[Files]
Source: "..\target\release\career-tracker-poc.exe"; DestDir: "{app}"; DestName: "career-tracker.exe"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Career Tracker Phase 0"; Filename: "{app}\career-tracker.exe"; AppUserModelID: "CareerTracker.Phase0"
