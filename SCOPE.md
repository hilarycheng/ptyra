# Ptyra — Project Scope

> **平台邊界更新 · TASK-225 · 2026-11-30**
>
> 本文件定義產品邊界；實作授權及完成狀態以使用者批准同 `TASKS.md` 為準，唔代表全部功能已交付。
>
> Linux 驗收平台：Ubuntu 24.04、Sway 1.10.1、Fcitx5、AMD GPU + Mesa。Windows 首個驗收基線暫定 Windows 11 x64；TASK-233 接通原生 runtime，鍵鼠／Clipboard／IME 仍依後續 TASK 交付。

## 1. Product Definition

**Ptyra** 係一個以 Rust 撰寫、目標同時支援原生 Linux／Wayland 同 Windows 嘅 Terminal Emulator。共用 Terminal core、Tabs、安全策略同 OpenGL 繪圖；Windows 原生視窗／ConPTY／繪圖接線由 TASK-233 提供，未完成鍵鼠／Clipboard／IME 前唔視為完整可用 app。

Ptyra 要解決四個實際問題：

1. **可靠 Copy & Paste**：Firefox、Terminal、Editor 之間複製繁體中文、多行文字唔出錯。
2. **原生中文輸入**：Linux Fcitx5 同 Windows IME 分別處理切換、Preedit、Candidate Position、Commit，唔重複輸入。
3. **原生分頁同窗格**：一個 Window 有 Tab Bar，每個 Tab 預設一個窗格。原生分割規劃見第 7 節。
4. **低資源、長時間穩定**：Idle 唔忙等；唔依賴 GTK、Qt 或 XWayland GUI runtime。

**Kitty Keyboard** 同 **Kitty Graphics** 都保留喺產品 Scope，但在基本 Terminal、Clipboard、IME 同 Tabs 工作完成後先實作。兩套協定分別驗收，不以一個籠統「Kitty compatible」聲稱代替。

## 2. File Roles and TASK Model

| File | Responsibility |
|---|---|
| `SCOPE.md` | 定義產品邊界、架構、安全策略、驗收需求 |
| `TASKS.md` | 所有 Atomic TASK、Dependencies、Unit Test、Done Criteria、checkbox |
| `AGENTS.md` | Coding Agent 執行、測試、權限、Scope 管理規則 |

- 所有工作用 `TASK-XXX` 追蹤，格式固定為 `- [ ]` 或 `- [x]`。
- TASK ID 唔代表 Priority、Phase 或執行次序。
- 每個 TASK 只實作一個可測試行為，列出明確 Dependencies。
- 每個 TASK 可獨立透過 fake adapter / pure logic 做 Unit Test。
- Unit Test **唔代替** 真 Sway、Fcitx5、Wayland Clipboard Integration Tests。
- Coding Agent 未獲使用者對指定 TASK 嘅 `APPROVE`，唔可以開始實作；批准規劃唔等於批准全部平台工作。

## 3. Scope Boundary

### Included: Foundation + Daily Terminal

- Rust application；Linux 使用 Native Wayland connection、xdg-toplevel、seat、keyboard、mouse、frame callbacks；Windows 原生 adapters 依下方 TASK 邊界交付。
- PTY、default Shell、terminal parser/core adapter、UTF-8、ANSI/VT、colors、alternate screen。
- Unicode cell width、繁體中文字型 fallback、cursor、selection overlay、bounded scrollback。
- GUI Tab Bar，新增、關閉、切換 Tabs。現有單窗格 Tab 各自擁有獨立 PTY / Grid / Scrollback / Selection。
- Wayland Clipboard：Copy/Paste、text MIME、FD lifecycle、UTF-8、多行、soft wrap。
- Mouse selection、double/triple click、Primary Selection、middle-click（compositor 支援時）。
- Bracketed Paste、Paste target isolation、multiline paste safety policy。
- Fcitx5 Native Wayland text-input-v3：enter/leave、Preedit、Commit、cursor rectangle、focus/tab ownership。
- TOML config：fonts、shortcuts、scrollback、resource caps、basic colors。
- Runtime：bounded memory、idle redraw suppression、telemetry-free process、diagnostics。
- Linux user-local 安裝及可回滾 `/usr/local` 安裝路徑，不覆寫系統程式。

