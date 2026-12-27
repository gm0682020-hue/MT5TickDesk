; MT5TickDesk v3.0.0 — NSIS Smart Installer & Uninstaller Hooks
;
; Included by Tauri v2's installer.nsi template right after MUI2 / FileFunc / StrFunc.
; Provides:
;   1. Smart MetaTrader 5 Terminal Setup page (auto-discovers AppData 32-hex
;      terminals with origin.txt, Registry InstallLocation entries, and default
;      Program Files portable installs) + Manual Browse... folder picker,
;      with case-insensitive path deduplication.
;   2. Selectable Official Plugins Pack page (non-overwriting copy into
;      $APPDATA\CleanReplay\plugins\, supports 0-plugin barebones install;
;      passive upgrades leave plugin updates to the Ed25519-signed in-app updater).
;   3. Removes any legacy install_path.txt (MT5TickDesk.mq5 ignores it and uses
;      the deterministic %LOCALAPPDATA%\MT5TickDesk\cleanreplay.exe path).
;   4. Safe uninstall removing ONLY MT5TickDesk files & empty RPL_* dirs while
;      preserving broker accounts, existing EAs, and user sessions/profiles.

!include "nsDialogs.nsh"

Var cr_Mt5Dialog
Var cr_ChkAutoMt5
Var cr_TxtCustomMt5
Var cr_BtnBrowseMt5
Var cr_UseAutoMt5
Var cr_CustomMt5Path
Var cr_Mt5Summary
Var cr_SeenMt5Roots

Var cr_PluginsDialog
Var cr_ChkPack
Var cr_ChkPlg01
Var cr_ChkPlg02
Var cr_ChkPlg03
Var cr_ChkPlg04
Var cr_ChkPlg05
Var cr_ChkPlg06
Var cr_ChkPlg07
Var cr_ChkPlg08
Var cr_ChkPlg09
Var cr_ChkPlg10
Var cr_ChkPlg11
Var cr_ChkPlg12
Var cr_ChkPlg13
Var cr_ChkPlg14
Var cr_ChkPlg15

Var cr_SelPack
Var cr_SelPlg01
Var cr_SelPlg02
Var cr_SelPlg03
Var cr_SelPlg04
Var cr_SelPlg05
Var cr_SelPlg06
Var cr_SelPlg07
Var cr_SelPlg08
Var cr_SelPlg09
Var cr_SelPlg10
Var cr_SelPlg11
Var cr_SelPlg12
Var cr_SelPlg13
Var cr_SelPlg14
Var cr_SelPlg15

!macro CR_COPY_PLUGIN_IF_ABSENT PLUGIN_ID
  ; On clean install/reinstall ($UpdateMode != 1), copy selected official plugins ONLY if absent
  ; so existing plugins and user configs in %APPDATA%\CleanReplay\plugins\ are never overwritten.
  ; On passive upgrade ($UpdateMode == 1), skip copying here and leave plugin updates to the
  ; Ed25519-signed in-app updater so pinned/uninstalled plugins are respected.
  ${If} $UpdateMode != 1
  ${AndIf} ${FileExists} "$INSTDIR\official-plugins\${PLUGIN_ID}\manifest.json"
  ${AndIfNot} ${FileExists} "$APPDATA\CleanReplay\plugins\${PLUGIN_ID}\manifest.json"
    CreateDirectory "$APPDATA\CleanReplay\plugins\${PLUGIN_ID}"
    CopyFiles /SILENT "$INSTDIR\official-plugins\${PLUGIN_ID}\*.*" "$APPDATA\CleanReplay\plugins\${PLUGIN_ID}"
  ${EndIf}
  ${If} "${PLUGIN_ID}" == "news-calendar"
    ${If} $UpdateMode != 1
    ${AndIf} ${FileExists} "$INSTDIR\official-plugins\news-calendar\data\default_news.crnews"
    ${AndIfNot} ${FileExists} "$APPDATA\CleanReplay\plugins\news-calendar\data\default_news.crnews"
      CreateDirectory "$APPDATA\CleanReplay\plugins\news-calendar\data"
      CopyFiles /SILENT "$INSTDIR\official-plugins\news-calendar\data\default_news.crnews" "$APPDATA\CleanReplay\plugins\news-calendar\data"
    ${EndIf}
  ${EndIf}
