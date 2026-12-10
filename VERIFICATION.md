# Runtime task verification

## TASK-235：Windows 滑鼠、選取及 Tabs（2026-12-03）

```text
TASK: TASK-235
Status: TODO（實作及自動檢查完成，桌面驗收未完成）
Dependencies: satisfied — TASK-233、138、141、142、157、162、203 均為 [x]
Changed files: src/input{.rs,/pointer.rs,/windows.rs}, src/window/windows{.rs,/native.rs,/pointer.rs},
  src/runtime/{pointer,scroll,selection,selection_overlay,windows,windows_keyboard,windows_menu,windows_pointer,windows_pointer_tests}.rs,
  src/renderer/raster.rs, src/tabs.rs, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace windows_pointer_routes_selection_tabs_and_mouse_reports --locked --offline -j 1 -- --test-threads=1
Result: PASS — 先 RED；Windows／Linux focus epoch／Tab 隔離通過
Workspace tests: PASS — Windows 284 unit、2 integration、2 doc；Linux 384 unit、24 integration、2 doc
Format / Clippy: PASS — 兩平台 fmt、all-targets Clippy（-D warnings）
Manual / Integration checks: PASS — 獨立 Win32 desktop pointer/capture、隱藏 WGL runtime；實體桌面 NOT RUN
Security / Privacy impact: 無新依賴／網絡／payload log；系統設定只讀；Win32 FFI 限 owned HWND／UI thread／有界 stack buffers
Known limitations: 真滑鼠、跨螢幕 DPI、互動 TUI 未驗；Windows Clipboard／IME 仍屬後續 TASK
Ready for [x]: NO
```

- 共用選取、雙／三擊、CJK／combining、soft wrap、history、autoscroll、mouse reporting byte encoding 同 Tab ownership tests 兩平台執行。只保留 Wayland Clipboard serial assertion 嘅 Linux 邊界，唔跳過整個 selection test。
- `windows_pointer_hidden_runtime_selection_menu_and_tabs` 使用隱藏視窗及無 child 嘅 Tabs，驗中文拖曳、取消、細幅 wheel 累積、stale Tab、失焦、中鍵唔 Paste、右鍵 TUI 路由、Shift+右鍵、選單方向鍵／Enter／Escape 消耗。冇 PTY 嘅 TUI 分支預期回報 MouseRejected；實際 bytes 由共用 MouseInput fake sink 測試驗證。
- 現有 `windows_native_window_headless` 加入真正 Win32 按鍵／負座標 motion／WM_CANCELMODE／capture lost 驗證，使用不切換至畫面嘅獨立 desktop。原有 synthetic DPI 測試保留，唔當作實體多螢幕驗收。
- Windows 選單沿用 Settings、SSH Session、Help、About 入口，目前全部清楚標示 unavailable，唔執行 placeholder；冇偷做 Clipboard、IME、SSH 或 Settings。
- Windows drag 使用已有 selection snapshot 繪製，輸出繼續處理；沿用 history snapshot 只保留文字嘅限制，未擴展 graphics history。現有整數字型 scale 限制保留，命中使用實際 framebuffer pixels。
- 初次完整 Windows 回歸受 sandbox ConPTY pipe OS error 5 阻擋，sandbox 外重跑。新增第二個獨立 desktop fixture 曾令其後既有 fixture 清理回報 OS error 170；最小兩測試組合重現，合併到原有 fixture 後完整回歸通過，無放寬 assertion 或 skip 測試。
- Windows 預設 4 個 ignored、Linux 3 個 ignored（包含 integration）均唔算 PASS。原始 workspace logs：`target/task235-windows-tests.log`、`target/task235-linux-tests.log`。最後補充右鍵／中鍵 assertions 後，Windows pointer 目標測試及 Clippy 再通過。
- Windows release build PASS；已更新根目錄 `ptyra.exe`，與 `target/release/ptyra.exe` SHA-256 一致：`E85B823C015EA3EE3312D754FDF19DD270F668B15EF427A557EA039CD4D30A1F`。未 commit／push，TASK checkbox 未更改。


## TASK-247：Windows 原生標題列跟隨系統主題（2026-12-01）

```text
TASK: TASK-247
Status: TODO（實作、自動檢查及使用者外觀驗收完成；checkbox 更新未批准）
Dependencies: satisfied — TASK-226、233 均為 [x]
Changed files: Cargo.toml, src/policy_tests.rs, src/window/windows{.rs,/native.rs},
  README.md, DEPENDENCIES.md, TASKS.md, VERIFICATION.md；本機產物 ptyra.exe
Unit test: cargo test --workspace --locked --offline -j 1 windows_title_bar_theme_respects_system_preferences -- --test-threads=1
Result: PASS — 先 RED；Windows／Linux 通過
Workspace tests: PASS — Windows 267 unit、2 integration、2 doc；Linux 383 unit、24 integration、2 doc
Format / Clippy: PASS — 兩平台 fmt、all-targets／all-features Clippy（-D warnings）
Manual / Integration checks: PASS — 真 HWND headless 主題／lifecycle；獨立桌面預覽及使用者外觀確認
Security / Privacy impact: 唯讀系統外觀；DWM 只修改 owned HWND；無全域設定、網絡或 payload log
Known limitations: 實體跨螢幕 DPI、高對比／系統主題切換及舊版 Windows 桌面未驗
Ready for [x]: YES（檢查及外觀驗收通過，狀態更新另待批准）
```

沿用 `windows-sys =0.61.2`，新增兩項既有 bindings features 並同步 dependency allowlist，無新 crate 或 lockfile 變更。唯讀 `AppsUseLightTheme` 及高對比狀態，以 documented `DwmSetWindowAttribute` 設定原生標題列；建立視窗及 `WM_SETTINGCHANGE`／`WM_THEMECHANGED`／`WM_DWMCOMPOSITIONCHANGED` 更新。未知／讀取失敗／高對比不強制深色，DWM 失敗只報 HRESULT metadata，保留可用視窗。原生 style、視窗操作及 Application Tab Bar 保持不變；FFI 邊界見 `DEPENDENCIES.md`。

純測試涵蓋深／淺色、高對比、缺值、未知值及查詢失敗，首次因 helper 尚未實作而 RED。Native fixture 讀回真 DWM 屬性，逐項先反轉自己 HWND 嘅值，再送三種更新訊息，確認恢復系統值而 style／geometry 不變。沿用 isolated desktop lifecycle，resize／move／focus／minimize／restore／合成 DPI／close 均通過；無改系統主題或其他 app。

Windows build 26100，現有 App 深色設定。`windows_native_title_bar_preview` 建立兩個無 Shell／PTY 嘅原生 fixture，比較舊淺色及新系統主題，60 秒後正常關閉；預覽測試 PASS，使用者看過兩張桌面截圖後確認「個UI 係 OK」。最初將預覽混入既有互動 lifecycle，預期 `Focus(false)` 卻收到額外 `Input`，該次 FAIL 保留於 `target/task247-visible.log`；之後將外觀預覽獨立，未放寬 lifecycle assertions，headless lifecycle PASS。不把預覽當成實體 DPI／高對比切換驗收。

兩平台完整 workspace、fmt、Clippy 通過；`--locked --offline`、Cargo job／test thread 各 1，Windows process affinity 及 Linux taskset 各一個 CPU。Windows 預設 4 個、Linux 3 個 opt-in tests ignored，唔算 PASS；Windows 外觀預覽另行明確執行。首次 Linux 回歸因 feature allowlist 未同步而 FAIL，補齊兩個實際使用 features 後完整重跑通過；未放寬未知 feature 拒絕。Windows release build 及 `git diff --check` 通過；無安裝依賴或改 Linux runtime。

已原子更新 root `ptyra.exe`，SHA-256 `8aef7753f2a3ca118aebb8848252816a2377cced6348ec27eeed35d9c4df58bd`，與 `target/release/ptyra.exe` 一致。舊版保留 `target/task247-before.exe`，SHA-256 `fd95ac9e90683fc413eece99f1f0d2c6a1793edc6be1bc12c9d1e849b65a19f4`；替換前確認無 Ptyra process，sandbox 拒絕後於批准嘅 sandbox 外完成。使用者已批准完成後 commit／push；執行檔及 `target/` logs 為本機產物，不納入 source commit。TASK checkbox 保持 `[ ]`。

Logs：`target/task247-{red,unit,native,preview,visible}.log`、`target/task247-windows-{workspace,fmt,clippy,build}.log`、`target/task247-linux-{final-workspace,fmt,clippy}.log`；首次 Linux 失敗保留於 `target/task247-linux-workspace.log`。

## TASK-246：Windows 完整繼承環境修正（2026-12-01）

```text
TASK: TASK-246
Status: TODO（修正及自動驗證完成；原始 Bash 場景及 checkbox 更新待使用者確認）
Dependencies: satisfied — TASK-098、229、233 均為 [x]
Changed files: src/pty/windows{.rs,_tests.rs,_native.rs,_native_tests.rs},
  README.md, DEPENDENCIES.md, TASKS.md, VERIFICATION.md, ptyra.exe
Unit test: cargo test --workspace --locked --offline -j 1 windows_spawn_preserves_environment -- --test-threads=1
Result: PASS — 兩個新測試先 RED；修正後 Windows／Linux 通過
Workspace tests: PASS — Windows 266 unit、2 integration、2 doc；Linux 382 unit、24 integration、2 doc
Format / Clippy: PASS — 兩平台 fmt、all-targets／all-features Clippy（-D warnings）
Manual / Integration checks: PASS — 真 ConPTY 重複名稱／環境傳遞；release MSYS2 Bash login 雙 Tab 及鍵盤輸入
Security / Privacy impact: 無新增 dependency／unsafe／網絡／正式 payload log；格式及容量檢查保留；無全域環境修改
Known limitations: 使用者退出 Codex 後原始 WezTerm → Bash 場景未獨立重現；Windows 處理子程序同名變數查詢
Ready for [x]: NO
```

使用者再次回報 `stage Validate: pty: InvalidInput`。唯讀探針透過 `GetEnvironmentStringsW` 喺當時工具子程序環境發現 `ALL_PROXY/all_proxy`、`HTTPS_PROXY/https_proxy`、`NO_PROXY/no_proxy`，總長 10,171 UTF-16 units，低於 32,767 上限；只比較名稱、長度及值是否相同，無輸出環境值。呢個證據確認現有拒絕重複名稱嘅條件可以觸發，唔證明使用者原 Bash 環境相同，亦未證明早前啟動成功嘅環境差異。

使用者明確批准保留所有 env。正式邏輯移除 18 行：大小寫重複名稱不再拒絕，TERM／COLORTERM／TERMINFO／TERMINFO_DIRS 不再刪除。保持 Windows ordinal case-insensitive 穩定排序，所有名稱／值原樣交予 `CreateProcessW`；唔自行合併或改寫。既有格式、NUL、容量、命令列及尺寸檢查不變。繼承嘅 Terminal 宣告唔代表 Ptyra 已驗證該能力。

Pure tests 比對完整 UTF-16 block，涵蓋相同及不同大小寫名稱、不同值、空值、Unicode、孤立 surrogate、隱藏項目及四個 Terminal 變數；舊有兩個重複名稱拒絕案例改為壞 key 驗證，其餘拒絕案例保留。Native fixture 同時傳入大小寫重複名稱及不同值，確認真 ConPTY／cmd／PowerShell 啟動及正常回收，child 實際收到四個 Terminal 變數；無斷言 Windows 必須保留兩份同名值。既有兩個 MSYS2 Bash opt-in fixture 喺 release 明確執行通過，涵蓋 `--login`、雙 Tab、鍵盤輸入及快捷鍵。

Windows／Linux workspace 序列執行，全程 `--locked --offline`、Cargo jobs 1；各 3 個預設 ignored tests 保持如實標示，Windows 兩個 Bash tests 另行執行。Windows native tests／WSL 於 sandbox 外執行；無新增依賴或安裝系統工具。Windows release build 通過；無改 Linux runtime，未另建 Linux release。`git diff --check` 通過。

已原子更新 root `ptyra.exe`，SHA-256 `fd95ac9e90683fc413eece99f1f0d2c6a1793edc6be1bc12c9d1e849b65a19f4`，與 `target/release/ptyra.exe` 相同；舊版保留 `target/task246-env-before.exe`（SHA-256 `7f83e0ba1b88f57029708f69cd2d357674fb1b0a126ea5da1e96757f184cde1d`）。替換前確認無 Ptyra process；sandbox 拒絕替換後，於批准嘅 sandbox 外操作完成。未改使用者 config、TASK checkbox，未提交 Git／push。

Logs：`target/task246-env-{red,unit,native}.log`、`target/task246-env-windows-{workspace,fmt,clippy,build,bash}.log`、`target/task246-env-linux-{workspace,fmt,clippy}.log`。以下舊 TASK 記錄保留當時驗證結果；環境行為以本次修正為準。

## TASK-234：Windows 鍵盤接入共用輸入路由（2026-12-01）

```text
TASK: TASK-234
Status: TODO（使用者已批准實作；桌面驗收及 checkbox 更新尚未完成）
Dependencies: satisfied — TASK-233、130、164、183 均為 [x]
Changed files: src/input{.rs,/windows.rs,/windows_tests.rs}, src/config/bindings.rs,
  src/window/windows{.rs,/native.rs,/keyboard.rs}, src/renderer/windows/native.rs,
  src/runtime/{keyboard,windows,windows_keyboard,windows_tests,windows_keyboard_tests,notice}.rs,
  src/terminal.rs, README.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline -j 1 windows_keyboard_preserves_shortcuts_and_text_ownership -- --test-threads=1
Result: PASS — Windows／Linux；先確認缺少實作而失敗，再完成最小實作
Workspace tests: PASS — 序列執行；Windows 264 unit、2 integration、2 doc；Linux 380 unit、24 integration、2 doc
Format / Clippy: PASS — 兩平台 fmt、all-targets／all-features Clippy（-D warnings）
Manual / Integration checks: PASS — 隱藏視窗 cmd／PowerShell debug、release 各連續五次；MSYS2 Bash release；桌面實體輸入 NOT RUN
Security / Privacy impact: 有界 Win32 keyboard／UTF-16 adapter；無新 dependency、網絡或正式 input／PTY payload log
Known limitations: 實體鍵盤、其他 layout／AltGr／dead keys、中文 IME 桌面驗收未跑；IME commit 屬 TASK-238
Ready for [x]: NO
```

Win32 adapter 取得 thread keyboard state／layout，將 physical key、modifiers、press／repeat／release 同文字交予純邏輯 router。文字使用有界 `ToUnicodeEx`／UTF-16 路徑；保留 AltGr、dead-key 組字、supplementary characters。一般實體按鍵唔再經 `TranslateMessage` 重複翻譯；`VK_PACKET` 保留系統文字路徑。Functional／Ctrl／Alt keys 重用既有 legacy／Kitty encoder，宣告仍限既有 `DISAMBIGUATE_ESC_CODES`，無擴充 Kitty flags。

Shortcuts 重用共用 bindings matcher；Linux caller 同步改用同一 matcher。Windows 接上新增／切換／關閉 Tab 同 scroll actions；Copy／Paste 消耗 shortcut 並顯示 unavailable，原生 Clipboard 仍依 TASK-236／237。Pure UI-blocked／IME owner 路徑保護 press／repeat／release；Windows menu／paste prompt 尚未交付，真 IME preedit／commit 仍屬 TASK-238。失焦、layout／Tab 變更清除舊 ownership、pending surrogate／dead key；stale focus epoch 不寫入新 Tab。

Native fixture 揭示首次 Tab 已由 registry 設為 active，但舊 `activate_tab` 提早返回，令 native keyboard target 留喺 Tab 0；現在每次同步有效 Tab。另以 RED regression 證明關閉背景 Tab 會清除前景 held-key state，再修成只有實際 target 改變先清除。Pure tests 覆蓋 shortcut 消耗、repeat／release、Ctrl／Alt、UTF-16 錯誤與上限、組字文字、UI／IME ownership、focus 隔離及 Kitty mode；native translation test 驗 AltGr modifiers 同 extended／keypad 區分。

隱藏 HWND fixture 同步送入已知 key／text events，經正式 window procedure、runtime、真 ConPTY 同 cmd／PowerShell，驗 Left／Delete 編輯、Ctrl+C 中斷、下一指令、Tabs shortcuts；cmd 另驗 `繁😀`。MSYS2 Bash 以 opt-in test 明確執行。呢啲係注入事件嘅原生 integration，唔係實體鍵盤／桌面 IME 驗收。