### Included: Windows Native Support（TASK-225–244）

- TASK-225 只隔離平台編譯邊界、驗證共用 library 同同步規格；保留 Linux runtime，Windows 未實作入口明確失敗。唔藉此交付空殼 Windows GUI。
- Windows Only：原生視窗／事件／DPI、OpenGL context、ConPTY、鍵鼠、Unicode Clipboard、中文 IME／候選位置、系統字型及設定路徑、明確操作嘅 URL opener、portable artifact。
- 共用現有 Terminal／Tabs／selection／Paste policy／IME target ownership／OpenGL draw code／config schema／資源上限。只抽離實際共用部分，唔建立兩套 core 或通用插件框架。
- Windows 不依賴 WSL、Wayland 或 Fontconfig；Linux 保留 Sway/Fcitx5、Unix PTY、Fontconfig、Wayland Clipboard／Primary 同原有安裝路徑。
- Windows 初版 portable package 唔修改 PATH／registry／全域設定，唔新增 MSI 或自動更新；每個平台嘅 native dependency 如實列明。
- Windows 無 Primary Selection 能力時停用該路徑，唔偷換成普通 Clipboard。已完成 Linux TASK 唔自動代表 Windows 完成；雙平台各自驗收。

### 已規劃：原生分割窗格（TASK-318–335）

- 2026-12-15 使用者批准更新範圍同拆分任務。Linux 同 Windows 共用佈局及操作規則，快捷鍵參照使用者現有 WezTerm 設定。實作、編譯及測試另待批准。
- 支援同一 Tab 內重複左右及上下分割、方向鍵及滑鼠切換焦點、拖動分隔線、確認關閉目前窗格。沿用 Ptyra TOML 及 Shell 設定，唔讀取或執行 WezTerm Lua。

### Planned: Rust 重寫 OpenConsole（TASK-250–289）

- 2026-12-10 使用者批准記錄及拆分 TASK：目標係用 Rust 重現固定版本嘅完整 OpenConsole，獨立放於 `rust-console/`，再供 Ptyra 及其他程式重用；唔係只包裝 Microsoft binary。今次未批准實作、編譯、測試或發布。
- 同日後續已明確批准 TASK-250–255 實作及測試；TASK-250 上游盤點新增 TASK-290–304，只記錄缺口，未批准該批實作。完成狀態仍按 TASK 規則確認。
- TASK-255 驗收後，使用者再批准完成標記、提交及繼續下一個 TASK，授權 TASK-256 Windows Console handle／標準串流實作及驗證；唔擴及 TASK-257 或 Linux。
- TASK-256 驗收後，使用者批准完成標記、提交及繼續 TASK-257 有界 screen buffer 建立／選取／關閉及 Windows 驗證；cursor、cell I/O、resize 同 Linux 不屬今次範圍。
- 先盤點完整 API／host／VT／傳統視窗表面，並驗證 Windows native console transport 接入；私有介面可行性未確認，唔保證完整替代。缺項須繼續拆成 TASK，唔以 headless 子集冒充完成。
- 完整重寫包含獨立傳統 Console 視窗；Ptyra 現有 UI／Linux 路徑保持原有邊界。Windows OS APIs／driver 仍為依賴；parser 優先重用現有 Rust 元件，唔自動授權另寫完整 ANSI parser。
- `TASK-248` 自帶 Microsoft OpenConsole 與本組分開；現有後端及 packaging 依賴暫不切換，待 `TASK-289` 提出具體遷移。TASK 狀態、Dependencies、測試名稱及完成條件以 `TASKS.md` 為準。

### Included: Later TASK Groups

- **Kitty Keyboard Protocol**：enhancement flags、query、event encoding、stack、screen-scoped state、Shift+Enter。
- **Kitty Graphics Protocol**：安全、有界 direct transmission、PNG/RGBA、placement、delete、resource limits。
- Kitty Graphics `file`、`temporary file`、`shared memory` 途徑**不在目前交付範圍**；另需安全評審與明確批准。

### Not Included