!macroend

!macro CR_SEED_DISABLED_DEFAULTS_IF_ABSENT
  ${IfNot} ${FileExists} "$APPDATA\CleanReplay\disabled-plugins.json"
    CreateDirectory "$APPDATA\CleanReplay"
    FileOpen $R6 "$APPDATA\CleanReplay\disabled-plugins.json" w
    ${If} $R6 != ""
      FileWrite $R6 '["chart-snap","sessions-overlay","theme-calm-dark"]'
      FileClose $R6
    ${EndIf}
  ${EndIf}
!macroend

; Checks whether $R1 is exactly 32 hexadecimal characters; sets $R0 = 1 if true, 0 otherwise.
Function cr_IsHex32
  Push $R2
  Push $R3
  Push $R4
  StrLen $R0 $R1
  ${If} $R0 != 32
    StrCpy $R0 0
    Goto cr_hex_done
  ${EndIf}

  StrCpy $R3 0
  ${DoWhile} $R3 < 32
    StrCpy $R2 $R1 1 $R3
    ${StrLoc} $R4 "0123456789abcdefABCDEF" $R2 ">"
    ${If} $R4 == ""
      StrCpy $R0 0
      Goto cr_hex_done
    ${EndIf}
    IntOp $R3 $R3 + 1
  ${Loop}
  StrCpy $R0 1

cr_hex_done:
  Pop $R4
  Pop $R3
  Pop $R2
FunctionEnd

; Normalizes a user-supplied or discovered MT5 folder path in $R1 to its root
; containing MQL5\Experts (handles picking either the terminal root or MQL5\).
; Strips all trailing backslashes/slashes and outputs normalized path in $R1 ("" if invalid).
Function cr_NormalizeMt5Root
  Push $R2
  ${Do}
    StrCpy $R2 $R1 1 -1
    ${If} $R2 == "\"
    ${OrIf} $R2 == "/"
      StrCpy $R1 $R1 -1
    ${Else}
      ${ExitDo}
    ${EndIf}
  ${Loop}

  ${If} ${FileExists} "$R1\MQL5\Experts\*.*"
    Goto cr_norm_done
  ${EndIf}
  ${If} ${FileExists} "$R1\Experts\*.*"
    ${GetParent} "$R1" $R1
    ${Do}
      StrCpy $R2 $R1 1 -1
      ${If} $R2 == "\"
      ${OrIf} $R2 == "/"
        StrCpy $R1 $R1 -1
      ${Else}
        ${ExitDo}
      ${EndIf}
    ${Loop}
    ${If} ${FileExists} "$R1\MQL5\Experts\*.*"
      Goto cr_norm_done
    ${EndIf}
  ${EndIf}
  StrCpy $R1 ""

cr_norm_done:
  Pop $R2
FunctionEnd

; Checks whether normalized root $R1 was already seen (case-insensitive via StrCmp)
; in pipe-delimited $cr_SeenMt5Roots. Sets $R0 = 1 if duplicate, 0 if newly recorded.
Function cr_CheckAndMarkSeenRoot
  Push $R2
  Push $R3
  Push $R4
  Push $R5

  ; Strip any trailing slashes before comparing
  ${Do}
    StrCpy $R2 $R1 1 -1
    ${If} $R2 == "\"
    ${OrIf} $R2 == "/"
      StrCpy $R1 $R1 -1
    ${Else}
      ${ExitDo}
    ${EndIf}
  ${Loop}

  StrLen $R3 $cr_SeenMt5Roots
  StrCpy $R4 0
  StrCpy $R5 ""
  ${DoWhile} $R4 < $R3
    StrCpy $R2 $cr_SeenMt5Roots 1 $R4
    ${If} $R2 == "|"
      ${If} $R5 != ""
        ${If} $R5 == $R1
          StrCpy $R0 1
          Goto cr_seen_done
        ${EndIf}
        StrCpy $R5 ""
      ${EndIf}
    ${Else}
      StrCpy $R5 "$R5$R2"
    ${EndIf}
    IntOp $R4 $R4 + 1
  ${Loop}

  StrCpy $cr_SeenMt5Roots "$cr_SeenMt5Roots$R1|"
  StrCpy $R0 0

