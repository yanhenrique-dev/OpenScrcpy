Unicode True
!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef SOURCE_DIR
  !define SOURCE_DIR "."
!endif
!ifndef OUTFILE
  !define OUTFILE "OpenScrcpy-setup.exe"
!endif

Name "OpenScrcpy ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\OpenScrcpy"
InstallDirRegKey HKCU "Software\OpenScrcpy" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

Page directory
Page instfiles

Section "OpenScrcpy" SecMain
  SetOutPath "$INSTDIR"
  File "${SOURCE_DIR}\openscrcpy.exe"
  File "${SOURCE_DIR}\OpenScrcpy.ico"
  File "${SOURCE_DIR}\README.md"
  File "${SOURCE_DIR}\LICENSE"
  File "${SOURCE_DIR}\THIRD_PARTY_NOTICES.md"
  CreateShortcut "$SMPROGRAMS\OpenScrcpy.lnk" "$INSTDIR\openscrcpy.exe" "" "$INSTDIR\OpenScrcpy.ico"
  CreateShortcut "$DESKTOP\OpenScrcpy.lnk" "$INSTDIR\openscrcpy.exe" "" "$INSTDIR\OpenScrcpy.ico"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenScrcpy" "DisplayName" "OpenScrcpy"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenScrcpy" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenScrcpy" "Publisher" "yanhenrique-dev"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenScrcpy" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenScrcpy" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegStr HKCU "Software\OpenScrcpy" "InstallDir" "$INSTDIR"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\openscrcpy.exe"
  Delete "$INSTDIR\OpenScrcpy.ico"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\OpenScrcpy.lnk"
  Delete "$DESKTOP\OpenScrcpy.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenScrcpy"
  DeleteRegKey HKCU "Software\OpenScrcpy"
SectionEnd