- GTK / Qt / Electron / WebView / XWayland UI、完整 KDE libraries。
- 自行重寫完整 Shell 或 ANSI parser。
- 自帶 SSH client、Kitty kittens、Kitty remote control、Web browser、插件系統。
- 完整 Kitty private features 兼容聲明。
- 自動恢復已失去 PTY process 嘅 Shell session、跨 Window 移動 Tabs。
- 改動系統全域 Fcitx5、Sway、Mesa、Firefox 或其他 Terminal 設定。
- Shell child process sandbox；Terminal 不保證 child program 嘅行為或網絡活動。

## 4. Architecture

```text
Sway / Wayland compositor
  ├─ xdg-toplevel / wl_surface / wl_seat
  ├─ wl_data_device / primary-selection (optional)
  ├─ zwp_text_input_v3
  └─ frame callbacks / output scale
                  │
                  ▼
             Wayland Adapter
                  │
                  ▼
            Pure Event Router
    ├─ Clipboard Policy + Transfer State
    ├─ IME State Machine
    ├─ Tabs / Focus Manager（規劃加入 Pane 佈局）
    ├─ Terminal Core Adapter
    ├─ PTY Process Controller
    └─ Renderer / Tab Bar / Overlay
                  │
                  ▼
          PTY / Shell（現時每 Tab 一組，規劃每 Pane 一組）
```

上圖係 Linux 路徑。Windows 原生視窗／輸入／Clipboard／IME adapters 接入相同 pure logic，Shell 連接使用 ConPTY；Windows context 接入共用 OpenGL renderer。平台 I/O 與 pure reducer 分開，沿用 TabPty 同既有 API；平台 API 必須有 fake adapters。

Cargo native dependencies、module exports、entry points、examples 同 native fixtures 依平台隔離；共用程式唔做 Unix FD／Windows handle I/O。Windows native runtime 接線屬 TASK-233，唔係 TASK-225 嘅完成條件。

### Candidate Libraries（待驗證）

| Component | Candidate | Notes |
|---|---|---|
| Wayland | `wayland-client`、`smithay-client-toolkit` | 唔依賴 GTK/Qt |
| Wayland IME | `wayland-protocols` `text_input::zv3` | 必須測試 Sway/Fcitx5 event ordering |
| Event loop | `calloop` 或功能相同方案 | Event-driven，無固定忙等 |
| Terminal Core | `alacritty_terminal` | 不承諾現成 Kitty Graphics support |
| Fonts | Linux Fontconfig；Windows 系統字型來源待 TASK-228 | 共用可用 rasterizer／cache，維持 CJK fallback、monospace metrics |
| Renderer | Linux Wayland / EGL / OpenGL ES 3.0；Windows WGL / GL 3.3 | 共用 grid/glyph 繪圖；Windows runtime 接線見 TASK-233 |
| Config | TOML | 不依賴 GUI framework |

Ptyra 主要用 Rust，但可依賴合理嘅 Linux／Windows native libraries。唔承諾零 C dependencies。

## 5. Clipboard Contract — Core Function

本節文字完整性、Tab routing、多行確認、限額同 OSC 52 policy 兩平台共用。Wayland MIME／serial／FD 條款只適用 Linux；Windows 由 TASK-236／237 處理 Unicode Clipboard、UTF-16、鎖定及 memory ownership，唔套用 Wayland serial。無法無損表示嘅內容明確報錯，唔偷偷改文字。

### 5.1 Copy

- `Ctrl+Shift+C` Copy selected text。冇 selection 時不得清空外部 Clipboard。
- Copy 要支援繁體中文、ASCII、Unicode combining、空格、Tab character。
- Soft-wrapped lines 不加入多餘 newline；Hard line breaks 要保留。
- Wayland `wl_data_source` 要宣告合適 text MIME。
- Clipboard owner 可能消失。Ptyra 唔承諾 owner 退出後 Clipboard 一定保留，因為需要 compositor/clipboard manager 協作。

### 5.2 Paste