cr_seen_done:
  Pop $R5
  Pop $R4
  Pop $R3
  Pop $R2
FunctionEnd

; Installs bridge files into normalized MT5 root $R1 (deduplicated) and logs exact paths to $R9.
; Increments $R8.
Function cr_InstallBridgeIntoRoot
  Push $R5
  Push $R4
  Push $R0
  ${If} $R1 == ""
    Goto cr_ibr_done
  ${EndIf}

  Call cr_CheckAndMarkSeenRoot
  ${If} $R0 = 1
    DetailPrint "Skipping duplicate MT5 terminal path: $R1"
    Goto cr_ibr_done
  ${EndIf}

  StrCpy $R5 ""
  ${If} ${FileExists} "$R1\origin.txt"
    FileOpen $R4 "$R1\origin.txt" r
    ${If} $R4 != ""
      FileRead $R4 $R5
      FileClose $R4
    ${EndIf}
  ${EndIf}

  DetailPrint "Installing CleanReplay MT5 Bridge into: $R1 ($R5)"

  ClearErrors
  CreateDirectory "$R1\MQL5\Experts"
  CopyFiles /SILENT "$INSTDIR\resources\mt5\MT5TickDesk.ex5" "$R1\MQL5\Experts\MT5TickDesk.ex5"
  ${If} ${Errors}
    DetailPrint "WARNING: Could not copy MT5TickDesk.ex5 into $R1 (close MetaTrader 5 and retry)."
    ClearErrors
  ${Else}
    ${If} $R9 != ""
      FileWrite $R9 "$R1\MQL5\Experts\MT5TickDesk.ex5$\r$\n"
    ${EndIf}
  ${EndIf}
  ; Remove legacy bridge filenames if present from older builds
  Delete "$R1\MQL5\Experts\MT5TickDeck.ex5"
  Delete "$R1\MQL5\Experts\CleanReplay\CleanReplayBridge.ex5"
  RMDir "$R1\MQL5\Experts\CleanReplay"

  ClearErrors
  CreateDirectory "$R1\MQL5\Indicators\CleanReplay"
  CopyFiles /SILENT "$INSTDIR\resources\mt5\CleanReplayHelper.ex5" "$R1\MQL5\Indicators\CleanReplay\CleanReplayHelper.ex5"
  ${If} ${Errors}
    DetailPrint "WARNING: Could not copy CleanReplayHelper.ex5 into $R1 (close MetaTrader 5 and retry)."
    ClearErrors
  ${Else}
    ${If} $R9 != ""
      FileWrite $R9 "$R1\MQL5\Indicators\CleanReplay\CleanReplayHelper.ex5$\r$\n"
    ${EndIf}
  ${EndIf}

  IntOp $R8 $R8 + 1

cr_ibr_done:
  Pop $R0
  Pop $R4
  Pop $R5
FunctionEnd

