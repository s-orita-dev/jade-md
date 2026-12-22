; GPUI 版のインストーラーとアンインストーラーに足す NSIS のスクリプト（electron-builder の nsis.include。tools/dist/common.ps1）。
;
; 動いている Jade の止め方（customCheckAppRunning）を、electron-builder 26.15.3 の _CHECK_APP_RUNNING
; （app-builder-lib\templates\nsis\include\allowOnlyOneInstallerInstance.nsh）と同じ流れで書き直す。直すのは、動いているかの見方の 1 か所だけ。
;   electron-builder は (Get-CimInstance ... | ? {...}).Count -gt 0 で見る。Windows PowerShell 5.1 では、当たったプロセスが 1 つだけだと
;   CimInstance の .Count が空になり、「動いていない」と判断する。Electron 版はいつも複数のプロセスで動くので当たるが、
;   GPUI 版は 1 つのプロセスなので、動いていても止めずに入れ替えてしまう（tools/dist/check.ps1 で見つけた）。
;   止めないと、古い版が動いたまま残り、--force-run で起こした新しい版は 2 つ目として終わる。
;   ここでは @(...) で包んで数える。
; アンインストーラーも、静かに動くとき（/S）は同じ見方で止める（uninstaller.nsh の un.checkAppRunning）。Electron 版に戻すときは、
; Electron 版のインストーラー（直していない見方）が GPUI 版のアンインストーラーを /S で呼ぶので、ここで動いている GPUI 版を止める。

;
; インストーラーの画面の文は、electron-builder が入れる全部の言語から、Windows の表示言語に合う物を NSIS が選ぶ（$LANGUAGE）。
; 説明の文（ショートカットの説明・登録の Comments・exe のプロパティ）だけは 1 つしか持てないので、英語（installer.json の descriptionEn）で
; 作り、表示言語が日本語（1041）のときは、ここで日本語（installer.json の description と同じ字。tools/installer-config.test.mjs が比べる）に書き直す。
!define JADE_DESCRIPTION_JA "Jade — ナレッジメモ"

!include "getProcessInfo.nsh"
Var pid

!macro JADE_FIND_PROCESS _FILE _RETURN
  ${if} $IsPowerShellAvailable == 0
    nsExec::Exec `"$PowerShellPath" -C "if (@(Get-CimInstance -ClassName Win32_Process | ? {$$_.Path -and $$_.Path.StartsWith('$INSTDIR', 'CurrentCultureIgnoreCase')}).Count -gt 0) { exit 0 } else { exit 1 }"`
    Pop ${_RETURN}
  ${else}
    nsExec::Exec `"$CmdPath" /C tasklist /FI "USERNAME eq %USERNAME%" /FI "IMAGENAME eq ${_FILE}" /FO CSV /NH | "$SYSDIR\findstr.exe" /B /I /C:"\"${_FILE}\""`
    Pop ${_RETURN}
  ${endIf}
!macroend

!macro customCheckAppRunning
  !insertmacro IS_POWERSHELL_AVAILABLE
  ${GetProcessInfo} 0 $pid $1 $2 $3 $4
  ${if} $3 != "${APP_EXECUTABLE_FILENAME}"
    ${if} ${isUpdated}
      Sleep 300
    ${endIf}
    !insertmacro JADE_FIND_PROCESS "${APP_EXECUTABLE_FILENAME}" $R0
    ${if} $R0 == 0
      ${if} ${isUpdated}
        Sleep 1000
        Goto doStopProcess
      ${endIf}
      MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "$(appRunning)" /SD IDOK IDOK doStopProcess
      Quit
      doStopProcess:
      DetailPrint "$(appClosing)"
      !insertmacro KILL_PROCESS "${APP_EXECUTABLE_FILENAME}" 0
      Sleep 300
      StrCpy $R1 0
      loop:
        IntOp $R1 $R1 + 1
        !insertmacro JADE_FIND_PROCESS "${APP_EXECUTABLE_FILENAME}" $R0
        ${if} $R0 == 0
          Sleep 1000
          !insertmacro KILL_PROCESS "${APP_EXECUTABLE_FILENAME}" 1
          !insertmacro JADE_FIND_PROCESS "${APP_EXECUTABLE_FILENAME}" $R0
          ${if} $R0 == 0
            DetailPrint `Waiting for "${PRODUCT_NAME}" to close.`
            Sleep 2000
          ${else}
            Goto not_running
          ${endIf}
        ${else}
          Goto not_running
        ${endIf}
        ${if} $R1 > 1
          MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(appCannotBeClosed)" /SD IDCANCEL IDRETRY loop
          Quit
        ${else}
          Goto loop
        ${endIf}
      not_running:
    ${endIf}
  ${endIf}
!macroend

; インストーラーとアンインストーラーの exe のプロパティの、日本語の版（英語の版は electron-builder が書く）
!macro customHeader
  !define /date JADE_YEAR "%Y"
  VIAddVersionKey /LANG=1041 "ProductName" "${PRODUCT_NAME}"
  VIAddVersionKey /LANG=1041 "ProductVersion" "${VERSION}"
  VIAddVersionKey /LANG=1041 "LegalCopyright" "Copyright © ${JADE_YEAR} ${COMPANY_NAME}"
  VIAddVersionKey /LANG=1041 "FileDescription" "${JADE_DESCRIPTION_JA}"
  VIAddVersionKey /LANG=1041 "FileVersion" "${VERSION}"
  VIAddVersionKey /LANG=1041 "CompanyName" "${COMPANY_NAME}"
!macroend

; ショートカットを作った後に呼ばれる（installSection.nsh）。作り直すのは、今のインストールで作ったときだけ
; （$keepShortcuts が "true" の入れ替えでは、利用者のショートカットに触らない。installer.nsh の addStartMenuLink と同じ条件）
!macro JADE_DESCRIBE_LINK _LINK
  ${if} ${FileExists} "${_LINK}"
    CreateShortCut "${_LINK}" "$appExe" "" "$appExe" 0 "" "" "${JADE_DESCRIPTION_JA}"
    ClearErrors
    WinShell::SetLnkAUMI "${_LINK}" "${APP_ID}"
  ${endIf}
!macroend

!macro customInstall
  ${if} $LANGUAGE == 1041
    WriteRegStr SHELL_CONTEXT "${UNINSTALL_REGISTRY_KEY}" "Comments" "${JADE_DESCRIPTION_JA}"
    ${if} $keepShortcuts == "false"
      !insertmacro JADE_DESCRIBE_LINK "$newStartMenuLink"
      ${ifNot} ${isNoDesktopShortcut}
        !insertmacro JADE_DESCRIBE_LINK "$newDesktopLink"
      ${endIf}
    ${endIf}
  ${endIf}
!macroend