- `Ctrl+Shift+V` 使用 Wayland `wl_data_offer` 讀取文字。
- MIME 選擇有固定順序；支援 `text/plain;charset=utf-8` 同可用 fallback。
- FD streaming 支援 partial read/write、EINTR、EOF、cancellation、可設定 byte limit。
- 不自動 trim、不自動補 newline、不靜默截斷。
- Paste 目標綁定發起時嘅 `TabId`，分割後同時綁定 `PaneId`。切換或關閉 Tab／Pane 時取消待處理 Paste，唔可以將餘下內容送到其他 Shell。
- Terminal mode 開啟 Bracketed Paste 時按規格處理。
- Terminal mode 冇 Bracketed Paste 時，多行 Paste 需明確安全確認策略。
- Bracketed Paste 唔係 Shell command sandbox，不能保證所有指令都唔會被執行。

### 5.3 Primary Selection and OSC 52

- Primary Selection 同普通 Clipboard 係兩組獨立 state。
- Middle-click Paste 只用 Primary Selection；唔支援該 protocol 時 graceful degrade。
- `OSC 52` Clipboard Read 預設拒絕。
- `OSC 52` Clipboard Write 預設拒絕，明確 opt-in 後先容許。
- 限制 OSC 52 base64 payload 大小，避免惡意 output 消耗無界 RAM。

### 5.4 Clipboard Acceptance

- Firefox → Ptyra → Kitty → Firefox 可以交換繁體中文同多行文字。
- 同時開 5–10 Tabs，Clipboard/Paste 不會串到另一個 Tab。
- Selection、soft wrap、Primary Selection、empty Clipboard、large Paste 有 regression coverage。
- Clipboard owner 消失或 fd 讀寫錯誤後，Ptyra 不 crash。

## 6. Fcitx5 Contract — Native Wayland

- Ptyra 與 Sway 用 `zwp_text_input_v3`。
- Sway 與 Fcitx5 用 compositor/IME 一側嘅 `input-method-v2`。Ptyra 唔直接實作此 protocol。
- 處理 enter、leave、enable、disable、commit request 時序。
- Preedit 係 UI overlay。唔可以直接寫入 PTY。
- `commit_string` 只在相應 `done` transaction 完成後送入原本聚焦嘅 PTY 一次。
- 使用 focus epoch / TabId，分割後加上 PaneId，防止過期事件跨窗格或切走再切返後生效。
- `set_cursor_rectangle` 追隨 Cursor、resize、scroll、scale、Tab／Pane 切換及窗格偏移。
- 無可靠 editable surrounding text 時唔偽造內容；`delete_surrounding_text` 不可盲目送 Backspace。
- Fcitx5 restart / temporarily unavailable 時，普通英文 keyboard 應繼續正常。

**Release Gate:** 真 Sway + Fcitx5 必須通過中文切換、Preedit、Commit、候選字定位、focus/tab switching。只有 mock Unit Test 不足以宣稱成功。

Windows IME 由 TASK-238／239 獨立處理原生組字／提交／候選位置；共用 preedit 唔入 PTY、commit 一次及 focus epoch／TabId 隔離要求。Windows 唔沿用 Wayland done transaction；必須用已記錄版本嘅 Windows 繁體中文輸入法另作真機驗收。

## 7. 分頁同窗格

- GUI 顯示可點擊 Tab Bar；唔用 Sway tabbed layout、tmux 或 Zellij 代替。
- 現有單窗格 Tab 以 `TabId` 隔離 PTY、Shell PID、terminal grid、scrollback、selection、title 同輸入。
- 一個 Tab 關閉唔可以殺死或污染其他 Tab。
- 隱藏 Tab 仍處理 PTY output，但只 Render active Tab。
- Tab label 來自 untrusted title 時需要控制字元過濾與長度上限。

### 7.1 分割後嘅操作規格（待實作）

| 預設快捷鍵 | 操作 |
|---|---|
| `Alt+Shift+H` | 左右分割目前窗格，新窗格喺右邊 |
| `Alt+Shift+V` | 上下分割目前窗格，新窗格喺下面 |
| `Alt+←` / `Alt+Shift+→` | 移向左／右相鄰窗格 |
| `Alt+↑` / `Alt+↓` | 移向上／下相鄰窗格 |
| `Ctrl+Shift+W` | 要求確認後關閉目前窗格，最後一格關閉時一併關閉所屬 Tab |