; Builds a concise human-readable list of auto-detected MT5 terminals in $cr_Mt5Summary.
Function cr_ScanMt5Summary
  SetShellVarContext current
  StrCpy $cr_Mt5Summary ""
  StrCpy $R8 0

  ${If} ${FileExists} "$APPDATA\MetaQuotes\Terminal\*.*"
    FindFirst $R0 $R1 "$APPDATA\MetaQuotes\Terminal\*"
    ${DoWhile} $R1 != ""
      ${If} $R1 != "."
      ${AndIf} $R1 != ".."
      ${AndIf} $R1 != "Common"
      ${AndIf} $R1 != "Community"
        Push $R0
        Call cr_IsHex32
        StrCpy $R2 $R0
        Pop $R0
        ${If} $R2 = 1
        ${AndIf} ${FileExists} "$APPDATA\MetaQuotes\Terminal\$R1\MQL5\Experts\*.*"
          StrCpy $R5 ""
          ${If} ${FileExists} "$APPDATA\MetaQuotes\Terminal\$R1\origin.txt"
            FileOpen $R4 "$APPDATA\MetaQuotes\Terminal\$R1\origin.txt" r
            ${If} $R4 != ""
              FileRead $R4 $R5
              FileClose $R4
            ${EndIf}
          ${EndIf}
          ${If} $R5 != ""
            StrCpy $cr_Mt5Summary "$cr_Mt5Summary• $R1  ($R5)$\r$\n"
          ${Else}
            StrCpy $cr_Mt5Summary "$cr_Mt5Summary• $R1$\r$\n"
          ${EndIf}
          IntOp $R8 $R8 + 1
        ${EndIf}
      ${EndIf}
      FindNext $R0 $R1
    ${Loop}
    FindClose $R0
  ${EndIf}

  ${If} ${FileExists} "$PROGRAMFILES64\MetaTrader 5\MQL5\Experts\*.*"
    StrCpy $cr_Mt5Summary "$cr_Mt5Summary• $PROGRAMFILES64\MetaTrader 5 (portable)$\r$\n"
    IntOp $R8 $R8 + 1
  ${EndIf}
  ${If} ${FileExists} "$PROGRAMFILES\MetaTrader 5\MQL5\Experts\*.*"
    StrCpy $cr_Mt5Summary "$cr_Mt5Summary• $PROGRAMFILES\MetaTrader 5 (portable)$\r$\n"
    IntOp $R8 $R8 + 1
  ${EndIf}

  ${If} $R8 = 0
    StrCpy $cr_Mt5Summary "No MetaTrader 5 terminal auto-detected. Use Browse... below to pick your MT5 Data or portable folder."
  ${EndIf}
FunctionEnd

Function cr_OnBrowseMt5
  Pop $R0
  nsDialogs::SelectFolderDialog "Select your MetaTrader 5 Data Folder (or portable MT5 / MQL5 folder)" ""
  Pop $R1
  ${If} $R1 != "error"
  ${AndIf} $R1 != ""
    ${NSD_SetText} $cr_TxtCustomMt5 "$R1"
  ${EndIf}
FunctionEnd

Function cr_InstallAllOfficialPlugins
  SetShellVarContext current
  CreateDirectory "$APPDATA\CleanReplay\plugins"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "multi-file-catalog"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "timezone-presets"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "hotkey-profiles"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "jump-slots"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "target-markers"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "quick-journal"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "export-center"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "session-persistence"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "drawings-templates"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "news-calendar"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "sessions-overlay"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "chart-snap"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "theme-calm-dark"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "paper-trader"
  !insertmacro CR_COPY_PLUGIN_IF_ABSENT "journal-addon-trader"
  !insertmacro CR_SEED_DISABLED_DEFAULTS_IF_ABSENT
FunctionEnd

Function cr_OnTogglePack
  Pop $R0
  ${NSD_GetState} $cr_ChkPack $R1
  ${NSD_SetState} $cr_ChkPlg01 $R1
  ${NSD_SetState} $cr_ChkPlg02 $R1
  ${NSD_SetState} $cr_ChkPlg03 $R1
  ${NSD_SetState} $cr_ChkPlg04 $R1
  ${NSD_SetState} $cr_ChkPlg05 $R1
  ${NSD_SetState} $cr_ChkPlg06 $R1
  ${NSD_SetState} $cr_ChkPlg07 $R1
  ${NSD_SetState} $cr_ChkPlg08 $R1
  ${NSD_SetState} $cr_ChkPlg09 $R1
  ${NSD_SetState} $cr_ChkPlg10 $R1
  ${NSD_SetState} $cr_ChkPlg11 $R1
  ${NSD_SetState} $cr_ChkPlg12 $R1
  ${NSD_SetState} $cr_ChkPlg13 $R1
  ${NSD_SetState} $cr_ChkPlg14 $R1
  ${NSD_SetState} $cr_ChkPlg15 $R1
FunctionEnd

