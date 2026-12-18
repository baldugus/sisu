; Instalador do SISU para Windows (NSIS 3).
;
; Gere o executável e depois o instalador, a partir da raiz do repositório:
;   cargo build --release -p sisu-app
;   makensis -DVERSION=0.2.0 -DBINARY=..\..\..\target\release\sisu.exe build\windows\installer\sisu.nsi
; O instalador sai em target\release\sisu-<versão>-amd64-installer.exe.
;
; Diferente da versão Go/Wails, não há WebView2 para instalar: o app em Rust
; desenha a própria interface.

Unicode true
SetCompressor /SOLID lzma

!ifndef VERSION
  !define VERSION "0.2.0"
!endif
!ifndef BINARY
  !define BINARY "..\..\..\target\release\sisu.exe"
!endif
!ifndef OUTDIR
  !define OUTDIR "..\..\..\target\release"
!endif

!define PRODUCT_NAME "SISU"
!define PRODUCT_EXECUTABLE "sisu.exe"
!define COMPANY_NAME "sisu"
; Mesma pasta e chave de desinstalação do app antigo (Go/Wails): este
; instalador o substitui. O app novo abre sisu2.db, não o banco antigo, então
; só instale depois que o processo seletivo atual terminar (veja o README).
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${COMPANY_NAME}${PRODUCT_NAME}"

!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "FileFunc.nsh"

VIProductVersion "${VERSION}.0"
VIFileVersion "${VERSION}.0"
VIAddVersionKey "CompanyName" "${COMPANY_NAME}"
VIAddVersionKey "FileDescription" "Instalador do ${PRODUCT_NAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductName" "${PRODUCT_NAME}"
VIAddVersionKey "LegalCopyright" "${COMPANY_NAME}"

Name "${PRODUCT_NAME}"
OutFile "${OUTDIR}\sisu-${VERSION}-amd64-installer.exe"
InstallDir "$PROGRAMFILES64\${COMPANY_NAME}\${PRODUCT_NAME}"
RequestExecutionLevel admin
ShowInstDetails show

!define MUI_ICON "..\icon.ico"
!define MUI_UNICON "..\icon.ico"
!define MUI_FINISHPAGE_NOAUTOCLOSE
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${PRODUCT_EXECUTABLE}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "PortugueseBR"

Function .onInit
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_OK "O SISU precisa do Windows 10 ou mais recente."
    Quit
  ${EndIf}
  ${IfNot} ${IsNativeAMD64}
    MessageBox MB_OK "Este instalador é para Windows de 64 bits (x64)."
    Quit
  ${EndIf}
  SetRegView 64
FunctionEnd

Section
  SetShellVarContext all
  SetOutPath $INSTDIR
  File "/oname=${PRODUCT_EXECUTABLE}" "${BINARY}"

  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}.lnk" "$INSTDIR\${PRODUCT_EXECUTABLE}"
  CreateShortcut "$DESKTOP\${PRODUCT_NAME}.lnk" "$INSTDIR\${PRODUCT_EXECUTABLE}"

  WriteUninstaller "$INSTDIR\uninstall.exe"
  SetRegView 64
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "${COMPANY_NAME}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${PRODUCT_NAME}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${PRODUCT_EXECUTABLE}"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegStr HKLM "${UNINST_KEY}" "QuietUninstallString" "$\"$INSTDIR\uninstall.exe$\" /S"
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKLM "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

; O banco de dados fica na pasta de configuração do usuário e não é apagado.
Section "uninstall"
  SetShellVarContext all
  Delete "$INSTDIR\${PRODUCT_EXECUTABLE}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  RMDir "$PROGRAMFILES64\${COMPANY_NAME}"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}.lnk"
  Delete "$DESKTOP\${PRODUCT_NAME}.lnk"
  SetRegView 64
  DeleteRegKey HKLM "${UNINST_KEY}"
SectionEnd