- 快捷鍵可設定。將原本 `close_tab` 嘅預設鍵移交 `close_pane`，保留明確自訂嘅綁定。舊設定已佔用新預設鍵時沿用自訂動作，提示衝突，唔改寫設定檔。明確關閉整個 Tab 仍針對該 Tab 全部窗格。
- 每個 Tab 保存獨立佈局、字型大小同焦點。只對目前窗格等分，支援混合方向巢狀分割。新窗格沿用目前平台嘅 Shell 啟動設定，成功後取得焦點。空間、資源不足或啟動失敗時保留原狀並提示。
- 點擊窗格切換焦點。拖動分隔線只調整相鄰區域，保留最小可用尺寸。關閉後由同層剩餘窗格或子樹填滿空位。

### 7.2 分割後嘅隔離規格（待實作）

- `Window → Tab → Pane → PTY`。每個窗格有穩定 `PaneId`、獨立 Shell、Grid、Scrollback、Selection、title、終端模式同圖像狀態。沿用平台 PTY adapter，唔因位置或焦點改變而重啟 Shell。
- 鍵盤、Clipboard、IME 同延遲操作核對原本視窗、Tab、Pane 及有效期。PTY 回覆送返來源窗格。個別 Shell 退出或失敗唔影響其他窗格。
- 持續處理所有窗格輸出，只繪製目前 Tab 內可見窗格。繪圖、滑鼠、選取同候選字定位共用同一套窗格座標。限制窗格數量、佈局深度及總資源，字型同 glyph cache 繼續共用。

## 8. Rendering / Resource Budget

- Event-driven rendering；Window 冇變化唔應持續 redraw。
- 可共享 glyph cache；Scrollback、Clipboard、Graphics 都要有上限。
- 字型測試包括繁體中文、double-width、combining marks、cursor alignment。
- Linux runtime 唯一繪圖路徑係 OpenGL；CPU raster 留作比較基準。EGL 不可用時明確報錯，唔靜默切換 renderer。
- Windows 由 TASK-227 建立 desktop OpenGL 3.3 context，共用 draw code；無 context／driver 支援時明確報錯。Windows working set／private bytes 同 Linux PSS／RSS 分開量度，唔直接當成同一指標。

### Provisional Targets（未實測）

| Metric | Target | Benchmark Context |
|---|---:|---|
| 1 empty Tab PSS | ≤ 80 MiB | 1920×1080、scale=1、同一 font，穩定 60 秒 |
| Additional idle Tab PSS | ≤ 15 MiB | 同一 Window，新開空白 Shell |
| Idle CPU | < 1% of one core | 使用 htop 單核計，不用全 CPU 平均 |
| Scrollback | 預設每個終端 5,000 行 | 分割後每窗格獨立，受總資源上限約束 |
| Idle repaint | No continuous repaint | 除 cursor blink / surface updates |

以上係 Design Targets，唔係保證。必須以用戶實機測試調整並記錄差異。

## 9. Security / Privacy Boundary

| Risk | Mandatory Behavior |
|---|---|
| Telemetry / Analytics | 不加入、不上報 |
| Terminal auto-update network | 不自動連線 |
| Untrusted PTY output | Bounded ANSI/OSC/APC parser；不把 output 當指令 |
| Clipboard read via OSC 52 | 預設拒絕 |
| Clipboard write via OSC 52 | 預設拒絕，需要 opt-in |
| Hyperlinks | 只在用戶明確操作後開啟 |
| File/SHM Kitty Graphics | 當前不支援，不能讀任意本機檔案 |
| Image decode | Byte / Pixel / Cache limits |
| Logs | 預設不包含 Key、Clipboard、PTY 內容 |
| Child process | 不提權；PTY/FD 生命周期正確 |
| Dependencies | `Cargo.lock`、授權/安全性檢查 |

**Rust 不能單靠語言保證所有功能安全。** FFI、Font/GPU libraries、Terminal escape parsing 仍需安全測試。

## 10. Verification Strategy

### Unit Tests