!macro NSIS_HOOK_PREFINISHPAGE
  Page custom cr_Mt5SetupPageCreate cr_Mt5SetupPageLeave
  Page custom cr_OfficialPluginsPageCreate cr_OfficialPluginsPageLeave

  Function cr_Mt5SetupPageCreate
    ${If} $PassiveMode = 1
    ${OrIf} $UpdateMode = 1
      StrCpy $cr_UseAutoMt5 ${BST_CHECKED}
      Abort
    ${EndIf}

    Call cr_ScanMt5Summary

    !insertmacro MUI_HEADER_TEXT "MetaTrader 5 Bridge Setup" "Auto-detected MT5 terminals or choose a custom/portable MT5 folder."
    nsDialogs::Create 1018
    Pop $cr_Mt5Dialog
    ${If} $cr_Mt5Dialog == error
      Abort
    ${EndIf}

    ${NSD_CreateCheckbox} 0u 0u 100% 12u "Auto-install bridge into all detected MetaTrader 5 terminals"
    Pop $cr_ChkAutoMt5
    ${NSD_SetState} $cr_ChkAutoMt5 ${BST_CHECKED}

    nsDialogs::CreateControl EDIT "${DEFAULT_STYLES}|${WS_TABSTOP}|${ES_MULTILINE}|${ES_READONLY}|${ES_AUTOVSCROLL}|${WS_VSCROLL}" "${__NSD_Text_EXSTYLE}" 0u 16u 100% 56u "$cr_Mt5Summary"
    Pop $R0

    ${NSD_CreateLabel} 0u 78u 100% 11u "Optional: custom or portable MetaTrader 5 folder (terminal root or MQL5\):"
    Pop $R0

    ${NSD_CreateText} 0u 91u 240u 14u ""
    Pop $cr_TxtCustomMt5

    ${NSD_CreateButton} 244u 90u 54u 16u "Browse..."
    Pop $cr_BtnBrowseMt5
    ${NSD_OnClick} $cr_BtnBrowseMt5 cr_OnBrowseMt5

    ${NSD_CreateLabel} 0u 113u 100% 24u "Tip: Launch MT5TickDesk from Start Menu or attach Expert Advisors -> MT5TickDesk in MT5 (enable 'Allow DLL imports' to auto-launch the desktop app; zero OrderSend or install_path.txt used)."
    Pop $R0

    nsDialogs::Show
  FunctionEnd

  Function cr_Mt5SetupPageLeave
    ${NSD_GetState} $cr_ChkAutoMt5 $cr_UseAutoMt5
    ${NSD_GetText} $cr_TxtCustomMt5 $cr_CustomMt5Path
    ; NOTE: Tauri runs NSIS_HOOK_POSTINSTALL BEFORE NSIS_HOOK_PREFINISHPAGE!
    ; Run MT5 bridge installation right here after the user confirms their selection.
    Call cr_RunMt5BridgeInstall
  FunctionEnd

  Function cr_OfficialPluginsPageCreate
    ${If} $PassiveMode = 1
    ${OrIf} $UpdateMode = 1
      Abort
    ${EndIf}

    !insertmacro MUI_HEADER_TEXT "Official Plugins Pack" "Select optional standalone plugins to install (uncheck all for 0-plugin barebones)."
    nsDialogs::Create 1018
    Pop $cr_PluginsDialog
    ${If} $cr_PluginsDialog == error
      Abort
    ${EndIf}

    ${NSD_CreateCheckbox} 0u 0u 100% 12u "Install Official Plugins Pack (15 standalone SDK v2 plugins)"
    Pop $cr_ChkPack
    ${NSD_SetState} $cr_ChkPack ${BST_CHECKED}
    ${NSD_OnClick} $cr_ChkPack cr_OnTogglePack

    ${NSD_CreateLabel} 0u 13u 100% 11u "Existing plugins and user configs in %APPDATA%\CleanReplay\plugins\ are never overwritten."
    Pop $R0

    ; Left column (7 plugins)
    ${NSD_CreateCheckbox} 4u 27u 142u 12u "multi-file-catalog"
    Pop $cr_ChkPlg01
    ${NSD_SetState} $cr_ChkPlg01 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 4u 41u 142u 12u "timezone-presets"
    Pop $cr_ChkPlg02
    ${NSD_SetState} $cr_ChkPlg02 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 4u 55u 142u 12u "hotkey-profiles"
    Pop $cr_ChkPlg03
    ${NSD_SetState} $cr_ChkPlg03 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 4u 69u 142u 12u "jump-slots"
    Pop $cr_ChkPlg04
    ${NSD_SetState} $cr_ChkPlg04 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 4u 83u 142u 12u "target-markers"
    Pop $cr_ChkPlg05
    ${NSD_SetState} $cr_ChkPlg05 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 4u 97u 142u 12u "quick-journal"
    Pop $cr_ChkPlg06
    ${NSD_SetState} $cr_ChkPlg06 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 4u 111u 142u 12u "export-center"
    Pop $cr_ChkPlg07
    ${NSD_SetState} $cr_ChkPlg07 ${BST_CHECKED}

    ; Right column (8 plugins)
    ${NSD_CreateCheckbox} 152u 27u 144u 12u "session-persistence"
    Pop $cr_ChkPlg08
    ${NSD_SetState} $cr_ChkPlg08 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 152u 41u 144u 12u "drawings-templates"
    Pop $cr_ChkPlg09
    ${NSD_SetState} $cr_ChkPlg09 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 152u 55u 144u 12u "news-calendar (92k events)"
    Pop $cr_ChkPlg10
    ${NSD_SetState} $cr_ChkPlg10 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 152u 69u 144u 12u "sessions-overlay (default OFF)"
    Pop $cr_ChkPlg11
    ${NSD_SetState} $cr_ChkPlg11 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 152u 83u 144u 12u "chart-snap (default OFF)"
    Pop $cr_ChkPlg12
    ${NSD_SetState} $cr_ChkPlg12 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 152u 97u 144u 12u "theme-calm-dark (default OFF)"
    Pop $cr_ChkPlg13
    ${NSD_SetState} $cr_ChkPlg13 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 152u 111u 144u 12u "paper-trader (demo-only sim)"
    Pop $cr_ChkPlg14
    ${NSD_SetState} $cr_ChkPlg14 ${BST_CHECKED}

    ${NSD_CreateCheckbox} 0u 125u 180u 12u "journal-addon-trader (3-way export)"
    Pop $cr_ChkPlg15
    ${NSD_SetState} $cr_ChkPlg15 ${BST_CHECKED}

    nsDialogs::Show
  FunctionEnd

  Function cr_OfficialPluginsPageLeave
    ${NSD_GetState} $cr_ChkPack $cr_SelPack
    ${NSD_GetState} $cr_ChkPlg01 $cr_SelPlg01
    ${NSD_GetState} $cr_ChkPlg02 $cr_SelPlg02
    ${NSD_GetState} $cr_ChkPlg03 $cr_SelPlg03
    ${NSD_GetState} $cr_ChkPlg04 $cr_SelPlg04
    ${NSD_GetState} $cr_ChkPlg05 $cr_SelPlg05
    ${NSD_GetState} $cr_ChkPlg06 $cr_SelPlg06
    ${NSD_GetState} $cr_ChkPlg07 $cr_SelPlg07
    ${NSD_GetState} $cr_ChkPlg08 $cr_SelPlg08
    ${NSD_GetState} $cr_ChkPlg09 $cr_SelPlg09
    ${NSD_GetState} $cr_ChkPlg10 $cr_SelPlg10
    ${NSD_GetState} $cr_ChkPlg11 $cr_SelPlg11
    ${NSD_GetState} $cr_ChkPlg12 $cr_SelPlg12
    ${NSD_GetState} $cr_ChkPlg13 $cr_SelPlg13
    ${NSD_GetState} $cr_ChkPlg14 $cr_SelPlg14
    ${NSD_GetState} $cr_ChkPlg15 $cr_SelPlg15

    SetShellVarContext current
    CreateDirectory "$APPDATA\CleanReplay\plugins"

    StrCpy $R5 0
    ${If} $cr_SelPlg01 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "multi-file-catalog"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg02 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "timezone-presets"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg03 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "hotkey-profiles"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg04 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "jump-slots"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg05 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "target-markers"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg06 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "quick-journal"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg07 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "export-center"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg08 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "session-persistence"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg09 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "drawings-templates"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg10 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "news-calendar"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg11 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "sessions-overlay"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg12 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "chart-snap"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg13 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "theme-calm-dark"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg14 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "paper-trader"
      IntOp $R5 $R5 + 1
    ${EndIf}
    ${If} $cr_SelPlg15 == ${BST_CHECKED}
      !insertmacro CR_COPY_PLUGIN_IF_ABSENT "journal-addon-trader"
      IntOp $R5 $R5 + 1
    ${EndIf}

    ${If} $R5 > 0
      !insertmacro CR_SEED_DISABLED_DEFAULTS_IF_ABSENT
    ${EndIf}
  FunctionEnd