初版 fixture 用 `PostMessage` 配合合成 modifiers，曾出現間歇取消／shortcut／Shell 退出失敗；改為同 thread 固定 keyboard state、同步 callback，避開 queue 重新同步合成狀態，debug、release 各連續五次通過。`set /p` 驗證亦改等自身提示，取消後等新 prompt。測試結束還原 thread state，唔向 foreground 注入鍵盤輸入。Microsoft 說明 [PostMessage 並不模擬鍵盤狀態](https://devblogs.microsoft.com/oldnewthing/20050530-11/?p=35513)；[SetKeyboardState](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setkeyboardstate) 只影響呼叫 thread。

新增 unsafe 邊界限 Win32 adapter：固定 256-byte state、最多 16 個 UTF-16 code units、檢查 API 結果；只使用當前 thread 嘅 layout、UI-thread HWND，同步 stack buffers 不跨 callback 保存。`ToUnicodeEx` flag 4 用於不改組字狀態嘅預覽，真正文字只翻譯一次；focus／Tab 失效只清除自己未完成嘅 dead key。[API 行為依 Microsoft 文件](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-tounicodeex)。未載入／切換全域 keyboard layout，未修改其他 Terminal／系統設定。

Windows 最終回歸曾漏傳單 test thread，既有 shutdown fixture 比較 process-wide handle 數時受並行測試干擾（415／470）；恢復 `--test-threads=1` 後完整通過，未放寬 assertion。Windows native tests／WSL 於 sandbox 外執行；使用 `--locked --offline`、Cargo jobs 1，無安裝 dependency。Linux 沿用既有 `target/task225-tools/unpacked/usr/bin` 提供 packaging fixture 所需工具。兩平台共保留各 3 個預設 ignored gates，唔當成 PASS；Bash keyboard fixture 另行明確執行。

Windows release build、Linux executable build 均通過。已原子更新 workspace `ptyra.exe`，SHA-256 `7f83e0ba1b88f57029708f69cd2d357674fb1b0a126ea5da1e96757f184cde1d`，與 `target/release/ptyra.exe` 一致；舊版保留 `target/task234-before.exe`（SHA-256 `17a58387d90c075cd003f1efe9ed478a310386eb80aff6f8ec7c99c43da41371`）。未改使用者 `[shell]` 設定。原子替換因 sandbox 拒絕而在批准後於 sandbox 外執行。

Logs：`target/task234-red.log`、`target/task234-{sync,release}-repeat-*.log`、`target/task234-windows-{workspace,fmt,clippy,release,bash,build}.log`、`target/task234-linux-{workspace,fmt,clippy,build}.log`；並行失敗另存 `target/task234-windows-parallel-failure.log`。未修改 TASK checkbox，未提交 Git／push。Windows 標題列／白色外框不屬本 TASK。

## TASK-246：同一份 TOML 指定 Shell 及 Windows 啟動診斷（2026-12-01）

```text
TASK: TASK-246
Status: TODO（實作及驗證完成；使用者確認啟動錯誤已消失，狀態更新未批准）
Dependencies: satisfied — TASK-098、229、233 均為 [x]
Changed files: src/config{.rs,/shell.rs,/document.rs}, src/main.rs,
  src/pty/windows{.rs,_native.rs,_tests.rs}, src/runtime{.rs,/windows.rs,/windows_tests.rs},
  tests/config_startup.rs, assets/config.{default,example}.toml, README.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline -j 1 shell_config_preserves_program_and_arguments -- --test-threads=1
Result: PASS — 先確認 unknown field 失敗，再實作；Windows／Linux 通過
Workspace tests: PASS — Windows 259 unit、2 integration、2 doc；Linux 378 unit、24 integration、2 doc
Format / Clippy: PASS — 兩平台 fmt、all-targets／all-features Clippy（-D warnings）
Manual / Integration checks: PASS — release cmd／MSYS2 Bash login 雙 Tab；更新後 ./ptyra 自動讀取設定啟動 Bash
Security / Privacy impact: 無新 dependency／production unsafe／網絡；參數不拼接解讀，錯誤僅保留 stage／kind／OS code
Known limitations: 原先 PTY 啟動錯誤未重現，不能宣稱根因已修復；Windows 鍵鼠／IME 仍依 TASK-234–239
Ready for [x]: NO
```

同一份 TOML 新增可選 `[shell]`，`program` 為絕對執行檔路徑，`args` 為原樣傳入嘅字串列表；省略參數為空。Windows 限 `.exe`；拒絕未知欄位、錯誤類型、NUL、超過 256 個參數及超額 UTF-16 長度，底層 PTY 仍執行最終尺寸／command-line／environment 驗證。首次及新增 Tab 使用啟動時載入嘅設定；省略整個區段則保留 Windows `cmd.exe /d` 同 Linux `$SHELL`／`/bin/sh`。Linux Settings 儲存其他欄位時保留 Shell 區段及註解。

後續使用者補充原場景為 WezTerm GUI → Bash → `./ptyra`。以現有 WezTerm CLI 建立獨立測試分頁，由 MSYS2 Bash `--login -ic` 啟動新版，觀察到 Ptyra process，測試分頁最終回報 `PtyraExit=0` 並自行結束。使用者其後確認「依家無左error」；原錯誤根因仍未有重現證據。另回報打字無反應及雙重標題／白色外框：原生 window procedure 尚無 key／text 事件處理，屬未實作 TASK-234；Tab bar 與標準 Win32 caption 同時存在，外觀變更另待批准。以上未作鍵盤、外框或 TASK checkbox 修改。

Windows 保留原有 transactional spawn／rollback，將 `PtySpawnError` 嘅 stage、error kind 同可用 OS code 傳到入口。測試確認不存在 executable 回報 `stage Spawn`／OS error 2，而且不顯示路徑、參數或環境內容；失敗不移除另外兩個活躍 Tabs。HRESULT 非 Win32 facility 嘅數值亦保留供診斷。

原有 root release（SHA-256 `f2c59cbae90ca8d620c52a83ca99e32fb6fe28610b14ff710102533dafd983ea`）由 PowerShell 及 MSYS2 Bash 啟動均保持運行八秒並正常關閉，未重現使用者報錯。Debugger MCP 不可用；以上係真 process 行為，唔以靜態推論作根因。既有 sandbox named-pipe 限制不能直接當成使用者嗰次失敗原因。

`windows_shell_config_starts_tabs_and_reports_spawn_errors` 喺 debug／release 核對兩個真 cmd process、各自 marker、失敗 rollback、預設 Shell 同隱藏 HWND。`windows_msys_bash_login_uses_configured_shell` 需要外部 MSYS2，預設明確 ignored；今次以 `PTYRA_TEST_BASH=C:\msys64\usr\bin\bash.exe` 喺 release 明確執行通過，兩個 Bash `--login` 經各自 ConPTY 接收輸入並產生指定 marker。其餘既有 Windows 可見視窗測試及 Linux EGL／SSH／fish opt-in gates 未另跑。

Windows／Linux 使用 Rust 1.97.1，編譯及測試採單 CPU／job／test thread、`--locked --offline`。Windows release build、Linux executable build 通過。Linux 首輪因環境缺少 `desktop-file-validate` 喺 packaging fixture 失敗；沿用 `target/task225-tools/unpacked/usr/bin` 加入測試程序 PATH 後，完整 workspace 重跑通過，無系統套件安裝或測試放寬。Windows native tests 及 WSL 在 sandbox 外執行。

已建立 `%LOCALAPPDATA%\ptyra\config.toml`，內容為 `program = 'C:\msys64\usr\bin\bash.exe'`、`args = ['--login']` 嘅 `[shell]` 區段；原檔不存在，使用禁止覆寫嘅建立操作。已原子更新 workspace `ptyra.exe`，新版 SHA-256 `17a58387d90c075cd003f1efe9ed478a310386eb80aff6f8ec7c99c43da41371`，原版保留喺 `target/task246-before.exe`。由互動 MSYS2 Shell 執行 `./ptyra`，無額外 config 參數，核對真 Ptyra process 及其指定 Bash child，之後正常關閉；無 `Ptyra:` 啟動錯誤。未提交 Git／push，未改 TASK checkbox。

Logs：`target/task246-{red,config}.log`、`target/task246-windows-{workspace,release,bash,fmt,clippy,build}.log`、`target/task246-linux-{workspace,workspace-missing-tool,fmt,clippy,build}.log`、`target/task246-{baseline,msys-baseline,final-launch}.{out,err}`。

## TASK-233：Windows runtime 接通共用 Tabs／Terminal／OpenGL（2026-11-30）

```text
TASK: TASK-233
Status: DONE
Dependencies: satisfied (TASK-226, TASK-227, TASK-228, TASK-230, TASK-231, TASK-232, TASK-137, TASK-139)
Changed files: src/main.rs, src/lib.rs, src/runtime/{shared*,windows*,sessions,bar,cursor,
  notice,sync,raster,selection_overlay,ime/layout}.rs, src/renderer/{selection,raster,
  raster/preedit,opengl,windows/native}.rs, src/ime{,/layout}.rs, src/window/windows/native.rs,
  src/tabs{,/selection}.rs, src/terminal{,/sync}.rs, src/{clipboard,keymap,kitty/protocol,
  pty/write}.rs, tests/config_startup.rs, README.md, SCOPE.md, DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline -j 1 shared_runtime_routes_windows_and_linux_tabs_identically -- --test-threads=1
Result: PASS — Windows／Linux
Workspace tests: PASS — Linux 357 unit、18 integration、2 doc；Windows 247 unit、1 integration、2 doc
Format / Clippy / Executable build: PASS — 兩平台 fmt、all-targets／all-features Clippy（-D warnings）、executable build
Manual / Integration checks: PASS — Linux headless EGL；Windows 隱藏視窗／ConPTY runtime
Security / Privacy impact: owned handles、有界 waits／PTY／parser；無新增 dependency、網絡或 payload log
Known limitations: 真鍵鼠／Clipboard／IME 待 TASK-234–239；未做正式可見桌面驗收、fractional font scale 或 soak
Ready for [x]: YES — 使用者已批准標記、commit／push
```

使用者批准 TASK-232–233 逐項實作、headless test、標記 `[x]`、commit／push；本節 base commit `1503a1c`。Windows 11 x64 build 26100／MSVC、WSL Ubuntu 24.04.1／GNU、Rust 1.97.1；兩平台順序跑，Windows process affinity 單 CPU、Linux `taskset` CPU 0，Cargo jobs／test threads 都係 1，tests／build／Clippy 使用 `--locked --offline`。無改全域環境或系統設定。

Windows executable 啟動系統 `cmd.exe /d`，接 NativeWindow／WGL、ConPTY、同一個 TabRegistry／parser／core reply FIFO／字型 raster／Tab bar／title／selection／failure notice。新增、切換、關閉 actions 由 runtime fixture 驅動；未實作原生鍵鼠、Clipboard、IME、Linux context menu 嘅 Windows producers。既有 preedit geometry／painting 同 regression 抽離至共用 renderer，真 Windows preedit events 仍屬 TASK-238。Linux entry point、安裝、Wayland adapters 同原有行為保留。

輸出採 bounded round-robin，每輪最多四個 ready sessions；hidden output 繼續送自己嘅 Terminal，同來源 core replies 回同一 FIFO。只有 active content、Tab strip title、focus／geometry／notice／cursor 等可見變化先 damage；sync hold 同 cursor deadline 沿用共用邏輯。原生 size 只由 accepted grid 同步 ConPTY；configure 遇 child exit race 轉入正常 final drain，唔錯誤停另一個 session。關閉後移走 owned PTY，保留 cancelled I/O 至 completion，再釋放；最後 Tab 關閉後唔再用舊 cursor deadline 喚醒 cleanup。

`shared_runtime_routes_windows_and_linux_tabs_identically` 以兩種 fake adapter 跑相同十 Tabs sequence，核對輸出／title／回覆隔離、active-only render、切換、失敗保留其他 Tab、重複 close 同 spawn rollback。`target/task233-red.log` 記錄 shared entry 尚未存在時嘅失敗。

`windows_runtime_headless_shell_tabs_render_and_shutdown` 用五個真 cmd sessions、隱藏 HWND 同真 WGL renderer，檢查各自 marker／OSC title、native window title、grid／PTY size、切換、idle suppression、真 hidden output 唔 redraw、failure notice、逐個 close、另一個 child 仍存活、exit code 7／9、最後 Tab 退出 event loop 同 cleanup。全程 fixture HWND 保持不可見。`windows_runtime_waits_cover_all_tabs_without_idle_polling` 驗 192 個 wait registrations 嘅最後一個能提早喚醒、193 個拒絕及 rollback、移除 registrations 後真正阻塞等待，同 title NUL／過長拒絕。共用 preedit clipping／grid 不變 regression 同 Windows GPU／ConPTY 舊 fixtures 全部保留。

首次完整回歸揭示兩個 fixture 假設過時：native window 可有待處理 wake，不能要求下一次 wait 一定阻塞；舊 Windows startup fixture 假設 executable 永遠失敗，啟動新 runtime 後等待退出。已核對 parent／executable ownership，正常關閉該 fixture 建立嘅可見視窗；新入口測試只跑 invalid arguments／config，驗無 payload disclosure／檔案重寫，成功 runtime 由 hidden fixture 驗。冇將呢次意外開窗當成正式桌面驗收。Debugger MCP 不可用，使用測試結果、process ownership 同事件／耗時記錄核對。

另一次 native fixture 偶發 redraw 由 `target/task233-windows-trace-4.log` 確認：hidden Tab 2／4 輸出同一輪伴隨 active Tab 1 嘅遲到啟動輸出，當時 redraw 正確。測試改為比較 active content epoch／Tab titles／geometry／focus／notice，只在可見狀態無變時要求不繪圖；runtime routing 無因此改動。臨時 metadata trace 已移除，最終完整 Windows workspace／build／Clippy 全部通過。

限制：Windows shared raster 仍用 1–4 整數 scale，fractional DPI 向上取整；只驗 logical／physical 接線，未驗實體多螢幕字型比例。Child exit 後 final drain 上限兩秒，遲到輸出不保留；異常 OS／driver 下 Drop 仍承接 TASK-232 非硬 deadline 限制。OS wait callbacks 只 SetEvent；FFI lifetime、join 同 64 sessions／192 waits 上限見 `DEPENDENCIES.md`。未測 Sway／Fcitx5／Windows IME 真機、舊 Windows、長時間 soak 或效能 benchmark。

Logs：`target/task233-windows-{target,workspace,build,clippy,fmt}.log`、`target/task233-linux-{target,workspace,build,clippy,fmt,egl}.log`。Windows named-pipe headless fixtures 喺 sandbox 外跑；visible-window、Linux owned SSH、fish 等既有 manual gates 保持未完成，Linux offscreen EGL 另行明確執行。

## TASK-232：Windows ConPTY 退出及關閉回收（2026-11-30）

```text
TASK: TASK-232
Status: DONE
Dependencies: satisfied (TASK-230, TASK-025, TASK-134, TASK-135)
Changed files: src/pty.rs, src/pty/{exit,windows,windows_native,windows_pipe,
  windows_shutdown,windows_shutdown_native_tests}.rs, DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline -j 1 windows_conpty_shutdown_is_bounded_and_tab_isolated -- --test-threads=1
Result: PASS — Windows／Linux
Workspace tests: PASS — Windows 236 unit、1 integration、2 doc；Linux 356 unit、18 integration、2 doc
Format / Clippy: PASS — 兩平台 fmt、all-targets／all-features Clippy（-D warnings）
Manual / Integration checks: Windows repeated close／exit code／drain／handle count headless PASS
Security / Privacy impact: 只使用 owned handles；無 worker／新 dependency／payload log／global changes
Known limitations: Pending session 需保留至 completion；Drop／舊 Windows／driver 不提供硬 deadline
Ready for [x]: YES — 使用者已批准標記、commit／push
```

使用者批准 TASK-232–233，逐項執行、驗證、標記及 commit／push；本節只包含 TASK-232。Base commit `732b57b`，環境沿用 TASK-231。兩平台順序執行，Windows process affinity 單 CPU、Linux `taskset` CPU `0`；Cargo jobs／test threads 都係 1，所有 tests／Clippy 用 `--locked --offline`。

`try_wait`／`take_exit_event` 區分 child exit 同 EOF，保留 pipes 供 output drain；共用 Linux 嘅 once-only exit reducer。`begin_shutdown` 係明確 user close／app shutdown 取消入口，`poll_shutdown` 每次只 probe 各 pending operation／child 一次。取消 completion 同 child exit 未確認前保留資源；兩秒未完成回報 TimedOut，可保留 session 後續再確認。確認後關 read／write handles，再關 child／ConPTY；重複關閉安全，exit status 同 child ID 保留供 metadata 查詢。原 Tab 嘅 pending input 不會重送或轉去其他 session。

Fake clock／backend 覆蓋 I/O 完成及 child exit 兩種先後次序、兩者仍 pending、每輪固定 probe 數量、兩秒 timeout、timeout 後完成、取消後 terminate 失敗／retry、重複 close 同另一個 backend 完全未被呼叫。`target/task232-red.log` 記錄尚未實作 lifecycle 時編譯失敗。

Windows `windows_conpty_shutdown_headless` 先等真正 PowerShell 退出，再讀回固定 marker，驗合法 exit code 259、一次性 Tab exit event 同正常回收。持續輸出測試先讀到真正 128 個連續 `x`，再以同一 native overlapped adapter 配合獨立無 reader pipe 保證 pending write；保留原 ConPTY input handle，避免提前造成 EOF。連續 6 次關閉均確認 cancelled I/O、直接 child exit 1、Ptyra process handle count 回到基線；另一個 cmd session 仍執行。既有 spawn 部分失敗、resize、Unicode roundtrip 同 pipe backpressure 全部加跑。

無新增 worker、dependency、global setting 或 payload logging。Explicit shutdown 路徑不阻塞等待 child／I/O；未完成就直接 Drop 仍需等待 kernel cancellation acknowledgement，唔當作安全逾時處理。ClosePseudoConsole 依 build 26100 非同步行為，舊 Windows／異常 driver 無硬 deadline 保證；唔提供 descendant sandbox。API／FFI 理由見 `DEPENDENCIES.md` TASK-232。

Logs：`target/task232-windows-{target,native,workspace,clippy}.log`、`target/task232-linux-{target,workspace,clippy}.log`。Windows native tests 按 TASK-230 named pipe 限制喺 sandbox 外跑；既有 visible window、Linux EGL／owned SSH／fish probes 維持 ignored，未做實體桌面／舊 Windows／長時間 soak。

## TASK-231：Windows ConPTY 同步尺寸（2026-11-30）

```text
TASK: TASK-231
Status: DONE
Dependencies: satisfied (TASK-229, TASK-024, TASK-136)
Changed files: src/pty.rs, src/pty/{resize,windows,windows_resize_tests,
  windows_native,windows_native_tests}.rs, src/runtime.rs, src/tabs.rs,
  src/tabs/resize.rs, DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline -j 1 windows_conpty_resize_tracks_tab_grid -- --test-threads=1
Result: PASS — Windows／Linux
Workspace tests: PASS — Windows 234 unit、1 integration、2 doc；Linux 355 unit、18 integration、2 doc
Format / Clippy: PASS — 兩平台 fmt、all-targets／all-features Clippy（-D warnings）
Manual / Integration checks: Windows 雙 PowerShell headless size queries PASS；Linux 真 PTY resize regression PASS
Security / Privacy impact: 有界尺寸、owned HPCON／child handle、原 Tab grid routing；無 payload log／新 dependency／worker
Known limitations: child exit 可與 resize 競爭；同步 OS API 無硬 deadline；實體 DPI／GUI event 接線未驗
Ready for [x]: YES — 使用者已批准標記、commit／push
```

使用者批准實作、headless test、完成後標記 `[x]`、commit／push。Base commit `76b598d`；Windows 11 x64 build `26100`／MSVC、WSL Ubuntu `24.04.1`／GNU、Rust `1.97.1`。兩平台順序執行；Windows process affinity 單 CPU、Linux `taskset` CPU `0`，Cargo jobs／test threads 全部為 1，使用 `--locked --offline`。

原有 `ResizeState`／公開 result types 移至 `src/pty/resize.rs` 共用，Linux ioctl 行為不變。Windows resize 同 spawn 共用尺寸驗證：正數、各維度不超過 32,767、總 cells 不超過 32,768；API 接收 cells，無 DPI 重複縮放。新增 `TabPtyResize` 同 `sync_pty_size(TabId)`，只讀該 Tab 已通過 reservation／allocation 檢查嘅 grid，核對 adapter ownership；Linux runtime 亦使用同一 routing，保留原有失敗停止該 session 嘅處理。Windows native GUI event 接線仍屬 TASK-233。

`windows_conpty_resize_tracks_tab_grid` 使用 fake apply／liveness：最小 1×1、i16 維度邊界、32,768-cell 邊界、零／溢位／超額拒絕、重複無 I/O、API／wait 錯誤保留舊尺寸、退出後連相同尺寸亦拒絕。兩 Tab 以不同 physical content／font-cell pairs 得到相同已驗證 grid，切 active Tab 不改 resize 目標；一個失敗唔影響另一個，retry 成功、拒絕大 grid、close 同錯誤 adapter TabId 亦覆蓋。呢個係 cells routing 測試，唔係實體 DPI 驗收。`target/task231-red.log` 記錄新 trait／transport resize 未實作時嘅編譯失敗。

`windows_conpty_resize_headless` 啟動兩個真正 PowerShell sessions，以固定 script 呼叫 `[Console]::WindowHeight`／`WindowWidth`，經獨立臨時結果檔比對 24×80 → 30×90 → 12×60。每個 query 使用不同 token，父程序持續 drain ConPTY output；最多等 15 秒，無可見視窗或外部 Shell 設定。只改第一個 session 時，第二個仍回報 24×80；隨後各自縮小，重複 resize 回報 Unchanged。注入 E_ACCESSDENIED 回傳確認 metadata／cache，超額尺寸拒絕，child exit 0 後改變／相同尺寸均回報 NotConnected，而另一個仍能查詢。

新增 FFI、安全界線及 [ResizePseudoConsole](https://learn.microsoft.com/en-us/windows/console/resizepseudoconsole) 依據見 `DEPENDENCIES.md` TASK-231。每次成功 OS 呼叫先更新 cache；失敗由 caller 處理，唔假稱 grid／PTY 已同步。Native API 係同步呼叫，冇硬 deadline；child liveness 同 resize 之間仍有退出競爭。無新增 dependency／worker／payload log／全域設定改動。

Logs：`target/task231-windows-{target,native,workspace,clippy}.log`、`target/task231-linux-{target,workspace,clippy}.log`。Windows headless tests 喺 sandbox 外執行，沿用 TASK-230 named-pipe 權限限制。可見 Windows window、Linux EGL／owned SSH／fish 維持既有 ignored 狀態；未重跑實體桌面 DPI、Sway／Fcitx5、舊 Windows 或長時間 soak。

## TASK-230：Windows ConPTY 有界雙向資料流（2026-11-30）

```text
TASK: TASK-230
Status: DONE
Dependencies: satisfied (TASK-229, TASK-022, TASK-023, TASK-026, TASK-178)
Changed files: Cargo.toml, src/policy_tests.rs, src/pty.rs, src/tabs.rs,
  src/pty/{read,write,windows,windows_io,windows_io_tests,windows_pipe,
  windows_native,windows_native_tests,windows_tests}.rs,
  DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline -j 1 windows_conpty_io_handles_partial_progress_and_backpressure -- --test-threads=1
Result: PASS — Windows／Linux（最後以 windows_conpty filter 一併重跑）
Workspace tests: PASS — Windows 232 unit、1 integration、2 doc；Linux 354 unit、18 integration、2 doc
Format / Clippy: PASS — 兩平台 fmt、all-targets／all-features Clippy（-D warnings）
Manual / Integration checks: Windows overlapped pipes／PowerShell Unicode roundtrip headless PASS
Security / Privacy impact: 有界 buffers／queue、原 Tab routing、完成後回收 FFI 資源；無 worker、payload log 或全域設定修改
Known limitations: Drop 依賴 kernel 取消 acknowledgement；resize／完整退出／GUI runtime 仍屬 TASK-231–233
Ready for [x]: YES — 使用者已批准標記、commit／push
```

使用者批准實作、headless test、完成後標記 `[x]`、commit／push。Base commit `28ece93`；Windows 11 x64 build `26100`／MSVC、WSL Ubuntu `24.04.1`／GNU、Rust `1.97.1`。兩平台順序執行；Windows process affinity 單 CPU、Linux `taskset` CPU `0`，全部 Cargo 使用 `CARGO_BUILD_JOBS=1`／`-j 1` 同 `RUST_TEST_THREADS=1`／`--test-threads=1`。

ConPTY 端用同步 byte pipes，host 端用 overlapped read／write。每 session 各一個 16 KiB operation buffer／completion event，無新增 worker；input 沿用 64 KiB `WriteQueue`，完成後先推進 queue，pending 時只准追加，唔重送。超量 enqueue 整筆拒絕；正常 I/O 永不等待 child，等待交畀現有 Windows event handles。`ReadState` 移至共用檔案，保留每次 16 KiB／四次 EINTR budget 同 Linux EIO→EOF；Windows broken pipe 轉 EOF。既有 `tabs::output` 解除 Linux-only 限制，`PtySession` 直接接入相同 parser／TabId routing／terminal reply queue，每輪最多四個 sessions。唔提前接通 TASK-233 GUI runtime。

Deterministic fake pipe 驗 pending／partial completion、UTF-8 跨 chunk、零進度／broken pipe／錯誤／取消、invalid byte count、64 KiB backpressure、16 KiB submit cap、pending 期間追加輸入同不重送。六個 Tab 每次一 byte 餵入中文，四 sessions budget 中間仍可處理切 Tab；所有 output 留喺原 Tab。既有 shared write／parser／reply tests 亦開始喺 Windows 執行。Test-first log `target/task230-red.log` 記錄尚未提供 transport 時編譯失敗。

原生 `windows_conpty_overlapped_headless` 驗 manual-reset event、分段 UTF-8、真正 broken-pipe EOF、64 KiB pattern 次序、無 reader 時 pending backpressure、取消 completion 同 Drop。`windows_conpty_roundtrip_headless` 經真正 PowerShell／ConPTY 輸入繁中，三-byte output chunks 接共用 parser；確認結果只到原 hidden Tab，active Tab 維持空白，child exit 0、取消後拒絕新 input。既有 cmd／PowerShell spawn、handle inheritance 同多 session cleanup regression 同時執行；無可見視窗。

初次 sandbox 原生測試因 named pipe `AccessDenied` 失敗；sandbox 外通過，無放寬 pipe 權限或 skip。開發中修正 fixture 對空白 grid／重複 activate 嘅錯誤假設；Linux Clippy 發現 Windows-only `Io` stage 未使用，補平台邊界後重跑。FFI buffer 同 OVERLAPPED 以固定 heap／`UnsafeCell` 保存，pending 期間不讀取或重用；安全理由、資源上限及 API 依據見 `DEPENDENCIES.md` TASK-230。

取消只停止後續 I/O，唔撤回已交付 bytes；Drop 會等 kernel 取消 acknowledgement 才釋放記憶體，壞 driver 仍可能拖延清理，唔聲稱硬 deadline。完整 process exit／drain、resize、GUI runtime 分別保留 TASK-232／231／233。Windows 可見 window、Linux EGL／owned SSH／fish 維持既有 ignored 狀態；本次冇另跑 Sway／Fcitx5、實體桌面、舊 Windows 或長時間 soak，headless 唔代替呢啲驗收。

Logs：`target/task230-windows-{native,workspace,clippy}.log`、`target/task230-linux-{target,workspace,clippy}.log`。Cargo tests／Clippy 用 `--locked --offline`；兩平台 Format 用 `cargo fmt --all -- --check`，Clippy 用 `--workspace --all-targets --all-features -- -D warnings`。

## TASK-229：Windows ConPTY 獨立 Shell 啟動（2026-11-30）

使用者批准實作、headless test、完成後標記 `[x]`、commit／push。Base commit `adfefbb`；Windows 11 x64 build `26100`／MSVC、WSL Ubuntu `24.04.1`／GNU、Rust `1.97.1`。兩平台順序執行；Windows process affinity 單 CPU，Linux `taskset` CPU `0`；全部 Cargo 使用 `CARGO_BUILD_JOBS=1`／`-j 1` 同 `RUST_TEST_THREADS=1`／`--test-threads=1`。

```text
TASK: TASK-229
Status: DONE
Dependencies: satisfied (TASK-225, TASK-020, TASK-021, TASK-131)
Changed files: Cargo.toml, src/lib.rs, src/policy_tests.rs, src/pty.rs,
  src/pty/{windows,windows_native,windows_tests,windows_native_tests}.rs,
  DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline -j 1 windows_conpty_spawn_is_tab_owned -- --test-threads=1
Result: PASS — Windows／Linux；test-first 因 native module 尚未實作而編譯失敗
Workspace tests: PASS — Windows 210 unit、1 integration、2 doc；Linux 352 unit、18 integration、2 doc
Format / Clippy: PASS — 兩平台 fmt、all-targets／all-features Clippy（-D warnings）
Manual / Integration checks: Windows cmd／PowerShell／child fixture 原生 headless PASS；無可見視窗
Security / Privacy impact: 明確 application／argv／cwd／environment；禁止無關 handle 繼承；無 payload log、全域設定修改或新增 worker
Known limitations: 只驗 Windows 11 build 26100；byte transport／resize／完整退出流程／GUI runtime 仍屬 TASK-230–233
Ready for [x]: YES — 使用者已批准標記、commit／push
```

Windows `pty::PtySession` 實作既有 `TabPty`，每次 spawn 建立獨立 pipes、HPCON 同 child，保留原 TabId；Linux PTY runtime 不變，Windows pure spawn contract 透過 test-only module 喺 Linux 執行。`default_shell()` 用 `GetSystemDirectoryW` 定位 `cmd.exe /d`，唔讀 SHELL／COMSPEC／PATH 選 Shell。呼叫者明確提供絕對 `.exe`、cwd、argv 同完整 environment snapshot（可由 `std::env::vars_os()` 取得）；失敗唔 fallback 到其他 Shell／工作目錄。

參數以 UTF-16 同 [MS C runtime quoting](https://learn.microsoft.com/en-us/cpp/c-language/parsing-c-command-line-arguments?view=msvc-170) 編碼，application name 另行傳入，冇隱式 `/c`／`-Command`、字串插值或 batch wrapper。呼叫者如明確使用 interpreter code switches，仍須只傳可信 script；唔聲稱 quoting 可以令 Shell code 變成安全資料。Environment 依 Windows ordinal case-insensitive 排序並拒絕重複 key，保留 Unicode、空白同 `=C:`／`=::` 隱藏項目；移除 TERM／COLORTERM／TERMINFO／TERMINFO_DIRS。上限及 FFI ownership 詳見 `DEPENDENCIES.md` TASK-229。

Fake adapter 驗證 7 個資源取得步驟嘅失敗／回收數量同 pipes-before-console 次序、Unsupported、錯誤 stage／TabId、正確 input-read／output-write 配對、cwd／command line／environment、空參數、quotes／backslashes、孤立 surrogate、隱藏環境項目、空 environment 同 20 組 invalid／超限 input。原生 headless fixture 複製測試 executable 到含空格／繁中路徑，child 實際核對 argv、cwd、Unicode environment 同 console stdout；另以固定可信 script 驗 cmd exit 23 同 Windows PowerShell exit 24。兩個同時存在嘅 sessions 有不同 HPCON／PID，關閉其中一個唔影響另一個；unrelated inheritable pipe 喺 child 活躍時仍得到 broken-pipe，證明冇洩漏 writer handle；不存在 executable／cwd 亦正確失敗。

父程序 stdout 被 redirect 時，需要 `STARTF_USESTDHANDLES` 配合 null stdio，先可以正確接到 ConPTY，做法與 [Microsoft Terminal](https://github.com/microsoft/terminal/blob/main/src/cascadia/TerminalConnection/ConptyConnection.cpp) 一致。Drop 先關 pipes、以 owned process handle 終止未退出嘅直接 child，再關 ConPTY；原生測試重現過 child 尚在啟動時漏收 close event，現有 process guard 同 cleanup wait 已覆蓋。依 [ClosePseudoConsole](https://learn.microsoft.com/en-us/windows/console/closepseudoconsole)，build 26100 關閉可非同步；Drop 不提供 graceful exit、output drain 或 descendant sandbox。測試會用獨立 process handle 等待退出後清理臨時目錄；開發期間失敗 fixture 嘅已核實 child／ConHost 同目錄亦已清理。

Windows 預設 workspace 包含既有 window／GPU／font headless regression；可見 window probe 仍 ignored。Linux EGL、owned SSH、fish probes 維持既有 ignored 狀態，本 TASK 冇 renderer 改動，未另跑 EGL 或 Sway／Fcitx5 真機驗收。新 Windows adapter 未接上 app entry；未提供 byte transport 前，child output 填滿 pipe 可以停等，唔代表可用嘅互動 terminal。Logs：`target/task229-red.log`、`target/task229-windows-{target,native,workspace,clippy}.log`、`target/task229-linux-{target,workspace,clippy}.log`。

## TASK-228：Windows 系統字型／TTC／CJK fallback（2026-11-30）

使用者批准實作、headless test、完成後標記 `[x]`、commit／push。Base commit `f3f455e`；Windows 11 x64 build `26100`／MSVC、WSL Ubuntu `24.04.1`／GNU、Rust `1.97.1`。兩平台順序執行，Windows process affinity 單 CPU、Linux `taskset` CPU `0`；全部 Cargo 使用 `CARGO_BUILD_JOBS=1`／`-j 1` 同 `RUST_TEST_THREADS=1`／`--test-threads=1`。

```text
TASK: TASK-228
Status: DONE
Dependencies: satisfied (TASK-225, TASK-032, TASK-033, TASK-034, TASK-168)
Changed files: Cargo.toml, Cargo.lock, src/policy_tests.rs, src/font.rs,
  src/font/load.rs, src/font/windows.rs, src/font/windows/{native,tests}.rs,
  src/runtime/fonts.rs, src/renderer/opengl/gpu_tests.rs, src/renderer/windows/native.rs,
  DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline -j 1 windows_font_discovery_preserves_coverage_and_limits -- --test-threads=1
Result: PASS — Windows／Linux；test-first 因 Entry／load_inventory 尚未實作而編譯失敗
Workspace tests: PASS — Windows 207 unit、1 integration、2 doc；Linux 351 unit、18 integration、2 doc
Format / Clippy: PASS — 兩平台 fmt、all-targets／all-features Clippy（-D warnings）
Manual / Integration checks: Windows 系統字型／Unicode 檔案／真 GPU headless PASS；Linux EGL GLES／GL regression PASS
Security / Privacy impact: 唯讀 registry／本機字型；無字型安裝、Fontconfig subprocess、payload log 或背景網絡
Known limitations: 沿用 ttf-parser 停止維護風險；未驗可見桌面及其他 Windows 版本；完整 runtime 尚待 TASK-233
Ready for [x]: YES — 使用者已批准標記、commit／push
```

`font::windows::load(&Config)` 提供一次性載入 API，供共用 `Raster::new` 套用原有 font size、metrics、cache；沒有提前接通 TASK-233。讀取 HKCU／HKLM Fonts 嘅 `REG_SZ` 安裝記錄，以 UTF-16 保留路徑；system-relative 檔名依 Windows directory API 定位，完整 user-font 路徑亦可讀。`monospace` 使用 Cascadia Mono／Consolas／Courier New 候選，優先繁中 families 再其他 fallback；registry label 只作排序提示，真正 family／TTC face index 依 font metadata。每個檔案選一個 face，TTC 整份 retained bytes 計入上限；相同路徑、已選已知 family 不重複保留。找不到 requested family 或無可用檔案會清楚失敗，缺 glyph 沿用共用 missing-glyph 行為。

Deterministic fixture 在兩平台執行：既有 primary／CJK／combining fonts；測試內組合 TTC，指定 CJK family 必須讀第二個 face；Unicode path、缺檔、壞檔、去重、缺 family／glyph、候選 64、faces 16、collection 32、總 bytes 同 Vec capacity accounting 均驗證。原 Linux `read_bounded` 原樣移入 `font/load.rs` 共用，保留 partial read／EINTR／bounded capacity 行為，Linux Fontconfig 選擇流程不變。

Windows 預設 workspace 包含兩個 native headless checks：`windows_system_fonts_headless` 用真 registry／系統 fonts，驗 `A繁體中文e + U+0301` coverage、18px metrics／scale 2；本機載入 6 faces、50,259,696 bytes（低於 48 MiB），不代表 process RSS。臨時 Unicode 目錄／TTC 檔案驗真檔案讀取，超過單檔 32 MiB 拒絕，fixture 清理自身檔案；不寫系統字型或 registry。`windows_system_fonts_render_headless` 將系統 fonts（default monospace、18px）交畀 TASK-227 隱藏 HWND／Intel UHD 630 GL 3.3，scale 1／2 比對 CJK、combining、SGR、cursor、overlay、image 同 frozen selection pixels；無可見視窗或 activation。需要具備本機 CJK fonts 同可用圖形 session，唔以 skip 冒充 PASS。

Linux 同時重跑 `LIBGL_ALWAYS_SOFTWARE=1 cargo test --lib --locked --offline -j 1 opengl_profiles_match_cpu_terminal_pixels -- --ignored --test-threads=1`，GLES 3.0／GL 3.3 共用 fixture 通過。Windows 可見 window probe、Linux owned SSH／fish probes 本次仍 ignored；Sway／Fcitx5、實體跨螢幕同可見字型品質未重驗。Log：`target/task228-red.log`、`target/task228-windows-{native,target,workspace,clippy}.log`、`target/task228-linux-{target,workspace,pixels,clippy}.log`。

依賴／FFI／資源上限詳見 `DEPENDENCIES.md` TASK-228。重新查核完整 RustSec snapshot `05e4504a7e156a2c313ce29dd5b4c15cd76ce1dc`：`ttf-parser 0.25.1` 嘅 [RUSTSEC-2026-0192](https://github.com/RustSec/advisory-db/blob/05e4504a7e156a2c313ce29dd5b4c15cd76ce1dc/crates/ttf-parser/RUSTSEC-2026-0192.md) 為 unmaintained、無 patched version，沿用 TASK-126 已知風險；不是「無漏洞」結論。API 依據：[RegEnumValueW](https://learn.microsoft.com/en-us/windows/win32/api/winreg/nf-winreg-regenumvaluew)、[Windows font registry](https://learn.microsoft.com/en-us/windows/win32/gdi/font-installation-and-deletion)、[GetWindowsDirectoryW](https://learn.microsoft.com/en-us/windows/win32/api/sysinfoapi/nf-sysinfoapi-getwindowsdirectoryw)。

## TASK-227：Windows WGL／共用 renderer／headless GPU（2026-11-30）

使用者批准本 TASK 實作、headless test、完成後標記 `[x]`、commit／push，另批准核對及更新 TASK-224 狀態。全部 build／tests 順序執行：Windows process 單 CPU affinity；Linux `taskset` CPU `0`；`CARGO_BUILD_JOBS=1`、`-j 1`、`RUST_TEST_THREADS=1`、`--test-threads=1`。Base commit `6bc9877`；環境沿用 TASK-226。

```text
TASK: TASK-227
Status: DONE
Dependencies: satisfied (TASK-224 經批准核對並更新；TASK-226 已完成)
Changed files: Cargo.toml, src/policy_tests.rs, src/renderer.rs,
  src/renderer/opengl.rs, src/renderer/opengl/gpu_tests.rs,
  src/renderer/windows.rs, src/renderer/windows/native.rs,
  src/window/windows/native.rs, tests/opengl_render.rs（移至共用 unit fixture）,
  TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline -j 1 windows_gl_context_preserves_renderer_lifecycle -- --test-threads=1
Result: PASS — Windows／Linux；test-first 缺少實作時編譯失敗，實作後通過
Workspace tests: PASS — Windows 204 unit、1 integration、2 doc；Linux 350 unit、18 integration、2 doc
Format / Clippy: PASS — 兩平台 fmt、all-targets／all-features Clippy（-D warnings）
Manual / Integration checks: Windows 真 GPU 隱藏 HWND 像素及 swap PASS；Linux EGL GLES／GL 像素 PASS
Security / Privacy impact: WGL FFI 限 thread-bound adapter；資源有界；無 CPU fallback、payload log 或背景連線
Known limitations: 未驗可見 compositor 畫面、實體跨螢幕 DPI、其他 GPU／driver、長時間 soak；完整 Windows runtime 屬 TASK-233
Ready for [x]: YES — 使用者已批准標記、commit／push
```

Windows `windows_gl_headless_pixels_and_cleanup` 喺預設 workspace 執行：不呼叫 ShowWindow、不 activation，前後核對 `IsWindowVisible == 0`。實際 driver 回報 `Intel(R) UHD Graphics 630`、`3.3.0 - Build 31.0.101.2115`，核對 core profile；硬件 fixture 拒絕 GDI Generic／llvmpipe／softpipe。比對真正 GPU framebuffer 嘅 CJK、combining、SGR、cursor、solid overlay／invert、RGBA 圖片及 GPU-local frozen selection；scale `1/1/2/1`、client `192×96`／`256×128`。每次畫完成功 swap；idle 不執行 draw closure。六個建立階段注入失敗，驗 owned HWND 已銷毀、原有另一個 context／DC 已還原；draw 失敗鎖定、不重試。最小化／restore 抑制由共用 fake lifecycle 驗證，真 OS 最小化由既有 `windows_native_window_headless` 在非 input desktop 驗證，兩者唔冒充 GPU 最小化畫面驗收。

初次嘗試喺獨立非 input desktop 跑 GPU：`wglCreateContext` 成功，但 `wglMakeCurrent` 回傳 `0`，`GetLastError == 0`；sandbox 外亦失敗。同一 adapter 喺原 desktop 嘅完全隱藏 HWND 像素通過，故 GPU fixture 採後者。此 headless 方法仍需要可用 Windows 圖形 session／OpenGL driver，無 display session 嘅 service／CI 未驗；唔改用軟件 backend 或 skip 冒充 PASS。

Linux 原 `tests/opengl_render.rs` 移入 `src/renderer/opengl/gpu_tests.rs`，兩平台使用同一 fixture，無擴大 renderer public API。明確執行 `LIBGL_ALWAYS_SOFTWARE=1 cargo test --lib --locked --offline -j 1 opengl_profiles_match_cpu_terminal_pixels -- --ignored --test-threads=1 --nocapture`：GLES 3.0／desktop GL 3.3 core PASS。這係 Mesa software EGL correctness 比對，唔當作 Linux 硬件效能結果。Windows 可見 lifecycle probe、本次 Linux owned SSH／fish probes 保持 ignored、未重跑；Linux EGL 預設 ignored 已另跑。Log：`target/task227-windows-{target,workspace,clippy}.log`、`target/task227-linux-{target,pixels,workspace,clippy}.log`。

FFI ownership：`Window` 擁有 `NativeWindow`，沿用其不可跨 thread 移動嘅限制；`CS_OWNDC`／clip styles 及每 HWND 一次 pixel format。建立 bootstrap 後要求 WGL 3.3 core，缺 driver／extension 清楚失敗。Drop 先在 own context 釋放 GL objects，再刪 contexts、釋放 DC borrow，最後銷毀 HWND；每個建立失敗點同樣經 RAII 回收。若 own context 無法 current，放棄 GL IDs，由 context destruction 回收，避免喺另一個 context 刪錯 object。借用嘅原 current context 由 guard 還原；不公開 raw HWND／HGLRC。

Dependency：只開啟既有 Windows-only `windows-sys 0.61.2` 嘅 `Win32_Graphics_OpenGL`，無新增 crate／version，`Cargo.lock` 不變；用途係系統 `opengl32.dll` WGL bindings。授權、維護來源及同日 RustSec review 沿用下方 TASK-226 記錄。API 依據：[SetPixelFormat](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-setpixelformat)、[wglCreateContext](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-wglcreatecontext)、[wglGetProcAddress](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-wglgetprocaddress)。無安裝 driver、系統套件或修改全域設定。

TASK-224 狀態核對：`47d9380` 已實作 Linux mandatory EGL、共用 GL draw、GPU selection snapshot 及明確 EGL unavailable；依賴 TASK-030／126／167／196／197 全部 `[x]`。下方原有記錄涵蓋 AMD RX 6600 headless Sway、Fcitx5、EGL unavailable；本次核對並沿用該證據，另重跑當前 workspace、fmt／Clippy、擴充共用 EGL 像素 fixture。使用者已明確批准更新 checkbox；本次無重跑真 Sway／Fcitx5，無新增 Linux runtime 改動。

## TASK-226：Windows 原生視窗／DPI／headless（2026-11-30）

使用者已批准實作、完成後標記 `[x]`、commit／push，並補充 Windows 亦須 headless test。Build／tests 順序執行：Windows process affinity `1`；Linux `taskset` CPU `0`；兩邊 `CARGO_BUILD_JOBS=1`、`-j 1`、`RUST_TEST_THREADS=1`、`--test-threads=1`。喚醒測試嘅 helper thread 亦受同一 process CPU affinity 限制。

```text
TASK: TASK-226
Status: DONE — 實作及本 TASK 驗證完成，使用者已批准更新 checkbox
Dependencies: satisfied (TASK-225, TASK-010, TASK-015)
Changed files: Cargo.toml, Cargo.lock, src/lib.rs, src/policy_tests.rs, src/window.rs,
  src/window/windows.rs, src/window/windows/native.rs, AGENTS.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline -j 1 windows_window_events_preserve_focus_and_geometry -- --test-threads=1
Result: PASS — Windows／Linux；test-first 因尚未實作 WindowState／Message 而編譯失敗，實作後通過
Workspace tests: PASS — Windows 202 unit（包括 native headless）、1 integration、2 doc；Linux 349 unit、18 integration、2 doc
Format / Clippy: PASS — Windows／Linux fmt 及 all-targets／all-features Clippy（-D warnings）
Manual / Integration checks: Windows 非 input desktop headless PASS；可見原生視窗自動化驗收 PASS；實體跨螢幕 DPI NOT RUN
Security / Privacy impact: Win32 FFI 限 adapter／native fixture；有界事件及幾何；無 payload log、背景連線或系統設定修改
Known limitations: 尚未接通 Windows 完整 runtime／OpenGL／ConPTY／原生輸入／Clipboard／IME；headless 不代表 GPU 或實體 DPI 驗收
Ready for [x]: YES — 使用者已批准完成後標記 [x]、git commit 同 push
```

環境沿用 TASK-225：Windows 11 x64 build `26100`／MSVC、WSL Ubuntu `24.04.1`／Linux GNU、Rust `1.97.1`；base commit `a170dff`。WSL 只驗 Linux，Windows adapter 同 headless 均喺 Windows 原生執行。

實作與驗證邊界：

- `WindowEvent` 帶 `WindowId`，接入共用 `AppEvent` 路由；native APIs 只喺 Windows module。保留 Linux Wayland 路徑及 Windows main 嘅 unavailable 診斷，完整 app 接線屬 TASK-233。
- Fake sequence 驗 focus epoch／切 Tab 舊輸入失效、close／destroy 去重、事件順序、96／120／144 DPI、logical／physical client 座標、零尺寸、超額尺寸及 queue overflow。事件最多 256；沿用 Linux surface 嘅 4 Mi-pixel budget。零尺寸／最小化回傳無 framebuffer size；此 TASK 本身不配置 framebuffer。
- Native adapter 使用 `GetClientRect`，唔依賴 WM_SIZE 嘅 16-bit dimensions；DPI 變更採用建議 RECT，thread DPI context 操作後還原。錯誤鎖定並回報，唔繼續提供假成功。
- `MsgWaitForMultipleObjectsEx(INFINITE)` 等待 OS messages 或 auto-reset event；每輪最多 dispatch 64 個 queued messages。測試驗延後工作喚醒，以及 `PeekMessageW` 回傳零時仍可能 dispatch sent message 嘅邊界。
- `windows_native_window_headless` 納入預設 workspace。建立獨立 Win32 desktop、核對 `UOI_IO == 0`，不要求 `DESKTOP_SWITCHDESKTOP` 權限、不呼叫 SwitchDesktop；在該 desktop 執行真視窗 create／move／resize／focus／minimize／restore／close／destroy，另注入 DPI message。完結後還原 thread desktop、關閉 handle；測試錯誤亦經 unwind cleanup。
- `windows_native_window_lifecycle` 係可見視窗 probe，預設 ignored，已明確執行通過：`cargo test --lib --locked --offline -j 1 windows_native_window_lifecycle -- --ignored --test-threads=1 --nocapture`。可見同 headless probe 共用同一 lifecycle fixture；DPI message injection 不冒充實體跨螢幕測試。

FFI ownership：HWND 同 callback state 由建立佢嘅 UI thread 擁有，`NativeWindow` 不可跨 thread 移動；Box 保持 USERDATA 地址穩定，WM_NCDESTROY 清除指標，所有可能 re-enter Win32 嘅呼叫前釋放 RefCell borrow。DestroyWindow 完成後先釋放 state；異常 teardown 先移除 callback 指標。Wake 使用 `Arc<OwnedHandle>`，唔 post 去可能重用嘅 HWND；測試包括 window drop 後保留 wake handle。Headless desktop 僅 fixture 使用，借用嘅原 desktop handle 不關閉。

Dependency review：將原有 transitive `windows-sys =0.61.2` 設為 Windows-only direct dependency，無新增 package version；`Cargo.lock` 只增加 root dependency edge。用途係 Microsoft Win32 bindings（視窗、DPI、wait/event、test desktop），授權 `MIT OR Apache-2.0`，維護來源為 [Microsoft windows-rs](https://github.com/microsoft/windows-rs)。2026-11-30 讀取完整 [RustSec advisory-db](https://github.com/RustSec/advisory-db/tree/05e4504a7e156a2c313ce29dd5b4c15cd76ce1dc) tree，revision `05e4504a7e156a2c313ce29dd5b4c15cd76ce1dc`，`windows-sys`／既有 `windows-link 0.2.1` 無 advisory entry；唔等於完整 workspace vulnerability audit。OSV endpoint 因 proxy 502 未能使用，冇寫成 PASS。

API 依據：[WM_DPICHANGED](https://learn.microsoft.com/en-us/windows/win32/hidpi/wm-dpichanged)、[MsgWaitForMultipleObjectsEx](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-msgwaitformultipleobjectsex)、[SetThreadDpiAwarenessContext](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setthreaddpiawarenesscontext)、[Win32 desktops](https://learn.microsoft.com/en-us/windows/win32/winstation/desktops)。

最後檢查使用 `cargo fmt --all -- --check` 同 `cargo clippy --workspace --all-targets --all-features --locked --offline -j 1 -- -D warnings`。Windows headless 喺 workspace 正常執行，唔係 skip；可見 probe 嘅 ignored 已另跑。Linux 3 項既有 ignored（owned SSH、EGL pixel comparison、fish prompt）未重跑；真 Sway／Fcitx5、Windows GPU／IME 及長時間 soak 不屬本 TASK 驗收。Log：`target/task226-windows-workspace.log`、`target/task226-linux-target.log`、`target/task226-linux-workspace.log`。Linux 重用 TASK-225 嘅本地 `desktop-file-validate` 解壓目錄，無安裝系統套件。

## TASK-225：Linux／Windows 平台編譯邊界（2026-11-30）

使用者批准本 TASK 實作，並限制一個 CPU。Windows shell／child 使用單一 CPU affinity mask `1`；Linux shell／cargo／rustc 使用 `taskset` CPU `0`，已唯讀核實。全部 Cargo checks 用 `CARGO_BUILD_JOBS=1`／`-j 1`，測試使用 `RUST_TEST_THREADS=1`／`--test-threads=1`，兩平台順序執行。

驗證環境：Windows build `26100`、`x86_64-pc-windows-msvc`；現有 WSL Ubuntu `24.04.1 LTS`、`x86_64-unknown-linux-gnu`；兩邊 Rust `1.97.1`。Base commit `47d9380` 加工作目錄改動。WSL 只用作 Linux native 驗證，Windows tests 喺 Windows 原生執行；未安裝或修改任何系統設定。

```text
TASK: TASK-225
Status: DONE — 實作及本 TASK 驗證完成，使用者已批准更新 checkbox
Dependencies: satisfied (TASK-001, TASK-004, TASK-005)
Changed files: src/main.rs, src/lib.rs, src/tabs.rs, src/tabs/tests.rs,
  examples/renderer_probe.rs, tests/config_startup.rs, tests/benchmark.rs,
  SCOPE.md, AGENTS.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline -j 1 platform_boundaries_preserve_shared_core -- --test-threads=1
Result: PASS — Windows／Linux 各 1；test-first Windows workspace 因 main 引用 Linux-only runtime／install 而編譯失敗，隔離後通過
Workspace tests: PASS — Windows 200 unit、1 integration、2 doc；Linux 348 unit、18 integration、2 doc，另有 3 項既有 ignored
Format / Clippy: PASS — Windows／Linux 均通過 fmt 同 all-targets／all-features Clippy（-D warnings）
Manual / Integration checks: Windows unsupported entry／renderer probe 明確失敗；Linux PTY／Clipboard FD／packaging PASS；真 desktop／GPU／IME NOT RUN
Security / Privacy impact: 無新 Cargo／runtime dependency、unsafe、payload log 或背景連線；不執行 Windows install／config／runtime
Known limitations: Windows GUI／ConPTY／原生 Clipboard／IME 未實作；Windows-only dead_code lint 暫時豁免，TASK-233 移除
Ready for [x]: YES — 使用者已明確批准標記 [x]、git commit 同 push
```

平台盤點同最小改動：

| 範圍 | 實際處理 |
|---|---|
| Cargo dependencies | 保留既有 Linux target dependencies，`Cargo.toml`／`Cargo.lock` 無改動；Windows dependency tree 無 Wayland、glutin、nix 或 Fontconfig。兩邊首次 cache 缺少既有依賴，下載 locked versions 後其餘 checks 用 offline。 |
| Module exports | `runtime`、`pty`、`shell`、`install`、`tabs::output` 保留既有 Linux gate；core／Tabs／renderer 仍喺兩邊編譯。`SelectionAction` 只喺 Linux callers 或共用 tests 匯出。 |
| Entry／example | Linux main／install 路徑不變；非 Linux 入口在讀取 config／install 前以錯誤退出。`renderer_probe` 只喺 Linux 呼叫 Wayland/EGL runtime，Windows build 後執行回報 unsupported（exit 1）。唔宣稱 Windows app 可用。 |
| Native fixtures | 保留既有 Linux PTY／FD／packaging／EGL gates；Wayland config startup 同匯入 Unix tty／procfs 嘅 Python benchmark harness 明確限 Linux。Windows 新增入口錯誤檢查；共用 Rust tests 沒有整批跳過。 |
| Shared reducer fixture | 沿用 FakePty／TabRegistry，驗繁體中文 hidden-tab output、錯誤 TabId 拒絕、child-exit effect、重複／已關 Tab 事件同其他 Tab 隔離；相同 fixture 喺兩個 native targets 執行。 |
| Lint 邊界 | Windows 尚無 runtime callers，暫容許 library `dead_code`；Linux 仍保留原有 strict lint，其餘 warnings 兩邊均作錯誤。唔將共用 helper 刪除、改成 public 或加假呼叫去湊過檢查。 |

Windows 額外 checks：`cargo clippy --workspace --all-targets --all-features --locked --offline -j 1 -- -D warnings`；`cargo build --example renderer_probe --features gles-probe --locked --offline -j 1`；Windows native dependency tree 檢查。測試／診斷 executable 唔係已交付 Windows GUI。

Linux 使用 `CARGO_TARGET_DIR=target/task225-linux`。第一次完整回歸喺 `tests/packaging.rs` 因缺少 `desktop-file-validate` 失敗；從 Ubuntu 套件來源下載 `desktop-file-utils=0.27-2build1`，只解壓至 `target/task225-tools/unpacked`，再以該 `usr/bin` 加入測試程序 PATH，重跑全部 workspace 通過。冇安裝系統套件或放寬測試 assertion。最後以 fail-fast shell 明確核對 workspace／fmt／Clippy 各自成功，外層 exit 0；workspace log：`target/task225-linux-workspace.log`。

Linux 3 項既有 ignored 保持未執行：owned OpenSSH session、Mesa EGL pixel comparison、fish prompt regression。呢啲同真 Sway／Fcitx5／Windows GUI 驗收唔屬 TASK-225 編譯邊界交付，冇冒充 PASS 或更新其 gates。Clippy 包括 renderer-probe／gles-probe features，Linux runtime 同例子均編譯檢查。

## TASK-224: OpenGL-only Linux runtime (2026-11-30)

The Linux app presents via Wayland/EGL unconditionally. It no longer allocates a CPU-composited SHM frame or switches to CPU rendering for menus, paste confirmation, selection, preedit, notices, or Kitty graphics. Selection freeze is a bounded GPU-local copy with no readback; decoded image data uses a transient texture. CPU raster remains the fixture and legacy comparison reference. EGL initialization failure exits with an explicit error before spawning a shell.

Verification covers workspace, format and Clippy, an AMD RX 6600 headless Sway run (text/styles, image placement, native menu, HiDPI, frozen selection, paste, keyboard and reconnect), an explicit missing-EGL run, a private Fcitx5 Cangjie session, and an EGL pixel comparison for both desktop OpenGL 3.3 core and GLES 3.0. The Windows library target shares the drawing code; a native Windows window, WGL, ConPTY and Windows input remain out of scope. No physical desktop long soak or 4K result is claimed.


## TASK-224: Earlier opt-in prototype benchmark (2026-11-30)

The shared terminal-grid raster, glyph masks and GL batches build without a Wayland dependency on the Windows target. Linux connects the same renderer to an EGL Wayland window. OpenGL is opt-in at build and run time; CPU/wl_shm remains the default. The GL path draws glyph masks directly (no CPU-frame upload or production readback). Visible menus, selection, preedit, notices and Kitty image placements use the existing CPU renderer; a lost/invalid GL backend falls back for the remainder of that run.

- Workspace suites passed with default CPU (390 tests, 2 opt-in ignored) and with OpenGL enabled (392 tests, 3 opt-in ignored). Format and Clippy with warnings denied passed on both Linux configurations. The opt-in desktop/GLES pixel test was also run explicitly and passed.
- Deterministic atlas bounds/reuse and failed-backend checks pass. The Mesa pbuffer test compares OpenGL ES 3 and desktop OpenGL 3.3 core output with the CPU reference, including scale changes, CJK, combining marks, styles and cursor.
- On owned headless Sway, the actual OpenGL path passed synthetic-font CJK and style pixels, scale 1/2/1, cursor blink/focus, Tab switching, graphical menus, Kitty image fallback, and Wayland reconnects. A separate run forced EGL unavailable and confirmed CPU rendering, input and reconnect. In a private headless Sway/Fcitx5 session, Cangjie preedit, exact Chinese commit, focus reset, IME restart and Tab isolation passed.
- Windows target: `cargo check --offline --features opengl --target x86_64-pc-windows-gnu --lib` checks the shared library. No Windows native window, WGL presentation, keyboard/IME, clipboard, fonts or ConPTY was implemented or run.

### Same-machine scrolling comparison

Ubuntu 24.04.4, headless Sway 1.9 / wlroots 0.17.1, Mesa with AMD Radeon RX 6600 (radeonsi). Release build, identical fixed fonts and input, one Tab, 2 s warmup and 8 s sample per case, same 2-CPU affinity. CPU use is percent of one core; PSS and frame-submission time are means. Frame counts include startup/warmup; the timing is not display latency.

| Viewport | CPU usage: SHM → GL | Draw/submit: SHM → GL | PSS: SHM → GL | Frames: SHM → GL |
| --- | ---: | ---: | ---: | ---: |
| 1920×1080 | 51.6% → 11.1% | 8.13 → 1.40 ms | 17.4 → 57.3 MiB | 605 → 605 |
| 2560×1440 | 72.7% → 12.7% | 11.75 → 1.74 ms | 25.0 → 59.0 MiB | 603 → 604 |

Linux DRM reported about 42 / 63 MiB resident VRAM for GL at these sizes; CPU SHM GPU memory was NOT AVAILABLE. An additional llvmpipe comparison showed higher CPU and fewer frames for software GL than SHM. This is a synthetic scrolling comparison, not desktop end-to-end or long-soak acceptance. Full 3840×2160 is outside the current 4,194,304-pixel surface cap and was not tested. No user installation or default change. TASK-224 remains unchecked pending approval to close.


## TASK-201（2026-11-13）

```text
TASK: TASK-201
Status: BLOCKED — 實作同目標測試完成；既有 packaging regression 令完成檢查未能全 PASS
Dependencies: satisfied (TASK-141, TASK-142, TASK-143, TASK-144, TASK-146, TASK-153, TASK-155, TASK-159)
Changed files: src/terminal.rs, src/tabs.rs, src/tabs/selection.rs,
  src/runtime.rs, src/runtime/{selection,selection_overlay,clipboard,keyboard,notice,pointer}.rs,
  tests/native_runtime.py, tests/native_selection_snapshot.py,
  README.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace runtime_selection_snapshot_survives_output
Result: PASS — test-first 喺 output 後 release 失敗；snapshot 實作後通過
Workspace tests: FAIL — 340 unit PASS；17 integration PASS、1 FAIL、1 ignored；2 doc PASS
Format / Clippy: PASS — cargo fmt --all -- --check；cargo clippy --workspace --all-targets -- -D warnings
Manual / Integration checks: PASS — 獨立 headless Sway snapshot、mouse、history、Copy/Primary、paste、sync 同 Fcitx5 probes
Security / Privacy impact: 無新 dependency、unsafe、背景連線或 payload log；snapshot 同保留文字有界
Known limitations: 真 desktop byobu 操作 NOT RUN；未更新已安裝 binary；既有 packaging failure 未改
Ready for [x]: NO — workspace 未全 PASS；Checkbox 維持 [ ]
```

拖曳只複製可見 grid（最多 32,768 cells）同一份有界 frame（最多 16 MiB），唔複製全部 scrollback。
PTY 繼續 parse output 同回覆 queries。放手後丟棄 frozen grid/frame，畫最新內容，只保留選中原文。
保留文字受 `clipboard_bytes` 同跨 Tabs 合計 16 MiB 上限約束；新 selection／Tab close 釋放舊文字。
Copy／Primary 共用原文 extraction。Copy serial／payload limit 錯誤唔消耗已保留文字；無 silent truncation。
Live highlight 仍會喺內容改變後消失，避免高亮更新後嘅另一段文字；已保存嘅 Copy 內容唔受影響。
Snapshot 遇到 focus、Tab、scroll、resize、screen/reset 或 session failure 會取消；完成嘅文字仍屬原 Tab。

英文 UI：`Selecting. View paused; output continues.`、`Selection saved. Ctrl+Shift+C to copy.`、`Copied.`。
自訂 Copy binding 用 `Selection saved. Use your Copy shortcut.`，避免顯示錯誤 shortcut。
錯誤沿用 fixed metadata notices，唔顯示或記錄 Clipboard／PTY 文字。

驗證平台：Ubuntu `24.04.4 LTS`、Sway `1.10.1-fde480b`、headless／pixman、Fcitx5 `5.1.7`、Rust/Cargo `1.97.1`。
Base commit：`5cf4423` 加本次工作目錄改動。
`./build.sh` PASS，產物係 repo 嘅 `ptyra` 同 `target/release/ptyra`；冇執行 install。

- `PTYRA_TEST_SELECTION_SNAPSHOT=1 PTYRA_TEST_MOUSE=1 PTYRA_TEST_HISTORY=1 PTYRA_TEST_HISTORY_SELECTION=1 python3 tests/native_runtime.py target/debug/ptyra`：PASS。
  真 pointer 拖曳期間，compositor pixels 保持原色；PTY 反覆覆寫文字仍回覆 queries；放手恢復新色。
  延後 Copy／Primary 都係原本中文同 combining bytes；英文 saved／copied notice 同底部提示 pixels 通過。
- `PTYRA_TEST_SELECTION_SNAPSHOT=1 PTYRA_TEST_SYNC=1 python3 tests/native_runtime.py target/release/ptyra`：PASS。
  Clipboard notice 同 receive probes 分開跑。
  初次合併 notice／receive flags，兩者需要嘅 16-byte／131072-byte limits 衝突，失敗屬 fixture 設定；分開重跑通過。
- `PTYRA_TEST_CLIPBOARD_NOTICE=1`：PASS；empty／non-text／cap／UTF-8／owner-loss／EPIPE 提示同恢復。
- `PTYRA_TEST_CLIPBOARD_RECEIVE=1 PTYRA_TEST_PRIMARY=1 PTYRA_TEST_PASTE_CANCEL=1`：PASS；exact bytes、framing、backpressure、多行確認、focus／Tab cancellation。
- `tests/native_ime.py target/release/ptyra /tmp/ptyra-task201-ime.png --tabs --kitty`：獨立 Fcitx5／Cangjie session PASS。
  原 harness 兩次喺 Sway IPC startup 提前退出。臨時 runner 只為 `swaymsg get_version` 加最多五秒 readiness retry，再執行原 probe。
  冇修改 IME harness、使用者設定或現有 desktop session；驗證 preedit、exactly-once commit、Tab/focus isolation、legacy／enhanced Kitty 同 restart。

唯一 workspace failure 係 `tests/packaging.rs:61` 嘅 `install_script_registers_launcher_and_icon`。
測試期望安裝後有 `custom data/terminfo/p/ptyra`，但檔案不存在。
用 `git archive HEAD` 喺 `/tmp/ptyra-task201-baseline-0o72tk4a` 建立原始副本，重跑同一測試亦喺同一行失敗。
相關安裝 source 同 packaging test 今次冇改；唔將其他 TASK 嘅修正混入 TASK-201。
最終 workspace log：`/tmp/ptyra-task201-workspace.log`。

## TASK-199（2026-11-13）

```text
TASK: TASK-199
Status: DONE
Dependencies: satisfied (TASK-106, TASK-149, TASK-160, TASK-175, TASK-179)
Changed files: src/runtime/ime.rs, src/runtime/ime/malformed_tests.rs,
  README.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline runtime_malformed_events_remain_bounded_and_isolated
Result: PASS — fixed seed 重播兩次；test-first 缺少 corpus，fixture ID 重用修正後通過
Workspace tests: PASS — all-features；336 unit、17 integration、2 doc；1 optional fish ignored
Format / Clippy: PASS — all-targets / all-features
Manual / Integration checks: deterministic fake adapters；真 120 秒五 Tabs soak 另見 TASK-198
Security / Privacy impact: 只新增 tests；無新增 runtime log/dependency/unsafe
Known limitations: 固定 corpus 唔係全面 fuzz；Wayland wire decoder／kernel races 未覆蓋
Ready for [x]: YES
```

256 組 event sequences、serial 0/MAX 邊界、現有 malformed byte corpus 同 128 組 seeded byte streams，各重播兩次。
覆蓋 Clipboard device generation、offer object reuse、stale readiness、FD cancellation、EINTR 每次最多四次、UTF-8／byte limits。
IME 測錯誤 preedit cursor、oversized commit、future/old done、切 Tab 後再返回、exactly-once commit、pending paste epoch。
PTY 測 duplicate/unknown ready IDs、四個 reads 上限、query flood／64 KiB FIFO、錯誤來源／長度／OSC、source failure cleanup。
健康 Tab 嘅 grid 同 input 不變；關閉 Tab ID 不可重用，stale readiness 無 dispatch。
Output/configure caps 保持 bounded；冇聲稱固定 fixtures 可以證明任意輸入都安全。
證據：`/tmp/ptyra-t199-{red,test,workspace}.log`、`/tmp/ptyra-final-clippy.log`。

最終 SHM 額外 regression：CJK／combining／styles compositor pixel checks PASS。
合併 fonts/styles/scale 初次 run 出現 timeout；screenshot 證實 headless software cursor 遮住取樣格。
`tests/native_scale.py` 加一行移開 fixture pointer，重跑完整合併 run PASS。
同時通過 output move/removal、mouse、CJK Copy、Tab click、keyboard/focus、reconnect 同正常 exit。
證據：`/tmp/ptyra-t196-native-final.log`；日常 desktop acceptance gates 不變。

三份量測已保存喺 `target/benchmarks/task-196-199/`：`renderer-shm.json`、`renderer-amd.json`、`soak.json`。
`target/` 係本機產物，唔提交 Git；每份 JSON 都保留當次 binary／harness hashes，同執行環境。

## TASK-198（2026-11-13）

```text
TASK: TASK-198
Status: DONE
Dependencies: satisfied (TASK-135, TASK-152, TASK-175, TASK-179, TASK-195)
Changed files: tools/soak.py, tools/soak_session.py, tests/soak_runner.py,
  tests/benchmark.rs, README.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline soak_runner_records_failures_and_cleanup
Result: PASS — 3 deterministic fake process/clock checks；test-first missing runner 後通過
Workspace tests: PASS — 335 unit、17 integration、2 doc；1 optional fish ignored
Format / Clippy: PASS
Manual / Integration checks: 五 Tabs，seed 198，120.022 秒／571 operations／106 samples，cleanup PASS
Security / Privacy impact: 私有 Sway/D-Bus/Fcitx5；固定 workload；只記錄 metadata；無新 dependencies/unsafe
Known limitations: 短測試唔係長期驗收；未跑場景獨立記錄；無自動判斷 leak slope
Ready for [x]: YES
```

30 秒 smoke 完成 149 operations；最終 120 秒完成 output 81、resize 82、switch 82、reopen 82、input 81、Clipboard 81、IME 82 次。
同一 Ptyra process，samples 全部維持五個 children；Ptyra FD count 首／尾／peak 都係 11。
PSS 首 6,857,728 bytes，尾／peak 22,656,000 bytes；包含初次 history/glyph/cache 分配，唔據此宣稱無 memory leak。
每次 reopen 即時確認舊 child 消失；最後 close 亦核對所有 owned children 已退出。
最初 setup timeout 如實保留 ERROR／NOT RUN 報告，延長 startup 等待後重跑通過。
報告：`/tmp/ptyra-t198-soak.json`；regression：`/tmp/ptyra-t198-final-tests.log`。

## TASK-197（2026-11-13）

```text
TASK: TASK-197
Status: DONE
Dependencies: satisfied (TASK-126, TASK-167, TASK-196)
Changed files: Cargo.toml, src/runtime/renderer_probe.rs,
  src/runtime/renderer_probe/gpu.rs, src/runtime/renderer_probe/gpu/native.rs,
  DEPENDENCIES.md, TASKS.md, VERIFICATION.md, README.md
Unit test: cargo test --workspace --locked --offline gpu_renderer_probe_preserves_frame_and_resource_bounds
Result: PASS; test-first 缺少 Context/Gpu，實作後通過
Workspace tests: PASS — all-features，335 unit、16 integration、2 doc；1 optional fish ignored
Format / Clippy: PASS — all-targets / all-features
Manual / Integration checks: AMD RX 6600、OpenGL ES 3.2 Mesa 26.2.4，SHM/GLES 各 800 frames
Security / Privacy impact: optional system FFI；理由、pointer/lifecycle/resource 邊界見 DEPENDENCIES.md
Known limitations: offscreen hybrid CPU raster + GPU blit；GPU memory NOT AVAILABLE；未測 Sway GPU presentation
Ready for [x]: YES
```

Sandbox 內 EGL 初始化失敗；正常 OS 環境使用真 AMD driver，800 frames 全部 exact readback 一致。
PSS/RSS、單核 CPU、每 frame timings 同 driver metadata 記錄於 `/tmp/ptyra-t197-amd.json`。
Rough submit mean：SHM 0.615 ms，GLES 1.354 ms；呢組包含 resize/冷 cache，唔係 renderer 選型結論。
GPU PoC 唔替換預設 SHM，亦唔聲稱 GPU glyph 加速或長時間 desktop 驗收完成。
OS package metadata 係 Mesa 25.2.8；實際 GL driver 回報 Mesa 26.2.4，兩者分開記錄，唔混作同一版本。

## TASK-196（2026-11-13）

```text
TASK: TASK-196
Status: DONE
Dependencies: satisfied (TASK-030, TASK-195)
Changed files: Cargo.toml, examples/renderer_probe.rs, src/runtime.rs,
  src/runtime/renderer_probe.rs, tools/renderer_benchmark.py,
  tests/benchmark.rs, tests/renderer_benchmark.py, tests/native_scale.py,
  TASKS.md, VERIFICATION.md, README.md
Unit test: cargo test --workspace --locked --offline renderer_benchmark_replays_identical_frames
Result: PASS; test-first missing implementation, then idle-fixture failure, both resolved
Workspace tests: PASS (sandbox 外；sandbox owner/socket checks 被限制)
Format / Clippy: PASS
Manual / Integration checks: release replay，兩次 SHM 各 16 frames，exact readback PASS；最終 native pixel probes PASS
Security / Privacy impact: metadata only；無新 dependency/unsafe；預設 renderer 不變
Known limitations: offscreen CPU raster / SHM transfer；不量度 compositor/vsync
Ready for [x]: YES
```

固定 synthetic fonts、grid/input、dirty rows、scale=1/2、resize，同一 binary 重播。
SHM 重用 runtime `write_frame_rows`，兩個 memfd slots 保留 stale rows。
每 frame 先比較 partial/full raster，再逐 byte 核對 backend readback；digest 只用作 trace identity。
Python driver 重用 TASK-195 procfs 計算，記錄 CPU/PSS/RSS/GPU、timings、failure、hash 同平台。
CPU/resource 包括 validation；raster/submit timings 排除 full reference 同 readback。
未包含 Tab bar、selection、IME overlay、Wayland presentation；唔可用結果決定正式 backend。
證據：`/tmp/ptyra-t196-{red,test,workspace-native,clippy}.log`、`/tmp/ptyra-t196-benchmark.json`。

## TASK-194（2026-11-13）

先完成 TASK-193 同 checkbox 更新，再實作本項。
新增完整 default config 同部分 override example，測試先因檔案未存在而失敗，再驗證 parser 結果。
README 更新 config path、shortcuts、paste confirmation、caps、native dependencies、install／uninstall API 同能力表。
修正開頭過時嘅 Kitty／cursor／HiDPI 說明；有日期嘅舊 verification 紀錄保留。
Task count 依 TASKS.md 核對為 199 項，195 項已勾選；四項 backlog 同整體 desktop gates 保持未勾選。

```text
TASK: TASK-194
Status: DONE
Dependencies: satisfied (TASK-130, TASK-154, TASK-172, TASK-193)
Changed files: assets/config.default.toml, assets/config.example.toml,
  src/config.rs, README.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline documented_config_examples_parse_with_defaults
Result: PASS — full defaults equal Config::default; partial overrides preserve other defaults
Workspace tests: PASS — 333 unit, 15 integration, 2 doctests; 1 optional fish ignored
Format / Clippy: PASS
Manual / Integration checks: documented values checked against config/runtime owners;
  native dependencies checked against local build; packaging evidence recorded under TASK-193
Security / Privacy impact: documentation and fixtures only; no runtime policy or dependencies changed
Known limitations: actual desktop/AMD/Fcitx5/full TUI gates NOT RUN in this task;
  no persistent receipt or install CLI; no performance superiority claim
Ready for [x]: YES
Approval: APPROVE for TASK-192 to 194; existing checkbox authorization in TASKS.md
```

最終 workspace log：`/tmp/ptyra-task194-tests.log`。冇安裝／移除真正 user 或 system prefix，亦冇改全域設定。

## TASK-192–193（2026-11-13）

兩項逐項實作同驗證。沿用 TASKS.md 已記錄嘅 checkbox 更新批准，同本次 `APPROVE for TASK-192 to 194`。

TASK-192 receipt 只由成功 install 建立，欄位保持 private。
Uninstall 先核對完整三條 plan paths，再逐項檢查 device、inode、size、mode、owner、mtime 同 ctime。
沿用 directory FD、O_NOFOLLOW 同 private capture/recheck，保留 replacement、symlink、外部修改同 parent directories。
檔案已消失視為完成；個別拒絕唔阻止清理其他已核實檔案。重複 uninstall 可安全執行。
Prefix 須由 operator 控制；同 UID 惡意 concurrent writer 仍唔屬隔離範圍。

```text
TASK: TASK-192
Status: DONE
Dependencies: satisfied (TASK-191)
Changed files: src/install/adapter.rs, src/install/adapter/filesystem.rs,
  src/install/adapter/tests.rs, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline uninstall_preserves_unowned_or_changed_files
Result: PASS — fake receipt validation + real temporary prefix
Workspace tests: PASS — 331 unit, 14 integration, 2 doctests; 1 optional fish ignored
Format / Clippy: PASS
Manual / Integration checks: replacement, same-length edit, mode, symlink,
  parent symlink, unrelated files, missing file, foreign receipt and repeat PASS
Security / Privacy impact: no new dependency, unsafe, payload log or system writes
Known limitations: Linux GNU; in-memory receipt; directories remain; operator-controlled prefix
Ready for [x]: YES
```

TASK-193 嘅 installed desktop entry 使用已 escape 嘅 absolute Exec 同 TryExec。
依 [Desktop Entry Exec 規則](https://specifications.freedesktop.org/desktop-entry/latest/exec-variables.html) 處理引號同 backslash；唔經 Shell。
Prefix 須為 UTF-8，而且唔可以包含 `=` 或 `%`；GIO 對含 `%` executable path 嘅實測載入失敗，installer 喺寫檔前拒絕。
Source terminfo 用 `tic` 重建後逐 byte 比對；installer 同 runtime 共用 `terminfo::COMPILED`。
保留已測試嘅 16 colors／256 pairs／op／bold 能力，冇新增未驗證 capabilities。

```text
TASK: TASK-193
Status: DONE
Dependencies: satisfied (TASK-020, TASK-123, TASK-124, TASK-191)
Changed files: src/install/adapter.rs, src/install/adapter/tests.rs, src/terminfo.rs,
  src/pty/terminfo.rs, tests/packaging.rs, tests/native_packaging.py, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline packaged_capabilities_match_runtime_support
Result: PASS — fake launcher/asset contract + compiled asset/install integration
Workspace tests: PASS — 332 unit, 15 integration, 2 doctests; 1 optional fish ignored
Format / Clippy: PASS
Manual / Integration checks: PTYRA_TEST_PACKAGING_NATIVE=1 with the same targeted command
  and -- --nocapture PASS; user-local/staged install, Gio launch, actual binary identity,
  foreign cwd, private TERMINFO, ncurses capabilities, cleanup and uninstall verified
Security / Privacy impact: no new runtime dependency, unsafe, network or system writes
Known limitations: receipt is not persistent; staged launcher is bound to its absolute prefix
  Actual Sway 1.10.1 desktop/AMD/Fcitx5/full TUI acceptance NOT RUN
Ready for [x]: YES
```

環境：Ubuntu 24.04.4、owned headless Sway 1.9／pixman、ncurses 6.4.20240113。
Native probe 額外用已安裝嘅 Python GI/GIO 同 desktop-file-validate；Ptyra runtime 冇引入 GIO／GTK。
先寫測試，再確認缺少實作時失敗。TASK-192 初次 disk test 受 sandbox owner mapping 阻擋；sandbox 外 PASS。
TASK-193 初次 probe 欠 mapping barrier；修正等待後再測，發現 `%` prefix 問題並加入拒絕測試。
最終兩種 prefix 完整 native probe PASS；測試 cleanup 有 terminate/kill fallback。
Workspace logs：`/tmp/ptyra-task192-tests.log`、`/tmp/ptyra-task193-tests.log`。

## TASK-130

- Dependencies: TASK-096 and TASK-128 satisfied.
- Configured Copy/Paste/New/Close/Next/Previous shortcuts route once on press; matching releases and repeat are consumed. IME toggle remains compositor-owned and forwarded unclaimed keys keep their prior path.
- Not-yet-wired actions emit an explicit unavailable diagnostic, without recording input payloads.
- `cargo test --workspace runtime_bindings_route_actions_once`: PASS.
- `cargo test --workspace`: PASS (196 library tests, 13 integration tests, 2 doc tests; 1 existing opt-in test ignored).
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`: PASS.
- `python3 tests/native_runtime.py target/debug/ptyra`: PASS in an owned headless Sway session, including configured shortcut hold/release, ordinary keyboard, repeat/focus, rendered output and reconnect.
- CPU affinity restricted to CPUs 0–1; Cargo build jobs limited to 2.
- Pre-existing TASK-129 changes are not included in this commit. Actual desktop IME acceptance remains incomplete.

## TASK-131

- Dependencies satisfied. Every runtime terminal and PTY, including the initial Shell, is owned by TabRegistry. Spawn failure rolls back only the new reservation; IDs remain monotonic. Existing tab and cell caps apply.
- `runtime_new_tab_spawns_one_session`, workspace tests (197 library tests), fmt and Clippy: PASS.
- `PTYRA_TEST_NEW_TAB=1 python3 tests/native_runtime.py target/debug/ptyra`: PASS; one held shortcut creates exactly one additional real child, and original Shell input still works.
- Active-tab switching and background PTY drainage are separate following tasks. T129 compatibility edits remain uncommitted.

## TASK-132

- Dependencies satisfied. One poll loop registers every live PTY and routes readiness by TabId. The existing rotating drain limits each dispatch to four sessions and 64 KiB; hidden output does not redraw the active grid. Pending writes are flushed in the same bounded service pass.
- `runtime_multi_pty_poll_is_fair`, workspace regression, fmt, Clippy: PASS.
- `PTYRA_TEST_NEW_TAB=1 PTYRA_TEST_MULTI_PTY=1 python3 tests/native_runtime.py target/debug/ptyra`: PASS; hidden Shell drains 256 KiB and active keyboard remains responsive.
- Per-tab EOF handling remains TASK-135.

## TASK-133

- Dependencies satisfied. New/Next/Previous and direct activation share one active Tab; focus epochs and repeat are reset, other sessions remain unchanged, and rendering reads only the active grid.
- `runtime_tab_switch_retargets_keyboard`, workspace regression, fmt, Clippy: PASS.
- Native test with `PTYRA_TEST_NEW_TAB=1 PTYRA_TEST_MULTI_PTY=1 PTYRA_TEST_TAB_SWITCH=1`: PASS; exact Shell PIDs verify new/previous Tab keyboard isolation without extra spawning.
- T129 remains uncommitted. Its single-tab IME is disabled outside original TabId(1), rather than pretending multi-tab IME is complete; TASK-175 remains required.

## TASK-134

- Dependencies satisfied. Close removes only the named session/readiness entry, reaps that child, selects one successor, resets input focus when needed, and exits on last close. Stale IDs are no-ops and never reused.
- `runtime_close_tab_preserves_other_sessions`, workspace regression, fmt, Clippy: PASS.
- Native test additionally with `PTYRA_TEST_CLOSE_TAB=1`: PASS; closing second Tab removes only its exact child PID and the original Shell remains interactive.

## TASK-135

- Dependencies satisfied. Exit policy: drain through EOF, capture/reap that child, retain bounded TabId/exit-status metadata, and close only its Tab. The last Tab exits the app. A child that closes its PTY while still running is terminated under the same close policy.
- `runtime_child_exit_is_per_tab`, workspace regression, fmt, Clippy: PASS.
- Native multi-tab test with `PTYRA_TEST_EXIT_TAB=1`: PASS; exit 7 from second Shell preserves final output processing, reaps its child, and leaves original Shell interactive. Last exit and reconnect still pass.

## TASK-136

- Dependencies satisfied. All grids and cell reservations are validated together before resizing; over-budget requests preserve prior dimensions/reservations and report metadata once per rejected size. Active and hidden PTYs receive the accepted size.
- Terminal content deducts one font-height plus 8 pixels for the tab strip; terminal drawing uses the remaining buffer.
- `runtime_resize_updates_tab_budgets`, workspace regression, fmt, Clippy: PASS.
- Native multi-tab test additionally with `PTYRA_TEST_RESIZE_TABS=1`: PASS; both real Shells report identical resized PTY dimensions, and input/exit isolation still pass.

## TASK-137

- Dependencies satisfied. The native buffer draws tab numbers/titles and a blue active state in a reserved strip above terminal rows. Bounded pages always include the active Tab; Next/Previous reaches off-page tabs. No compositor-tabbed substitute is used.
- `runtime_tab_bar_layout_reserves_content_area`, workspace regression, fmt, Clippy: PASS.
- Native multi-tab test with `PTYRA_TEST_TAB_BAR=1`: PASS, including compositor pixel evidence and resize. Screenshot visually inspected; strip cursor artifact removed and regression rerun.
- T140 precedes T138 because pointer binding is a declared dependency of tab clicking.

## TASK-140 (before TASK-138 by dependency)

- Dependencies satisfied. Seat pointer capability binds/releases wl_pointer; surface enter/leave, motion, button and axis events capture TabId and surface coordinates. Input serials are retained by the existing seat policy; enter serial cannot authorize clipboard publication. Capability removal, focus loss and tab changes cancel drag/serial state. Stale pointer objects/surfaces and stale routed targets are ignored.
- `runtime_pointer_lifecycle_preserves_serials`, workspace regression, fmt, Clippy: PASS.
- Native test with `PTYRA_TEST_POINTER=1`: PASS; actual virtual-pointer enter/press/release/axis events reach the native adapter. Trace is opt-in and contains event categories only.
- Scale remains the existing runtime scale=1; output scaling is separately TASK-167. Selection and application mouse reporting remain later tasks.

## TASK-138

- Dependencies satisfied, including TASK-140. Left press hit-tests the same layout that was last submitted to the compositor and routes through common Tab activation. Resized layouts and removed IDs reject stale clicks; terminal-area clicks do not activate tabs.
- `runtime_tab_bar_click_selects_exact_tab`, workspace regression, fmt, Clippy: PASS.
- Native test with `PTYRA_TEST_POINTER=1 PTYRA_TEST_TAB_CLICK=1`: PASS; real clicks on first/second labels route a PID probe to exactly the corresponding Shell.

## TASK-139

- Dependencies satisfied. Each drained terminal refreshes its sanitized, bounded label; title changes redraw the tab strip. Only the current active label updates xdg-toplevel title; switching tabs updates it too. Title text is never executed.
- `runtime_titles_are_sanitized_and_tab_scoped`, workspace regression (205 library tests), fmt, Clippy: PASS.
- Native multi-tab test with `PTYRA_TEST_TITLES=1`: PASS; active, delayed hidden title, switch and title-stack ResetTitle event update the correct window/tab. The terminal core does not emit ResetTitle on RIS; the tested reset is title-stack restoration.

## Final regression review — TASK-130–140

- Reproduced and fixed three edge cases: shifted digit/Tab shortcut aliases, pointer serial focus after drag cancellation, and retained terminal row capacity after shrinking. Added regressions passed after first failing as expected.
- Shortcut matching prefers explicit translated symbols, then unshifted symbols; reserved IME-toggle matches remain compositor-owned. Every configured action is covered.
- Resize accounting now reserves conservative high-water rows/columns until Tab close. Shrink does not free budget while the core retains row capacities.
- Shared `unicode-width` direct dependency and review metadata are included for tab labels; IME-specific protocol feature and implementation remain uncommitted.
- Final worktree: 207 library tests + 13 integration tests + 2 doc tests PASS; one pre-existing opt-in integration test ignored. Standalone staged tree without T129: 205 library tests + the same integration/doc tests PASS. Both fmt and Clippy PASS.
- Full owned-headless-Sway matrix PASS on both trees: held NewTab, exact Shell PID switching/clicks, genuinely hidden 256 KiB flood, native strip pixels, active/hidden/reset titles, both PTYs resize, per-tab exit, last-tab Close, repeat/focus and reconnect.
- CPU affinity remained CPUs 0–1; Cargo jobs=2. No push, system configuration changes, or T141+ implementation. Actual desktop/IME candidate acceptance remains NOT RUN.

## TASK-141

- Dependencies satisfied. Native left-button press/motion/release now update the original Tab and screen selection, deducting the tab strip origin. Reverse ranges expand to whole CJK glyphs and preserve combining marks. Starts outside content are ignored; ongoing drags clip to the nearest grid edge. Pointer leave, focus loss, tab switch/close and screen mismatch cancel the drag. No PTY bytes are generated.
- `runtime_drag_selects_whole_glyphs`: initially failed before implementation, then PASS. Workspace regression, fmt and Clippy: PASS in the worktree and the staged tree excluding T129.
- `PTYRA_TEST_POINTER=1 PTYRA_TEST_SELECTION=1 python3 tests/native_runtime.py ...`: PASS in owned headless Sway, including real native drag events and keyboard/reconnect regression.
- CPU affinity 0–1 and Cargo jobs=2. Selection highlight is TASK-143; screen/content mutation invalidation is TASK-144. Actual desktop acceptance: NOT RUN. T129 edits remain uncommitted and preserved.

## TASK-142

- Dependencies satisfied. An injectable monotonic clock groups up to three clicks within 400 ms and a 4-pixel tolerance. Double click uses the existing Unicode word policy; triple click selects the complete soft-wrapped logical line. Timeout, pointer displacement, focus/tab cancellation and screen identity reset the count. A fourth click starts a new single-cell drag.
- `runtime_click_count_selects_word_or_line`: initially failed, then PASS, including ASCII/CJK/combining, wrapped rows, timeout, displacement, Tab and screen resets. Full workspace, fmt and Clippy pass both combined and T129-free staged trees.
- Owned-headless native matrix with `PTYRA_TEST_POINTER=1 PTYRA_TEST_SELECTION=1 PTYRA_TEST_MULTI_CLICK=1`: PASS on both trees, checking actual ASCII word, whole CJK and multi-row logical-line selection. Opt-in tracing contains coordinates/cell geometry only, not selected text. Desktop acceptance remains NOT RUN.

## TASK-143

- Dependencies satisfied. The active Tab's whole-glyph selection range is attached to a renderer snapshot and consumed by the existing independent overlay iterator. A bounded RGB inversion layer preserves glyph pixels and alpha; it never changes terminal cells, cursor, or PTY input. Cleared selections redraw from the base frame.
- `runtime_selection_overlay_matches_range`: initially failed, then PASS. Tests cover two-cell CJK spans, unchanged outside pixels/alpha/cursor/text, clearing and malformed buffer size. Workspace, fmt and Clippy PASS in both worktree and T129-free staged tree.
- Native pointer/multi-click matrix plus `PTYRA_TEST_SELECTION_PIXELS=1`: PASS on both trees. Compositor pixels verify the full two-cell highlight; `/tmp/ptyra-t143-clean-selection.png` visually inspected. This is headless Sway evidence, not desktop/font/IME acceptance.

## TASK-144

- Dependencies satisfied. Selection anchors and click/drag ownership carry the terminal's content epoch. Conservative policy: any nonempty input-to-parser batch invalidates both screen selections, including cursor/control-only output and main→alt→main within one chunk. Changed grid size invalidates anchors; no-op resize and other Tabs do not. New selection starts against the current epoch; stale motion/release cannot rebuild it. Closed IDs are never reused; epoch exhaustion permanently disables selection for that Tab instead of wrapping.
- `runtime_selection_survives_only_valid_anchors` initially failed, then PASS. Additional regressions cover immediate click-count reset across screen round trips, epoch exhaustion, and the generic renderer snapshot. Review found and fixed the generic renderer's raw-selection accessor; its new regression failed before the fix.
- Final workspace regression (213 library tests in combined tree; 211 without T129), fmt and Clippy PASS on both trees. Native selection/pixels/lifecycle matrix PASS on both, including visible highlight removal after actual PTY output. Desktop acceptance remains NOT RUN.
- Deliberate limitation: selection is cleared by new output rather than maintained through reflow/scroll mutations. This prevents stale row/column anchors from copying unrelated text; stable history interaction remains TASK-159.

## TASK-145

- Dependencies satisfied. Runtime binds one data device to the selected seat and manager, with monotonic device identity. Seat/global removal releases the device and clears pending serial state; stale objects cannot change current state. Both actual keyboard press and pointer press serials are recorded against the originating seat/Tab; focus/tab changes invalidate them.
- Requires wl_data_device_manager v2 or newer so the device has an explicit release request. v1/missing manager leaves Clipboard unavailable without stopping the terminal. Manager itself has no protocol destructor. Incoming offers are explicitly destroyed until TASK-148 connects offer ownership; Copy/Paste remain later tasks.
- `runtime_data_device_tracks_seat_lifecycle`, full workspace, fmt and Clippy: PASS in combined and standalone staged trees. Native owned-headless matrix confirms exactly one device binding and existing pointer/selection/output/reconnect behavior on both trees.
- The first incremental rustc run crashed while serializing its compiler cache. Retried with `CARGO_INCREMENTAL=0 RUST_MIN_STACK=16777216`; all final checks above passed. CPU affinity remained 0–1 and build jobs=2. No system settings changed. Desktop clipboard interoperability is NOT RUN.

## TASK-146

- Dependencies satisfied. Configured Copy validates the active focus, current selection, size limit and one fresh seat serial before creating a real data source. It advertises the two planned text MIME types and publishes the selection. No selection leaves the external Clipboard untouched. Replaced/cancelled sources release only their owned payload; stale source callbacks cannot revoke a newer source.
- Found and reproduced extra tab-filler spaces in the old extractor. Runtime Copy now queries current custom tab destinations through the core's public forward-tab handler, restores the cursor before extraction, and suppresses only blank filler. Selected trailing spaces, combining-on-space, CJK, hard/soft wraps, partial tab spans and right-edge clamping are tested. Grid, cursor, pending wrap and content epoch remain unchanged; the query adds only harmless damage metadata. Historical tab-stop settings are not stored by the core.
- `runtime_copy_publishes_selected_text_only` and `terminal_copy_preserves_tabstops_and_selected_spaces`: FAIL before implementation/fix, then PASS. Full workspace, fmt and Clippy PASS in combined and T129-free trees. Native `wl-copy`/`wl-paste --list-types` probe PASS on both: existing owner preserved without selection, exact MIME publication, and external replacement cancellation.
- FD delivery is deliberately TASK-147; this commit validates source publication, not end-to-end Copy transfer. Actual Firefox/Kitty desktop interoperability remains NOT RUN.

## TASK-147

- Dependencies satisfied. Source Send events validate the source object/MIME, own the supplied FD, preserve existing descriptor flags while enabling O_NONBLOCK, and enqueue a bounded transfer. The main poll loop registers writable descriptors and pumps each ready job once; no callback performs a blocking write.
- At most four transfers, each bounded by the validated Clipboard payload cap; one dispatch writes at most 4 × 16 KiB. Short writes, EINTR/EAGAIN, EPIPE and stale readiness retain/drop only the appropriate job. Source replacement/cancellation and seat/global cleanup cancel owned transfers and close their FDs. No payload logging or new dependencies/unsafe code.
- `runtime_clipboard_send_resumes_partial_writes` initially failed, then PASS. Additional real nonblocking-pipe and dispatch-budget tests PASS; they verify full-pipe backpressure, resumption, exact UTF-8 and EOF after completion. Full tests (219 combined / 217 standalone library tests), fmt and Clippy PASS. Read-only review found no actionable issue.
- Native `PTYRA_TEST_COPY_TRANSFER=1` matrix PASS on both combined and T129-free trees: wl-paste receives the exact selected CJK bytes for both advertised MIME types; replacement/cancellation and terminal input/reconnect regressions pass. Firefox/Kitty desktop and native slow-reader acceptance remain NOT RUN.

## TASK-148

- Dependencies satisfied. Real DataOffer/MIME/Selection events now populate a bounded object-to-offer identity book. The exact advertised text MIME is selected by the existing preference policy. Non-text offers remain non-text; stale/unknown/duplicate selection events cannot become a newer owner. Replacement, selection None, seat/global removal and keyboard focus loss destroy retired offers. Drag-and-drop offers never become Clipboard selections.
- Four live offer records maximum, with the existing 64-format / 256-byte MIME limits. Rejected MIME announcements retain a cancelled identity until Selection clears the old owner; capacity/identity failure clears external offers fail-closed. Focus loss clears external offers but preserves local Copy sources and outgoing transfers. Local source cancellation cannot clear a newer external owner.
- `runtime_clipboard_offers_ignore_stale_objects`, rejected-replacement and focus/local-owner regressions PASS. Review found the stale-owner-on-rejection and missing focus-loss cleanup cases; the rejected-offer regression first failed, both issues were fixed, and re-review found no remaining issue. Full workspace (222 combined / 220 standalone library tests, 13 integration tests, 2 doc tests), fmt and Clippy PASS. One pre-existing opt-in integration test remains ignored.
- Full native owned-headless-Sway matrix PASS on both combined and T129-free trees: text/non-text replacement, None, focus-loss cleanup/reacquisition, exact Unicode Copy transfer after focus loss, selection/pixels/output invalidation, hidden-output/tab-title/resize/click/exit and keyboard/reconnect behavior. Standalone separate CloseTab matrix PASS. CPU affinity 0–1, Cargo jobs=2, incremental compilation disabled as recorded above.
- Receive/Paste remains TASK-149 onward. Actual desktop Sway/Fcitx5/Firefox/Kitty acceptance is NOT RUN. T129 implementation remains uncommitted; no push or system configuration changes.

## TASK-149

- Dependencies satisfied. Paste now requests the exact preferred MIME from the selected native offer, sends a CLOEXEC pipe writer, closes the local writer, and registers the nonblocking reader in the existing poll loop. One receive job at a time, monotonic readiness identity, at most 16 KiB/four interrupted attempts per dispatch. Validated config clipboard cap is applied; overflow and invalid UTF-8 reject the entire payload rather than truncate.
- Completion, failure, replacement, cancelled offers, focus/tab changes, seat/global removal and a new receive release the old FD/payload. Offer validity is checked even without read readiness. Errors contain fixed metadata only. No new dependencies or unsafe code.
- `runtime_clipboard_receive_is_bounded_and_cancellable`: initially FAIL, then PASS. Additional tests verify stale readiness, owner replacement/rejection, bounded dispatch work and real nonblocking pipes with split UTF-8, EOF and reader close. Workspace: 226 combined / 224 standalone library tests, 13 integration tests and 2 doc tests PASS; one existing opt-in integration ignored. fmt and Clippy PASS on both trees.
- Full owned-headless-Sway matrix PASS on both trees, including real receive of a 72,000-byte Unicode payload, configured 131,072-byte cap rejection, invalid UTF-8/non-text rejection and a later successful receive. Review found a combined TRACE/RECEIVE test-ordering issue; fixed and both flags PASS together on combined and standalone trees. No production-code review findings.
- This task receives but deliberately does not deliver text to the PTY; delivery and multiline confirmation are TASK-150/151. Native stalled-transfer owner-replacement coverage and real Firefox/Kitty desktop acceptance are NOT RUN; deterministic cancellation and normal native lifecycle tests passed. T129 remains preserved/uncommitted. CPU affinity 0–1, Cargo jobs=2, no push/system changes.

## TASK-150

- Dependencies satisfied. The configured Paste action captures the exact Tab/window and keyboard focus epoch before receiving. Completion validates that original live target, snapshots its bracketed-paste mode once, and moves the unchanged bytes with at most one framing pair into that PTY's owned FIFO segment. No normalization, truncation or extra newline. Empty data and stale focus round trips are deterministic.
- The PTY reserves the paste's FIFO position at request time, so even keys received before clipboard EOF cannot overtake it. Existing ordinary input stays before it, subsequent input stays after it, and partial writes/EINTR/EAGAIN preserve progress. One moved payload per session (maximum configured Clipboard limit plus 12 framing bytes); ordinary queued input remains capped at 64 KiB. New paste requests are rejected while that target already has a paste, avoiding replacement of in-flight bytes.
- Waiting receive/confirmation reservations do not request POLLOUT, preventing writable busy loops. Receive failure, stale target, cancelled FD and empty completion release an unfilled reservation and preserve later ordinary keys on their original PTY. Review identified the pre-EOF ordering gap before commit; it was fixed and re-reviewed without remaining findings. Tests include a partial paste interrupted after bytes were written and empty-reservation completion.
- `runtime_paste_preserves_payload_and_target` and three FIFO/limit/reservation tests PASS; initial owned-queue regression first FAILed before implementation. Full workspace: 230 combined / 228 standalone library tests, 13 integration tests, 2 doctests PASS; one existing opt-in test ignored. fmt and Clippy PASS on both trees.
- Full native owned-headless-Sway matrix PASS on both final production trees, including exact raw PTY capture of 72,000 Unicode bytes plus one framing pair, a slow reader, a key sent immediately after the Paste shortcut, nonbracketed literal recovery and cap/UTF-8 rejection. All existing Clipboard/selection/tab/keyboard tests also PASS. No clipboard payload logs.
- Unbracketed multiline data is held without any paste bytes being sent; native confirmation UI is TASK-151. Cancellation after bytes enter the PTY queue is TASK-152; until then that queued paste finishes on its original PTY, never another Tab. Desktop interoperability remains NOT RUN. T129 edits preserved/uncommitted, CPU affinity 0–1, Cargo jobs=2, no push/system changes.

## TASK-151

- Dependencies satisfied. Unbracketed CR/LF payloads remain withheld behind the existing FIFO reservation. A native red warning strip displays only fixed metadata: “Multiline paste may run commands. Enter: paste Esc: cancel”. Normal typing is consumed while it is pending, and key repeat is stopped. Enter accepts only the exact current focus/instance token already submitted for presentation, with enough current geometry to display the entire warning; Escape cancels even when too small. No bracketed-paste sandbox claim.
- Focus loss/tab invalidation cancels the pending payload/reservation; stale or repeated decisions cannot approve a different instance. The prompt is redrawn/removed without modifying terminal cells. Pointer interactions over content are gated while the modal prompt is active; tab-strip navigation still follows existing routing.
- `runtime_multiline_paste_waits_for_user_decision`: initially FAIL, then PASS. Prompt fit tests PASS. Review reproduced a held-selection/release-inside-prompt bug: motion after Escape extended a phantom drag. The new native regression failed before the fix; cancelling the drag on confirmation entry fixed it. Enter also rechecks fit after resize. Re-review found no remaining actionable issue.
- Final full workspace: 232 combined / 230 standalone library tests, 13 integration tests and 2 doctests PASS; one existing opt-in test ignored. fmt and Clippy PASS on both trees. Full native owned-headless-Sway matrix PASS on both final trees: visible warning pixels, zero bytes before explicit decision, exact accepted text, Escape/focus cancellation, ordinary-key suppression, no phantom drag, plus all previous receive/copy/selection/tab/keyboard regressions.
- `/tmp/ptyra-t151-prompt.png` visually inspected: complete legible warning and keyboard actions, no Clipboard preview. Desktop Firefox/Kitty acceptance and native early/held decision or tab-switch-specific prompt cases are NOT RUN; token/epoch/fit logic has deterministic coverage. Cancellation after the payload is queue-owned remains TASK-152. T129 unchanged/uncommitted; no push/system changes; CPU affinity 0–1 and Cargo jobs=2.


## TASK-152

- Dependencies satisfied. Paste retains its original focus epoch after ownership moves to the PTY queue. Focus loss, Tab changes and keyboard removal cancel receive/confirmation and undelivered queued payload immediately. Closing a target drops its queue without routing to a successor.
- Explicit bracketed-mode metadata distinguishes payload from framing. Cancellation before any write sends nothing; after a partial write, only the incomplete start marker and/or remaining end marker finish on the original live PTY, before ordinary queued keys. Repeated cancellation preserves this cleanup. Already written bytes cannot be retracted; no rollback is claimed.
- `runtime_partial_paste_cancel_never_crosses_tabs`: first reproduced queued-paste non-cancellation, then PASS for every byte boundary of framed/unframed Unicode payload, repeated cancellation, closed target and unfilled receive/confirmation barrier.
- Workspace regression: 233 library tests, 13 integration tests, 2 doc tests PASS. Standalone staged tree excluding T129: 231 library tests, same integration/doc tests PASS. One pre-existing opt-in integration test remains ignored. Format and Clippy `-D warnings`: PASS on both trees.
- Owned headless Sway: `PTYRA_TEST_CLIPBOARD_RECEIVE=1 PTYRA_TEST_PASTE_CANCEL=1` PASS on both binaries. Gated raw readers force partial 120,000-byte paste; focus loss and Tab creation drop its unsent suffix, close only its original framing, preserve FIFO tail, and leave a new Shell's probe uncontaminated. Native multiline accept/Escape/focus cancellation also PASS.
- Full clipboard/selection/multi-tab native matrix PASS on both binaries, including MIME/FD send and receive, Unicode, original-target routing, hidden output, title, resize and child exit. Read-only review found no correctness/security defects. No Clipboard/key/PTY payload diagnostics added.
- CPUs 0–1; Cargo jobs=2. T129 independent files byte-compared unchanged and excluded. Actual desktop Firefox/Kitty/Fcitx5 acceptance: NOT RUN. No push or system-setting changes.


## TASK-156 (independent dependency-satisfied task)

- Dependencies TASK-029/TASK-030 satisfied. Terminal exposes bounded viewport scrolling through the core API, including delta/page/top/bottom operations and a changed-offset result. Extreme signed deltas clamp before core arithmetic; no Shell cursor, terminal cells, content epoch, or input bytes are changed by scrolling.
- `terminal_viewport_scroll_clamps_to_history`: first failed against a no-op stub, then PASS. Covers history bounds, signed extremes, zero history, alternate screen/main offset restoration, oldest-row eviction, resize, stopped core and unchanged cell/cursor/input state. A test-only raw Grid equality assumption was corrected to compare logical cells because the upstream ring-buffer equality requires normalized storage.
- Full workspace: 234 library + 13 integration + 2 doc tests PASS; clean standalone tree excluding T129: 232 library + same integration/doc tests PASS. One existing opt-in integration test ignored. Format and Clippy `-D warnings` PASS on both trees. Independent read-only review found no issues.
- Pure adapter-only API: native wheel/bindings, history pixels and history selection are not claimed here; TASK-157–159 remain unchecked. Native/desktop viewport acceptance NOT RUN because this task adds no runtime input path. CPU affinity 0–1, Cargo jobs=2; T129 edits remain uncommitted. No push or system-setting changes.


## TASK-153

- Dependencies satisfied. Optional Primary Selection has independent native manager/device/source/offer state and serial storage. Completed drag (including unchanged release), double-click and triple-click publish selected text without consuming ordinary Copy serials or replacing Clipboard. Middle-click inside the focused terminal uses only Primary.
- Shared bounded send/receive pumps retain selection-tagged readiness identity. Paste captures selection kind and original focus/Tab, using the existing payload cap, exact UTF-8/bracketed bytes, multiline confirmation and partial-PTY cancellation. Missing protocol/offer never falls back to Clipboard.
- `runtime_primary_selection_never_uses_clipboard_offer`: first failed before the independent offer constructor, then PASS. Additional deterministic tests cover distinct serial consumption, missing device, completion-triggered publication and Primary focus-bound safety.
- Full workspace: 238 library + 13 integration + 2 doc tests PASS; clean standalone tree without T129: 236 library + same integration/doc tests PASS. One existing opt-in integration test ignored. Format, Clippy `-D warnings`, build and expanded full headless native matrix PASS on both binaries.
- Native Primary cases PASS on both binaries: exact Unicode/bracketed middle paste; independent Clipboard/Primary content; cap/nontext/invalid UTF-8 recovery; multiline accept/Escape/focus cancellation; automatic drag/word/line CJK publication and source retained after focus loss; real backpressured partial paste cancellation on focus/Tab change for both selections. Actual Sway `primary_selection disabled` removes the global and confirms zero fallback bytes while ordinary Copy/Paste remains working.
- A new publication assertion initially raced motion vs release/compositor ownership; its test-only wait now checks the actual published Primary bytes. Final reruns PASS. Coordinator reviewed the transport, routing, lifecycle and isolated staging with no correctness/security defects found.
- The pinned wayland-protocols `unstable` feature and corresponding policy assertion are shared prerequisites independently required by Primary zv1. Only those overlapping T129 lines and a T153 dependency explanation are included; all IME-specific implementation/docs remain uncommitted and preserved. No package/version/lockfile change, native dependency, app unsafe, push, install or global setting change.
- CPUs 0–1; Cargo jobs=2. Real desktop Firefox/Kitty/Fcitx5 acceptance and performance benchmarking: NOT RUN. Logs: `/tmp/ptyra-t153-{test,clippy,native,cancel,no-primary}.log` and matching `clean-*` logs.


## TASK-154

- Dependencies satisfied. Top-level TOML `osc52_write = true` is the only runtime opt-in; omitted/false stays denied, non-boolean values fail validation. Config applies to existing and newly created Tab cores. Explicit registry-policy revocation clears pending writes on every live core and disables future Tab writes; config file reload is not implemented, so file changes take effect at restart.
- A PTY data dispatch drains at most the latest bounded write per selection, preserving the source Tab and explicit Clipboard/Primary kind. Native publication uses the existing bounded source/send implementation. Only the currently keyboard-focused source Tab with a real, unused seat input serial may publish; no focus, missing protocol, consumed/stale serial or configured byte-cap violation discards the request immediately. Rejected output is never queued for a later keypress. One input serial is independently consumable once per selection; output does not manufacture or refresh it.
- OSC encoded input remains bounded by the existing 4 KiB parser envelope and decoded payload also obeys `clipboard_bytes`. Empty explicit OSC writes are allowed; ordinary Copy-without-selection remains unchanged. Read queries remain disabled even with write opt-in; no clipboard read/reply is performed. Diagnostics are fixed metadata, without payload text.
- Config regression first failed before implementation. `runtime_osc52_respects_explicit_write_policy` PASS, covering config default/opt-in, independent kinds/serials, one-shot consumption, wrong Tab/seat/focus, absent capability, cap rejection, empty writes, revocation of existing pending writes, new-Tab policy, and read denial.
- Final workspace: 239 combined / 237 standalone library tests, 13 integration tests and 2 doc tests PASS. One pre-existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees. Standalone tree excludes all unaccepted T129 implementation.
- Owned headless-Sway OSC fixtures PASS on both binaries with enabled, omitted and missing-Primary configurations: startup denial before focus/input; exact Unicode Clipboard/Primary publication; no-input second-write denial; raw-PTY read-query denial; configured-cap rejection; hidden-source rejection; newly created Tab inherits policy; successful later recovery. Initial startup assertion was corrected to accept either pre-focus denial or no-input-serial denial, both legitimate orderings.
- Existing full native Clipboard/Primary/selection/tab matrix and separate partial-paste cancellation matrix PASS on both binaries. T129 README/raster/IME fixture files byte-compare unchanged; IME runtime/keyboard hunks excluded by isolated staging. No push, install, dependency/unsafe addition or user/global settings changed. CPU affinity 0–1, Cargo jobs=2.
- User deferred real desktop Sway/Fcitx5/Firefox/Kitty acceptance until home; that acceptance and all blocked descendants remain NOT RUN/unchecked. Logs `/tmp/ptyra-t154-*` record combined/clean workspace, OSC/native and cancellation results.


## TASK-155

- Dependencies satisfied. Recoverable Clipboard/Primary failures now display a bounded, non-modal amber metadata strip. Empty/no offer, non-text, payload cap, invalid UTF-8, owner replacement/disappearance, unavailable transport, absent selection/serial, changed target, busy transfer and generic FD failures have fixed outcomes. No caller error string or Clipboard/key/PTY payload is retained or rendered; unknown errors map to a fixed generic notice.
- Notices do not consume input, mutate terminal cells or terminate sessions. The next key/pointer press or focus/Tab transition dismisses them; a multiline confirmation takes visual precedence. No expiry timer or recurring idle redraw was added. Text wraps within bounded geometry; if it cannot fit at the current font/window size, a visible amber strip remains until resize reveals the metadata.
- Send pumps report failures while retaining unrelated jobs and source ownership. Receive failures release only their pending endpoint/FIFO reservation; a later Copy/Paste remains usable. A compositor offer disappearing during a stalled read is an owner-change result. Explicit user/focus/Tab cancellation and routine source replacement stay quiet. Empty text produces no Shell bytes and a clear empty notice.
- `runtime_clipboard_errors_do_not_leak_or_exit`: first FAIL against generic-only mapping, then PASS. Tests cover fixed metadata, arbitrary secret-bearing error suppression, geometry bounds, empty/failed/recovered receives, owner loss, silent explicit cancellation, failed-send isolation and subsequent successful sends.
- Workspace: 240 combined / 238 standalone library tests, 13 integration tests and 2 doctests PASS; one pre-existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees. Standalone excludes unaccepted T129.
- Owned headless Sway on both binaries: visible empty/no-offer, non-text, limit, UTF-8, stalled-owner disappearance and real EPIPE notices PASS. A private data-control fixture keeps the writer FD open while its owner disconnects, proving cancellation is not just EOF. Another requests native-source data with the read end already closed, then confirms a later transfer from the same source succeeds. Quiet focus cancellation, continued Shell input, unchanged later Paste and no payload logs also PASS.
- Existing full native Clipboard/Primary/selection/multi-tab matrix and separate partial-paste cancellation matrix PASS on both binaries. `/tmp/ptyra-t155-notice.png` visually checked: readable fixed error text, no Clipboard preview. New native flags are isolated from the existing TRACE/matrix cases.
- T129 preserved/excluded, no dependency or unsafe changes, no push/install/global configuration changes. CPU affinity 0–1; Cargo jobs=2. Real desktop Sway/Fcitx5/Firefox/Kitty acceptance remains deferred and NOT RUN. Logs `/tmp/ptyra-t155-*`.


## TASK-157

- Dependencies satisfied. Four configurable bindings join the existing duplicate/IME-conflict validation: `scroll_page_up`/`scroll_page_down` default to Shift+Page_Up/Shift+Page_Down; `scroll_top`/`scroll_bottom` default to Shift+Home/Shift+End. The normal action router consumes them without PTY bytes or repeat leakage.
- Vertical wheel input inside terminal content scrolls only the captured active Tab. Ten Wayland logical units equal one line; fractional input accumulates, with finite/axis checks and a bounded per-event delta. Focus/pointer-enter/leave, Tab changes and keyboard operations reset residual motion. Tab-strip/modal-prompt events cannot scroll content. Application mouse modes reserve wheel events; alternate-screen history remains inactive. Explicit scroll keys remain available even with application mouse ownership.
- Follow-bottom policy: successfully queued nonempty legacy keyboard bytes (including repeat) return only the active viewport to the live cursor. New PTY output alone preserves the scrolled history position using the core policy, subject to bounded history eviction. Switching/new Tabs preserves other offsets. Changed viewports cancel an in-progress drag/click sequence and request a frame, without mutating cells/cursor or injecting scroll bytes into a Shell.
- Config regression first FAILed before bindings existed. `runtime_scroll_input_targets_active_viewport` PASS for fractional/large/invalid/horizontal wheel events, mouse/alt ownership, active-only operation, page/top/bottom bounds, unchanged cursor, history-output preservation, Tab isolation and residual reset. All four custom actions also pass the existing keyboard/IME-reservation tests.
- Full workspace: 241 combined / 239 standalone library tests, 13 integration tests and 2 doc tests PASS; one existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees.
- Owned headless Sway on both binaries: real wheel/fractional input, default page/bottom and custom Alt+Home mapping, no history spill into a new Tab, preserved old-Tab offset, output remaining above bottom, subsequent keyboard input following bottom and application mouse ownership all PASS. Opt-in trace records only Tab ID/display offset, no terminal text.
- Full Clipboard/Primary/selection/tab native matrix, partial-paste cancellation, T154 OSC policy and T155 visible-error/owner-loss/EPIPE recovery fixtures PASS on both final binaries. T129 source/docs preserved and excluded; no push/install/global configuration/dependency/unsafe changes. CPUs 0–1, Cargo jobs=2.
- This task validates input routing and actual viewport offsets. Correct historical row pixels/CJK/reflow and history selection/copy are TASK-158/TASK-159 and remain unchecked. IME viewport integration and real desktop acceptance remain deferred. Logs `/tmp/ptyra-t157-*`.


## TASK-158

- Dependencies TASK-126/TASK-156 satisfied. Both background and glyph passes map signed core rows through the snapshot display offset, with checked addition and visible-grid clipping. The live cursor uses the same transform and is hidden outside the grid even when the pixel buffer has spare rows. Whole-frame clearing still prevents stale scroll pixels; no cells, cursor position or PTY bytes are changed.
- `runtime_history_rows_use_display_offset`: first FAIL against collapsed history rows, then PASS. Pixel equality covers separate historical background/glyph rows, CJK/combining and soft-wrap placement, narrower-width reflow, top/bottom round trips, offscreen cursor including extra buffer padding, and an onscreen cursor shifted by one history row.
- Full workspace: 242 combined / 240 standalone library tests, 13 integration tests and 2 doctests PASS; one existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees. Standalone explicitly excludes unaccepted T129 additions.
- Owned headless-Sway native pixel fixtures PASS on both binaries with default and custom scroll bindings: original live rows equal their later historical glyph/background pixels, offscreen cursor produces no pixel changes, scroll round trip leaves no residual pixels, and a verified actual window/PTY column resize reflows history identically to freshly emitted reference text. CJK/combining glyphs and soft wrap were visually inspected in `/tmp/ptyra-t158-combined-history.png`. Sway configure/frame timing is awaited; clear-screen precedes clear-history to avoid accidentally retaining the test's command line.
- Full existing native Clipboard/Primary/selection/tab matrix and separate partial-paste cancellation PASS on both binaries. Read-only review found no raster defect; its combined-suite custom-shortcut finding was fixed and retested.
- T129 raster additions were reverse-compared with their preserved baseline; README/IME source/fixture byte comparisons passed. No dependency, unsafe, push, install or global settings changes. CPU affinity 0–1 and Cargo jobs=2.
- Real desktop Sway/Fcitx5/Firefox/Kitty acceptance remains deferred and NOT RUN. This checks native SHM history pixels, not IME acceptance, history selection (TASK-159), HiDPI or GPU rendering. Logs `/tmp/ptyra-t158-*`.


## TASK-159

- Dependencies TASK-144/TASK-146/TASK-156/TASK-158 satisfied. Pointer hit-testing subtracts the active display offset after clamping to the visible grid. Drag, double/triple click, Copy and the already offset-aware overlay now share original historical coordinates.
- Selection policy: completed ranges remain tied to unchanged grid lines across viewport moves and Tab switches, including offscreen Copy. Runtime scroll cancels an active drag/click sequence. Any output or geometry change invalidates the content epoch, preventing history eviction/reflow from silently retargeting a selection.
- `runtime_history_selection_copies_original_lines`: first FAIL, copying live rows instead of history; then PASS. Covers negative anchors, hard/soft wrap, CJK/combining, exact spaces, historical overlay pixels, offscreen retention, Tab isolation, wide-spacer double click, logical-line triple click, cancelled drag, eviction and resize invalidation.
- Full workspace: 243 combined / 241 standalone library tests, 13 integration tests and 2 doctests PASS; one existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees. Standalone excludes deferred T129.
- Owned headless Sway on both binaries, with default/custom scroll bindings: negative-row pointer hits, complete CJK spacer Copy, exact soft-wrap/combining/spaces, historical highlight pixels, offscreen settled-range Copy, and output invalidation removing the highlight all PASS. Every Copy first replaces Clipboard with a verified sentinel, preventing a stale result from passing. The pointer sprite is moved outside the sampled surface for exact pixel comparison.
- Full native Clipboard/Primary/selection/tab and separate partial-paste cancellation matrices PASS on both binaries, plus T158 history/reflow/cursor pixels. Review found no production defect; its stale-Clipboard test gap was fixed and retested.
- T129 edits unchanged/uncommitted. No push/install, dependency/unsafe addition or global settings changes. CPUs 0–1; Cargo jobs=2. Real desktop Firefox/Kitty/Fcitx5 acceptance NOT RUN. Logs `/tmp/ptyra-t159-*`.


## TASK-160

- Dependencies TASK-023/TASK-026/TASK-132 satisfied. Core `Event::PtyWrite` is captured in a per-Terminal ordered byte queue capped at 64 KiB with bounded geometric allocation. One runtime data dispatch drains it once into the original Tab's existing 64 KiB regular-input FIFO. It never uses active keyboard focus, renders response bytes, bypasses a pending paste barrier, or writes directly to the PTY FD.
- Accepted responses remain ordered through partial writes, EINTR and WouldBlock. Collector overflow rejects the complete response and remaining batch suffix; shared FIFO rejection rejects the whole drained batch, preserving already accepted input. Rejections produce fixed visible metadata and are not silently retried or sent to a successor. The parser remains usable after reply overflow. General keyboard backpressure and PTY/stream failure isolation remain TASK-178/TASK-179.
- `runtime_terminal_replies_return_to_source_pty`: first FAIL against an empty collector, then PASS. Every split of DA/DSR/CPR produces exact ordered replies once on a hidden source, without changing cell text. Fake-writer tests exercise interrupted/short/blocked writes, paste reservation/framing, preceding/following input, full shared FIFO rejection and closed-source isolation. `core_reply_overflow_is_bounded_atomic_and_recovers` verifies the exact cap, complete-response rejection and recovery.
- Workspace: 245 combined / 243 standalone library tests, 13 integration tests and 2 doctests PASS; one pre-existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees. Standalone excludes unaccepted T129 implementation.
- Owned headless Sway on both binaries: exact split DA/DSR/CPR and 3,000-query bursts return once to two distinct raw PTYs, including a hidden Tab while the entire window is unfocused. Delayed raw reads exercise actual kernel backpressure. Full Clipboard/Primary/selection/multi-Tab matrix and separate partial-paste cancellation matrix PASS on both binaries. Read-only review found no T160 issue.
- T129 source/docs/fixture preserved and excluded. No dependency/unsafe addition, push, install or system settings changes. CPUs 0–1; Cargo jobs=2. Real desktop Sway/Fcitx5/Firefox/Kitty acceptance remains deferred and NOT RUN. Logs `/tmp/ptyra-t160-*`.


## TASK-161

- Dependencies TASK-136/TASK-160 satisfied. Bounded core `ColorRequest` and `TextAreaSizeRequest` callbacks format replies through T160's original-Tab FIFO. Ordinary callbacks drain before the next parser step. A narrow handler on OSC 4's terminating byte delegates parsing/mutation to VTE/Term while answering each color request before a later pair can modify the same index. The existing OSC cap also recognizes this dispatch boundary, including ignored C0 and BEL/ST/CAN/SUB behavior; no ANSI/color parser, unsafe code or dependency was added.
- Raster and queries share one resolved default/OSC-override palette for ANSI 0–255, foreground/background and nominal cursor color. Cursor strokes follow that color and OSC reset, preserving their prior default; focused block cursors retain the existing pixel-inversion policy. Unknown query indices/types receive no fabricated response. ClipboardLoad remains ignored, including with explicit OSC write opt-in.
- Pixel geometry uses the actual grid rows/columns and raster cell advances, excluding the Tab Bar and unused partial cells. Metrics initialize before grid resize attempts so new Tabs created during a rejected configure still answer for their retained valid grid. Absent/invalid metrics and areas not representable by the upstream u16 formatter are not reported; multiplication is checked first.
- `runtime_queries_report_actual_colors_and_geometry`: first FAIL, then PASS for every split, ordered DA/color/size/DSR, palette defaults/overrides/resets, actual cell/grid resize, same-OSC mixed query/update pairs, absent/invalid/overflow geometry, unknown events, bounded callback/reply floods and explicit ClipboardLoad denial. `terminal_palette_dispatch_matches_vte_boundary` compares all 256 inserted byte values and four dispatch terminators with VTE. The resize regression covers a new valid Tab under rejected resize. Deterministic raster pixels verify queried ANSI background and beam-cursor override/reset colors.
- Review identified the same-OSC ordering and rejected-resize initialization gaps; both were reproduced or covered by new regressions, corrected, inspected and retested with the full suites.
- Final workspace: 248 combined / 246 standalone library tests, 13 integration tests and 2 doctests PASS; one existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees. Standalone excludes unaccepted T129.
- Owned headless Sway on both binaries: source-Tab defaults/overrides/resets and mixed OSC query/update replies match actual compositor marker-cell colors. Pixel/character replies match actual cell dimensions, content origin and both raw PTY sizes before/after resize. OSC 52 read queries return no data. T160 split/burst/source-isolation probes, history/reflow/cursor/selection pixels, full Clipboard/Primary/selection/Tab matrix and separate partial-paste cancellation all PASS on both binaries.
- T129 raster implementation blocks and complete preedit test remain byte-identical relative to their clean counterparts; independent README/IME/fixture comparisons pass. No push, install, system settings change, dependency or unsafe addition. CPUs 0–1; Cargo jobs=2. Real desktop Sway/Fcitx5/Firefox/Kitty acceptance remains deferred and NOT RUN. Logs `/tmp/ptyra-t161-*`.


## TASK-162

- Dependencies TASK-027/140/141/157/160 satisfied. Runtime routes DEC 1000 button/release, 1002 held-button cell motion, 1003 all cell motion, 1005 UTF-8 and 1006 SGR reports through the original active/focused Tab's existing bounded ordered PTY FIFO. Left/middle/right and vertical/horizontal wheel reports include actual one-based content cells and Ctrl/Alt modifiers. Same-cell motion is suppressed. Ten logical wheel units equal one tick, with fractional accumulation and a 64-report per-event cap.
- Shift starts a local selection/Primary gesture whose ownership lasts through release even if Shift changes. Shift-wheel uses local history; a normal app-owned middle click never also pastes. Fresh Tab Bar/padding-outside events do not report. Accepted app drags/releases clip at content edges; legacy/UTF-8 positions beyond their 223/2015 one-based range are not newly reported, while an accepted press's release clips to the encodable edge. SGR uses actual bounded grid coordinates. Unsupported X10, highlight tracking, urxvt and pixel-report modes are not implemented or advertised; terminfo remains conservative.
- Focus/Tab/pointer removal and observed tracking/encoding/screen-mode changes cancel captured ownership. Same-tab viewport scrolling cancels selection drag without discarding mouse button ownership. Rejected reports are dropped as whole events with fixed visible metadata; accepted presses are recorded only after enqueue succeeds, preventing orphan releases. Paste FIFO/barriers remain shared; no direct FD writes, retry/rerouting, payload logs, dependency or unsafe additions.
- `runtime_mouse_reports_only_enabled_modes` first FAILed against the empty router, then PASS. Covers enabled/disabled modes, exact button/release/motion/wheel/modifier bytes, local gesture ownership, strip/stale-target exclusion, finite/bounded wheel events, rejection and lifecycle reset. `mouse_encoding_bounds_are_exact` checks legacy/UTF-8 maxima and release clipping. `viewport_scroll_preserves_mouse_press_ownership` checks both local and app ownership through real core history movement plus the runtime cancellation helper.
- Independent review found the viewport cancellation bug: Shift-wheel/PageUp after an accepted press dropped its release; local selection could also leak 1003 motion. Native regression reproduced the missing releases before the fix. Both variants were corrected, re-reviewed with no remaining concrete findings, and retested.
- Final workspace: 251 combined / 249 standalone library tests, 13 integration tests and 2 doctests PASS; one existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees. Standalone excludes deferred T129.
- Owned headless Sway on both final binaries: exact raw-PTY mouse bytes, middle-click exclusivity, Shift selection/Primary paste, strip exclusion, focus cancellation, and both ownership cases across verified viewport changes PASS. Color/geometry queries, split/burst source replies, history/reflow/selection pixels, custom/default scroll bindings, full Clipboard/Primary/selection/Tab matrix and partial-paste cancellation also PASS. The previous scroll probe now owns a raw input reader while mouse mode is enabled, so valid mouse bytes never contaminate its Shell command line.
- T129 implementation/docs/fixtures remain preserved and excluded. No push, install or system settings changes. CPU affinity 0–1; Cargo jobs=2. Real desktop Sway/Fcitx5/Firefox/Kitty acceptance remains deferred and NOT RUN. Logs `/tmp/ptyra-t162-*`.


## TASK-163

- Dependencies TASK-027/133/160 satisfied. A deduplicated runtime focus tracker emits `CSI I` / `CSI O` only when the corresponding source Tab currently enables DEC 1004. Keyboard window enter/leave, active-Tab switch/close successor and seat/keyboard removal update the tracker immediately. Duplicate/no-op events do not repeat reports; unrelated-surface leave events are ignored. Switching while unfocused remains quiet.
- Enabling/disabling the mode alone does not invent a focus transition. Actual transitions sample each source's current mode, including the old hidden Tab. Closed sources are skipped rather than redirected; the valid focused successor receives its own focus-in only when enabled. Both transitions use the existing bounded source-Tab FIFO and paste ordering. A whole-report enqueue failure shows fixed metadata and advances the tracker without retrying or suppressing the other Tab's transition.
- `runtime_focus_reports_follow_tab_focus`: first FAIL against the empty tracker, then PASS. Covers disabled/enabled modes, same-target deduplication, separate old/new source modes, repeated leave/removal, invalid/inactive targets, queue rejection without cross-Tab starvation/retry, and closed-source/successor isolation.
- Final workspace: 252 combined / 250 standalone library tests, 13 integration tests and 2 doctests PASS; one existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees. Standalone excludes unaccepted T129.
- Owned headless Sway on both binaries: three raw PTYs verify exact focus streams across new/switch Tabs, window workspace leave/enter, repeated no-op focus and active-Tab close successor. The third Tab keeps reporting disabled across all transitions and receives no focus bytes. Existing mouse/gesture-ownership, palette/geometry, reply burst, history/selection/scroll, full Clipboard/Primary/Tab and partial-paste cancellation matrices PASS on both final binaries. Seat/keyboard-removal state is deterministic coverage, not a claimed separate native hot-unplug run.
- Self-reviewed the lifecycle call sites and existing FIFO/poll integration. T129 source/docs/fixtures remain preserved and excluded. No dependency/unsafe addition, push, install or global settings change. CPUs 0–1; Cargo jobs=2. Real desktop Sway/Fcitx5/Firefox/Kitty acceptance remains deferred and NOT RUN. Logs `/tmp/ptyra-t163-*`.


## TASK-164

- Dependencies TASK-012/027/128/130 satisfied. Runtime samples each active Tab's APP_KEYPAD and APP_CURSOR modes for both initial keys and repeat. XKB translation carries NumLock state from the compiled keymap's named virtual modifier, not an assumed Mod2 bit. The deterministic fixture deliberately maps NumLock to Mod3.
- Explicit legacy subset: normal keypad digits/operators/Enter/Tab/Space and navigation aliases map to their ordinary keys. Application keypad emits VT100/VT220 SS3 suffixes for digits/navigation, decimal, operators, equal, Enter, Tab and Space; PF1–4 keep the established F-key encoder. NumLock overrides application keypad. Shift/Ctrl use the ordinary modified-navigation/control path; Alt prefixes ESC. Navigation follows APP_CURSOR where applicable. Reference: https://invisible-island.net/xterm/ctlseqs/ctlseqs.pdf. This is a documented subset, not full PC/VT220/xterm keypad compatibility.
- Existing Enter/arrows/Ctrl+C/F-key bytes are unchanged. Legacy Ctrl+Shift printable combinations use ordinary control bytes; Super combinations explicitly return Unsupported instead of unsolicited CSI-u. NumLock/ScrollLock modifier events emit nothing. Unknown multimedia keys and multi-symbol XKB results remain explicit Unsupported, without partial bytes. Negotiated Kitty keypad/event semantics remain later tasks, not a claimed legacy feature.
- `legacy_keypad_obeys_terminal_modes`: first FAIL for KP Enter, then PASS across normal/application cursor and keypad combinations, NumLock on/off and nonstandard mapping, modifiers, repeat mode changes, release and focus cancellation. `legacy_keypad_aliases_and_modifier_bytes_are_explicit` covers rare keypad aliases, modifier bytes and explicit unsupported cases.
- Final workspace: 254 combined / 252 standalone library tests, 13 integration tests and 2 doctests PASS; one existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees. Standalone excludes deferred T129. Independent read-only review found no concrete correctness, ownership or security regression; it did not independently execute tests.
- Owned headless Sway on both final binaries: actual XKB keypad keys and raw PTYs verify all mode combinations, NumLock, modified navigation, ordinary Enter/Shift+Enter/Ctrl+C/F1–5, no unsolicited Kitty bytes, distinct active-Tab modes and RIS reset. Existing mouse/focus/query/reply/history/selection/scroll probes, full Clipboard/Primary/Tab matrix and partial-paste cancellation PASS on both binaries.
- T129 source/docs/fixtures remain preserved and excluded. No dependency/unsafe addition, push, install or global settings change. CPUs 0–1; Cargo jobs=2. Real desktop Sway/Fcitx5/Firefox/Kitty acceptance remains deferred and NOT RUN. Logs `/tmp/ptyra-t164-*`.


## TASK-165

- Dependencies TASK-100/140/158 satisfied. The native pointer adapter calls the existing explicit Ctrl+left-press HTTP(S) gate only for the active keyboard-focused Tab, with the content origin removed and historical display offset respected. Output, hover, release, ordinary clicks, stale targets, unsupported schemes and outside/Tab-Bar coordinates never launch. Application mouse keeps ownership; Shift+Ctrl+click uses its existing local override without also sending mouse bytes or starting a selection.
- Activation must match the last submitted Tab/content epoch/display offset/content geometry. Notice/paste-covered submitted frames cannot activate links, including the click dismissing a notice. Review found that using a newer live grid or clearing a notice before hit-test could open an unseen target. The deterministic stale-scroll/output/geometry/Tab/overlay regression first failed, then passed after this guard; independent re-review found no remaining concrete issues.
- The adapter invokes `xdg-open` with exactly one literal URI argument, never a shell command. Stdin/stdout/stderr are null. At most four outstanding helpers have bounded 256 KiB-stack waiters; their one-byte status Unix sockets wake the existing poll loop. This narrowly justified blocking wait is off the UI thread because a desktop opener may wait for its browser, and avoids unbounded threads, zombies or periodic child polling. It does not constrain the external browser's resource usage or force-close it. A missing/failing opener or exhausted limit yields only fixed recoverable visible metadata; no URI or child output is logged.
- `runtime_hyperlink_open_requires_explicit_click`: first FAIL for missing behavior, then PASS. Tests historical hit-testing, exact URI preservation, focus/Tab/button/modifier/outside gates and metadata-only errors. `hyperlink_adapter_is_literal_bounded_and_recoverable` verifies argv, cap, completion/failure/closed-channel cleanup and reuse. The submitted-frame regression additionally covers the reviewed visibility risk.
- Final workspace: 257 combined / 255 standalone library tests, 13 integration tests and 2 doctests PASS; one existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees. Standalone excludes deferred T129.
- Owned headless Sway on both final binaries uses a temporary fake `xdg-open`, not a real browser/network target. Exact argv containing shell metacharacters remains literal; output/hover/invalid clicks stay inert; history clicks, application-mouse ownership, four slow helpers with keyboard input still draining, reaped helper PIDs, failure/dismiss/retry and payload-free logs all PASS. Existing keypad/focus/mouse/query/reply/history/selection/scroll probes, full Clipboard/Primary/Tab matrix and partial-paste cancellation PASS on both binaries.
- T129 implementation/docs/fixtures remain preserved and excluded. No dependency/unsafe addition, push, install or global settings change. CPUs 0–1; Cargo jobs=2. Real desktop Sway/Fcitx5/Firefox/Kitty acceptance and real browser handoff remain deferred and NOT RUN. Logs `/tmp/ptyra-t165-*`.


## TASK-166

- Dependencies TASK-006/017/026/127 satisfied. DEC 2026 is observed through the existing secondary VTE parser, alongside its keyboard protocol observer, without adding an ANSI parser. The terminal core intentionally continues immediate parsing, queries and bounded source-Tab replies. Presentation alone is held until end or a 150 ms monotonic deadline after runtime observes the begin. The former `NoSync` shortcut is replaced with this explicit presentation policy; VTE byte buffering remains disabled to preserve the verified one-byte OSC palette/query dispatch path.
- Each Tab owns its hold state. Hidden Tabs cannot hold the active Tab's frame; their deadlines still expire. Runtime takes the earliest sync/repeat deadline in its existing poll, with no periodic wakeup after expiry. PTY draining, keyboard input and query replies continue while a frame is held. DECRQM 2026 reports the actual held/reset state through a narrow parsed-query handler and the existing reply FIFO. RIS and ordinary end release the requested mode.
- Repeated begins, end+begin or RIS+begin before any frame submission retain the first deadline, preventing indefinite extension. After a timeout and actual submitted frame, a new end+begin can rearm even when both arrive in one PTY read. Expired repeated begins alone cannot rearm. Local selection is cancelled while synchronized pixels are unsubmitted, including the interval between deadline expiry and actual submission; this prevents copying unseen replacement text. Application-mouse routing and release ownership remain earlier and unchanged; T165's submitted-link guard remains effective.
- `runtime_sync_update_timeout_releases_frame`: first FAIL for the missing deadline, then PASS with fake clock, immediate grid/replies, repeat-begin bound, active/hidden Tab isolation, end and reset. `sync_sequences_preserve_queries_and_split_boundaries` covers every split, mixed sync/DSR/same-OSC palette queries, unsupported/cancelled sequences, actual query state and clock overflow. `sync_reset_cannot_extend_hold_or_select_unseen_text` covers selection, reset deadline, post-expiry pre-submission visibility, and batched restart after actual submission.
- Independent review identified reset-based deadline extension, unseen local selection, and expired-state restart across coalesced end+begin. The selection regression reproduced the defect before correction; all three have deterministic coverage, were corrected and re-reviewed with no remaining concrete findings. The reviewer did not execute tests.
- Final workspace: 260 combined / 258 standalone library tests, 13 integration tests and 2 doctests PASS; one existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees. Standalone excludes deferred T129.
- Owned headless Sway on both binaries: actual compositor pixels remain unchanged while the new core state and exact mode/DSR replies are already available; keyboard bytes drain during the hold. Early end, silent missing-end timeout, repeated begin and repeated pre-presentation RIS+begin release correctly. The silent case needs the poll deadline alone; post-timeout idle CPU sampling finds no busy loop (not a formal performance benchmark). Existing hyperlink/keypad/focus/mouse/query/reply/history/selection/scroll probes, full Clipboard/Primary/Tab matrix and partial-paste cancellation PASS on both binaries.
- T129 implementation/docs/fixtures remain preserved and excluded. No dependency/unsafe addition, push, install or global settings change. CPUs 0–1; Cargo jobs=2. Actual presentation still waits for compositor/frame/buffer readiness; 150 ms is the terminal's hold limit, not a compositor latency guarantee. Real desktop Sway/Fcitx5/Firefox/Kitty acceptance remains deferred and NOT RUN. Logs `/tmp/ptyra-t166-*`.


## TASK-167

- Dependencies TASK-015/031/125/126/140 satisfied. Runtime negotiates compositor up to v6 and output up to v4. A fresh `preferred_buffer_scale` takes precedence; otherwise it uses the maximum completed scale of entered outputs, or 1 with none. Output scale updates apply at `done`. Surface enter/leave, output identity and global removal are tracked without polling. Ordinary enter/leave retains a valid surface preference. Removing an entered output invalidates a potentially stale preference: native Sway 1.9 sent global removal and a new enter without a replacement preference during this test.
- Logical configure size is separate from physical buffer size. One checked conversion drives SHM dimensions/stride/damage, raster metrics, content origin, Tab Bar, query cell pixels, pointer conversion and paste-prompt geometry. The buffer scale is committed with its matching buffer. Logical cell advances stay stable across integer scales; glyph size/baseline scale with them, and a scale change clears cached masks. The 8-logical-unit Tab Bar padding scales too. Local hit tests wait for submitted geometry, while accepted application-mouse releases retain ownership. Double/triple-click motion tolerance remains 4 logical units at every scale.
- Supported buffer scale is integer 1–4, reduced to the highest scale fitting the existing 4,194,304-pixel and 256x512 physical-cell caps before allocation. Reduced resolution is a valid fallback; it does not promise fractional-scale sharpness. No fractional-scale/viewport protocol is implemented. At most 64 live outputs are bound. v3+ outputs receive `release`; v1/v2 use local backend retirement and a non-replenishing lifetime limit of 64 bindings because the legacy protocol has no release request. Beyond that legacy limit, new outputs use the remaining surface preference or scale-1 fallback. General oversized logical configure handling remains TASK-174.
- `runtime_scale_keeps_logical_and_buffer_coordinates_consistent`: first FAIL for missing implementation, then PASS for output enter/leave/done/removal, preferred-scale precedence, legacy binding limits, checked geometry/overflow/caps and pointer conversion. Additional deterministic tests cover scaled Tab boundaries, glyph-cache invalidation and exact scale-1 pixel restoration, and equivalent jittered word/line-selection gestures at 1/2/1. Configure invalidates unsubmitted local hit-test geometry.
- Review found the fixed-pixel multi-click tolerance and legacy object-retirement gaps. Native testing exposed the stale preference on output removal; review narrowed the workaround to removal rather than ordinary enter/leave. All were corrected and independently re-reviewed with no further concrete findings. The reviewer did not run builds/tests.
- Final workspace: 264 combined / 262 standalone library tests, 13 integration tests and 2 doctests PASS; one existing opt-in integration ignored. Format, Clippy `-D warnings` and build PASS on both trees. Standalone excludes deferred T129.
- Owned headless Sway on both final binaries: 1→2→1 scale changes, moving to a second scaled output and removing it verify doubled actual compositor marker pixels/cell metrics, unchanged logical rows/columns, exact application-mouse bytes, scaled Tab clicks and jittered CJK selection/Copy. A temporary standalone build capped negotiation at compositor v4/output v2 passes the same native sequence, exercising absence of preferred-scale events and legacy output retirement; normal negotiation was restored and rebuilt afterward.
- Synchronized-update, hyperlink, keypad, focus, mouse, query/reply, history/selection/scroll probes and the full Clipboard/Primary/Tab/partial-paste matrices PASS on both final binaries. One standalone matrix initially timed out because its old `cat` plus fixed sleep allowed the shell prompt to arrive after selection/publication. The fixture now holds raw PTY output behind a real DSR readiness barrier; the corrected complete matrix and separate partial-paste runs PASS on both binaries. The original failure log is retained as `/tmp/ptyra-t167-clean-native-before-fixture-fix.log`.
- T129 raster implementation blocks and complete preedit test, README, IME source and native fixture remain byte-preserved and excluded. No dependency/unsafe addition, push, install or global settings change. CPUs 0–1; Cargo jobs=2. Real desktop Sway/Fcitx5/Firefox/Kitty/AMD acceptance remains deferred and NOT RUN, including IME scale/candidate geometry reserved for TASK-176. Logs/scripts `/tmp/ptyra-t167-*`.

## TASK-173 follow-up: ncurses / htop color contract

- Real htop 3.3.0 reproduced the user's unreadable black-on-black fields in both the then-current debug binary and the older release binary. The embedded standalone terminfo entry omitted `op`. ncurses therefore rejected `use_default_colors()` and htop's normal `init_pair(..., foreground, -1)` requests, leaving those pairs black/black. Raising the pair count or adding bold alone did not fix them. The 8-color declaration also made htop select ANSI black for its gray pair instead of index 8. Pinned upstream evidence: [htop default-color initialization](https://github.com/htop-dev/htop/blob/68c970c7ef4a0682760ed570b3d82388ae7ccf54/CRT.c#L1039-L1042), [htop pair/gray selection](https://github.com/htop-dev/htop/blob/68c970c7ef4a0682760ed570b3d82388ae7ccf54/CRT.c#L1109-L1127), and [ncurses default-color prerequisite](https://github.com/ThomasDickey/ncurses-snapshots/blob/f94b0bf6e093e63f799ddfa04d2be2d0afe05e34/ncurses/base/lib_dft_fgbg.c#L69-L95).
- The fix only updates the source and embedded compiled terminfo to advertise existing support: 16 ANSI colors, 256 pairs, `op=\E[39;49m`, `bold=\E[1m`, and proper normal/bright foreground and background sequences. No raster policy, palette, user config or TERM override was changed. In particular, explicit black remains black; bold does not implicitly remap colors. This is a focused compatibility correction, not completion of the still-unchecked installation task TASK-193.
- The extended deterministic `terminfo_does_not_claim_unsupported_features` test failed against the old entry, then passed. It verifies the capability allowlist, all normal/bright core indices and that `op` resets colors while preserving bold. The new opt-in `PTYRA_TEST_TERMINFO=1` probe uses the actual private embedded TERMINFO, real ncurses default-background pairs, pair 255, all 16 `tparm` expansions and exact compositor pixels for foreground/background/bright black and default-color reset with bold. Every native harness launch also recompiles the source with `tic` and checks byte parity with the embedded entry.
- Full workspace checks: combined 279 / isolated 277 library tests, 13 integration tests and 2 doctests PASS; the opt-in fish integration is ignored by the aggregate run and was then explicitly run on both trees. `fish_multiline_prompt_redraw_keeps_one_character` PASS with `--no-config` and an owned deterministic prompt, without loading user startup files (`/tmp/ptyra-htop-{combined,clean}-fish.log`). Format, Clippy `-D warnings`, combined/isolated debug builds and the requested release rebuild PASS. Logs: `/tmp/ptyra-htop-{combined,clean}-{test,fmt,clippy}.log`, `/tmp/ptyra-htop-build.log`, `/tmp/ptyra-htop-clean-build.log`, `/tmp/ptyra-htop-release-build.log`. The standalone tree excludes all deferred TASK-129 changes.
- Controlled before/control htop captures used only an owned headless Sway, a private HTOPRC and an owned harmless process filter. Inspected baseline/control screenshots: `/tmp/ptyra-htop-diagnosis/debug-current/baseline-before.png` and `/tmp/ptyra-htop-diagnosis/debug-op16/baseline-before.png`. Actual SGR/pixel checks separated named/indexed black, explicit bright black, bold, dim, inverse and foreground/background. A temporary `op`-only entry restored normal colors; adding truthful 16-color support restored gray, without a renderer workaround.
- An initial throwaway capture wrapper incorrectly inherited its own SHELL through util-linux `script`; it was corrected to use `/bin/sh`, all exact-path residual probe processes were terminated and their absence was verified. No evidence from that invalid attempt counted. An initial style/scale invocation combined synthetic-font and normal-font fixture assumptions; style checks passed but the scale probe timed out. The unchanged established separate configurations were rerun. The invalid-combination log is retained at `/tmp/ptyra-htop-incompatible-font-scale-flags.log`; neither setup problem was treated as a production regression.
- Original TASK-129 tracked changes are byte-identical to the pre-fix diff; both untracked IME files retain their original hashes. No TASK checkbox, dependency, unsafe code, installation, push, desktop setting or other global configuration was changed. Checks ran on CPUs 0–1 with Cargo jobs=2. Real desktop/Fcitx5/AMD acceptance remains separate and NOT RUN. Restarting the entire Ptyra process is necessary to use its new embedded entry; opening a new Tab in an old running process does not update the executable.
- Final owned native matrix PASS: actual ncurses/default-color/16-color pixels on combined, isolated and rebuilt release binaries; CJK/combining/missing-glyph fonts, SGR styles, cursor/blink/partial damage, scale/output migration, configured palette/OSC precedence and ordinary keyboard/reconnect on combined and isolated binaries. Summary `/tmp/ptyra-htop-native-checks.log`; detailed `/tmp/ptyra-htop-{combined,clean}-{terminfo,styles,scale,palette}.log` and `/tmp/ptyra-htop-release-terminfo.log`. Final real htop captures on both rebuilt binaries were inspected. The throwaway harness reused the filename `before.png`; the preserved pre-fix files are `baseline-before.png` (21:04 +08:00), while `/tmp/ptyra-htop-diagnosis/debug-current/before.png` (21:13:17, SHA-256 `9c98b2ad3e0af4639c2aa4ee248b099ab973b5eb9ae6aa2e32a3148ba86c8dbf`) and `/tmp/ptyra-htop-diagnosis/release-current/before.png` (21:13:25, SHA-256 `76e6342979d52fd03acf4229cb52e63a4ed2f34c24c59f0f40f72b76b485b34b`) are the actual post-fix screenshots. Both restore missing labels, bars and gray percentages with the same user font-only config, no palette override. Exact synthetic color samples also agree between debug and release (`/tmp/ptyra-htop-actual-after.log`).
- The old release artifact had mtime 2026-11-06 18:05:32 +08:00 and SHA-256 `00b889bbb2f1448ad87397a0f0df9a1db9e76421b37c01df73b7274da901937d`; its synthetic DIM pixels differed from current source. The rebuilt `target/release/ptyra` has mtime 2026-11-06 21:08:44 +08:00 and SHA-256 `f8436e4a4871a8a1d59afadf88fe8babcd385c8b0a7cf3751a6616c988b41e20`, verified with the fixed embedded entry. Combined binaries include the existing uncommitted T129 implementation. These artifact checks do not identify which binary any pre-existing user desktop process is running. No user process was restarted.


## TASK-181 — encoder coverage contract

- The complete ready-to-negotiate subset is **bit 1 only** (disambiguation), exported as `READY_KEYBOARD_FLAGS`. Press and repeat have identical bytes; release is suppressed. `KeyboardProtocol` and the live encoder still use zero. TASK-182 may enable only this ready subset; TASK-183 owns enhanced native IME/shortcut acceptance. Existing TASK-111 bit-2 event primitives remain accepted and tested separately, but are **not ready for negotiation**. Bits 4/8/16, every combination containing them, and unknown bits fail atomically.
- Verified 2026-11-06 against the [published Kitty protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/), its [reference encoder](https://raw.githubusercontent.com/kovidgoyal/kitty/master/kitty/key_encoding.c), [reference tests](https://raw.githubusercontent.com/kovidgoyal/kitty/master/kitty_tests/keys.py), and [XKB adapter](https://raw.githubusercontent.com/kovidgoyal/kitty/master/glfw/xkb_glfw.c). Literal fixtures cover every accepted functional identity: navigation, F1–F35, Print/Pause/Menu, available media keys, numeric/operator/navigation keypad keys and aliases. XKB AudioPlay means MEDIA_PLAY. No XKB identity is invented for MEDIA_PLAY_PAUSE or MEDIA_REVERSE; private-use Unicode text stays text.
- Printable keys preserve their actual shifted UTF-8 on press/repeat; release emits nothing. Non-text reports use the unshifted identity, including shifted media/function/control keys and Ctrl/Alt/Super/Hyper/Meta combinations; resolved keypad navigation retains XKB NumLock/Shift selection. Actual printable text is preserved even when the base is functional or unknown. Non-text repeat/release adds `:2`/`:3` with bit 2. Without bit 2, repeat equals press and release is suppressed. Plain/lock-only Enter/Tab/Backspace retain reset-friendly bytes and suppress release; modified forms, including Shift+Enter, have identical CSI press/repeat bytes with ready bit 1, and CSI release only in the unready bit-2 primitive. Non-text keypad identities are distinct with bit 1; bit 2 alone uses normal-key equivalents. Enhanced modes ignore legacy application cursor/keypad encoding. Lock state is included in CSI, not raw text. Modifier-only keys (including locks and ISO level switches) stay silent without bit 8.
- Bit-2 primitive limitations, not part of the ready subset: the published text-event rule suppresses printable releases, unlike current Kitty XKB reference tests that emit a CSI release for a textless release event. Bit-2-only Escape repeats/releases carry CSI event fields, unlike the reference's early raw-Escape shortcut. Modified reset-control releases follow the reference's distinction from plain reset keys. More decisively, current modifiers cannot identify a previously encoded press: Ctrl+A followed by releasing Ctrl before A, or Shift+Enter followed by releasing Shift before Enter, loses the matching key release. Independent review identified this and `kitty_event_primitive_is_not_ready_without_press_ownership` records it. Stateful press ownership must be completed before bit 2 can join the ready subset. No existing TASK-111 test was removed or weakened; this is not a claim of byte-identical Kitty behavior or full protocol support.
- Hyper/Meta come from distinct named XKB modifier bits after excluding conventional Shift/Ctrl/Lock/Alt/Super and mapped NumLock; overlapping Hyper takes precedence over Meta. Aliases do not duplicate Alt/Super. Named Hyper/Meta state is ignored in legacy mode, preserving its established bytes; the prior legacy Super restriction remains. Effective depressed/latched/locked state is used, and all eight protocol bits fit the maximum encoded value 256. Missing named mappings mean no invented Hyper/Meta state. Existing XKB multi-symbol keys and unmapped non-text symbols remain explicitly unsupported rather than partially written. IME commits remain a separate UTF-8 owner.
- Test-first failure: `/tmp/ptyra-t181-red.log` rejects the first enhanced keypad Home fixture before implementation. `kitty_supported_flags_match_complete_encoder_coverage` and companion fixtures cover each accepted key family, all modifier bit combinations, flags 0/1/2/3, press/repeat/release, actual XKB Shift/Unicode/remapped locks/aliases, unsupported combinations, and truthful zero query replies. A second red fixture, `/tmp/ptyra-t181-lock-escape-red.log`, exposed missing CapsLock on a bit-2 Escape press; the primitive now preserves it. A third red fixture, `/tmp/ptyra-t181-unshifted-red.log`, reproduced Shift+Play incorrectly reporting Pause; two-level media/function/control/text/keypad fixtures now verify canonical identity and preservation of actual text. Full verification results are recorded below after final checks.

- 2026-11-06 resume：核對 `ccd68a7` 同中斷前 baseline 一致。三個 TASK-181 source/test files 與先前獨立 checkout 逐 byte 相同；TASK-129 七個既有改動檔案嘅 SHA-256 全部吻合保留紀錄。今次只補驗證、TASK 狀態同 commit，冇再改 encoder。
- 重新執行目標 test：PASS。完整 workspace 首次喺 sandbox 內因 `UnixStream::pair()` 回傳 EPERM 而 FAIL；sandbox 外重跑 PASS：311 unit tests、13 integration tests、2 doctests。另明確執行 ignored fish regression：PASS。Format、Clippy `-D warnings`、`git diff --check`：PASS。全部 Cargo checks 用 `--locked --offline`，CPU affinity 0–1、build jobs=2、test threads=2。
- 先前相同 source 嘅獨立 checkout 驗證：307 unit tests、13 integration tests、2 doctests、額外 fish regression、Format、Clippy 同 build 全部 PASS。Log：`/tmp/ptyra-t181-checks.log` 同 `/tmp/ptyra-t181-{combined,clean}-test_--workspace.log`。今次冇重跑已通過而 source 未變嘅 native matrix。
- 先前 owned headless Sway matrix 喺 combined／獨立 binary 全部 PASS：Kitty query bursts/pressure、失敗 Tab 隔離、PTY backpressure、configure recovery、fonts/styles/cursor、scale、keyboard/keypad/focus/mouse、history/selection、Clipboard/Primary、Tabs 同 pending-paste cancellation。Combined binary 嘅 private Fcitx5 倉頡 preedit/commit、focus/restart，同 IME backpressure 亦 PASS。Logs：`/tmp/ptyra-t181-final-native.log`、`/tmp/ptyra-t181-final-{combined,clean}-*.log`；呢啲結果唔代替真 desktop acceptance。
- Release build、native terminfo/keyboard/query pressure 同兩種 stream-failure probes 先前全部 PASS；今次核對 `target/release/ptyra` SHA-256 仍為 `86b0100ebde0c7134bbcdde8da3f3898c893c108461881315a25832cd154dcf8`。Logs：`/tmp/ptyra-t181-final-release-build.log`、`/tmp/ptyra-t181-final-release-native.log`、`/tmp/ptyra-t181-final-release-failure-{osc,combining}.log`。

```text
TASK: TASK-181
Status: DONE
Dependencies: satisfied — TASK-108, TASK-110, TASK-111, TASK-164
Changed files: src/keymap.rs, src/kitty/encode.rs, src/kitty/encode_coverage.rs,
  TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline kitty_supported_flags_match_complete_encoder_coverage
Result: PASS
Workspace tests: PASS — 311 unit, 13 integration, 2 doctests；額外 fish regression PASS
Format / Clippy: PASS
Manual / Integration checks: 相同 source 嘅 owned headless Sway/private Fcitx5 matrix PASS
  真 desktop、enhanced runtime Kitty、AMD/Mesa acceptance：NOT RUN
Security / Privacy impact: 冇新增 dependency、unsafe、payload logging 或系統設定改動
Known limitations: 只有 bit 1 ready；bit 2 欠 press/release ownership；其他 flags 拒絕
  Runtime 仍宣告 0 flags，negotiation 屬 TASK-182；TASK-129 保持未提交及未勾選
Ready for [x]: YES — 沿用已批准嘅 checkbox 更新同逐項 commit
```

## TASK-182 — Runtime Kitty negotiation（2026-11-07）

- 預設保持 0 flags；app 要求 enhancement 後，只接受 TASK-181 已驗證嘅 bit 1。要求 31 flags 時，query 如實回覆 1。Runtime press／repeat 每次直接讀取 active Tab 嘅當前 mode；冇新增另一份 cached flags。Shift+Enter 喺 bit 1 下輸出 `CSI 13;2u`，未 opt-in 時維持 legacy bytes。
- 沿用每 Tab 嘅 main／alt stacks 同 32-entry 上限；set／add／remove、push／pop、screen switch 同 RIS reset 共用同一 state。未完成嘅 bits 2／4／8／16 不參與 negotiation，release 維持不輸出。Protocol 依據：[Kitty keyboard progressive enhancement](https://sw.kovidgoyal.net/kitty/keyboard-protocol/#progressive-enhancement)。
- `runtime_kitty_negotiation_controls_active_encoder` 使用固定 font/XKB fixtures、無 PTY 嘅 Tab registry 同 fake clock。逐 byte feed 驗證 query 同 actual encoder bytes、malformed mode、main／alt 隔離、mode 改變後嘅 repeat、切 Tab 取消 repeat、hidden Tab negotiation、close 同新 Tab reset。先測試失敗：`/tmp/ptyra-t182-red.log` 顯示要求 bit 1 後仍回覆 0；接線後 PASS。
- 更新已有 query fixtures，讓 negotiated flags 同 encoder 一致；native raw-child fixture 結束前重設 mode。新 native probe 逐步核對 Ctrl／Alt keys、Shift+Enter、F1、arrows、keypad Enter、Esc、普通文字、repeat 同 consumed shortcuts；兩個真 PTY 驗證 hidden Tab mode 改變唔影響 active Tab。首次 native run 嘅 Kitty assertions 已 PASS，但舊 harness 假設全程只發生一次 Copy；改為核對該步驟增加一次後，整套重跑 PASS。
- Combined workspace：312 unit tests、13 integration tests、2 doctests PASS；ignored fish regression 另行執行 PASS。獨立 checkout 排除 TASK-129：308 unit tests、13 integration tests、2 doctests，加跑 fish regression 全部 PASS。兩份 source 嘅目標 test、Format、Clippy `-D warnings` 同 build 均 PASS。Cargo 使用 `--locked --offline`、CPU affinity 0–1、jobs/test threads=2。Logs：`/tmp/ptyra-t182-{focused,workspace,fish,fmt,clippy}.log` 同 `/tmp/ptyra-t182-clean-*.log`。
- Combined／獨立 debug binaries 喺 Ubuntu 24.04.4、owned headless Sway 1.9 + pixman 通過新 Kitty probe、legacy keypad、query flood/backpressure、4096-query bursts、keyboard/focus/reconnect 同 font pixels。Combined 額外通過 Clipboard／Primary／Selection／Tabs matrix；private Fcitx5 5.1.7 通過既有 legacy-mode 倉頡 preedit、一次 UTF-8 commit、focus、restart regression。Logs：`/tmp/ptyra-t182-native-final.log`、`/tmp/ptyra-t182-clean-native.log`、`/tmp/ptyra-t182-clipboard.log`、`/tmp/ptyra-t182-ime.log`。
- Release build 同 native Kitty／query／ordinary keyboard probes PASS；`target/release/ptyra` SHA-256：`d878d4369b13b04130e6ca1d56052240ebd97b79011bf72ce028310e5c92a1d3`。Logs：`/tmp/ptyra-t182-release-build.log`、`/tmp/ptyra-t182-release-native.log`。冇重新啟動使用者現有 Ptyra。
- 冇新增 dependency、unsafe、FFI、payload logging 或系統設定改動。TASK-129 獨立檔案逐 byte 保留；共用 runtime/keyboard 檔案嘅原有 IME hunks 亦核對相同，唔包含喺本次 commit。未執行真 Sway 1.10.1 desktop、AMD/Mesa 或 enhanced multi-Tab IME acceptance；TASK-175／183 同其他 gates 保持未完成。

```text
TASK: TASK-182
Status: DONE
Dependencies: satisfied — TASK-112, TASK-113, TASK-130, TASK-133, TASK-180, TASK-181
Changed files: src/kitty/{encode.rs,encode_coverage.rs,protocol.rs}, src/terminal.rs,
  src/runtime.rs, src/runtime/{keyboard.rs,kitty_tests.rs,failure_tests.rs},
  src/pty/write/tests.rs, src/terminfo.rs,
  tests/{native_kitty.py,native_replies.py,native_runtime.py}, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline runtime_kitty_negotiation_controls_active_encoder
Result: PASS
Workspace tests: PASS — combined 312 unit；獨立提交 308 unit；各有 13 integration、2 doctests
  ignored fish regression 兩份 source 均另行執行 PASS
Format / Clippy: PASS
Manual / Integration checks: 隔離 Sway Kitty/legacy probes、Clipboard/Primary/Tabs、legacy Fcitx5 PASS
  release build/native probes PASS；真 desktop/enhanced multi-Tab IME acceptance NOT RUN
Security / Privacy impact: 只協商已驗證 bit 1；原有 resource limits、Tab ownership 同 logging policy 保留
Known limitations: bits 2/4/8/16 不支援 negotiation；未宣稱完整 Kitty Keyboard 支援
  TASK-129 保持未提交及未勾選；enhanced IME ownership 屬 TASK-183
Ready for [x]: YES — 沿用已批准嘅 checkbox 更新同逐項 commit
```

## Integration Gate Run 2026-11-13

Revision: `8aa0c804bbc4bade2e9e723821b40d0dfb7f50b4`.
Environment: Ubuntu 24.04.4 LTS; active native Wayland Sway `1.10.1-fde480b`; Fcitx5 5.1.7; AMD Radeon RX 6600, Mesa 26.2.4. Display mode was 1920x1080 at scale 1. The production renderer remains SHM.

| Gate | Result | Checkbox |
|---|---|---|
| Ubuntu 24.04 + Sway 1.10.1 launch, no GTK/Qt UI runtime | PASS on active desktop. Release `ptyra` mapped with app_id `ptyra`; `ldd` showed libc/libgcc_s and no GTK/Qt. | `[x]` |
| Firefox copy to Ptyra; Ptyra copy to Firefox/Kitty/other apps | NOT RUN. Owned headless fixtures verified Wayland offers and exact MIME bytes, but no browser or external terminal participated. | `[ ]` |
| Drag, double/triple click, soft-wrap selection copy | Headless Sway 1.10.1 integration PASS for pointer events, CJK, soft wraps, copy bytes. Real mouse acceptance NOT RUN. | `[ ]` |
| Large/empty offers, owner loss, paste cancellation and Tab routing | Headless Sway 1.10.1 integration PASS, including 131,073-byte rejection, invalid UTF-8, multiline decision, focus/Tab cancellation and Primary separation. | `[ ]` |
| Primary Selection / middle click | Headless virtual-pointer integration PASS. Real compositor/app workflow NOT RUN. | `[ ]` |
| Fcitx5 preedit/commit/focus/Tab | Private D-Bus Fcitx5 5.1.7 + Sway 1.10.1 integration PASS, including exact Cangjie commit, Tab lifecycle and restart. Candidate popup positioning on the user desktop NOT RUN. | `[ ]` |
| 5–10 Tabs, isolated PTYs/Clipboard/IME | 60-second five-Tab smoke PASS across output, resize, switch, reopen, input, Clipboard and IME. Full soak below ended early. | `[ ]` |
| htop, vim, tmux, Codex | htop, vim and isolated tmux opened in Ptyra on active Sway and accepted their quit/detach keys. Codex interactive TUI NOT RUN. Vim printed a user-plugin warning (`YouCompleteMe` could not import `imp`). | `[ ]` |
| PSS, idle CPU and frame rate | Headless 60-second samples recorded for 1/5/10 Tabs. FPS and GPU memory are unavailable; frame counts include startup. | `[ ]` |
| Long soak | 3,600 seconds requested; run ended after 2,624 seconds with `TimeoutError` in `reopen`, operation 15,008. Each scenario ran 2,144 times; cleanup PASS. This is a failed/incomplete gate. | `[ ]` |
| Kitty Keyboard / Graphics official probes | Project native probes PASS on Sway 1.10.1; official external Kitty protocol probes NOT RUN. | `[ ]` |

### Commands and measurements

`cargo build --release --locked --offline`: PASS. Headless native probes used `PATH=/opt/sway-1.10.1/bin:$PATH` so the owned sessions matched the active compositor version.

- `native_runtime.py` with font/style/scale/graphics/Kitty flags: PASS.
- `native_ime.py ... --tabs --kitty`: PASS; private Fcitx5/Cangjie flow, exact UTF-8 commit, focus and Tab routing.
- Clipboard receive/Primary/cancel fixtures: PASS; selection/copy/pointer fixtures: PASS.
- Terminfo, color/query replies, keypad, mouse reporting, synchronized updates, focus and hyperlink fixtures: PASS. `PTYRA_TEST_TITLES=1` timed out waiting for `first-title`, both grouped and alone; title behavior remains unverified.
- Documented native packaging test, `PTYRA_TEST_PACKAGING_NATIVE=1 cargo test --workspace --locked --offline packaged_capabilities_match_runtime_support -- --nocapture`: PASS; temporary staged launcher, absolute binary, private TERMINFO and cleanup.

Benchmark ran 60-second samples after 5-second warmup per case. Mean Ptyra PSS was 14.85 MiB / 31.43 MiB / 52.04 MiB for 1 / 5 / 10 Tabs; single-core CPU registered 0.0% in each sample. Lifetime frame counts were 3 / 11 / 21, not FPS. GPU memory was `NOT AVAILABLE`. Results: `/tmp/ptyra-gates-benchmark-8aa0c80-final.json`.

The 100-round SHM/GLES offscreen replay produced identical 800-frame sequences and pixel readback PASS on both backends. Mesa identified AMD Radeon RX 6600 / Mesa 26.2.4. Mean SHM/GLES submit was 0.69/1.50 ms; mean PSS was 15.37/76.15 MiB; GPU memory remained unavailable. This probe has no Wayland presentation or vsync, so it does not decide the production backend. Results: `/tmp/ptyra-gates-renderers-8aa0c80-gles.json`.

The first soak attempt hit an existing Sway IPC readiness race during setup. The successful-start rerun used an in-memory retry around `get_version`; no source file changed. A 60-second smoke passed 346 operations, all seven scenarios, 55 samples and cleanup. The requested 3,600-second run later ended after 2,624 seconds on a `reopen` timeout; the report status is `ERROR`, not PASS. Five children remained in recorded samples and cleanup passed. One isolated five-Tab reopen action passed afterward, but the long-run timeout was not reproduced or explained. Reports: `/tmp/ptyra-gates-soak-smoke.json` and `/tmp/ptyra-gates-soak-8aa0c80-retry.json`.

Full browser-to-terminal Clipboard, real desktop candidate placement, Codex interactive use, official Kitty protocol probes, real-display FPS and the completed one-hour soak remain outstanding. Headless results do not check those gates.


## TASK-210 / TASK-211 — 2026-11-15

使用者要求先修正 selection auto-scroll 同 reset。兩項按次序實作；checkbox 保持 `[ ]`，等待真 desktop 驗收同狀態更新批准。

```text
TASK: TASK-210
Status: TODO（實作／自動驗證完成；真 desktop 手感驗收待做）
Dependencies: satisfied — TASK-006/141/143/144/156/158/159 全部 [x]
Changed files: src/runtime/selection.rs, src/runtime.rs, src/runtime/pointer.rs,
  src/runtime/raster.rs, src/terminal.rs, src/tabs/selection.rs,
  tests/native_selection_snapshot.py, tests/native_runtime.py,
  README.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace runtime_selection_autoscroll_is_bounded_and_variable_speed
Result: PASS
Workspace tests: PASS
Format / Clippy: PASS
Manual / Integration checks: headless Sway 1.10.1 PASS；真 desktop mouse 手感 NOT RUN
Security / Privacy impact: 無新 dependency、unsafe、network 或 payload logs；snapshot 最多
  MAX_TERMINAL_CELLS（2,000,000）個 occupied cells，唔複製 core spare rows。
Known limitations: 拖曳期間 RAM 隨 retained history 增加；未做新 benchmark。
  Auto-scroll 後 snapshot 只畫文字，沿用現有無 image-history anchors 嘅限制。
  放手恢復 live view，選取文字另行保存；Copy byte limit 不變。
Ready for [x]: NO（等待真 desktop 驗收同批准）
```

Auto-scroll 每 100 ms 移動 1–10 行，速度按超出內容區嘅 cell 距離增加。
Fake-clock tests 覆蓋上下方向、靜止 pointer、history 邊界、回到內容區、放手、切 Tab、reset、resize、alt screen、零 history。
Frozen-history rendering test 覆蓋 live output／palette 改動、CJK、combining 同 soft/hard wrap；原有 selection snapshot regression 保留。

```text
TASK: TASK-211
Status: TODO（實作／自動驗證完成；真 desktop 驗收待做）
Dependencies: satisfied — TASK-141/144/159/189/193 全部 [x]
Changed files: assets/ptyra.terminfo, assets/ptyra.terminfo.bin, src/terminfo.rs,
  src/terminal.rs, src/tabs/selection.rs, src/tabs/output.rs,
  src/runtime/raster/palette_tests.rs, src/runtime/selection.rs,
  tests/pty_spawn.rs, tests/native_selection_snapshot.py, tests/native_runtime.py,
  README.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace terminal_reset_clears_history_modes_and_saved_selection
Result: PASS（修正前重現 reset 後仍可 Copy 舊 saved selection）
Workspace tests: PASS
Format / Clippy: PASS
Manual / Integration checks: 真 reset utility + owned PTY PASS；headless Sway PASS；
  真 desktop／remote SSH reset NOT RUN
Security / Privacy impact: 只清除原 Tab terminal state；唔終止 shell，唔清除系統 Clipboard，
  唔修改全域 terminfo。清除 scrollback 無法復原。
Known limitations: 已開啟／已安裝嘅舊 binary 唔會自動更新；需要用新 binary 開啟 session。
  Remote reset 仍使用 remote host 自己嘅 terminfo。
Ready for [x]: NO（等待真 desktop 驗收同批准）
```

`rs2=\Ec` 已加入 source 同 compiled terminfo。RIS 清除 main/alt grid、history、graphics、saved selection、snapshot，恢復 modes、cursor、title 同 configured palette。原有 shell process 同其他 Tabs 保留。

### 實際驗證

- `cargo test --workspace`：**365 PASS，1 個原有 fish opt-in test ignored**。涵蓋 Clipboard、Selection、IME、Tabs、Renderer 同 Kitty regression。
- `cargo fmt --all -- --check`：PASS。
- `cargo clippy --workspace --all-targets -- -D warnings`：PASS。
- `cargo build --locked`：PASS，產物 `target/debug/ptyra`；未安裝、未替換 desktop launcher。
- `git diff --check`：PASS。
- `reset_utility_uses_embedded_terminfo_and_clears_history`：PASS。真正 `reset` command 經 private TERMINFO 產生 RIS；餵入有 history 嘅 terminal 後，history／display offset 為零，舊行不可再捲回。
- `PATH=/opt/sway-1.10.1/bin:$PATH PTYRA_TEST_SELECTION_SNAPSHOT=1 PTYRA_TEST_TERMINFO=1 python3 tests/native_runtime.py target/debug/ptyra /tmp/ptyra-selection-reset.png`：PASS。獨立 headless Sway `1.10.1-fde480b`／pixman；驗證原有 frozen pixels、持續 PTY output、Clipboard／Primary、stationary pointer 跨 12 行 history 嘅精確中文 Copy、reset 後空白畫面／無舊 history／舊 selection 失效，系統 Clipboard 保留。
- 測試曾遇 sandbox 拒絕 Unix socket／暫存 install 操作；取得執行權限後完整重跑通過。新增 fixture 嘅超界 pointer、escape 同 cursor-over-pixel 問題已修正，最後結果以上述完整重跑為準。

Logs：`/tmp/ptyra-task211-tests.log`、`/tmp/ptyra-selection-reset-native.log`。Headless integration 唔代替真 desktop mouse 速度手感、Fcitx5 或 Firefox／Kitty 互通驗收。


## TASK-212 — Color profile urgent fix (2026-11-15)

User APPROVE covers this fix. Checkbox remains pending desktop acceptance and status approval.

- Dependencies: TASK-020, TASK-172, TASK-173, TASK-193 are checked.
- Changed files: `src/shell.rs`, `src/pty.rs`, `src/pty/tests.rs`, `src/runtime.rs`, `src/runtime/failure_tests.rs`, `src/terminfo.rs`, `assets/ptyra.terminfo`, `assets/ptyra.terminfo.bin`, `tests/pty_spawn.rs`, `tests/fixtures/color_profile.py`, `tests/native_terminfo.py`, README/TASKS/VERIFICATION.
- Behavior: preserve TERM=ptyra; advertise 256 indexed colors and truecolor; derive COLORFGBG startup brightness hint from configured palette. Preserve explicit ANSI/RGB values and application themes.
- RED: `cargo test --workspace terminal_color_profile_matches_palette` failed before implementation because COLORTERM was removed.
- GREEN: `cargo test --workspace terminal_color_profile` PASS. Actual PTY integration runs Vim defaults with dark and light backgrounds; verifies background, 256 colors, syntax, dircolors recognition and ls SGR output. Uses temporary files and no user vimrc.
- Compiled terminfo tparm checked for every foreground/background index 0..255. Core test checks all indexed colors. Native fixture checks default-color pairs through pair 32766.
- Workspace: `cargo test --workspace` PASS outside sandbox: 345 unit tests, 20 integration tests, 2 doc tests; 1 pre-existing ignored test. Initial sandbox attempt blocked four filesystem/process tests with EPERM.
- Format / Clippy: `cargo fmt --all -- --check` PASS; `cargo clippy --workspace --all-targets -- -D warnings` PASS.
- Headless Sway: separate `PTYRA_TEST_TERMINFO=1` and `PTYRA_TEST_PALETTE=1` native runs PASS. Covers default and custom colors, cursor pixels, OSC replies/resets, truecolor/indexed rendering and new-Tab isolation. Initial combined flags failed because the custom palette replaces default expected colors; separate fixture runs resolve this conflict.
- Build: `cargo build --release --locked` PASS; workspace `ptyra` artifact replaced atomically with release binary. No user installation or global configuration changed.
- Security / privacy: no dependency, network, unsafe or logging changes; only child environment and bundled capabilities change.
- Limitations: COLORFGBG is a startup hint, not live theme synchronization. Explicit user Vim themes/settings retain control. Existing sessions require restart. Remote SSH terminfo remains separate. User desktop Vim/colorscheme acceptance NOT RUN; Ready for [x]: NO.

## TASK-213 — less warning / reverse scroll（2026-11-16）

```text
TASK: TASK-213
Status: TODO（實作及自動測試完成，待真 Sway 畫面驗收同狀態批准）
Dependencies: satisfied（TASK-027、TASK-193）
Changed files: assets/ptyra.terminfo, assets/ptyra.terminfo.bin,
  src/terminfo.rs, tests/pty_spawn.rs, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace terminfo_reverse_scroll_matches_core
Result: PASS（先因缺少 capability 而 FAIL，再補宣告後 PASS）
Workspace tests: PASS（346 unit、21 integration、2 doc；1 個原有 fish test ignored）
Format / Clippy: PASS
Manual / Integration checks: 真 PTY + less 590 PASS；真 Sway 畫面 NOT RUN
Security / Privacy impact: 無新增 dependency、unsafe、網絡或 payload logging；
  無修改全域 terminfo 或 user settings。
Known limitations: 未安裝或替換現有 launcher binary；已開啟 session 不會自動更新。
Ready for [x]: NO（待真 Sway 畫面驗收同狀態批准）
```

- `ri=\EM` 同 `il1=\E[L` 嘅 core fixtures 覆蓋 main／alt screen、頂行、scroll region 上下邊界、一般位置同 region 外；核對 grid 同 cursor。
- `less_uses_embedded_terminfo_without_warning` 使用 Ptyra 真 PTY/private TERMINFO；`tput` 核對 compiled bytes，實際 less 顯示 80 行固定資料，確認無 warning，`j` 後第一行係 row002，`k` 後恢復 row001，`q` 正常退出。無使用壓制 warning 選項。
- `cargo test --workspace terminfo` PASS；涵蓋 private entry lifecycle、capability allowlist 同 reset utility regression。
- `cargo test --workspace` 完整重跑 PASS，包含 packaging source／compiled／install 一致性。初次 sandbox run 有四個既有 filesystem／process tests 被 EPERM 阻擋；獲執行權限後重跑通過。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`git diff --check` PASS。
- Logs：`/tmp/ptyra-task213-unit.log`、`/tmp/ptyra-task213-tests.log`、`/tmp/ptyra-task213-clippy.log`。

## TASK-214–220 — Terminfo 宣告同能力驗證（2026-11-17）

使用者 APPROVE 實作 TASK-214–220，逐項完成 RED → 最小宣告／保留未宣告 → regression。使用者另外批准 TASK-217 嘅 dependency 例外，並確認 TASK-213「係 work」；TASK-213 真機驗收記錄通過，checkbox 未作狀態更新。

| TASK | Status | Dependencies | Unit test（`cargo test --workspace <name>`） | Result | Ready for [x] |
|---|---|---|---|---|---|
| 214 | TODO：實作完成，待驗收／狀態批准 | satisfied | `terminfo_keys_match_legacy_encoder_modes` | PASS | NO |
| 215 | TODO：實作完成，待真 desktop 驗收 | satisfied | `terminfo_cursor_visibility_matches_raster` | PASS | NO |
| 216 | TODO：實作完成，待真 TUI 驗收 | satisfied | `terminfo_text_styles_match_raster` | PASS | NO |
| 217 | TODO：實作完成，待真 TUI 驗收 | TASK-213 checkbox 未完成；使用者批准例外 | `terminfo_line_operations_respect_scroll_region` | PASS | NO |
| 218 | BLOCKED：core wide-cell 邊界問題 | satisfied | `terminfo_character_operations_preserve_cell_boundaries` | PASS：重現已知問題並禁止宣告；功能未修復 | NO |
| 219 | BLOCKED：部分完成，CBT 邊界問題 | satisfied | `terminfo_cursor_operations_match_core_state` | PASS：其餘能力正常；CBT 仍未宣告 | NO |
| 220 | TODO：實作完成，待真 TUI 驗收 | satisfied | `terminfo_background_erase_matches_core_and_raster` | PASS | NO |

### Changed files / scope

- `assets/ptyra.terminfo`、`assets/ptyra.terminfo.bin`：加入驗證通過嘅能力，TERM 仍然係 ptyra。
- `src/terminfo.rs`：test-only sequence helpers、core fixtures、allowlist；冇新增 production parser。
- `src/kitty/encode.rs`：fake translated-key／mode tests，production encoder 無改動。
- `src/runtime/raster.rs`：test-only cursor、style、background erase 驗證。原 cursor blink test 改名為 TASK-215 test，保留原有檢查。
- `tests/pty_spawn.rs`、`tests/fixtures/terminfo_keys.py`、`tests/fixtures/terminfo_operations.py`：真 PTY/private TERMINFO、ncurses getch／tparm／flags 驗證。
- `TASKS.md`、`VERIFICATION.md`：批准、結果同限制記錄。保留工作區既有其他改動。

### 實際測試結果

- 每項 target test 先 FAIL：214／215／216／217／219／220 因缺少 capability；218 因 ICH 留下不完整 wide cell。219 加宣告後再發現自訂 tab stops 嘅 CBT 邊界錯誤，已移除 cbt 宣告，保留 regression。
- 每個 TASK 嘅 workspace regression 同 Clippy 均完成；最終 `cargo test --workspace`：**352 unit + 23 integration + 2 doc = 377 PASS**，1 個既有 fish opt-in test ignored。Workspace 包含 Shift/Ctrl／legacy／Kitty／IME ownership、Selection／Clipboard／CJK／Tabs 同 packaging source／compiled／install consistency。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`git diff --check`：PASS。
- `cargo build --locked`：PASS，更新 `target/debug/ptyra`；未替換 repo root release artifact 或安裝 binary。
- `terminfo_ncurses_keypad_decodes_compiled_keys`：PASS。25 個 key definitions 經實際 ncurses keypad/getch 解碼；使用獨立 PTY 同 private entry。
- `terminfo_compiled_operations_match_ncurses`：PASS。核對 cursor／style bytes、scroll region、line operation／position 參數、bce flag，同六個暫緩能力保持缺席。
- TASK-215：cursor 顯示／隱藏、focus、blink、三種 shape 同 scale 1／2 pixels；render 唔改 grid。
- TASK-216：standout／underline／italic／dim／hidden flags 同 raster，退出一項樣式時保留其他 attributes；既有 SGR raster tests 一併通過。
- TASK-217：main／alt grid、region 外首尾行保留、正常／超量計數同 cursor；ncurses tparm 參數展開通過。既有真 PTY less 前後捲動 regression 保持 PASS。
- TASK-219：home／hpa／vpa 邊界、save／restore cursor 同 attributes、el1、default／自訂 tab stops 通過；CBT 問題另列。
- TASK-220：120 組 core／raster cases 通過。涵蓋 default／indexed／RGB 背景、inverse、main／alt、clear line／screen、ECH、ICH／DCH、insert／delete line、scroll 同 reverse index。空白格背景色正確唔代表 ICH／DCH／ECH 嘅 CJK 邊界亦正確。
- `PATH=/opt/sway-1.10.1/bin:$PATH PTYRA_TEST_TERMINFO=1 python3 tests/native_runtime.py target/debug/ptyra /tmp/ptyra-terminfo-214-220.png`：PASS。獨立 headless Sway 驗證 ncurses default-color pairs、ANSI colors、op 保留 bold，同真 Wayland keyboard／focus／rendered PTY output；唔代替新增所有能力嘅真 desktop 驗收。
- Logs：`/tmp/ptyra-214-*` 至 `/tmp/ptyra-220-*`、`/tmp/ptyra-terminfo-build.log`、`/tmp/ptyra-terminfo-native.log`。

### 未修復問題 / proposed follow-up

1. **TASK-218**：5-column row `ABC中` 喺第一格 ICH 1 後，行尾剩下 wide leading cell；`A中BC` 喺第二格 DCH／ECH 1 後，留下孤立 wide spacer。`ich1`、`ich`、`dch1`、`dch`、`ech` 全部保持未宣告。下一個獨立變更需要修正 core 邊界處理，驗證 combining、行尾、selection／Copy 同 raster，再補宣告。
2. **TASK-219**：清除預設 tab stops，設 zero-based columns 5、11；由 column 5 執行 CBT，core 停喺 5，應退到 0。`cbt` 保持未宣告；`kcbt` 係 Shift+Tab input key，已獨立驗證，唔受呢個 output 操作問題影響。需獨立修正 core backward-tab 邊界，再補宣告。

以上 core 修正尚未實作，按 TASK contract 先提出範圍，唔喺 terminfo 宣告工作內擴大修改 parser。

Security / Privacy：無新 dependency、unsafe、telemetry 或 payload logs；無改全域 terminfo／Sway／Fcitx5／user settings。所有 `[ ]` 保留；新 binary 要重新啟動 session 先套用。新能力嘅真 desktop acceptance NOT RUN；TASK-213 嘅使用者驗收獨立記錄為 PASS。

## 2026-11-27 工作目錄驗證

- TASK-213 DONE。Dependencies TASK-027 同 TASK-193 已完成。重新執行 `cargo test --workspace terminfo_reverse_scroll_matches_core` PASS。Workspace PASS（377 passed、1 ignored），fmt 同 Clippy PASS。沿用 11 月 17 日使用者對 `less` 嘅真機確認。今次只更新 TASK 狀態同驗證紀錄。
- TASK-202 TODO。TASK-193、194 已完成。改動 `.github/workflows/release.yml` 同 `tests/release_workflow.rs`。指定測試 `release_workflow_config_is_valid` RED → PASS，workspace 378 passed、1 ignored，fmt、Clippy、locked release build PASS。本機以有效及無效 tag、實際 tarball、SHA-256 同模擬 gh 參數驗證。Workflow 限定兩份指定檔案，只用 contents:write。GitHub 公開查詢見 0 runs，hosted draft 上載未驗證，保留 [ ]。
- TASK-203 DONE。Dependencies 130、133、134、140、158、162、175 已完成。新增 native menu、render/hit testing、pointer/key/IME ownership 同 lifecycle，見 `src/runtime/menu.rs`、`src/runtime{.rs,/keyboard.rs,/ime.rs,/pointer.rs,/scale.rs,/sessions.rs}`、`tests/native_menu.py` 同 `tests/native_runtime.py`。指定測試 `runtime_context_menu_preserves_input_ownership` 先 RED 後 PASS，三項 menu tests 通過。修正測試使用嘅 Kitty flags 後 workspace 381 passed、1 ignored。fmt 同 Clippy PASS。獨立 Sway 1.10.1 真 compositor 上，`PTYRA_TEST_MENU=1 PTYRA_TEST_MOUSE=1 python3 -B tests/native_runtime.py target/debug/ptyra` PASS，核實選單 pixels、右鍵／Shift 右鍵、raw PTY press/release、Esc 關閉同 mouse reporting。虛擬 pointer／keyboard。開 menu 唔寫檔或執行 shell command。
- TASK-201：舊 packaging failure 已喺新 workspace 通過。實際 Byobu/tmux pane 喺私人 Sway 持續刷新，選取期間畫面保持、放手恢復、Copy／Primary 精確保留 CJK 同 combining bytes。獨立驗收 PASS。使用虛擬 pointer。
- TASK-218 DONE。TASK-193 已完成。改動 `src/terminal{.rs,/grid_ops.rs,/tests.rs}`、`src/kitty/protocol.rs`、`src/terminfo.rs`、`assets/ptyra.terminfo*`、`tests/fixtures/terminfo_operations.py`。兩項 core regression 同目標 `terminfo_character_operations_preserve_cell_boundaries` 先 RED 後 PASS。9 組行界／Copy fixtures，同 compiled ncurses 參數測試 PASS。selection 34、raster 17 項通過。Workspace 383 passed、1 ignored；fmt、Clippy PASS。同步跑多套測試時一度遇到既有 Vim fixture timeout；單獨重跑通過。計數限制喺當前行，只檢查切點，無新 dependency 或 payload log。

- TASK-219 DONE。TASK-193 已完成。`src/terminal/grid_ops.rs`、`src/terminal.rs`、`src/kitty/protocol.rs`、`src/terminfo.rs`、`assets/ptyra.terminfo*` 同 ncurses fixture。目標 `terminfo_cursor_operations_match_core_state` RED → PASS。驗證自訂／清空 tab stops、ORIGIN、右邊界 pending wrap、過量 count，真 PTY ncurses PASS。修正 capability allowlist 後，跟 TASK-204 一齊跑完整 regression 通過。
- TASK-204 DONE。Dependencies 已完成。改動 config model/validators、runtime/menu、keyboard／IME、headless settings/IME probes。`settings_draft_validates_before_apply` RED → PASS。33 個欄位驗證、shortcut conflict、Apply／Cancel、F2 熱套用、原檔完整 PASS。真 headless Sway + Fcitx5 倉頡驗證欄位 preedit pixels、候選框位置、「日」只 commit 一次、PTY 冇收到操作。Workspace 385 passed、1 ignored，fmt、Clippy PASS。Vim regression 原本三秒 timeout 喺高負載下失敗，改用 -X、隔離 display、排清 PTY output 同有界等待，單獨同完整重跑通過。Settings 唔傳送 shell command。
- TASK-201、211、214 DONE。201 已用戶指定嘅 headless 方法喺真 Byobu/tmux 驗證，另有 Firefox／Kitty 互通測試。211 真 reset utility、scrollback 清空、系統 Clipboard 保留喺私人 Sway 驗證。214 真 PTY ncurses key decoding、mode、modifier 同 IME regressions PASS。沿用先前記錄嘅 dependencies、source 同指定 deterministic tests，此輪 workspace 385 passed、1 ignored。實體桌面驗收獨立保留。
- TASK-215、216、217、220 DONE。Dependencies 已滿足，包括 217 依賴嘅 213。指定 tests、workspace、fmt、Clippy 已通過。2026-11-27 headless Sway 1.10.1 pixman、800×600 scale 1，真 ncurses 驗收 curs_set(0)／endwin 游標恢復、standout／underline／dim／invisible／italic 同回復 normal，每項核對 compositor pixels。scroll region 上下捲，對五行三個狀態逐行核對，邊界外完整，新行繼承 bkgd。見 /tmp/ptyra-20261127-gates-ukq4dpNe/curses-acceptance.log。
- Daily TUI gate：獨立 headless Ptyra 實際開啟 Vim、htop、tmux、Codex CLI 0.165.0。核對畫面、鍵盤操作、各程式 exit 0。Codex 使用離線測試 profile。
- TASK-210、212 DONE。兩項指定 unit tests 同 workspace、fmt、Clippy 通過。Headless Sway 嘅真 Wayland pointer 靜止 0.80 秒，超出邊界 1 px、90 px 分別捲 7 同 35 行，放手再讀 Clipboard 核實。真 PTY Vim、ls、ncurses 同 compositor pixels 確認 TERM、COLORFGBG、default/explicit colors。用戶指定 headless；未評估實體滑鼠手感或實體屏幕顏色。
- Firefox → Ptyra：真 Firefox 喺獨立 Wayland session 用 Clipboard 傳繁體中文同換行，Ptyra 收到嘅 bytes 一致。反方向嘅行尾空格另見 TASK-221。
- Performance gate：headless Sway/pixman 量度 1、5、10 Tabs 各 60 秒。PSS 分別 13.77、30.13、50.83 MiB，idle 單核 CPU 同閒置畫面提交率為 0。30 Hz 工作負載嘅提交率分別 26.30、29.30、27.77 fps。RX 6600/Mesa 26.2.4 offscreen SHM/GLES 畫面一致。GPU memory 未量到。

## TASK-245 — 移除普通文字嘅 Graphics 結果 copy（2026-11-30）

```text
TASK: TASK-245
Status: TODO（實作及 Linux 驗證完成；待 Windows native regression 同狀態批准）
Dependencies: satisfied（TASK-115、TASK-184、TASK-195）
Changed files: src/kitty/graphics.rs, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline kitty_graphics_plain_text_preserves_stream_state
Result: PASS
Workspace tests: Linux PASS（402 passed、3 個既有 opt-in tests ignored）；Windows native NOT RUN
Format / Clippy: PASS；Linux 同 x86_64-pc-windows-gnu all-targets Clippy PASS
Manual / Integration checks: 真 RX 6600／headless Sway 嘅 Kitty Graphics、Keyboard、OpenGL PASS；
  14 次 64 MiB cat benchmark 已記錄；使用者實體桌面／原有 log NOT RUN
Security / Privacy impact: 無新 production unsafe、dependency、telemetry 或 payload logging；
  parser limits、transport 拒絕、error recovery 不變，無改全域設定。
Known limitations: Windows 只做 cross-target checks；輸入延遲同長時間 soak 未量度。
  CPU 百分比仍接近一個核心；減少嘅係同一 workload 所需 CPU 時間。
Ready for [x]: NO（Windows native regression 未跑，狀態更新未批准）
```

### 修正同驗證

- 原版基線係 `bc9bab30506722b49a2783c610d9647f4ff38153` 嘅 `./ptyra`。主 thread profiling 同 caller probe 指向 `GraphicsParser::push` 嘅空結果回傳：普通 byte 都會複製 856 bytes。原版 release assembly 亦確認呢條路徑。
- 實作只加一個 `Ok(None)` 直接回傳分支。完整指令同錯誤沿用原有處理，public API 不變。
- 新增 deterministic 行為測試先喺修正前 PASS，再喺修正後 PASS；涵蓋 ASCII／UTF-8、ANSI、OSC／其他 APC、CAN／SUB、逐 byte 完成指令同 error latch／recovery。效能 RED 由獨立 release copy-count check 提供，唔將行為測試冒充效能測試。
- Copy-count probe 先餵 0 bytes，再餵 10,000 個普通 bytes。原版 856-byte `memcpy` 計數由 0 變 10,000，assert FAIL；新版兩者都係 0，assert PASS。私人 `LD_PRELOAD` counter 只載入單 thread probe，唔編入 Ptyra。新版 release assembly 嘅空結果路徑直接寫 discriminant，唔再呼叫大型 copy；完整指令嘅合法 copies 保留。
- `cargo test --workspace --locked --offline`：**402 PASS、3 ignored**，包括 malformed input、payload limits、Graphics／Keyboard、IME ownership、Tabs、Clipboard 同 Renderer regressions。首次 sandbox run 有 5 個既有 ownership／process tests 被拒絕；獲執行權限後完整重跑 PASS。Ignored 係原有 GPU pbuffer、isolated SSH 同 fish opt-in tests。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、Windows GNU target 同一組 Clippy、`cargo build --release --locked --offline`、`git diff --check`：PASS。Windows native execution **NOT RUN**。
- `PATH=/opt/sway-1.10.1/bin:$PATH PTYRA_TEST_GRAPHICS=1 PTYRA_TEST_KITTY=1 PTYRA_TEST_RENDERER=opengl PTYRA_TEST_COMPOSITOR_RENDERER=gles2 python3 -B tests/native_runtime.py target/release/ptyra target/task245/graphics.png`：PASS。真 compositor pixels 核對 split RGBA／PNG、alpha／crop、query／quiet／error replies、screen／hidden Tab isolation、delete／reset／close；另驗 Kitty negotiation、key bytes、repeat 同 reconnect。

### 同機 benchmark

Ubuntu 24.04.4、Xeon E3-1230 v3、RX 6600／Mesa 26.2.4、Sway 1.10.1 headless GLES2、Rust 1.97.1。固定 1920×1080、scale 1、Source Code Pro／font_size 14、274×75 cells、1 Tab、5,000 行 scrollback。每次經真 PTY 執行 `/bin/cat`，以最後 DSR reply 確認處理完成。輸入係固定約 64 MiB synthetic log，PTY 保留 ONLCR。所有 A/B 使用無 sampler 嘅 optimized release，交替執行，冇同時跑 build 或 tests。

下面用全部 run 嘅算術平均；ASCII 每版 3 次，ANSI／中文每版 4 次。唔同 run 有波動，尤其 ANSI／中文原版，結果只代表呢部機同呢組 workload。

| Workload | 吞吐量 before → after（MiB/s） | 變化 | Ptyra CPU 時間 before → after（秒） | 變化 | 完成時間 before → after（秒） |
|---|---:|---:|---:|---:|---:|
| ASCII | 7.71 → 9.26 | +20.1% | 8.21 → 6.86 | −16.5% | 8.37 → 6.92 |
| ANSI／中文 | 7.09 → 8.19 | +15.5% | 8.93 → 7.64 | −14.4% | 9.16 → 7.83 |

- ASCII 吞吐量範圍：原版 6.79–8.40，新版 9.05–9.52 MiB/s；ANSI／中文：原版 5.81–7.96，新版 7.63–8.57 MiB/s。ANSI／中文嘅 median 吞吐量係 7.30 → 8.27 MiB/s。
- 全部 run 嘅單核基準 CPU 係 95.1–99.1%。完成後 3 秒 idle window 全部 0 ticks，記錄為 0.0%；唔當作長期 idle 或 latency 保證。
- 每次 workload 嘅 peak PSS 約 116.5–123.7 MiB、RSS 171.3–171.6 MiB、VRAM 42.2–45.2 MiB、GTT 14.0 MiB。無宣稱降低記憶體；仍高於原有 provisional PSS budget。
- 14 次 benchmark 同 native probe 正常退出，owned app／compositor 由 harness 清理。

### 產物同重跑

- 已用上述測試嘅 release binary 原子替換 repo `./ptyra`；已開啟嘅 session 保留原 binary，要重新開啟先用新版。無改安裝版或 desktop launcher。
- Before SHA-256：`947f55df35c8dd4f357e0059ddcee95b719427e7f77ba64ff0263b4da316dedd`。
- After SHA-256：`e399addb70c89c84e4ead911658479e683029d30fd32d836acb00aed64953bd9`。
- `target/task245/` 保存 before／after binaries、copy probe／counter／RED／GREEN logs、新版 assembly、unit／workspace／Clippy／build／native logs 同 `comparison.json`。
- `target/profiles/20261130-cat-wgymggd8/task245-*/result.json` 保存每次 samples、CPU／PSS／RSS／GPU memory、renderer、binary／input hashes。原 profiling 報告及原版 assembly 保留喺上層目錄。
- 重跑一組：`python3 target/profiles/20261130-cat-wgymggd8/run_profile.py --case NEW_CASE --mib 64 --binary target/task245/after-ptyra`。原版改用 `before-ptyra`；ANSI／中文加 `--kind ansi-cjk`。需要真 GPU device access；每次使用新 case 名稱。

上述 `target/` 資料係本機 ignored artifacts，唔會隨 source commit 保存。實體桌面手感、使用者原有 log、Windows native 同 soak 結果保持 NOT RUN。

## TASK-236 — Windows Unicode Copy（2026-12-03）

```text
TASK: TASK-236
Status: BLOCKED（實作完成；原生 Clipboard 驗證及桌面驗收未完成）
Dependencies: not satisfied（TASK-234／235 尚未 [x]；使用者明確 APPROVE TASK-236 後接續實作）
Changed files: Cargo.toml, src/policy_tests.rs, src/clipboard.rs,
  src/clipboard/windows.rs, src/clipboard/windows/native.rs,
  src/clipboard/windows/native/tests.rs, src/runtime/windows.rs,
  src/runtime/windows_keyboard.rs, src/runtime/windows_clipboard.rs,
  src/runtime/notice.rs, DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline windows_clipboard_copy_preserves_text_and_ownership -j 1
Result: PASS
Workspace tests: Linux PASS（385 unit、24 integration、2 doc；3 ignored）；
  Windows FAIL（286 unit PASS、1 FAIL、4 ignored）；失敗係私人 station 建立 OS error 5。
  Windows 額外執行 2 integration、2 doc tests：PASS。
Format / Clippy: Windows／Linux PASS（all-targets、-D warnings）
Manual / Integration checks: 原生 Clipboard fixture 已寫但環境拒絕建立 station；
  Ptyra → Firefox／記事本：NOT RUN。
Security / Privacy impact: OSC 52 write 預設拒絕，opt-in 後只接受 active／focused source；
  Primary 不映射至 Clipboard；讀取政策不變。payload 有界，NUL 拒絕，無 payload logging。
Known limitations: EmptyClipboard 成功後發布若失敗，舊內容可能已清空；
  Paste 留待 TASK-237，IME 留待 TASK-238／239。
Ready for [x]: NO
```

- 測試先加入、未實作時編譯失敗；其後 fake 測試驗 Unicode／supplementary characters、原有 CRLF／LF、空格／tab、NUL／超限拒絕、無 selection、空文字、配置／busy／清空／發布／關閉失敗同 ownership。
- Copy 沿用 `copy_selection_text`，包括已保存 selection；無 selection 不呼叫系統 Clipboard。共用 selection／soft wrap／hard wrap 回歸包含喺兩平台 workspace tests。
- 原生測試使用獨立 process、私人 window station／desktop，預期核對 CF_UNICODETEXT 及無 selection／非法文字不覆寫。一般及提升執行、最小 station 權限皆喺 CreateWindowStationW 失敗（OS error 5）；未跳過測試或冒充 PASS，亦無改用使用者剪貼簿。
- Windows 全套測試 log：`target/task236-windows-tests.log`；Linux：`target/task236-linux-tests.log`。

- `cargo build --release --locked --offline -j 1`：PASS；repo `ptyra.exe` 已更新，重新啟動後可測試選取文字 → Ctrl+Shift+C → Firefox／記事本貼上。原生發布仍未驗證，無 commit／push，TASK checkbox 未變。

- 使用者驗收補充：使用者確認「236，Copy & Paste 係 OK」，並授權 commit／push。未提供逐方向及 edge-case 明細；此確認不代表 TASK-237 原生 Paste 已實作，亦不消除上述 headless OS error 5 阻擋。

## TASK-237 — Windows Unicode Paste（2026-12-03）

```text
TASK: TASK-237
Status: BLOCKED（實作及目標測試完成；原生 Clipboard／桌面驗收未完成）
Dependencies: not satisfied（TASK-236 仍 [ ]；TASK-150／151／152 已 [x]，依使用者明確 APPROVE 接續實作）
Changed files: src/clipboard/windows.rs, src/clipboard/windows/read.rs,
  src/clipboard/windows/native.rs, src/clipboard/windows/native/tests.rs,
  src/input/windows.rs, src/pty/windows_io.rs, src/pty/windows_io_tests.rs,
  src/pty/windows_native.rs, src/runtime/paste.rs, src/runtime/notice.rs,
  src/runtime/windows.rs, src/runtime/windows_clipboard.rs,
  src/runtime/windows_keyboard.rs, src/runtime/windows_keyboard_tests.rs,
  src/runtime/windows_pointer.rs, src/runtime/windows_paste.rs,
  src/runtime/windows_paste_tests.rs, DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline windows_clipboard_paste_preserves_payload_and_original_tab -j 1
Result: PASS（2 tests；兩平台均涵蓋文字 decode 及原 Tab／bracketed／多行 policy）
Workspace tests: Linux PASS（388 unit、24 integration、2 doc，3 ignored）；
  Windows FAIL（295 unit PASS、1 FAIL、4 ignored；2 integration、2 doc PASS）
Format / Clippy: Windows／Linux PASS（all-targets、-D warnings）
Manual / Integration checks: 隱藏 Windows runtime／ConPTY prompt 及 cancellation PASS；
  Clipboard 私人 station fixture 仍喺 CreateWindowStationW 被拒，OS error 5；
  真 Firefox／記事本 → Ptyra：NOT RUN。
Security / Privacy impact: bounded UTF-16／UTF-8、只讀 Unicode 格式、不記錄 payload；
  共用確認／framing、Tab／focus epoch、取消及 backpressure 保留。
Known limitations: GetClipboardData 同步延遲 rendering 可暫停 UI；
  已提交 OS 嘅 in-flight bytes 不可撤回，取消只影響未送出內容及保留必要 framing。
Ready for [x]: NO
```

- 先加 fake 測試，未實作時編譯失敗；之後驗繁體中文／emoji／combining／spaces／tabs／CRLF／LF、空文字、UTF-16 surrogate、缺失 terminator、UTF-8 超限、busy、owner 變更、原 Tab 及 focus 往返。
- `cargo test --workspace --locked --offline windows_paste -j 1 -- --test-threads=1`：3 PASS，含真 ConPTY／隱藏視窗，提示未呈現或 Enter 未放開時不能確認；確認鍵不進 Shell，切 Tab／失焦／關 Tab 取消 pending Paste。busy 保留原有 Paste，並唔讀系統 Clipboard。
- ConPTY fake transport 驗 OVERLAPPED pending prefix 未確認前不可改 queue；partial acknowledgement 後只送必要 closing framing，不重播 payload。沿用共用 queue 對 QueueFull、short write、WouldBlock、取消及排隊先後次序嘅回歸。
- 舊 keyboard native fixture 改為預留 busy Paste slot，驗快捷鍵 consumption 時不讀取使用者 Clipboard；原生 Clipboard fixture 使用私人 station，增加 Copy→Read 原字串同 malformed UTF-16 驗證，環境阻擋仍如實算 FAIL。
- Windows：`target/task237-windows-tests.log`；Linux：`target/task237-linux-tests.log`。無修改全域設定、無 commit／push；TASK-237 checkbox 保持未勾選。

- 最終 Windows regression（含關窗 cancellation）結果不變：295 unit PASS、1 native station FAIL（OS error 5）、4 ignored；2 integration／2 doc PASS。`cargo fmt --all -- --check`、Windows Clippy 同 release build PASS。
- 已更新 repo `ptyra.exe`；SHA-256：`9DFE1C5BC55F3E70AF55E4D6CAC3D10E70B1B9F550CD95A9828E752EE8EA400C`。重新開啟後以 Ctrl+Shift+V 驗收；非 bracketed 多行需 Enter 確認／Esc 取消。

# TASK-238 — Windows 中文 IME 組字及提交隔離（2026-12-03）

```text
TASK: TASK-238
Status: BLOCKED（實作已接通；真機驗收及既有 Windows Clipboard 回歸阻擋未解除）
Dependencies: not satisfied（TASK-234 保持 [ ]；TASK-175／183 已 [x]；使用者明確 APPROVE 本 TASK）
Changed files: Cargo.toml, src/policy_tests.rs, src/ime.rs, src/ime/windows.rs,
  src/window/windows.rs, src/window/windows/native.rs, src/window/windows/ime.rs,
  src/runtime/windows.rs, src/runtime/windows_ime.rs, src/runtime/windows_pointer.rs,
  src/runtime/windows_paste.rs, src/renderer/raster/preedit.rs,
  DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline windows_ime_commits_once_to_matching_focus_epoch -j 1
Result: PASS（先加入測試確認缺實作編譯失敗，再加入最小實作）
Workspace tests: Windows 297 unit +2 integration +2 doc PASS；1 FAIL，4 ignored。
  Linux 389 unit +24 integration +2 doc PASS；3 ignored。
Format / Clippy: Windows／Linux PASS；--all-targets -- -D warnings
Manual / Integration checks: 私人 desktop native fixture、隱藏 runtime／ConPTY PASS；
  Microsoft 倉頡實體鍵盤／候選窗互動 NOT RUN。
Security / Privacy impact: bounded UTF-16／UTF-8、原 Tab／focus epoch／取消 token；無輸入內容 log。
Known limitations: IMM32 compatibility path；候選位置屬 TASK-239。
  IME commit 沿用鍵盤有界 queue：滿時顯示 InputRejected，不自動重試或重送。
Ready for [x]: NO
```

- `windows_ime_commits_once_to_matching_focus_epoch`：組字只更新 preedit；嚴格 UTF-16／非 BMP 字元／cursor byte offset；一次 result、重複 event／result、同字連續輸入、End 後已排隊結果、取消舊批次、快速切 Tab／失焦／重返原 Tab、IME Enter repeat／release／Text 同 Kitty ownership。
- `windows_native_window_headless` 沿用同一私人 desktop fixture：真 HWND 接收 START／END／CHAR messages，composition/result payload 由 fixture 注入；驗 event queue、epoch 唔被組字開始／結束錯誤重設、原 Tab routing。**唔代表真 ImmGetCompositionStringW payload 或 Microsoft 倉頡驗收。**
- `windows_ime_runtime_preedit_and_commit_use_original_conpty`：隱藏 runtime＋真 ConPTY；preedit 零 enqueue、共用 GL overlay、UTF-8 enqueue 一次、重複 commit 不增 bytes、切 Tab 不誤送。
- Windows 唯一失敗：`clipboard::windows::native::tests::windows_clipboard_native_headless`，私人 `CreateWindowStationW` Access denied (OS error 5)，升權命令下仍出現；沿用既有失敗，沒有 skip 或改用使用者 Clipboard。
- 保留 TASK-237 未提交改動。未 git commit／push；TASK-238 保持 `[ ]`。
- 真機驗收指定 **Microsoft 倉頡**（使用者已確認）：開啟新 executable，切至中文，輸入「中文測試」確認組字可見、空白／Enter 選字只提交一次，Esc 取消；組字中切 Tab／失焦再返回，確認冇殘留文字／誤送。候選位置只記錄，不以本 TASK 宣稱完成 TASK-239。

Logs: `target/task238-windows-tests.log`, `target/task238-linux-tests.log`。

- Release build：`cargo build --release --locked --offline -j 1` PASS；已更新 repo 根目錄 `ptyra.exe`（1,408,000 bytes），同 `target/release/ptyra.exe` SHA-256 相同：`D13EDBF6D50BDEEC09607F7AF2612AF65C99583F6CCBD86B6A0A9D804D8610B6`。

# TASK-250 — Windows OpenConsole 固定版本盤點（2026-12-10）

```text
TASK: TASK-250
Status: DONE（使用者批准豁免既有 Clipboard 環境失敗並標記完成；原 FAIL 結果保留）
Dependencies: satisfied（無）
Changed files: rust-console/compatibility.toml, rust-console/upstream-surfaces.tsv,
  rust-console/README.md, rust-console/LICENSE.upstream,
  tests/rust_console_inventory.rs, TASKS.md, SCOPE.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline rust_console_inventory_has_no_unclassified_surface -j 1 -- --test-threads=1
Result: PASS（先 RED：缺少 inventory；完成後 PASS）
Workspace tests: Windows FAIL（library 297 PASS、1 FAIL、4 ignored；失敗後未繼續 integration/doc suites）
Format / Clippy: Windows PASS（cargo fmt --all -- --check；all-targets、-D warnings）
Manual / Integration checks: 上游 source/行號/符號盤點完成；Rust native host NOT RUN。
Security / Privacy impact: 無 runtime 改動、無新 dependency／FFI；保留 MIT 聲明。
Known limitations: source 分類唔係行為相容證明；ConDrv 接入仍待 TASK-251。
Ready for [x]: YES（使用者已批准本 TASK 豁免及狀態更新）
```

- 固定上游正式版 `v1.25.3131.0`，commit `f88b209f1e57e1d8ca35977260c3cddacccaeb31`；來源下載只放 `target/openconsole-upstream/`，沒有搬入 C++ runtime 或更改 Ptyra 後端。
- 清單共 34 組、517 項；包括 77 API slots（26 deprecated）、8 I/O verbs、14 ConDrv IOCTL、14 ConPTY exports／aliases、78 host virtual methods、121 VT callbacks、110 layout 宣告，以及啟動／COM／TSF／UIA／設定／授權表面。每項有對應 source location 及永久 TASK。
- 測試涵蓋固定 upstream、reviewed catalog 指紋／數量、缺項、重複、未知 symbol、缺 TASK、無效 ABI；同步刪除 manifest／catalog 嘅反例同樣拒絕。指紋只偵測盤點漂移，唔係密碼學安全驗證。
- 相容性缺口新增 TASK-290–304 並接入 TASK-283 gate；新項目只屬規劃。上游 permissive policy stubs、OSC 52 預設差異及 Windows build／architecture 限制明確記錄，唔宣稱完整重寫或零 native dependencies。
- 第一次 Windows workspace 在沙箱內：286 PASS、12 FAIL、4 ignored；原生 pipe／Clipboard 存取被拒。依批准在沙箱外重跑後為 297 PASS、1 FAIL、4 ignored；唯一失敗為 `clipboard::windows::native::tests::windows_clipboard_native_headless`，`CreateWindowStationW` 回覆 `OS error 5`，與既有 TASK-236–238 記錄一致。沒有 skip 該測試或改用使用者 Clipboard。
- Clippy 初次發現新測試 `byte_char_slices`，修正後 Clippy 及指定測試重跑 PASS。未改 production code，沒有另建 release executable、commit 或 push。
- 使用者於執行期間明確指定 Windows Only；Linux 測試 NOT RUN。此前 WSL 只查詢工具路徑，沒有執行 Linux build／test 或改動系統；後續停止 WSL 工作。
- TASK-251–255 已獲實作授權，但 TASK-250 尚未滿足全套回歸／checkbox gate，因此尚未開始依賴項實作。TASK-251 只做過唯讀 source feasibility 分析，未建立 probe，未聲稱原生接入成功。

Logs: `target/task250-inventory-test.log`、`target/task250-windows-tests.log`、`target/task250-windows-tests-unrestricted.log`、`target/task250-windows-clippy.log`。

- 後續使用者明確 `APPROVE to MARK and do git commit and process for next`：批准 TASK-250 既有 Clipboard 失敗豁免、完成標記及提交；解除下一 TASK-251 嘅 Dependency gate。此豁免唔代表 Clipboard 測試通過，亦唔授權跳過新 probe 自身失敗。

- TASK-250 已提交：`916d7bd`（`docs(console): 完成 TASK-250 上游相容性盤點`）；沒有 push。以上「尚未開始／未提交」為批准前嘅執行記錄。

# TASK-251 — Rust host 原生 ConDrv 接入（2026-12-10）

```text
TASK: TASK-251
Status: DONE（本 TASK 接入驗證通過；使用者批准既有 Clipboard 環境失敗豁免及標記）
Dependencies: satisfied（TASK-250 已 [x]，commit 916d7bd）
Changed files: rust-console/probe.rs, rust-console/probe/native.rs,
  examples/rust_console_probe.rs, tests/rust_console_probe.rs,
  rust-console/README.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline rust_console_native_attach_probe_reports_real_backend -j 1 -- --test-threads=1
Result: PASS（先 RED：缺少 probe.rs；實作後 PASS）
Workspace tests: Windows FAIL；297 library + 6 integration + 2 doc PASS，1 FAIL、5 ignored。
  唯一失敗仍為既有 windows_clipboard_native_headless，CreateWindowStationW OS error 5。
Format / Clippy: PASS（cargo fmt --all -- --check；workspace all-targets、-D warnings）
Manual / Integration checks: 獨立 native probe 及預設 regression controller PASS；
  Windows 11 24H2 build 26100.7462 x64。cmd／PowerShell／GUI 相容驗收 NOT RUN。
Security / Privacy impact: 新增只供 probe 使用嘅 FFI，固定 layout、逐處 safety 理由、
  有界 IO／timeout／cancel、owned child 清理；不改系統 host、不記錄 payload。
Known limitations: 私有 x64 ABI，只驗單一受控 client／固定 modes／UTF-8；
  輸出只進 sink，LANGID／screen 查詢回 unsupported，未完成完整 Console。
Ready for [x]: YES（使用者已明確批准 TASK-251 環境豁免及狀態更新）
```

- 修改範圍只涉及隔離 probe、example、tests 及驗證記錄；沒有更改 Cargo dependency、Ptyra runtime、Linux／WSL 或全域設定。獨立 Cargo 套件邊界仍留待 TASK-252。
- `cargo run --example rust_console_probe --locked --offline -j 1` 實測 PASS：host PID `380`、client PID `23816`、`connected=true`、`mode_calls=2`、`disconnected=true`、`client_exit=0`。PID 只係該次程序 metadata，唔係固定預期值。
- Rust process 自己開啟 ConDrv server，以 console reference attribute 啟動同一 executable 嘅 client。CONNECT 必須吻合 CreateProcess 返回嘅 PID／TID；之後只接受本 host 分配嘅 process／object tokens。client 真正執行輸入及輸出 `GetConsoleMode` 並驗回覆；host 必須完成兩類回覆、斷線回覆及正常退出，先能驗證 Report。未呼叫 CreatePseudoConsole 或啟動 Microsoft OpenConsole／conhost 代辦。
- 原生 controller 已加入預設 regression；`cargo test --test rust_console_probe --locked --offline -j 1 -- --test-threads=1` 為 3 PASS、1 ignored。ignored 項係 controller 以 `--exact ... --ignored --nocapture --color never` 在隔離 Console 啟動嘅 child helper，實際執行及 exit code 都屬 controller 成功條件。另兩項測試檢查缺失證據、錯 PID、壞長度／token／opcode；fake 結果唔代替 native 證據。
- 首次真執行發現 METHOD_NEITHER 回傳 byte count 唔能套用頂層 output buffer cap；按上游 ConDrvDeviceComm／condrv.h 分開處理，嵌入 buffer 仍有界。其後斷線回覆遇到 OS995；上游 `src/winconpty/winconpty.h:22–36` 解釋 Reference refcount 控制 server pipe 壽命，保留 Reference 至 DISCONNECT 完成後，真執行通過；沒有忽略 OS995 或把失敗當成功。
- Windows loader 嘅 `GetConsoleLangId` 同 libtest 嘅 `GetConsoleScreenBufferInfo` 使用已識別 ABI、回 STATUS_NOT_SUPPORTED；前者對照上游 `src/host/srvinit.cpp:686–739` 可接受失敗路徑。libtest 另需 `GetConsoleCP`，probe 固定 UTF-8；raw write／WriteConsole 只確認有界輸出並丟棄內容。以上唔宣稱 locale、screen buffer、codepage 轉換或 Console UI 已完成。
- 每個 payload ≤64 KiB、每次 session ≤256 requests，IO 共用 10 秒 deadline；未知 ABI／API 明確失敗。非同步 IO buffer 留至完成或 cancel 確認；額外 2 秒未確認取消就終止隔離 probe，唔返回仍被 kernel 引用嘅 stack pointer。handle 用 OwnedHandle；只清理本次建立嘅 child，無預設 payload log。driver 不確認取消嘅 abort 分支未作故障注入。
- Windows 全量命令：`cargo test --workspace --no-fail-fast --locked --offline -j 1 -- --test-threads=1`。沙箱內 library 286 PASS、12 FAIL、4 ignored（ConPTY 存取限制）；沙箱外 library 297 PASS、1 FAIL、4 ignored，integration 6 PASS／1 child helper ignored、doc 2 PASS。唯一失敗係既有私人 Clipboard station Access denied；沒有 skip 或接觸使用者 Clipboard。`--no-fail-fast` 令 integration／doc 在 library 失敗後仍實際執行。
- Clippy 初次指出兩處偶數檢查應使用 `is_multiple_of`，修正後 Clippy PASS；重新 fmt、probe suite 及 standalone native PASS。全量回歸結果來自該等價語法修正前，未改 runtime 行為。Linux、其他 Windows build／架構、多 client、cmd／PowerShell 未驗證，亦未產生 release executable。
- TASK-251 改動未提交，checkbox 維持 `[ ]`；TASK-252–255 既有實作授權保留，尚未越過 TASK-251 completion gate。

Logs: `target/task251-native-probe.log`、`target/task251-probe-tests.log`、`target/task251-windows-tests.log`、`target/task251-windows-tests-unrestricted.log`、`target/task251-windows-clippy.log`。

- 後續使用者明確 `APPROVE to MARK and do git commit and process for next`：批准 TASK-251 既有 Clipboard station OS error 5 豁免、完成標記、提交及繼續 TASK-252；上文未提交／未勾選為批准前記錄。原 FAIL 保留，新 TASK 自身驗證仍須通過。

- TASK-251 已提交：`cbe77fc`（`feat(console): 驗證 Rust host 原生 ConDrv 接入`），沒有 push。

# TASK-252 — 獨立 Rust Console library／host（2026-12-10）

```text
TASK: TASK-252
Status: DONE（套件邊界驗證通過；使用者批准既有 Clipboard 環境失敗豁免及完成標記）
Dependencies: satisfied（TASK-251 已 [x]，commit cbe77fc）
Changed files: Cargo.toml, Cargo.lock, .gitignore, DEPENDENCIES.md,
  rust-console/Cargo.toml, rust-console/Cargo.lock, rust-console/LICENSE,
  rust-console/src/{lib.rs,main.rs,probe.rs,probe/native.rs},
  rust-console/tests/native_probe.rs, rust-console/fixtures/consumer/{Cargo.toml,Cargo.lock,src/main.rs},
  tests/rust_console_boundary.rs, rust-console/README.md, TASKS.md, VERIFICATION.md；
  舊 examples/rust_console_probe.rs、tests/rust_console_probe.rs、rust-console/probe* 已搬移。
Unit test: cargo test --workspace --locked --offline rust_console_build_boundary_has_no_ptyra_dependency -j 1 -- --test-threads=1
Result: PASS（先 RED：缺少獨立 Cargo.toml；建立後 PASS）
Workspace tests: Windows FAIL；306 PASS、1 FAIL、5 ignored。
  Ptyra library 297 PASS／1 Clipboard FAIL／4 ignored；root integration 4 PASS；
  rust-console library 1 PASS、integration 2 PASS／1 controller child helper ignored；doc 2 PASS。
Format / Clippy: PASS（workspace 及獨立 consumer；all-targets、-D warnings）
Manual / Integration checks: workspace 外獨立 host、consumer、native test PASS；
  Windows 11 24H2 build 26100.7462 x64，無 Ptyra source／Cargo／features 依賴。
Security / Privacy impact: 無新增 unsafe 或第三方版本；保留既有 FFI safety 邊界，
  native module 私有，不公開裸 handle；無發布、Ptyra runtime／系統設定修改。
Known limitations: 只包裝已驗證 probe，唔係完整 Console；只驗指定 Windows x64。
  最新 RustSec 官方 tree 刷新因代理 HTTP 502 失敗；沿用既有 snapshot，未跑 cargo-audit。
Ready for [x]: YES（使用者明確批准 TASK-252 豁免及狀態更新）
```

- 新 package metadata／dependencies 都自含，沒有 workspace inheritance 或回指根 source。root workspace 只加 member，`default-members = ["."]` 保留 Ptyra 預設 build／run。根 lock 只加本地 `rust-console`；另保留最小 standalone／consumer lock 供獨立建置，沒有更新第三方版本。
- 原 910 行 native adapter 完整搬到 `src/probe/native.rs`，只修正授權相對路徑；未重構 handle／decoder。公開 `probe::{Report,run,client}`，明列 run 啟動 current executable／child 分支契約及取消無法確認時可能 abort 嘅限制；host 同外部 fixture 都透過 library，唔再用跨目錄 `#[path]` 複製編譯 native implementation。
- boundary test 驗自含 metadata、library／host target、唯一 Windows dependency；direct／renamed／dev／build Ptyra dependency 注入及 workspace inheritance 反例均被拒。第一次編譯修正 test 使用不支援嘅 TOML `values_mut` 後，確認真正 RED 為缺少 package manifest，才建立套件。
- 外部 consumer 自有 workspace，`cargo metadata --manifest-path rust-console/fixtures/consumer/Cargo.toml --locked --offline --format-version 1` 實際 graph 只含 consumer、rust-console、windows-sys 0.61.2、windows-link 0.2.1。Windows features 只係 Foundation／Security／Console／IO／Threading 及其父節點；唔靠 Ptyra 合併 features 編譯。
- repo 內 consumer `cargo run --manifest-path rust-console/fixtures/consumer/Cargo.toml --locked --offline --target-dir target/task252-consumer -j 1` PASS：host PID 35668、client PID 29716，兩種 mode、斷線及 exit 0。
- 將 package 自含檔案複製到系統暫存目錄 `ptyra-task252-ddd2febac42c491d8339917e1d2f7839`，沒有複製根 Cargo／src／UI。獨立 host `--locked --offline` PASS：host 13948、client 12980；該副本嘅 consumer 同樣 PASS：host 29344、client 24004。兩次皆 connected=true、mode_calls=2、disconnected=true、client_exit=0；隔離 package test 亦 3 PASS、1 child helper ignored。獨立產生嘅最小 lock 已保留回 package，供之後複製直接 locked build。
- 沙箱限制已由前 TASK 證實，今次全量 Windows 回歸直接依批准在沙箱外執行：`cargo test --workspace --no-fail-fast --locked --offline -j 1 -- --test-threads=1`。唯一 FAIL 仍係 `windows_clipboard_native_headless` 嘅私人 CreateWindowStationW OS error 5；沒有 skip 或使用真 Clipboard。新 crate 原生 controller 在預設 regression 實際執行。
- workspace `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -j 1 -- -D warnings` PASS；consumer 獨立 fmt／Clippy 同樣 PASS。無 Linux／WSL 執行、完整 Shell／Console 相容驗收、release／發布或 git push。
- 授權檔及精確 package 來源已核對；windows-sys／windows-link 沿用 Microsoft windows-rs、MIT OR Apache-2.0。RustSec 沿用 TASK-228 完整 snapshot `05e4504` 對兩者無 entry 嘅既有記錄；最新 tree 讀取在沙箱拒絕後提升權限重試，代理 HTTP 502，不能聲稱最新漏洞審計通過。詳細來源同 unsafe 邊界已記錄於 package README／DEPENDENCIES.md。
- TASK-252 改動未提交，checkbox 保留 `[ ]`；TASK-253–255 實作授權仍有效，未越過本 TASK completion gate。

Logs: `target/task252-boundary-red.log`、`target/task252-boundary-test.log`、`target/task252-consumer.log`、`target/task252-consumer-metadata.json`、`target/task252-isolated-host.log`、`target/task252-isolated-consumer.log`、`target/task252-isolated-tests.log`、`target/task252-windows-tests.log`、`target/task252-windows-clippy.log`、`target/task252-consumer-clippy.log`。

- 後續使用者明確 `APPROVE to MARK and do git commit and process for next`：批准 TASK-252 既有 Clipboard station OS error 5 豁免、完成標記、提交及繼續 TASK-253；上文未提交／未勾選為批准前記錄。原 FAIL 及 RustSec 刷新限制不變。

- TASK-252 已提交：`593afcc`（`refactor(console): 建立獨立 Rust Console 套件`），沒有 push。

# TASK-253 — Windows native handle ownership（2026-12-10）

```text
TASK: TASK-253
Status: DONE（本 TASK 測試通過；使用者批准既有 Clipboard 環境豁免及完成標記）
Dependencies: satisfied（TASK-252 已 [x]，commit 593afcc）
Changed files: rust-console/src/{lib.rs,handles.rs,pending.rs,probe/native.rs},
  rust-console/README.md, DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline rust_console_handles_close_once_on_failure -j 1 -- --test-threads=1
Result: PASS（先 RED：缺少 handles／pending 實作，exit 101；實作後 PASS）
Workspace tests: Windows FAIL；314 PASS、1 FAIL、5 ignored。
  Ptyra library 297 PASS／1 Clipboard FAIL／4 ignored；root integration 4 PASS；
  rust-console library 9 PASS、integration 2 PASS／1 controller child helper ignored；doc 2 PASS。
Format / Clippy: PASS（workspace 及獨立 consumer，all-targets、-D warnings）
Manual / Integration checks: 原生 event duplicate、ConDrv cancel、client attach／disconnect、
  獨立 consumer PASS；Windows 11 24H2 build 26100.7462 x64。
Security / Privacy impact: 私有 handle／FFI 邊界，標準 owned／borrowed ownership；
  未確認 IO 完成就 abort，無裸 handle 對外 API、payload log 或全域設定改動。
Known limitations: 原生 process duplicate 失敗／無法取消嘅 abort 未注入；
  只驗指定 Windows x64；既有私有 ABI、隔離 probe／未完成 Console 限制不變。
Ready for [x]: YES（使用者明確批准 TASK-253 豁免及完成標記）
```

- 首先只加入測試及 private modules，指定測試因實作尚未存在而失敗，再建立最小實作。`ServerHandles::acquire`／`StartupHandles::acquire` 同時供 production 及 fake 使用；每組三步逐階失敗及成功路徑都核對 acquired／closed ledger，覆蓋借用、移交及一次釋放。沒有自行重寫 OwnedHandle 或新增 dependency。
- Native handle 測試以無名 event 驗 BorrowedHandle 不關閉來源、duplicate 在來源 drop 後仍可 SetEvent／Wait、移交及拒絕 invalid sentinels。Child RAII 先建立，再取得獨立 process duplicate；clone／resume 失敗依 Rust drop 清理，driver 唔再保存 Child 可能已關閉嘅裸 process handle。
- Pending helper fake sequence 驗正常完成／錯誤、cancel 與完成競態、ERROR_NOT_FOUND、wait failure、event 已觸發但仍 pending、取消後仍未確認必須 abort。fake abort 用 catch_unwind 觀察分支，唔代表 native abort 已實測。
- 真 ConDrv 測試保留 Reference、無 client 提交 request；連續兩輪 DeviceIoControl 明確回 ERROR_IO_PENDING，經 production NativePending／finish_pending 超時取消，GetOverlappedResult 確認 OS995 後先重用 event／buffer。避免只驗 TimedOut 而錯將提交前 deadline 過期當取消成功。此測試預設納入 Windows regression，無互動桌面／Clipboard 依賴。
- `cargo test -p rust-console --locked --offline -j 1 -- --test-threads=1`：9 library＋2 integration PASS，1 child helper ignored 但由 controller 在隔離 Console 中實際執行。workspace 同樣執行全部新測試。
- 獨立 consumer 命令：`cargo run --manifest-path rust-console/fixtures/consumer/Cargo.toml --locked --offline --target-dir target/task253-consumer -j 1`；PASS，host PID 6608、client PID 19676、connected=true、mode_calls=2、disconnected=true、client_exit=0。自有 workspace 同最小 features，不依賴 Ptyra features 合併；本 TASK 未重做上次 workspace 外實體複製驗收。
- Windows 全量 `cargo test --workspace --no-fail-fast --locked --offline -j 1 -- --test-threads=1` 在沙箱外執行；唯一失敗仍係既有 `windows_clipboard_native_headless` 私人 station 存取 OS error 5。保留測試及錯誤，無 skip 或改用使用者 Clipboard。
- workspace／consumer fmt 及 all-targets Clippy -D warnings 全部 PASS。唯讀審查確認 owned duplicate、drop 次序及有效 handle 下 ERROR_IO_INCOMPLETE 分類；無新實作缺陷。GetOverlappedResult 契約來源見 [Microsoft 文件](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-getoverlappedresult)。
- TASK-253 未提交、checkbox 保留 `[ ]`；TASK-254／255 授權仍有效，等待本 TASK completion gate。無 Linux／WSL、release、push、完整 Shell／Console 相容驗收；未重跑最新 RustSec 審計。

Logs: `target/task253-ownership-red.log`、`target/task253-ownership-test.log`、`target/task253-console-tests.log`、`target/task253-windows-tests.log`、`target/task253-consumer.log`、`target/task253-windows-clippy.log`、`target/task253-consumer-clippy.log`。

- 後續使用者明確 `APPROVE to MARK and do git commit and process for next`：批准 TASK-253 既有 Clipboard station OS error 5 豁免、完成標記、提交及繼續 TASK-254；上文未提交／未勾選為批准前記錄。原 FAIL 及 native 故障注入限制保留。

- TASK-253 已提交：`a1c42e2`（`refactor(console): 封裝 Windows native handle ownership`），沒有 push。

# TASK-254 — 有界 Console request／reply 解碼（2026-12-10）

```text
TASK: TASK-254
Status: DONE（本 TASK 測試通過；使用者批准既有 Clipboard 環境豁免及完成標記）
Dependencies: satisfied（TASK-253 已 [x]，commit a1c42e2）
Changed files: rust-console/src/{lib.rs,protocol.rs,probe/native.rs},
  rust-console/README.md, DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace --locked --offline rust_console_requests_reject_invalid_lengths -j 1 -- --test-threads=1
Result: PASS（先 RED：缺少 protocol 實作，exit 101；實作後 PASS）
Workspace tests: Windows FAIL；322 PASS、1 FAIL、5 ignored。
  Ptyra library 297 PASS／1 Clipboard FAIL／4 ignored；root integration 4 PASS；
  rust-console library 17 PASS、integration 2 PASS／1 controller child helper ignored；doc 2 PASS。
Format / Clippy: PASS（workspace 及獨立 consumer，all-targets、-D warnings）
Manual / Integration checks: 真 ConDrv attach／API／disconnect／cancel、獨立 consumer PASS；
  Windows 11 24H2 build 26100.7462 x64。
Security / Privacy impact: decoder forbid(unsafe_code)，先驗 bounds／client 再讀 payload，
  reply information／slice bounds 分別驗證；無 client pointer 解參考、payload log 或系統改動。
Known limitations: 固定單 client／API 子集；ConDrv 冇 version 欄位；
  READ_INPUT 採上游完整-buffer success 契約，未注入 driver 假成功短寫；完整 Console 未交付。
Ready for [x]: YES（使用者明確批准 TASK-254 豁免及完成標記）
```

- Scope 只係 Windows x64 request 解碼／reply framing；以本機固定 upstream `f88b209f1e57e1d8ca35977260c3cddacccaeb31` 嘅 condrv.h／conmsgl1.h、ApiMessage／ApiSorter／ConDrvDeviceComm／ApiDispatchers 為依據。保留 loader 所需能力查詢、固定 modes／UTF-8 及輸出 sink；沒有實作 TASK-255 多 client 或 TASK-256 完整 access／inheritance。
- Tests 先落盤並掛 private module，因 Descriptor／token／方法未實作而 RED；其後實作及 native 接線。9 項 pure tests 取代舊單一 probe bounds test：0–39-byte 截斷、未對齊 slice、inline payload、64 KiB 邊界、reserved、exact body、缺 API header、usize→u32／offset 溢位、CONNECT 身份／字串／terminator、錯 object、未知 layer／opcode／ABI size、boolean／Unicode parity、operation-specific reply 與 partial error progress。
- 保留 WriteConsole NumBytes 係 OUT 欄位；唔用 client 輸入值決定 allocation。Information 可大過 reply size，但不能超過 consumed input 範圍；Unicode odd progress 使用 NumBytes／Information 一致嘅 fixture 獨立驗證，另驗 ANSI odd progress 可接受。Descriptor 已改安全逐欄 LE 解碼；FFI Complete／Operation／Buffer 加入 size／offset asserts。
- Native 先驗 descriptor bounds 同 PID／TID／已連線 token，再配置有界 payload；READ_INPUT 以 request ID／offset 0 一次取得，空 payload 跳過，decoder 成功先執行。上游 `_CallIoctl` 明確忽略 cbWritten，故不加入無證據嘅 count==requested 或 byte-stream reassembly。Partial／截斷 payload tests 屬 decoder 測試，唔冒充 driver partial-transfer 故障注入。
- 未知 verb／API 回 STATUS_NOT_SUPPORTED 後 return Err；畸形 payload 回 STATUS_INVALID_PARAMETER 後 return Err。已知 LANGID／ScreenBufferInfo capability query 回 unsupported 後繼續，原生 loader／libtest regression 通過。Descriptor／client gate 失敗直接結束，唔以未驗證 request 回成功。
- `cargo test -p rust-console --locked --offline -j 1 -- --test-threads=1`：17 library＋2 integration PASS；1 child helper 標記 ignored，但 controller 實際啟動並驗 exit。原 TASK-253 真 pending／cancel／OS995 生命週期測試亦通過。
- 獨立 consumer：`cargo run --manifest-path rust-console/fixtures/consumer/Cargo.toml --locked --offline --target-dir target/task254-consumer -j 1` PASS；host PID 5128、client PID 28944、connected=true、mode_calls=2、disconnected=true、client_exit=0。自有 workspace／lock／minimal features，無 Ptyra features 合併依賴；未重做 workspace 外實體複製驗收。
- Windows 全量 `cargo test --workspace --no-fail-fast --locked --offline -j 1 -- --test-threads=1` 在沙箱外執行。唯一 FAIL 仍係既有 `windows_clipboard_native_headless` 嘅私人 station OS error 5，測試保留，無接觸真 Clipboard。workspace／consumer fmt、Clippy all-targets -D warnings 全部 PASS；審查提出嘅 Unicode parity 測試盲點已補。
- TASK-254 未提交、checkbox 保留 `[ ]`，TASK-255 既有實作授權保留但等待 dependency gate。無 Linux／WSL、release、push、完整 Shell／Console 相容驗收或最新 RustSec 重查；既有 private ABI／隔離 probe／native abort 故障注入限制不變。

Logs: `target/task254-decoder-red.log`、`target/task254-decoder-test.log`、`target/task254-console-tests.log`、`target/task254-windows-tests.log`、`target/task254-consumer.log`、`target/task254-windows-clippy.log`、`target/task254-consumer-clippy.log`。

- 後續使用者明確 `APPROVE to MARK and do git commit and process for next`：批准 TASK-254 既有 Clipboard station OS error 5 豁免、完成標記、提交及繼續 TASK-255；上文未提交／未勾選為批准前記錄。原 FAIL 及 driver 故障注入限制保留。
- TASK-254 已提交：`8a681df`（`feat(console): 驗證有界 Windows Console request 與 reply`），沒有 push。

# TASK-255 — client 連接及斷線（2026-12-10）

```text
TASK: TASK-255
Status: DONE（本 TASK 測試通過；使用者批准既有 Clipboard 環境豁免及完成標記）
Dependencies: satisfied（TASK-254 已 [x]，commit 8a681df）
Changed files: rust-console/src/{lib.rs,clients.rs,protocol.rs,probe.rs,probe/native.rs},
  rust-console/tests/native_probe.rs, rust-console/README.md,
  DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace rust_console_client_disconnect_cancels_own_requests --locked --offline -j 1
Result: PASS（先 RED：Registry／Ticket／Tokens／pair probe 未實作；實作後 PASS）
Workspace tests: Windows FAIL；332 PASS、1 FAIL、5 ignored。
  Ptyra library 297 PASS／1 Clipboard FAIL／4 ignored；root integration 4 PASS；
  rust-console library 25 PASS、integration 4 PASS／1 controller child helper ignored；doc 2 PASS。
Format / Clippy: PASS（workspace 及獨立 consumer，all-targets、-D warnings）
Manual / Integration checks: 真雙 client attach／正常 disconnect 隔離、原單 client、
  ConDrv pending／cancel 及獨立 consumer PASS；Windows 11 24H2 build 26100.7462 x64。
Security / Privacy impact: registry forbid(unsafe_code)，reply 核對 owner／ID／generation，
  每 client 獨立 tokens；無 client pointer 解參考、payload log 或全域設定變更。
Known limitations: 受控 clients／固定 API 子集，完整 Console 未交付；
  未注入強制終止帶 native pending 嘅 client 競態；完整 access／inheritance 留待 TASK-256。
Ready for [x]: YES（使用者明確批准 TASK-255 豁免及完成標記）
```

- 按既有 TASK-250–255 實作授權，完成 TASK-254 標記／提交後只處理 TASK-255，沒有開始 TASK-256。Scope 包括私有 registry、decoder token caller、native completion gate、雙 client probe export／report／tests；沒有改 Ptyra runtime、Linux／WSL、dependencies、features 或 locks。
- Tests 先加入並確認編譯 RED；其後實作 Registry／Tokens／pair probe。Registry 限制 16 clients、256 一般 pending，另外最多 16 個 DISCONNECT 控制 ticket，每 owner 只准一個。審查發現原上限會令滿 queue 拒絕 DISCONNECT；新增 `full_request_queue_still_allows_each_client_to_disconnect` 先重現 RED，再修正並驗兩個 owner 各自清理、總上限 272、重複 owner 拒絕及控制槽釋放。7 項 registry tests 全 PASS。
- CONNECT 只接受已登記 PID／TID，token 不重用；begin 在 checked counters／容量／身份驗證後先改狀態。Reply ticket 同時核對 owner／ID／generation，避免取消後重用 ID 接受舊 reply；完成 native IO 後先 finish。DISCONNECT 移除 client 同其他自身 pending，但保留自己嘅 reply ticket，B 嘅 ticket／token 仍有效。
- 原 decoder 身份測試移到 registry；新增兩組 client object tokens 互拒及正確 client 接受，保留 global object=0 查詢。原 malformed／reply bounds 測試維持；Unicode NumBytes=Information=1、4-byte UTF-16 input 嘅 odd progress rejection 亦驗成功及失敗 status。
- Native 沿用同一 ConDrv server、為兩個自行建立嘅 clients 分別持有 Reference／process handles。所有正常／錯誤 reply 經 ticket gate；斷線取消清單由 registry 撤銷後嘗試回 `STATUS_THREAD_IS_TERMINATING`。參照固定上游 ProcessList／WaitQueue／WaitBlock，容許已斷線 pipe completion 失敗；不呼叫 server-wide CancelIoEx 取消另一 client 嘅工作。未確認 host OVERLAPPED 取消嘅 abort 保護改為持有兩個 owned duplicates，維持原 lifetime 契約。
- `windows_rust_console_two_clients_detach_independently` 真正啟動兩個 native clients，分別取得獨立 tokens。Barrier 保留兩個首個 GetMode，先回 A；A 正常 DISCONNECT 完成後再回 B，繼續接收 B 新 GetMode，最後兩者正常退出。`PairReport::verify` 要求不同 PID、重疊連接、跨斷線 pending、新請求及兩份有效 Report；fake report 缺證據會拒絕。無 sleeps 或額外 event-loop thread。
- Windows 全量 `cargo test --workspace --no-fail-fast --locked --offline -j 1 -- --test-threads=1` 在沙箱外執行，包含 25 library／4 integration Console tests。唯一 FAIL 仍係 `windows_clipboard_native_headless` 建立私人 station 嘅 `CreateWindowStationW` 回 OS error 5；沒有 skip 該 test 或接觸真 Clipboard。5 ignored 包括既有 4 項及由 controllers 實際啟動嘅 1 child helper。
- 獨立 consumer：`cargo run --manifest-path rust-console/fixtures/consumer/Cargo.toml --locked --offline --target-dir target/task255-consumer -j 1` PASS；host PID 14372、client PID 1560、connected=true、mode_calls=2、disconnected=true、client_exit=0。沿用舊 public API，獨立 workspace／lock／minimal features；workspace／consumer fmt 及 Clippy all-targets -D warnings PASS。
- TASK-255 未提交、checkbox 保留 `[ ]`，等待本 TASK Clipboard 環境豁免及完成標記批准。無 Linux／WSL、release、push、workspace 外實體複製重驗或最新 RustSec 刷新；未注入強制終止 native pending client、driver 失敗 completion／拒絕取消嘅真 abort。正常雙 client 隔離結果唔代表完整 Console／任意 process attach／handle access policy 已驗收。

Logs: `target/task255-client-test.log`、`target/task255-windows-tests.log`、`target/task255-windows-clippy.log`、`target/task255-consumer.log`、`target/task255-consumer-clippy.log`。

- 後續使用者明確 `APPROVE to MARK and do git commit and process for next`：批准 TASK-255 既有 Clipboard station OS error 5 豁免、完成標記、提交及繼續 TASK-256；上文未提交／未勾選為批准前記錄。原 FAIL 及原生故障注入限制保留。
- TASK-255 已提交：`f5f4d84`（`feat(console): 隔離 Windows client 連接及斷線請求`），沒有 push。

# TASK-256 — Console object 及標準串流（2026-12-10）

```text
TASK: TASK-256
Status: DONE（本 TASK 測試通過；使用者批准既有 Clipboard 環境豁免及完成標記）
Dependencies: satisfied（TASK-255 已 [x]，commit f5f4d84）
Changed files: rust-console/src/{lib.rs,objects.rs,clients.rs,protocol.rs,probe/native.rs},
  rust-console/tests/object_handles.rs, rust-console/{Cargo.toml,README.md},
  tests/rust_console_boundary.rs, SCOPE.md, DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace rust_console_object_handles_preserve_access_and_inheritance --locked --offline -j 1
Result: PASS（先 RED：缺少 object／wire／driver-close 實作；實作後 PASS）
Workspace tests: Windows FAIL；343 PASS、1 FAIL、6 ignored。
  Ptyra library 297 PASS／1 Clipboard FAIL／4 ignored；root integration 4 PASS；
  rust-console library 35 PASS、integration 5 PASS／2 controller child helpers ignored；doc 2 PASS。
Format / Clippy: PASS（workspace 及獨立 consumer，all-targets、-D warnings）
Manual / Integration checks: 真 ConDrv objects／標準 inheritance／duplicates／redirects、
  原單／雙 client／cancel regression、獨立 consumer PASS；
  Microsoft ConPTY 差異 probe PASS，Windows 11 24H2 build 26100.7462 x64。
Security / Privacy impact: pure object table forbid(unsafe_code)，有界、不重用 token；
  不解參考 client pointer，native fixture 只操作自建 handles／隔離 child／暫存檔。
Known limitations: 額外 created object 跨代 inheritance 只有 fake aliases，未作原生驗收；
  固定 modes／UTF-8／輸出 sink，screen buffers／完整 Console 尚未交付；原生故障注入限制保留。
Ready for [x]: YES（使用者明確批准 TASK-256 環境豁免及完成標記）
```

- 只按「繼續下一個 TASK」批准處理 TASK-256，沒有開始 TASK-257。Table 最多 1024 objects；低半 tokens 為 process-owned defaults，高半為單調、不重用嘅 driver-owned created objects。connect 先完成兩個 share checks 再加入；disconnect 只清原 owner defaults，created object 留至最後 driver CLOSE。7 項 pure tests 驗 access-before-kind、完整 mask、generic type、雙向 share、atomic failure、cap／counter overflow、fake duplicate／inherit aliases。
- 依固定上游 `f88b209f1e57e1d8ca35977260c3cddacccaeb31` 嘅 IoDispatchers／ObjectHeader／ObjectHandle：CREATE 以 Information 回 token；completion 失敗回滾。CLOSE 不要求 live process，native 實際 Process=0，使用最多一個獨立控制 ticket，仍核對 ID／generation。Registry default token namespace 亦有溢位測試。未知／已關／錯類／欠權 object 回明確錯誤後繼續服務。
- Decoder 與 object policy 分開：opaque token 留待 table 查找，global object=0 規則保持。CREATE type 1／2／4 exact 12 bytes；type 3 NEW_OUTPUT 含額外 screen body，exact 24 bytes，先 RED 重現舊長度拒絕再修正 framing，功能回 Unsupported 留待 TASK-257。沒有解析 client pointer 或提前實作 screen buffer。
- `windows_rust_console_object_handles_and_redirects` controller 實際啟動 ignored child helper，驗標準 stdin／stdout／stderr 繼承、CONIN$／CONOUT$、duplicate 關原後可用、readonly duplicate 仍拒寫、writeonly mode 拒絕、wrong-kind／closed handle、stdout→匿名 pipe／暫存 file byte roundtrip。重導後 stdin／stderr 及另開 CONOUT$ 仍可用；GetConsoleMode／WriteConsoleW 失敗後 WriteFile 成功。只改本次 child，guard 還原 stdout，檔案 create_new＋delete-on-close；錯誤診斷只保存固定 fixture metadata。
- 原生測試初始對 reduced duplicate、share=0 及 pipe 錯誤嘅假設不符，先比對本機 Microsoft CreatePseudoConsole 再校準。兩次 reference child exit 0：RW→desired READ duplicate 嘅 WriteConsoleW 仍成功；獨立 READ-only open 拒寫 OS5、WRITE-only GetMode OS5；share=0 open 成功，Rust wire 觀測 share=3；pipe／disk GetMode 均 OS6，WriteConsoleW 分別 OS1／OS6。這些係指定 OS build 嘅實測，唔宣稱 duplicate desired access 提供安全隔離。Microsoft host 只用於差異測試，Rust host 未新增 fallback。
- Native fixture 使用現有 windows-sys 嘅 FileSystem／Pipes dev features；runtime graph／三份 lock 不變。首輪 workspace 因 boundary validator 只接受一個 dependency section 而失敗；修正為容許同樣受限嘅 target dev-dependencies，新增 Ptyra／rename／workspace／path／unpinned／build-dependencies 拒絕負例，RED→PASS。最後全量重跑只剩 Clipboard 建私人 station 嘅 `CreateWindowStationW` OS error 5；沒有 skip 或操作真 Clipboard。
- 獨立 consumer：`cargo run --manifest-path rust-console/fixtures/consumer/Cargo.toml --locked --offline --target-dir target/task256-consumer -j 1` PASS；host PID 10820、client PID 21352、mode_calls=2、connected／disconnected=true、exit 0。workspace／consumer fmt 及 Clippy all-targets -D warnings PASS；review 核對 close ownership、reply rollback、bounds，補上 readonly duplicate 原生測試。
- TASK-256 未提交／未勾選，等待本 TASK 環境豁免及完成標記批准。無 Linux／WSL、release、push、workspace 外實體複製重驗或最新 RustSec 刷新；未注入 driver completion 失敗、強制終止 pending client、拒絕取消嘅真 abort，未驗額外 object 原生跨代繼承。

Logs: `target/task256-{objects,protocol,registry}-red.log`、`target/task256-console-tests.log`、`target/task256-windows-tests.log`（修正前）、`target/task256-windows-tests-final.log`、`target/task256-windows-clippy-final.log`、`target/task256-consumer.log`、`target/task256-consumer-clippy.log`、`target/task256-wire-observation.log`。
Reference：在 `target/task256-reference/` 執行 `cargo run --offline`；metadata 為 `reference-16052.txt`／`reference-27140.txt`，只屬本機驗證 artifacts。

- 後續使用者明確 `APPROVE to MARK and do git commit and process for next`：批准 TASK-256 既有 Clipboard station OS error 5 環境豁免、完成標記、提交及繼續 TASK-257；上文未提交／未勾選為批准前記錄。原 FAIL 及原生跨代 inheritance／故障注入限制保留。
- TASK-256 已提交：`a43271b`（`feat(console): 路由 Windows Console objects 及標準串流`），沒有 push。

# TASK-257 — 有界 screen buffer 狀態（2026-12-10）

```text
TASK: TASK-257
Status: DONE（使用者批准既有 Clipboard 環境豁免及完成標記）
Dependencies: satisfied（TASK-252 已 [x]，commit 593afcc；TASK-256 已提交 a43271b）
Changed files: rust-console/src/{lib.rs,screens.rs,objects.rs,protocol.rs,probe/native.rs},
  rust-console/tests/screen_buffers.rs, rust-console/README.md,
  SCOPE.md, DEPENDENCIES.md, TASKS.md, VERIFICATION.md
Unit test: cargo test --workspace rust_console_screen_buffers_are_bounded_and_isolated --locked --offline -j 1
Result: PASS（先 RED：Store／wire commands／object 接線未實作；實作後 PASS）
Workspace tests: Windows FAIL；353 PASS、1 FAIL、7 ignored。
  Ptyra library 297 PASS／1 Clipboard FAIL／4 ignored；root integration 4 PASS；
  rust-console library 44 PASS、integration 6 PASS／3 controller child helpers ignored；doc 2 PASS。
Format / Clippy: PASS（workspace 及獨立 consumer，all-targets、-D warnings）
Manual / Integration checks: 真 ConDrv screen 建立／選取／last-close／duplicate／sharing PASS；
  Microsoft ConPTY lifecycle 差異 probe、原單／雙 client／objects／cancel、獨立 consumer PASS；
  Windows 11 24H2 build 26100.7462 x64。
Security / Privacy impact: screen model forbid(unsafe_code)，fallible 有界 cell allocation，
  每 screen 獨立 share／ownership；native fixture 只用自己嘅 Console handles、固定錯誤 metadata。
Known limitations: 初始 viewport 固定 80×25／attributes 7，固定 modes／UTF-8／輸出 sink；
  尺寸／cell 內容隔離只由 pure tests 驗，未交付 screen-info／cursor／cell I/O／resize／VT；
  flags=2／NULL 喺 Microsoft host 亦 client AV，native 改用 flags=4；其他 OS build 未驗。
Ready for [x]: YES（使用者明確批准 TASK-257 環境豁免及完成標記）
```

- 只按本次「繼續下一個 TASK」批准處理 TASK-257，沒有開始 TASK-258。先評估本機 Ptyra `src/terminal.rs` 同 alacritty_terminal 0.26.0：Ptyra wrapper 綁 TabId／parser／Clipboard／graphics，alacritty Term 只有主／alt grids、Cell 用 char／Color／VT flags，不能無損保存孤立 UTF-16 unit／Win32 WORD。Grid<T> 亦帶 cursor／history；故用小型獨立 Vec model，無新增 dependency／features／lock 或移植 ANSI parser。
- `screens.rs` 限 16 buffers（包括 original）及總 1,048,576 cells（4 MiB cell payload）。每 cell 為兩個 u16，建立填空白及 active default attributes，唔複製文字或自動 activate。尺寸為正 i16，總量及 ID checked；buffer slots／cells 先 try_reserve_exact，再提交。6 項 model tests 驗零尺寸／signed overflow／總量與數目 caps、失敗原子性、ID 不重用、切換不清內容、raw surrogate／attribute 隔離、original pin 及 newest surviving fallback。完整 Unicode／attribute API 語義屬後續 TASK。
- Objects 新增 screen identity：CURRENT_OUTPUT／process defaults 綁當時 active，既有 handle 保留原 buffer；share checks 只比較同 buffer。Original 依固定 upstream ObjectHeader／output 嘅虛擬 RW／share3 引用保留。最後 host object close／disconnect 先回收非 original buffer；OS duplicate aliases 共用 driver token。兩項新增 object tests 驗跨 buffer sharing、default ref 保留、cap／flags／access 失敗及 active 不變。原兩項 exclusive-output tests 改用新 screen，避免違反 original pin。
- NEW_OUTPUT body exact 24 bytes，type 3 才解 flags，其餘 types exact 12 bytes。依固定 upstream directio，只容許 bit 0（0／1），BitmapInfoLength／Usage 沿用忽略值但驗 framing。SetActive API 0x02000002 使用 input 8／output 0／size 0，經 WRITE＋output 查核及 empty reply framing；malformed／extra／truncated tests 保留。CREATE completion 失敗沿用 close 回滾；真 CompleteIo 失敗未注入。
- Native fixture 以可區分嘅 sharing 觀察 active：A=RW/share0，B=WRITE/shareREAD。建 A 不改 original；選 A 後 READ 開 CONOUT$ 拒絕，duplicate 關原仍拒；建 B 不改 A；最後關 A 後 READ 可開而 RW 拒絕，證明 fallback B；關 B 後 RW 可開 original。另驗 readonly／input／closed SetActive 拒絕、無效 flags、標準 handles identity 不變。沒有加入 screen-info／cell read-write API；client helper 雖標 ignored，controller 真正啟動並要求 exit 0。
- 首輪 native fixture 在 CreateConsoleScreenBuffer(flags=2, NULL) 出現 client exit 3221225477。Debugger MCP 不可用，臨時固定 stage trace 確認出事呼叫；Microsoft ConPTY reference 同樣 AV（parent 32660／child 34208）。獨立 flags=4 reference 正常回 OS87、exit 0（parent 11652／child 15888）；正式 native fixture 改用 flags=4，pure tests 仍驗 flags=2 拒絕。臨時 trace 已移除，無 payload log。Microsoft lifecycle probe（parent 35820／child 14128、exit 0）確認整套 A/B 行為；Microsoft host 只作差異校準，未加入 Rust runtime fallback。
- `cargo test -p rust-console --locked --offline -j 1 -- --test-threads=1` 最終 44 library＋6 integration PASS。Windows workspace 在沙箱外全量執行，唯一 FAIL 仍係 Clipboard 私人 station CreateWindowStationW OS error 5；未 skip，無操作真 Clipboard。獨立 consumer host PID 30420／client PID 18732，mode_calls=2、connected／disconnected=true、exit 0；workspace／consumer fmt、Clippy all-targets -D warnings PASS。Review 核對 share、last-ref／disconnect、pin、rollback、caps，未發現新 correctness blocker。
- TASK-257 已標記 `[x]`；使用者明確豁免既有 Clipboard station OS error 5。無 Linux、release、workspace 外實體複製重驗或最新 RustSec 刷新；原生 completion failure／拒絕取消 abort／額外 object 跨代 inheritance 限制保留。初始尺寸／attributes 仍為 probe 固定值，唔聲稱完成 Console 畫面或可替代 Microsoft host。

Logs: `target/task257-wire-red.log`、`target/task257-objects-red.log`、`target/task257-screen-test.log`、`target/task257-library-first.log`、`target/task257-console-tests.log`（校準前）、`target/task257-screen-trace.log`、`target/task257-console-tests-final.log`、`target/task257-windows-tests.log`、`target/task257-windows-clippy-final.log`、`target/task257-consumer.log`、`target/task257-consumer-clippy.log`。
Reference：`target/task257-reference/` 嘅 Microsoft ConPTY probe，metadata `reference-32660.txt`／`reference-11652.txt`／`reference-35820.txt`，只屬本機驗證 artifacts。

- 使用者批准 TASK-257 環境豁免、標記、提交及 push；唯一 Windows workspace FAIL 保留紀錄，無 skip Clipboard test。
