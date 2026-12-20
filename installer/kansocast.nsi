SetCompressor /SOLID lzma
SetCompressorDictSize 32

!define PRODUCT_NAME "KansoCast"
!define PRODUCT_VERSION "2.3.0"
!define PRODUCT_PUBLISHER "KansoCast Open-Source"
!define PRODUCT_EXE "kansocast.exe"

Name "${PRODUCT_NAME} v${PRODUCT_VERSION}"
OutFile "..\dist\KansoCast-v${PRODUCT_VERSION}-win64-setup.exe"
InstallDir "$PROGRAMFILES64\KansoCast"
RequestExecutionLevel admin
ShowInstDetails show

Section "KansoCast Core" SEC01
  SetOutPath "$INSTDIR"
  File "..\dist\KansoCast-v${PRODUCT_VERSION}-win64\${PRODUCT_EXE}"
  File "..\dist\KansoCast-v${PRODUCT_VERSION}-win64\README.md"
  File "..\dist\KansoCast-v${PRODUCT_VERSION}-win64\CHANGELOG.md"
  File "..\dist\KansoCast-v${PRODUCT_VERSION}-win64\LICENSE"
  File "..\dist\KansoCast-v${PRODUCT_VERSION}-win64\SECURITY.md"
  File "..\dist\KansoCast-v${PRODUCT_VERSION}-win64\CODE_SIGNING_POLICY.md"
  File "..\dist\KansoCast-v${PRODUCT_VERSION}-win64\THIRD_PARTY_NOTICES.md"
  File "..\dist\KansoCast-v${PRODUCT_VERSION}-win64\PLUGIN_SDK.md"

  SetOutPath "$INSTDIR\runtime"
  File /r "..\dist\KansoCast-v${PRODUCT_VERSION}-win64\runtime\*.*"

  SetOutPath "$INSTDIR\plugins"
  File /r "..\dist\KansoCast-v${PRODUCT_VERSION}-win64\plugins\*.*"

  SetOutPath "$INSTDIR\templates"
  File /r "..\dist\KansoCast-v${PRODUCT_VERSION}-win64\templates\*.*"

  CreateDirectory "$SMPROGRAMS\KansoCast"
  CreateShortCut "$SMPROGRAMS\KansoCast\KansoCast.lnk" "$INSTDIR\${PRODUCT_EXE}"
  CreateShortCut "$SMPROGRAMS\KansoCast\KansoCast (Safe Mode).lnk" "$INSTDIR\${PRODUCT_EXE}" "--safe-mode"
  CreateShortCut "$SMPROGRAMS\KansoCast\Uninstall.lnk" "$INSTDIR\uninstall.exe"
  CreateShortCut "$DESKTOP\KansoCast.lnk" "$INSTDIR\${PRODUCT_EXE}"

  WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

Section "Uninstall"
  Delete "$DESKTOP\KansoCast.lnk"
  RMDir /r "$SMPROGRAMS\KansoCast"
  RMDir /r "$INSTDIR\runtime"
  RMDir /r "$INSTDIR\plugins"
  RMDir /r "$INSTDIR\templates"
  Delete "$INSTDIR\${PRODUCT_EXE}"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\SECURITY.md"
  Delete "$INSTDIR\CODE_SIGNING_POLICY.md"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\PLUGIN_SDK.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