!macroend

Function cr_RunMt5BridgeInstall
  SetShellVarContext current
  StrCpy $R8 0
  StrCpy $cr_SeenMt5Roots "|"
  FileOpen $R9 "$INSTDIR\installed_mt5_paths.txt" w

  ; 1. Auto-discovered MetaTrader 5 terminals (AppData 32-hex + Program Files portable)
  ${If} $cr_UseAutoMt5 == ${BST_CHECKED}
    ${If} ${FileExists} "$APPDATA\MetaQuotes\Terminal\*.*"
      FindFirst $R0 $R1 "$APPDATA\MetaQuotes\Terminal\*"
      ${DoWhile} $R1 != ""
        ${If} $R1 != "."
        ${AndIf} $R1 != ".."
        ${AndIf} $R1 != "Common"
        ${AndIf} $R1 != "Community"
          Push $R0
          Call cr_IsHex32
          StrCpy $R2 $R0
          Pop $R0
          ${If} $R2 = 1
          ${AndIf} ${FileExists} "$APPDATA\MetaQuotes\Terminal\$R1\MQL5\Experts\*.*"
            Push $R1
            StrCpy $R1 "$APPDATA\MetaQuotes\Terminal\$R1"
            Call cr_InstallBridgeIntoRoot
            Pop $R1
          ${EndIf}
        ${EndIf}
        FindNext $R0 $R1
      ${Loop}
      FindClose $R0
    ${EndIf}

    ${If} ${FileExists} "$PROGRAMFILES64\MetaTrader 5\MQL5\Experts\*.*"
      StrCpy $R1 "$PROGRAMFILES64\MetaTrader 5"
      Call cr_InstallBridgeIntoRoot
    ${EndIf}
    ${If} ${FileExists} "$PROGRAMFILES\MetaTrader 5\MQL5\Experts\*.*"
      StrCpy $R1 "$PROGRAMFILES\MetaTrader 5"
      Call cr_InstallBridgeIntoRoot
    ${EndIf}

    ; Check Registry Uninstall entries for portable MT5 InstallLocation
    StrCpy $R3 0
    ${Do}
      EnumRegKey $R4 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall" $R3
      ${If} $R4 == ""
        ${ExitDo}
      ${EndIf}
      ReadRegStr $R5 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R4" "DisplayName"
      ${StrLoc} $R6 $R5 "MetaTrader 5" ">"
      ${If} $R6 != ""
        ReadRegStr $R1 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R4" "InstallLocation"
        ${If} $R1 != ""
          Call cr_NormalizeMt5Root
          Call cr_InstallBridgeIntoRoot
        ${EndIf}
      ${EndIf}
      IntOp $R3 $R3 + 1
    ${Loop}

    StrCpy $R3 0
    ${Do}
      EnumRegKey $R4 HKCU "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall" $R3
      ${If} $R4 == ""
        ${ExitDo}
      ${EndIf}
      ReadRegStr $R5 HKCU "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R4" "DisplayName"
      ${StrLoc} $R6 $R5 "MetaTrader 5" ">"
      ${If} $R6 != ""
        ReadRegStr $R1 HKCU "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R4" "InstallLocation"
        ${If} $R1 != ""
          Call cr_NormalizeMt5Root
          Call cr_InstallBridgeIntoRoot
        ${EndIf}
      ${EndIf}
      IntOp $R3 $R3 + 1
    ${Loop}
  ${EndIf}

  ; 2. User-picked manual/portable MT5 directory
  ${If} $cr_CustomMt5Path != ""
    StrCpy $R1 "$cr_CustomMt5Path"
    Call cr_NormalizeMt5Root
    ${If} $R1 != ""
      Call cr_InstallBridgeIntoRoot
    ${Else}
      DetailPrint "Custom MT5 folder did not contain MQL5\Experts: $cr_CustomMt5Path"
    ${EndIf}
  ${EndIf}

  ${If} $R9 != ""
    FileClose $R9
  ${EndIf}

  ${If} $R8 = 0
    DetailPrint "No MetaTrader 5 terminal detected. You can re-run setup or configure MT5 Bridge in Settings."
  ${Else}
    DetailPrint "CleanReplay MT5 Bridge installed into $R8 terminal(s)."
  ${EndIf}