- 每個 `TASK-XXX` 一個明確、確定性 Unit Test 名稱。
- Wayland / PTY / IME 協定事件用 fake adapters 驗證。
- Clipboard 測 MIME、UTF-8、FD partial reads、TabId target、limits、OSC 52 policy。
- IME 測 pending transaction、Preedit、Commit、done、focus epoch、tab reset。
- Tabs 測開/關、獨立 Scrollback、active-only Render、Clipboard/IME routing。
- 分割窗格用假 PTY 同固定事件序列測混合分割、方向焦點、拖動、關閉、資源不足、失敗回復及延遲輸入隔離。
- Rendering 測 CJK width、cell layout、damage、cache eviction。

### Integration / Acceptance

- Ubuntu 24.04 + Sway 1.10.1 + Fcitx5 real sessions。
- Windows 原生 GUI／ConPTY／GPU／Clipboard／繁體中文 IME 各自驗收，唔以 WSL、library-only build 或 Linux PASS 代替。
- Firefox / Kitty ↔ Ptyra Copy & Paste，含繁體中文及多行內容。
- 中文 IME 切換、Candidate placement、Fast key events、Tab switching。
- 多 Tabs + `vim`/`htop`/`tmux`/`Codex` 實際使用。
- 分割窗格分別喺 Sway／Fcitx5 同 Windows 原生桌面驗證快捷鍵、滑鼠、縮放、繁中輸入、複製貼上、背景輸出及最後一格關閉。分開記錄 headless 同真機結果。
- Long-running soak test，記錄 Crash、CPU、PSS、RSS 與 GPU resource usage。
- 受信任與不受信任嘅 OSC/ANSI input fuzz tests。

Unit Test PASS 與 Integration Test PASS 要分開報告。未執行嘅測試必須標示 NOT RUN。

## 11. Delivery Gates（依 TASK Dependencies，非 Priority/Phase）

| Gate | Conditions |
|---|---|
| Basic Terminal | Native Wayland、PTY、Grid、Font、Keyboard、Renderer 正常 |
| Clipboard | Copy/Paste、Selection、UTF-8、多行、Tab target、security tests 通過 |
| Fcitx5 | Fake state-machine tests + 真 Sway/Fcitx5 acceptance 通過 |
| Tabs | GUI Tabs、PTY lifecycle、Clipboard/IME isolation 通過 |
| Daily-use | Performance、Security、Stability、Packaging checks 通過 |
| Kitty Keyboard | 相關獨立 TASK + protocol probes 通過 |
| Kitty Graphics | Direct transport、decode、limits、placement、delete probes 通過 |

Kitty 未完成唔應令基本 Terminal 使用受阻。不可喺未完成 Kitty Keyboard 時設定虛假 full compatibility capabilities。

## 12. Architecture Decisions Still Open

- Renderer：已按 TASK-224 選用 EGL/GLES；仍需真桌面長時間測試同資源量度。
- Windows adapters：native window／OpenGL context／IME／字型來源實作依 TASK-226–244；未驗證嘅 OS、架構、GPU 同輸入法唔宣稱兼容。
- Font backend：Rust rasterizer / Fontconfig-compatible 方案；由 CJK correctness、RAM 決定。
- `alacritty_terminal` 版本、公共 API 同 Kitty 擴展點，需 PoC 驗證。
- Clipboard text size default limit 同多行 Paste confirmation UX，需實測後確定。
- Kitty Keyboard / Graphics 嘅可支援子集，按 protocol tests 獨立宣告。

唔可以只因某方案「理論上快」就鎖定技術選型。

## 13. References

- [Kitty Keyboard Protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/)
- [Kitty Graphics Protocol](https://sw.kovidgoyal.net/kitty/graphics-protocol.html)
- [Wayland text-input-unstable-v3](https://wayland.app/protocols/text-input-unstable-v3)
- [Rust wayland-protocols](https://docs.rs/wayland-protocols/latest/wayland_protocols/)
- [Smithay Client Toolkit](https://github.com/Smithay/client-toolkit)
- [alacritty_terminal](https://docs.rs/alacritty_terminal/latest/alacritty_terminal/)
- [Fcitx5 Wayland](https://fcitx-im.org/wiki/Using_Fcitx_5_on_Wayland/en)

---

**Current status:** Linux runtime 同共用 core 已有實作；Windows 原生 runtime 尚未交付。完成範圍同未驗收項目見 `TASKS.md`／`VERIFICATION.md`，每次只實作已明確 `APPROVE` 嘅指定 TASK。