FunctionEnd

!macro NSIS_HOOK_POSTINSTALL
  SetShellVarContext current

  ; Security: remove legacy install_path.txt (EA uses deterministic %LOCALAPPDATA%\MT5TickDesk\cleanreplay.exe).
  Delete "$APPDATA\MetaQuotes\Terminal\Common\Files\CleanReplay\install_path.txt"

  ; In silent, passive, or update installs, NSIS_HOOK_PREFINISHPAGE pages are skipped.
  ; Fresh silent/passive installs copy missing official plugins; passive upgrades ($UpdateMode == 1)
  ; leave plugin updates to the Ed25519-signed in-app updater (see CR_COPY_PLUGIN_IF_ABSENT).
  ${If} ${Silent}
  ${OrIf} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    StrCpy $cr_UseAutoMt5 ${BST_CHECKED}
    Call cr_InstallAllOfficialPlugins
    Call cr_RunMt5BridgeInstall
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  SetShellVarContext current

  ; Remove install_path.txt so MT5 doesn't try to launch an uninstalled binary
  Delete "$APPDATA\MetaQuotes\Terminal\Common\Files\CleanReplay\install_path.txt"
  Delete "$APPDATA\MetaQuotes\Terminal\Common\Files\CleanReplay\desktop_state.json"

  ; Remove only exact MT5 paths recorded in $INSTDIR\installed_mt5_paths.txt
  ${If} ${FileExists} "$INSTDIR\installed_mt5_paths.txt"
    FileOpen $R0 "$INSTDIR\installed_mt5_paths.txt" r
    ${If} $R0 != ""
      ${Do}
        FileRead $R0 $R1
        ${If} ${Errors}
          ${ExitDo}
        ${EndIf}

        StrCpy $R7 $R1 1 -1
        ${If} $R7 == "$\n"
          StrCpy $R1 $R1 -1
        ${EndIf}
        StrCpy $R7 $R1 1 -1
        ${If} $R7 == "$\r"
          StrCpy $R1 $R1 -1
        ${EndIf}

        ${If} $R1 != ""
        ${AndIf} ${FileExists} "$R1"
          Delete "$R1"
          ${GetParent} "$R1" $R2
          ${If} $R2 != ""
            RMDir "$R2"
          ${EndIf}
        ${EndIf}
      ${Loop}
      FileClose $R0
    ${EndIf}
    Delete "$INSTDIR\installed_mt5_paths.txt"
    RMDir "$INSTDIR"
  ${EndIf}

  ; Sweep empty bases\Custom\ticks\RPL_* folders ONLY if 0 files exist inside
  ${If} ${FileExists} "$APPDATA\MetaQuotes\Terminal\*.*"
    FindFirst $R0 $R1 "$APPDATA\MetaQuotes\Terminal\*"
    ${DoWhile} $R1 != ""
      ${If} $R1 != "."
      ${AndIf} $R1 != ".."
      ${AndIf} $R1 != "Common"
      ${AndIf} $R1 != "Community"
        ${If} ${FileExists} "$APPDATA\MetaQuotes\Terminal\$R1\bases\Custom\ticks\*.*"
          FindFirst $R2 $R3 "$APPDATA\MetaQuotes\Terminal\$R1\bases\Custom\ticks\RPL_*"
          ${DoWhile} $R3 != ""
            ${If} $R3 != "."
            ${AndIf} $R3 != ".."
              RMDir "$APPDATA\MetaQuotes\Terminal\$R1\bases\Custom\ticks\$R3"
            ${EndIf}
            FindNext $R2 $R3
          ${Loop}
          FindClose $R2
        ${EndIf}
      ${EndIf}
      FindNext $R0 $R1
    ${Loop}
    FindClose $R0
  ${EndIf}

  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RMDir /r "$APPDATA\CleanReplay"
  ${EndIf}
!macroend
