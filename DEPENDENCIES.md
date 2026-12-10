# Dependency review — TASK-012 (2026-10-29)

## Windows 原生標題列 — TASK-247（2026-12-01）

- 沿用 `windows-sys =0.61.2`，只啟用 `Win32_Graphics_Dwm` 同 `Win32_UI_Accessibility` bindings，無新 crate／version／lockfile 變更；同步既有 feature allowlist，維持拒絕未審閱 features。前者設定 DWM 原生外框深淺色，後者只提供 HIGHCONTRASTW 結構及旗標；無網絡功能。沿用既有 Microsoft 維護／MIT OR Apache-2.0 授權紀錄，本次未重跑完整漏洞審計。
- 參考 [WezTerm 系統外觀讀取](https://github.com/wezterm/wezterm/blob/main/window/src/os/windows/connection.rs) 及 [Microsoft 原生標題列主題指引](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/ui/apply-windows-themes)。`RegGetValueW` 唯讀 AppsUseLightTheme，限定 DWORD／4-byte buffer；`SystemParametersInfoW(SPI_GETHIGHCONTRAST)` 唯讀高對比狀態，失敗／未知值保留系統預設外觀。
- `DwmSetWindowAttribute(DWMWA_USE_IMMERSIVE_DARK_MODE)` 只作用於本程序同 UI thread 嘅有效 HWND，讀取固定大小 BOOL，無保留 stack pointer；初始化持有 RAII window，callback 無 RefCell borrow 跨 API。失敗只報 HRESULT metadata 並保留可用原生視窗。由建立及設定／主題／DWM 訊息觸發，無 polling／worker／全域設定修改。高對比模式不強制深色；無自繪標題列或 undocumented theme API。

## Windows runtime 接線 — TASK-233（2026-11-30）

- 無新 crate／version／Cargo.lock 變更。沿用 Windows／OpenGL／字型 dependencies；本次未重做完整漏洞審計。Linux entry point 同 Wayland adapters 保留，抽離既有 session helpers、preedit geometry／painting、selection GL commands；Tab bar、notice、cursor、sync deadline 共用原 source。
- `windows_wait.rs` 使用 [RegisterWaitForSingleObject](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-registerwaitforsingleobject)／[UnregisterWaitEx](https://learn.microsoft.com/en-us/windows/win32/sync/unregisterwaitex)。64 Tabs 各可有 read／write／process，共 192 handles，超過單次 MsgWait 63 個來源限制，所以用 OS wait pool；無自建 event-loop thread、每 Tab worker 或固定 polling timer。Callbacks 只對 owned `WindowWake` 做 SetEvent，唔碰 UI、Terminal、PTY buffers 或 payload。
- 每輪 registration 用 `WT_EXECUTEONLYONCE | WT_EXECUTEINWAITTHREAD`；handles 以 Rust borrow 保持存活，callback context 放固定 Box。UI owner 以 `UnregisterWaitEx(INVALID_HANDLE_VALUE)` 等待短 callback 完成後，先釋放 context／解除 borrow；callback 無鎖、無反向等待。若 owned registration 無法 join，abort 保護 FFI lifetime，唔釋放仍可能被 OS 引用嘅記憶體。呢個 join 依賴 OS scheduling，唔係硬 deadline 保證。
- Native window 新增有界 title setter（沿用 Tab title 256 UTF-8 bytes 上限，拒絕 control／NUL）、finite-deadline wait；只讀寫本程序 HWND，UTF-16 buffer 由同步 API 複製。正常 idle 使用 INFINITE；有限等待只用於 cursor／sync／exit-drain／shutdown deadlines。輸出每輪最多四個 sessions，沿用共用 parser、FIFO、grid／history／image budgets。
- Close 先移走原 Tab 嘅 owned PTY，取消後保留至 TASK-232 completion 確認。Active＋closing sessions 上限 64；child exit 後最多保留兩秒 final drain，避免 conhost 留住 pipe 令 app 永不退出。超出 drain 時限嘅遲到輸出不保留；取消後未完成就 Drop 仍有 TASK-232 舊 Windows／driver 限制。未對 descendant 提供 sandbox。
- 移除全 crate Windows dead-code 豁免，只對尚待 TASK-234–239 嘅 input／clipboard／IME helper 保留具體理由；共用 tests 繼續在兩平台跑。Windows config 只讀明確 `--config` 或 `%LOCALAPPDATA%/ptyra/config.toml`；無檔案重寫、registry／全域設定修改、網絡或 payload logs。

## Windows ConPTY shutdown — TASK-232（2026-11-30）

- 無新增 dependency／feature／worker；沿用 windows-sys 既有 Threading／IO bindings。`try_wait` 先以 owned process handle 零等待確認退出，再讀 exit code，避免將合法退出碼 259 誤當仍執行。共用一次性 exit event reducer，child exit 不關 pipe，保留 output drain。
- `begin_shutdown` 明確取消 I/O 並要求終止直接 child；`poll_shutdown` 每次各探測一次 read、write、child。兩秒仍未完成回報 TimedOut，保留 ownership 供後續完成／重試，唔假稱 Closed。只有 kernel acknowledgement 同 child exit 均確認後，先關 pipe handles，再釋放 child／HPCON；重複關閉不重複釋放。`shutdown_events` 只提供仍 pending 嘅 events，避免已 signal 嘅完成事件造成忙等。
- [TerminateProcess](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-terminateprocess) 係非同步要求，唔等同 child 已退出；用 process wait 確認，唔按 PID 清理其他程序或 descendants。[ClosePseudoConsole](https://learn.microsoft.com/en-us/windows/console/closepseudoconsole) 前先關 output pipe，避免 final-frame pipe deadlock；驗收平台 build 26100 嘅 close 為非同步。舊 Windows／壞 driver 冇硬 deadline 保證。
- Explicit shutdown 正常路徑不以阻塞 wait 等 I/O／child。未完成時直接 Drop 仍沿用 TASK-230 kernel cancellation acknowledgement 及 best-effort child cleanup；caller 必須保留 Pending session，唔將逾時誤當已安全釋放。無 payload logging、global setting 修改或背景網絡。

## Windows ConPTY resize — TASK-231（2026-11-30）

- 無新增 dependency、feature 或 lockfile 變更；沿用 TASK-229／230 嘅 windows-sys 同維護／授權查核，本次冇重跑完整漏洞審計。
- `windows_native.rs` 動態解析 [ResizePseudoConsole](https://learn.microsoft.com/en-us/windows/console/resizepseudoconsole)，缺 export 回報 Unsupported。FFI 使用 session 擁有嘅 HPCON、已驗證正數 i16 COORD；X=columns、Y=rows，唔傳 window pixels。每個維度最多 32,767、總 grid 最多 32,768 cells，與 Windows spawn 同一驗證；共用 Tab grid／scrollback／allocation budgets 另外先驗。
- Resize 前用 owned process handle 做零等待 liveness probe，已退出或取消 I/O 嘅 session 回報 NotConnected，重複尺寸亦唔當成功。每個改變最多一次同步 OS 呼叫，HRESULT 失敗只保留 error metadata，同時保留舊 cached size；無自動重試、額外 worker 或 payload log。Liveness probe 同 OS 呼叫之間仍可發生 child exit，唔宣稱兩者原子化或 OS 呼叫有硬 deadline。
- `TabRegistry::sync_pty_size` 只取原 Tab 已接受嘅 terminal grid，核對 adapter TabId，唔按 active Tab 改寫目標。DPI／font／chrome 尺寸由 caller 轉成實際 terminal rows／columns；adapter 不再縮放。Linux runtime 改用同一 routing，保留既有 resize 失敗停止該 session 嘅策略；Windows GUI 接線仍屬 TASK-233。

## Windows ConPTY transport — TASK-230（2026-11-30）

- 既有 `windows-sys =0.61.2` 只增加 `Win32_System_IO`，用於 overlapped completion／取消；無新 crate、版本或 lockfile 變更。沿用 Microsoft windows-rs、MIT OR Apache-2.0 同 TASK-228 當日完整 RustSec snapshot 查核；本次冇重跑完整漏洞審計。
- `windows_pipe.rs` 使用本機 byte-mode named pipes：ConPTY 端保持同步，host 端用 overlapped I/O，符合 [CreatePseudoConsole](https://learn.microsoft.com/en-us/windows/console/createpseudoconsole) 嘅同步 handle 要求。首個 instance、單一連線、拒絕 remote clients、核對 client PID，client 用 anonymous security QoS；handles 不繼承，失敗關閉。Pipe 名含本程序 PID／遞增 ID，唔接受外部名稱或 payload；本機搶佔只會令連線失敗，唔會接受其他程序輸入。
- 每 session 最多一個 pending read／write、各 16 KiB 固定 buffer 同一個 completion event；沿用 64 KiB input queue。每次 read／flush 最多 16 KiB、四次 interrupted attempts；共用 output router 每輪最多四個 sessions。Kernel pipe buffers 請求 16 KiB，實際系統配額由 Windows 管理；以上唔係 process RSS／GPU benchmark。無新增 worker thread 或 event-loop thread。
- FFI 留喺 Windows adapter。Kernel 使用嘅 buffer／OVERLAPPED 放入固定 heap allocation 同 `UnsafeCell`，pending 期間不讀取或重用；完成後先交畀 parser 或推進 queue。Manual-reset event 提供 wake；write 只喺 pending 時加入 wait set。`cancel_io` 永久停止兩個方向，唔重送可能已交付嘅 bytes；取消不代表撤回已交付 input。
- [CancelIoEx](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-cancelioex) 不等待完成；Drop 取消後用 [GetOverlappedResult](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-getoverlappedresult) 等待 kernel acknowledgement，先釋放記憶體同 handles，避免 use-after-free。正常 read／write／cancel 不等待 child；Drop 仍受 Windows driver 取消完成影響，唔聲稱硬 deadline。完整 process exit／drain 屬 TASK-232。無 payload logging、背景網絡或全域設定改動。

## Windows ConPTY spawn — TASK-229（2026-11-30）

- 只為既有 `windows-sys =0.61.2` 增加 Console／Pipes／Globalization features；無新 crate 或 lockfile version。沿用 Microsoft 維護嘅 [windows-rs](https://github.com/microsoft/windows-rs)、MIT OR Apache-2.0 授權，同 TASK-228 當日完整 RustSec snapshot `05e4504a7e156a2c313ce29dd5b4c15cd76ce1dc` 嘅 windows-sys／windows-link 查核結果；唔代表完整系統漏洞審計。
- FFI 限於 `src/pty/windows_native.rs`：動態解析 kernel32 ConPTY exports，缺 API 回報 Unsupported；pipe／process handles 用 `OwnedHandle`，HPCON 同 attribute list 有獨立 Drop。所有 UTF-16 buffers 喺同步呼叫期間有效；attribute storage 按 pointer alignment 配置，失敗路徑回收已取得資源。先關 pipes、再終止尚未退出嘅直接 child、最後關 ConPTY，避免 final-frame deadlock 同 child 啟動期間漏收 close event；唔以 PID 殺程序，亦唔聲稱提供 descendant sandbox。
- 使用明確 application path、cwd 同完整 environment snapshot，`bInheritHandles=FALSE`；`STARTF_USESTDHANDLES` 配合 null stdio 令 ConPTY 配置自身 console handles，唔繼承父程序已 redirect 嘅 stdout。原生測試另建一組可繼承 pipe，確認 child／ConHost 無保留非必要 handle。依據：[Microsoft Terminal startup](https://github.com/microsoft/terminal/blob/main/src/cascadia/TerminalConnection/ConptyConnection.cpp)、[CreateProcessW](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw)、[ClosePseudoConsole](https://learn.microsoft.com/en-us/windows/console/closepseudoconsole)。
- Ptyra 自訂上限：256 args；program／cwd／argv 原始資料合計及最終 command line 各最多 32,767 UTF-16 units；environment 最多 32,767 units；初始 grid 沿用 32,768 cells，行列亦須正數並符合 COORD。拒絕 NUL、相對路徑、batch program、壞 environment keys。TASK-246 後，環境以 Windows ordinal case-insensitive 穩定排序，保留所有名稱／值、重複 keys、Unicode／空白／合法隱藏項目及 TERM／COLORTERM／TERMINFO／TERMINFO_DIRS；不自行合併或改寫，重複名稱嘅子程序查詢結果由 Windows 處理。繼承嘅 Terminal 宣告唔代表 Ptyra 已驗證該能力。
- 冇新增 worker、GUI、背景網絡、global environment 修改或 payload logging。Drop 係 spawn ownership 嘅 best-effort 清理；有界資料流、resize、exit event／drain／取消仍分別屬 TASK-230–232。Windows 11 24H2 關閉可以非同步；未驗舊版 Windows。

## Windows 系統字型 — TASK-228（2026-11-30）

- 直接使用 lockfile 已有嘅 `ttf-parser =0.25.1`（`std`、MIT OR Apache-2.0），只解析 family metadata／TTC face index；字形仍交畀既有 `ab_glyph 0.2.32`。無新增 package version，`Cargo.lock` 只增加 root dependency edge。[上游來源](https://github.com/harfbuzz/ttf-parser)。
- 重新讀取完整 [RustSec tree 05e4504](https://github.com/RustSec/advisory-db/tree/05e4504a7e156a2c313ce29dd5b4c15cd76ce1dc)（`truncated=false`）：`ttf-parser` 有 [RUSTSEC-2026-0192](https://github.com/RustSec/advisory-db/blob/05e4504a7e156a2c313ce29dd5b4c15cd76ce1dc/crates/ttf-parser/RUSTSEC-2026-0192.md) 停止維護公告，無 patched version；`windows-sys`／`windows-link` 無 entry。呢個係 TASK-126 已記錄嘅 parser 風險，今次沿用同一版本，唔宣稱消除 complexity／DoS 風險；只讀可信本機已安裝字型，bytes／face limits 唔係 parser CPU deadline。更換整個 parser／rasterizer 不屬 TASK-228。
- 既有 Windows-only `windows-sys 0.61.2` 增加 Registry／SystemInformation／Storage_FileSystem features，讀取 HKCU／HKLM Fonts registry、Windows directory 同 drive type；授權及 Microsoft 維護來源沿用 TASK-226。只用 `KEY_QUERY_VALUE`，key 由 RAII 關閉，UTF-16 buffer／長度先驗證，唔寫 registry、唔安裝字型、唔啟動 Fontconfig。
- 每個 registry key 最多 4,096 records、合計 1 MiB UTF-16 metadata；最多 64 個候選 entries、每 TTC 最多 32 faces、每 face 最多 128 個 name records（每段最多 512 bytes）。單檔 32 MiB、保留字型資料 48 MiB（包含整個 TTC 同實際 Vec capacity）；成功讀入資料累計 64 MiB，讀取失敗亦受候選數／單檔上限限制。沿用共用 glyph cache 16 MiB／4,096 entries 上限及 GL atlas。呢啲係資料上限，唔係 process RSS／driver memory 測量。
- 字型檔只接受 local fixed-drive 路徑或 system Fonts 目錄下嘅檔名；拒絕 UNC／device prefixes／drive-relative／parent traversal。Registry label 只用作排序提示，最終 family 同 collection index 依檔內 metadata；缺 requested family、全壞檔或超限時回傳固定診斷。缺 glyph 沿用共用 coverage 選擇同可見 missing-glyph 標記，唔宣稱涵蓋全部 Unicode。

## Native OpenGL renderer — TASK-224 (2026-11-30)

- The native renderer uses [glow 0.16.0](https://github.com/grovesNL/glow) (MIT / Apache-2.0 / Zlib) for platform-neutral GL entry points; Linux uses [glutin 0.32.3](https://github.com/rust-windowing/glutin/tree/v0.32.3) (Apache-2.0) and [raw-window-handle 0.6.2](https://github.com/rust-windowing/raw-window-handle) (MIT / Apache-2.0 / Zlib) for Wayland/EGL context and surface creation. These are upstream-maintained window/GL interoperability crates with pinned versions. Only the glutin Wayland/EGL features are enabled, not X11/GLX. Wayland-client uses the dynamically loaded system backend for EGL interoperability.
- New lock entries were compared with the [complete RustSec tree at 05e4504](https://github.com/RustSec/advisory-db/tree/05e4504a7e156a2c313ce29dd5b4c15cd76ce1dc). Nine advisory files matched by crate name; the pinned versions match the eight active records' patched ranges. The ninth, the old xml-rs record, was withdrawn and xml-rs is only used by the build-time GL binding generator on bundled registry data. This is a targeted advisory check, not a full Cargo/driver audit.
- Native unsafe code is limited to the Wayland/EGL adapter and GL wrapper. The adapter pins its connection and surface, owns its context on the event-loop thread, releases GL objects while current and then releases EGL state before Wayland teardown. Fixed shaders contain no PTY text. Only bounded glyph masks and draw instances cross FFI; unpack layout is set explicitly and slice lengths are validated. No production readback, extra thread, configuration write, network access or terminal/input payload logging.
- The GL atlas is one 2048 × 2048 R8 texture (4 MiB), max 4,096 entries and 4,096 batched instances; atlas reuse flushes queued draws before recycling coordinates. Font/scale changes invalidate the atlas. Window buffers retain the existing viewport limits, and driver allocation overhead is separate. A transient RGBA image texture is released after the frame and a bounded GPU-only selection snapshot is released on selection completion. GL errors stop presentation rather than falling back to CPU. CPU composition remains a reference for tests and the legacy benchmark probe.

## Settings TOML editing — 2026-11-27

`toml_edit` 0.25.18 加入 parse 同 display features。Settings Save 用佢保留非編輯欄位同 comments。沿用現有 `toml-rs` 維護嘅 TOML parser、indexmap 同 writer。授權係 MIT 或 Apache-2.0。指定版本嘅 OSV crates.io 查詢於 2026-11-27 回傳空結果。原檔同輸出沿用 64 KiB 限額，更新後再經 Ptyra loader 驗證。[Upstream](https://github.com/toml-rs/toml/tree/main/crates/toml_edit)

## Optional EGL/GLES comparison probe — TASK-197（2026-11-13）

- 只喺 `gles-probe` feature 使用 system `libEGL` / `libGLESv2`；冇新增 Cargo package，Cargo.lock 不變。
  Default build 不連結 EGL/GLES。PoC 共享 CPU glyph raster，測 texture upload + GLES3 framebuffer blit，唔係 GPU glyph renderer。
- 本機 libglvnd 1.7.0-1build1、Mesa 25.2.8-0ubuntu0.24.04.4。
  [libglvnd](https://github.com/NVIDIA/libglvnd) 採 MIT-style licenses；本機 `/usr/share/doc/libglvnd0/copyright` 有逐檔授權。
  [Mesa license](https://docs.mesa3d.org/license.html) 主要係 MIT，個別 components 有獨立授權。
  [Mesa EGL](https://docs.mesa3d.org/egl.html) 維護 EGL 1.5；[Khronos headers/specs](https://registry.khronos.org/EGL/) 係 FFI signatures 依據。
- 查閱 [USN-8427-1](https://ubuntu.com/security/notices/USN-8427-1)：Ubuntu 24.04 修正版本係 25.2.8-0ubuntu0.24.04.2。
  本機版本較新；呢次唔係完整 system advisory audit，唔代表所有 driver/kernel 漏洞已排除。冇安裝或更新 system packages。
- 新 `unsafe extern C` 只喺 `renderer_probe/gpu/native.rs`。必要性係直接使用已安裝 EGL/GLES，避免為獨立 PoC 加框架。
  Context 唔跨 thread，raw handles 私有，固定 terminated attribute arrays；partial initialization 用 Drop 清理。
  每個 pointer 只指向仍然存活嘅本地 scalar/array/slice；GL call 同步讀取 upload，readback buffer 大小先核對。
  GL errors、context/config 不可用、texture limits、incomplete framebuffer 都回傳固定 metadata error，context failure 後禁止重用。
- Frame 上限沿用 4,194,304 pixels；兩張 RGBA8 textures 最多 32 MiB，另外有一個 <=16 MiB upload/readback scratch。
  Driver metadata/allocator/temporary internal copies 不受呢個 byte 上限直接控制，實際 PSS/RSS/GPU 由 harness 記錄。
  Resize 先刪舊資源；每次 blit `glFinish`，避免 timing 漏計未完成 GPU work。
- 只讀固定 fonts/fixtures，唔處理 user PTY；冇 network、payload logs 或 user compositor 連線。
  Surfaceless 1×1 pbuffer 提供 context；framebuffer 係 offscreen，唔代表 Sway presentation 正確。

## Runtime cursor blinking — TASK-170 (2026-11-06)

- Reuses pinned core `cursor_style().blinking` for DEC12 and DECSCUSR. No new dependency, unsafe, FFI, thread, subprocess, payload log or global setting. Default/RIS/DECSCUSR0 keep the core's steady block default; DECSCUSR1/3/5 blink block/underline/beam, and 2/4/6 are steady.
- One active-view 500 ms deadline joins the existing blocking poll timeout. Hidden cursor, offscreen history cursor, unconfigured surface, stale focus target, inactive Tab and unfocused view do not arm it. Focus/Tab/position/shape/mode changes restore a visible phase; identical refreshes and unrelated/background output do not postpone it. A late wake toggles once and rearms from now, never catches up; clock overflow cancels the timer and keeps the cursor visible.
- Only a changed effective cursor appearance adds dirty work. Existing synchronized-update hold, frame callback and available SHM slot gates remain authoritative. The raster suppresses only cursor ink during the off phase, leaves terminal cells unchanged, and restores each original shape; unfocused cursor remains a steady hollow outline. Full-buffer raster/presentation remains the pre-TASK-171 policy, not a partial-damage claim.
- Fake-clock tests cover boundaries, focus epochs/Tab lifecycle, history, reset, overflow and frame/sync gates. Synthetic-font pixel tests cover restoration at scale 1/2/1. `PTYRA_TEST_CURSOR=1` uses only private Fontconfig and an owned headless Sway to exercise silent PTY blinking, modes, focus/Tab restoration and inactive-view idle checks. These checks do not replace desktop/AMD/Mesa/Fcitx5 acceptance or a performance benchmark.

## Runtime SGR styles — TASK-169 (2026-11-06)

- No new dependency, unsafe, FFI, font process or global setting. Font/outline/cache caps and the known TASK-126 font-parser advisory remain unchanged.
- Bold uses a synthetic one-logical-pixel rightward dilation; italic shears the bounded regular mask by `(baseline - row) / 5` physical pixels. Both can combine, including fallback and combining glyphs. They retain the fixed cell advance, clip ink to the owning one/two cells, and do not select designed bold/italic faces. Tiny/clipped glyphs can lose stylistic detail. One bounded cell-width row scratch buffer is used only on a styled cache miss.
- DIM halves resolved foreground RGB channels (integer floor), without bright-palette promotion. INVERSE swaps foreground/background after dimming. HIDDEN suppresses glyphs and all decorations, retaining the resolved background. These rules apply equally to named, indexed, truecolor and OSC-overridden colors.
- Supports single/double/curly/dotted/dashed underline (SGR 4 / 4:1–5), strikeout (9), explicit underline color (58), and resets (22/23/24/27/28/29/59/0). Decorations use one logical pixel thickness; underline sits at the bottom of the cell, double/curly extend two pixels above it, strikeout sits halfway down. Patterns align with viewport x; wide cells cover both columns. Explicit underline color is resolved independently; otherwise it follows the displayed foreground. At very small cell heights, underline rows may merge. Hidden suppresses colored underline too.
- Cache identity includes synthetic bold/italic and cell span. The raster owns one immutable fallback set and font size; scalar coverage determines its face, and size/scale changes clear all masks. Color/dim/inverse/decorations are applied during composition and do not duplicate glyph masks. No output-triggered font reload is introduced.
- Pinned VTE interprets SGR 21 as cancel-bold, not double underline; use 4:2 for double underline. Unsupported: blinking text (SGR 5/6), overline/framed/encircled, alternate font selection, designed style faces, shaping/ligatures/emoji sequences. The conservative standalone terminfo is unchanged, so it adds no unsupported capability claims; fuller packaged capability checks remain TASK-193.
- `runtime_sgr_styles_match_terminal_cells` uses original synthetic fonts for deterministic styled/unstyled pixels, resets, fallback, combining, cache-disabled rendering and scale 1/2/1. `PTYRA_TEST_STYLES=1` in `tests/native_runtime.py` verifies the corresponding real headless compositor pixels with private Fontconfig. This is not desktop/AMD/Fcitx5 acceptance.

## Runtime font fallback — TASK-168 (2026-11-06)

- No new runtime dependency, unsafe or FFI. Reuses Fontconfig `fc-match -s` and existing `ab_glyph`/parser versions. The TASK-126 parser maintenance/complexity advisory remains unresolved; these limits are not a parser CPU deadline. Use trusted local fonts only.
- Replaces the old single-character CJK query: one startup lookup, at most 128 KiB captured stdout, 64 candidate records, 16 usable faces, 32 MiB per font file and 48 MiB total retained font-file bytes. Invalid/unreadable/oversized candidates are skipped; no usable font is an explicit startup error. Path/index pairs are deduplicated, including distinct TTC indices. File-byte caps exclude allocator/parser metadata; Fontconfig subprocess runtime has no deadline. No per-PTY-character subprocess, network access or global Fontconfig changes.
- Each cache miss checks actual cmap plus outline coverage in candidate order. Unsupported bitmap/color-only faces cannot hide a later usable outline. If no drawable visible glyph exists, a bounded box is drawn even when .notdef is empty. Blank whitespace and mapped zero-width format glyphs remain blank. Primary metrics determine grid/baseline; fallback scalars are clipped to one/two cells, combining ink is horizontally centered over its owner. This is not complex shaping, ligature, emoji sequence or OpenType mark-anchor support.
- Fonts and glyph cache are shared by the window. The cache belongs to one immutable font set; scalar and cell span identify the selected mask, and scale changes clear masks. No font changes are accepted from PTY output.
- Original synthetic `fallback-*.ttf` fixtures and their generator/provenance exercise actual cmap/outline selection, distinct face metrics, wide/combining pixels, unsupported-face fallthrough and missing glyphs. The private Fontconfig/headless Sway test checks compositor pixels at scale 1/2/1. It does not replace AMD/Mesa/Sway 1.10.1 desktop acceptance. fontTools is only an optional fixture-regeneration tool, not a Cargo/runtime/test dependency.

## Runtime tab labels — TASK-137 / final regression (2026-11-06)

- `unicode-width =0.2.3` is now a direct dependency for bounded CJK/combining tab-label layout, shared with the uncommitted IME implementation. It is the already-locked terminal-core version; no new package/version is introduced. Default features remain off, license MIT OR Apache-2.0, source https://github.com/unicode-rs/unicode-width.
- Maintenance/advisory review reuses the 2026-11-05 review below; no new complete cargo-audit run is claimed. The standalone committed tree includes the direct Cargo edge and dependency invariant, without enabling the IME-specific unstable Wayland feature.

## Runtime IME — TASK-129 (2026-11-05)

- 2026-11-13 workspace validation：既有 install adapter 已用 `nix/user` 嘅 `geteuid()` 核對 parent directory owner。同步 dependency allowlist；本機已鎖定嘅 nix 0.31.3 manifest 顯示 `user = ["feature"]`，冇額外 package、network feature 或版本變更。沿用既有 MIT／source review；本次冇重跑 advisory audit。呢項只修復共用檢查，唔代表 TASK-191 驗收完成。

- 既有 `wayland-protocols =0.32.13` 開啟 `unstable` feature，使用 `wp::text_input::zv3` client bindings；只綁 version 1。沿用 TASK-125 嘅 MIT license/source review，冇新增 package/version、FFI 或 app unsafe。
- 既有 `unicode-width =0.2.3` 改為 direct dependency，default features 關閉；與 terminal core 使用同一個版本。用途係 preedit CJK/combining cell width，避免自行維護 Unicode table。License：MIT OR Apache-2.0；[upstream](https://github.com/unicode-rs/unicode-width)。Cargo.lock 只增加 Ptyra 嘅 direct edge。
- 維護檢查：上游 repo 未標示 archived，仍有公開 issues/PR。RustSec package-name 網頁檢索未有命中；今次冇重跑完整 cargo-audit，唔將搜尋結果當作無漏洞保證。
- Payload 沿用每段 4096-byte 上限、UTF-8 byte boundary validation、focus epoch 同 PTY queue ownership。唔提供 surrounding text，唔將 delete_surrounding_text 轉成 Backspace，唔將 preedit 當 terminal escape sequences。
- Renderer 重用現有 bounded glyph cache；preedit 冇獨立 font cache。Core grid 同 preedit buffer 分開；普通 wl_keyboard events 沿用既有 encoder，唔根據 IME enabled/preedit 猜測 key consumption。
- Native test 只啟動自己嘅 Sway、private D-Bus 同 Fcitx5。臨時 D-Bus 冇 service directories，Fcitx 只啟用測試必需 addons；唔啟用 cloudpinyin。測試用 Wayland trace 只記錄自己產生嘅固定輸入，唔會開使用者 Shell startup files。

## Runtime keyboard — TASK-128 (2026-11-05)

- 冇新增 dependency、app unsafe 或 FFI。Wayland seat/keyboard adapter 讀取有界 keymap FD，重用 kbvm、focus epoch、KeyEncoder 同 RepeatScheduler；只接受 compositor-forwarded keyboard events，未開 text-input-v3。
- Legacy keyboard flags 固定為零；冇完整 Kitty capability 宣告。Key release/focus leave/keymap replacement 取消 repeat；poll timeout 只喺持有 repeat key 時設定，PTY write queue 只喺有 pending bytes 時監聽 writable readiness。
- `tests/native_runtime.py` 用 Python standard library 建立獨立 headless Sway，同 virtual-keyboard-v1 送固定測試按鍵。測試唔連接現有 user compositor；xkbcomp 只讀取系統 XKB definitions，寫入自己嘅 temporary directory。
- 原生測試核對 Enter、Backspace、arrows、Ctrl+C、repeat/focus、Shell 指令 side effect、compositor framebuffer 顏色同 exit。Unit regression 亦涵蓋未 focus、Shift、Ctrl、application cursor mode。未宣稱 IME、Clipboard 或完整 keyboard layout/Compose 驗收。

## Runtime PTY polling — TASK-127 (2026-11-05)

- 重用 `nix =0.31.3`，新增 poll feature；冇新 package 或 app unsafe。Wayland FD 同 PTY master 喺同一個阻塞 poll 等待，處理 EINTR、Wayland write backpressure；每輪最多四個 16 KiB output chunks。
- Shell 用既有 PtySession spawn/drop，argv 唔經字串 Shell evaluation。`SHELL` 必須符合既有 absolute-path validation；冇設定時用 `/bin/sh`。沿用 `TERM=dumb`，未宣稱完整 terminal capabilities。
- Resize 重用 Terminal allocation caps，再同步 PTY ioctl。Headless Sway + 真 `/bin/sh` 已驗證 output、中文、40×113 → 34×91 resize、close exit 0 同 child reaped。未做長時間 soak 或完整 TUI acceptance。

## Software text raster — TASK-126 (2026-11-05)

- `ab_glyph =0.2.32`（std only，Apache-2.0）提供 software glyph coverage；ab_glyph_rasterizer 0.1.10、owned_ttf_parser 0.25.1（Apache-2.0）、ttf-parser 0.25.1（MIT OR Apache-2.0）。Source/maintenance：https://github.com/alexheretic/ab-glyph 。
- 核對 TASK-125 同一完整 RustSec snapshot。`ttf-parser` 有 **RUSTSEC-2026-0192 unmaintained** 通知，冇 patched version；上游 issue 217 亦提及未公開細節嘅 complexity/DoS 報告。唔聲稱冇漏洞。呢個係已知維護風險，後續應換成維護中嘅 parser。
- 只讀本機 Fontconfig 選出嘅字型，唔接受 PTY 傳入字型/path；每個檔案 <=32 MiB、最多兩個 faces，glyph raster bounds <=1024²，cache 重用現有 byte/entry caps。檔案及像素上限唔係 parser CPU 時限。只應使用可信本機字型。
- Native dependency：Fontconfig `fc-match` executable；以 argv 執行，冇 Shell evaluation，唔改 Fontconfig 設定。Primary 來自 config；CJK fallback 用 charset query；缺字仍可能顯示 missing-glyph。
- `tests/fixtures/demo.ttf` 係 ttf-parser 0.25.1 嘅 400-byte test font；附上原 MIT notice `demo-LICENSE-MIT`。Unit test 唔依賴主機字型。
- 隔離 Sway screenshot 已目視核對 ASCII、綠色文字、繁體中文及 cursor。暫時 steady outline cursor、單一 regular face；完整 shaping、bold/italic faces、HiDPI raster calibration 未驗收。

## Native Wayland — TASK-125 (2026-11-05)

- `wayland-client =0.31.15` 同 `wayland-protocols =0.32.13`（只開 client feature），MIT，提供真 compositor connection、dispatch 同 xdg-shell。
- 維護狀態：Smithay/wayland-rs 仍有維護及 releases；核對上游 source/examples 同 https://github.com/Smithay/wayland-rs 。使用 Rust backend，冇加入 GTK/Qt、額外 event-loop thread 或 app unsafe。
- 新 transitive packages：wayland-backend 0.3.17、wayland-scanner 0.31.11、wayland-sys 0.31.11、quick-xml 0.41.0（MIT）；cc 1.11.0、find-msvc-tools 0.1.15、shlex 2.0.1（MIT OR Apache-2.0）；downcast-rs 1.2.1（MIT/Apache-2.0）。Cargo.lock 已提交。
- 讀取完整 RustSec tree `26fd2d43f7280a1fb925a3743ec463017afe7119`，核對以上新增 package names：quick-xml RUSTSEC-2026-0194/0195 已由 0.41.0 修正；shlex RUSTSEC-2024-0006 已由 >=1.3.0 修正；其餘未找到記錄。未執行 cargo-audit，唔代表完整供應鏈審計。
- 每個 frame 最多 4 Mi pixels；兩個 SHM slots 加一個 staging buffer，最多 48 MiB pixel storage。只喺 compositor release 後重用 slot；configure/ack 後先 attach，frame callback 限制提交頻率，idle blocking dispatch。
- Native checks：獨立 `/tmp` headless Sway 映射 800×600 xdg-toplevel、grim screenshot、close exit 0；500ms idle CPU 增量 <=1 tick。呢個係 smoke check，唔係產品 performance benchmark。

## PNG decoder — TASK-117 (2026-11-05)

`png = 0.18.1` supplies PNG decoding without an image framework or native codec.
The [maintained upstream](https://github.com/image-rs/image-png) and cached manifests were checked.
New locked packages and licenses:

| Package | Version | License |
|---|---|---|
| png | 0.18.1 | MIT OR Apache-2.0 |
| crc32fast | 1.5.4 | MIT OR Apache-2.0 |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 |
| flate2 | 1.1.10 | MIT OR Apache-2.0 |
| miniz_oxide | 0.8.9, 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| simd-adler32 | 0.3.10 | MIT |
| zlib-rs | 0.6.8 | Zlib |

The complete official RustSec tree `26fd2d43f7280a1fb925a3743ec463017afe7119` was checked for these package names.
Only zlib-rs had a matching advisory: [RUSTSEC-2024-0401](https://rustsec.org/advisories/RUSTSEC-2024-0401.html), fixed in 0.4.0.
The locked 0.6.8 is outside its affected range. This is a manual review, not a cargo-audit run.
Upstream [issue 721](https://github.com/image-rs/image-png/issues/721) documents an unreleased PLTE panic fix.
Ptyra rejects zero, oversized and non-multiple-of-three palettes before entering the decoder; a malformed fixture guards this boundary.
Chunk bounds, dimensions, pixels, compressed input, output and decoder allocations are bounded before decoding.
Animation is rejected; text and ICC metadata are ignored. The added code has no unsafe or FFI.
Dependencies contain their own implementation internals; this is not a complete source audit or a no-vulnerability guarantee.

## Direct graphics chunks — TASK-116 (2026-11-05)

The already reviewed and locked `base64 0.22.1` becomes direct with only `alloc` enabled.
No package/version is added. Its license remains MIT OR Apache-2.0.
The assembler accepts only direct transport, caps each encoded chunk at 4096 bytes,
and caps a transmission at 16 MiB decoded and 8192 chunks. Errors discard the incomplete transmission.

## Kitty keyboard primitives — TASK-108 (2026-11-05)

Flags reuse the pinned VTE `KeyboardModes` definition; no dependency changes.
Protocol reference: [Kitty keyboard specification](https://sw.kovidgoyal.net/kitty/keyboard-protocol/).
Defining flags does not advertise encoder or runtime support.
The pinned alacritty_terminal keyboard-stack overflow branch removes from `title_stack`, risking panic or unbounded growth.
Its built-in Kitty handling therefore remains disabled; Ptyra must own the bounded keyboard state before enabling capabilities.

TASK-109–112 use a secondary VTE observer behind the existing OSC/feed limits.
It handles keyboard queries and mode operations, with at most 32 queued replies and 32 stack entries.
Reply overflow stops that terminal stream; no untrusted text is executed or logged.
The encoder covers Unicode text, common functional keys and disambiguated modified keys, including repeat/release reporting.
Alternate-key, all-key and associated-text enhancements, multi-symbol XKB keys and unlisted functional keys return Unsupported.
Runtime query capabilities remain zero until screen-scoped stacks and input ownership integration are complete.
No full Kitty compatibility, native GUI input acceptance or protocol probe result is claimed.

## Network capability invariant — TASK-107 (2026-11-05)

The application exposes only Wayland, PTY, IME and Clipboard event sources.
No telemetry, analytics, update endpoint or network client is configured.
The invariant test exhaustively matches effects and checks reviewed runtime dependencies, versions and features.
Dependency or effect additions require updating that review guard; unknown telemetry config keys are rejected.
This is an architecture regression guard, not a syscall sandbox or a proof about dependency internals.
Shell children and explicitly requested external URL openers remain outside this guarantee.

## Sensitive logs — TASK-101 (2026-11-05)

`log = 0.4.34` was already locked and reviewed under TASK-026 (MIT OR Apache-2.0).
It is now a direct dependency to enforce `max_level_off` and `release_max_level_off` across the dependency graph.
No package or version is added. The cached manifest and macro implementation were checked.
Both build profiles compile out all `log` levels, including dependency statements that may contain sensitive payloads.
Runtime logger settings cannot enable them. No logger or payload-formatting API is introduced.
Safe diagnostics still use existing `AppError` metadata and config diagnostics on stderr.
The regression test checks the static level and metadata-only keyboard, clipboard and PTY errors.
Any future diagnostic output must keep raw payloads out of formatting and error sources.

## TOML parser — TASK-094 (2026-11-05)

`toml = 1.1.6+spec-1.1.0` parses config syntax instead of implementing a partial TOML parser.
Only `std`, `parse`, and `serde` are enabled; no serialization/display feature or unbounded parser mode.
Config input is capped at 64 KiB. Parser errors are reduced to static reason/field and byte offset.
Raw values and parser diagnostic excerpts are not logged.

The [upstream release](https://github.com/toml-rs/toml/releases/tag/toml-v1.1.6) was tagged on 2026-09-10;
the upstream repository is active, not archived. This pinned version was already cached locally.
Cargo.lock adds these packages; manifest licenses were checked:

| Package | Version | License |
|---|---|---|
| toml | 1.1.6+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_parser | 1.1.5+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_datetime | 1.1.2+spec-1.1.0 | MIT OR Apache-2.0 |
| serde_spanned | 1.1.2 | MIT OR Apache-2.0 |
| toml_writer (lockfile only) | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |
| winnow | 1.0.4 | MIT |

The complete official [RustSec tree at 26fd2d4](https://github.com/RustSec/advisory-db/tree/26fd2d43f7280a1fb925a3743ec463017afe7119)
was checked for all six added package names. No matching advisory records were found.
This is a manual advisory check, not a cargo-audit run or a guarantee of vulnerability-free code.


`kbvm = 0.2.0`, with default features disabled, implements XKB parsing and client-side keysym lookup. A real parser is needed for compositor-supplied layouts; a hard-coded US key table cannot meet TASK-012. No GUI framework, X11 connection, Compose engine, or logging feature is enabled. `pkg-config` is a build helper; no new system package is installed.

## Maintenance and licensing

The [upstream repository](https://github.com/mahkoh/kbvm) was not archived when checked. The registry reports 0.2.0 released on 2026-09-24, and the repository last pushed on that date. The pinned crate checksum was verified against registry metadata. It requires Rust 1.95; this change was tested with Rust 1.97.1. Upstream documents [compatibility differences](https://github.com/mahkoh/kbvm/blob/master/docs/compatibility.md); this adapter uses client lookup, not the compositor state machine.

Cargo.lock records the following dependencies, including build/proc-macro and lockfile-only entries. Licenses come from their package manifests. The direct dependency's maintenance status was checked; this is not a source/security audit of every transitive dependency.

| Package | Locked version | Declared license |
|---|---|---|
| arrayvec | 0.7.8 | MIT OR Apache-2.0 |
| bstr | 1.13.1 | MIT OR Apache-2.0 |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| debug-fn | 1.0.0 | MIT OR Apache-2.0 |
| equivalent | 1.0.3 | Apache-2.0 OR MIT |
| foldhash | 0.2.0 | Zlib |
| hashbrown | 0.17.1 | MIT OR Apache-2.0 |
| indexmap | 2.14.2 | Apache-2.0 OR MIT |
| isnt | 0.2.0 | MIT OR Apache-2.0 |
| kbvm | 0.2.0 | MIT OR Apache-2.0 |
| kbvm-proc | 0.3.0 | MIT OR Apache-2.0 |
| linearize | 0.1.8 | MIT OR Apache-2.0 |
| linearize-derive | 0.2.2 | MIT OR Apache-2.0 |
| memchr | 2.8.3 | Unlicense OR MIT |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| secure-execution | 0.1.0 | MIT OR Apache-2.0 |
| serde_core | 1.0.229 | MIT OR Apache-2.0 |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 |
| smallvec | 1.16.4 | MIT OR Apache-2.0 |
| syn | 3.0.9 | MIT OR Apache-2.0 |
| thiserror | 2.0.21 | MIT OR Apache-2.0 |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-width | 0.2.3 | MIT OR Apache-2.0 |
| version_check | 0.9.5 | MIT/Apache-2.0 |

## Advisory check

The complete, non-truncated official [RustSec tree at 40f5be6](https://github.com/RustSec/advisory-db/tree/40f5be6fb12ed93fc591bf4ab23b7d793b3f2239) was matched against every locked package name. Six records matched:

- hashbrown: RUSTSEC-2024-0402 is patched in >=0.15.1; the lockfile uses 0.17.1.
- smallvec: RUSTSEC-2018-0003, 2018-0018, 2019-0009, 2019-0012, and 2021-0003 are patched by the selected 1.16.4. The newest of these requires >=1.6.1 on the 1.x line.

No matching affected version was found. This was a manual registry/advisory review, **not a cargo-audit run**, and is not a guarantee that the dependencies have no vulnerabilities.

## Input and privacy boundaries

The adapter accepts self-contained text-v1 keymap bytes, with one optional trailing NUL. It rejects input above 256 KiB and embedded NULs. Context environment/default includes are disabled; include count/depth are zero, so the parser does not load files named by the payload. Warnings/errors fail closed and are converted to payload-free AppError metadata. Keymap and translated-key payloads have no Debug implementation.

KBVM's parser has an expression nesting limit; Ptyra additionally caps operator count per statement at 128 before parsing to bound left-associative AST depth. Its preflight follows KBVM 0.2.0's quoted string, key-name, `#`, and `//` comment boundaries. KBVM's work budget is 100,000 abstract steps (not a measured time limit). The parsed map is capped at 4,096 keys, 256 levels per group and 16 symbols per level before constructing the lookup table. KBVM stores large sparse key codes in maps; large level indexes are mappings rather than allocations sized by the index. Custom layouts beyond these limits are explicitly rejected.

No application unsafe or FFI was added. An isolated temporary compatibility check used the installed libxkbcommon 1.6.0 to generate a normal US/Greek serialized keymap from `/usr/share/X11/xkb`; ctypes signatures and object ownership were explicit, allocations freed in reverse order, and the helper had 256 MiB/10 CPU-second process limits. It did not connect to a display or modify configuration. The fixture was 70,067 bytes and the new adapter translated both layouts correctly. This is **offline library compatibility**, not Wayland/PTY/Fcitx5 integration acceptance.

The Wayland adapter still needs to bound/read the keymap FD, validate the protocol format, update modifier masks from compositor events, and replace the keymap atomically. Terminal byte encoding, Compose, IME ownership, and repeat timing are later tasks. Full Sway/Fcitx5/PTY checks remain NOT RUN.

# Dependency and unsafe-boundary review — TASK-021 (2026-10-29)

The Linux-only PTY spawn adapter pins `nix = 0.31.3`, with default features disabled and `fs`, `process`, `signal`, and `term` enabled. It uses Linux PTYs and libc; it does not add a GUI runtime or install a system package. The existing `std::process::Command` helpers remain responsible for literal argv and the conservative terminal environment.

## Backend choice and maintenance

[`portable-pty` 0.9.0](https://docs.rs/portable-pty/0.9.0/portable_pty/) (MIT, released 2025-02-11) was evaluated, including its Unix spawn and CommandBuilder source. Its builder resolves HOME/SHELL and silently substitutes HOME when an explicit cwd is not a directory. Its post-fork descriptor cleanup also enumerates descriptors with Rust library operations. That API does not preserve this task's strict explicit-cwd/error semantics without extra adaptation. It was not added to Cargo.lock.

[`nix` 0.31.3](https://docs.rs/nix/0.31.3/nix/pty/) provides the narrower PTY/FD/signal primitives needed with the existing Command. The [registry version record](https://crates.io/api/v1/crates/nix/0.31.3) reports release on 2026-05-11, MIT license, Rust 1.69 minimum, and not yanked. The [upstream repository](https://github.com/nix-rust/nix) was not archived and last pushed on 2026-10-18 when checked. Ptyra still requires Rust 1.95 through KBVM and was tested using Rust 1.97.1.

The following packages are newly locked; existing locked versions are unchanged. Their downloaded crate archives, lockfile checksums and official registry checksums match. `cfg-if 1.0.5` is reused from the prior dependency set.

| Package | Locked version | Declared license |
|---|---|---|
| nix | 0.31.3 | MIT |
| libc | 0.2.191 | MIT OR Apache-2.0 |
| bitflags | 2.13.2 | MIT OR Apache-2.0 |
| cfg_aliases | 0.2.2 | MIT |

The official, non-truncated RustSec tree was fetched again at [40f5be6](https://github.com/RustSec/advisory-db/tree/40f5be6fb12ed93fc591bf4ab23b7d793b3f2239). Matching the new package names and reused cfg-if found one advisory: [RUSTSEC-2021-0119](https://rustsec.org/advisories/RUSTSEC-2021-0119.html), a `getgrouplist` issue patched in nix >=0.23.0. The chosen 0.31.3 is outside the affected range, and the adapter does not use that API. No other matching advisory was present for these packages. This is a manual registry/advisory check, not cargo-audit or a full source audit; absence of a matching advisory does not guarantee safety.

## Native ownership and unsafe boundaries

- Master and slave are opened with atomic `O_CLOEXEC`. Slave duplicates use Rust's CLOEXEC duplication. Parent slave handles close on both success and failure. Only the master is nonblocking; the child's stdio stays blocking.
- `TIOCSWINSZ` receives a live owned slave FD and a pointer to a fully initialized, stack-owned `winsize` for the duration of that ioctl. It sets initial dimensions only, not TASK-024 runtime resize behavior.
- Rust's unsafe `CommandExt::pre_exec` runs after std has installed the slave on FD 0/1/2. The callback uses only setsid, the Linux TIOCSCTTY ioctl, sigaction and sigprocmask, with stack data prepared before fork. There is no allocation, logging, formatting, lock acquisition or directory enumeration after fork. TIOCSCTTY's force argument is zero; the new session does not steal another session's controlling terminal.
- Signal defaults are restored for HUP/INT/QUIT/TERM/PIPE/CHLD/TSTP/TTIN/TTOU, and the child signal mask is cleared. These changes affect only the new child. Existing unrelated inheritable FDs are the caller's responsibility; this adapter guarantees CLOEXEC for the descriptors it creates.
- A successful child is immediately wrapped in an owning guard. Failed exec/setup is reaped by std::Command. Explicit `terminate` closes the master and kills/reaps only the owned direct child; Drop is a best-effort fallback with no payload logging. The guard uses Child's reaped-status cache, avoiding signals to an already-reaped/reused PID. A kernel teardown wait may block; no reaper/event-loop thread is introduced. Detached descendants are not recursively killed, and this is not a shell sandbox.

## Input and test boundaries

Spawn requires an absolute executable path and absolute cwd. No PATH search, HOME fallback, shell-command concatenation or global environment mutation is added. Arguments retain the TASK-019 limits (256 arguments, 64 KiB including NUL separators); cwd is capped at 4,096 bytes and rejects NUL. Rows/columns are nonzero u16 values. `TERM=dumb` and removal of `COLORTERM` preserve TASK-020 until real terminal features exist. Other environment variables are inherited normally.

Typed spawn errors retain only TabId, the validation/open/spawn stage, and AppError metadata. Requests and sessions deliberately have no payload-bearing Debug implementation. Unit tests inject open/spawn failures and track independent resource ownership. Linux integration fixtures use fixed `/bin/sh -c` scripts with separate literal arguments, `/usr/bin/stty`, a five-second parent deadline, a 16 KiB output cap, and owned-child cleanup. They check stdio/control-terminal setup, size, argv bytes, environment, cwd failure, CLOEXEC, nonblocking master, repeated failure FD accounting, child reaping and session isolation. The test-only read loop does not implement TASK-022's production output stream.

Real Sway, Wayland, Fcitx5, application event-loop integration and interactive terminal acceptance remain NOT RUN. There is still no usable GUI terminal.

# Runtime PTY resize safety review — TASK-024 (2026-10-29)

No dependencies or lockfile entries change. The existing TIOCSWINSZ operation is
shared by initial slave sizing and runtime master sizing in `set_pty_size`.
Its unsafe call receives a BorrowedFd from the adapter's live OwnedFd/File and
a fully initialized stack `libc::winsize`. Row/column values are nonzero u16;
pixel fields remain zero. The ioctl reads the structure during the call and does
not retain its pointer or acquire FD ownership. No arbitrary integer FD, global
terminal, or user-selected external process is targeted.

Runtime resize makes at most one syscall per changed valid request. Invalid and
unchanged sizes do not call the adapter; an explicitly terminated session reports
NotConnected before duplicate-size handling. The cache starts from the successful
spawn size and updates only after successful ioctl. Errors, including EINTR,
return metadata and preserve the prior cache so the caller may retry later.
The cache is the last size applied by Ptyra, not a live query of changes made by
a child or direct FD user.

Linux sends SIGWINCH to the affected PTY's foreground process group when its size
changes ([Linux man-pages](https://man7.org/linux/man-pages/man2/TIOCSWINSZ.2const.html)).
The adapter does not separately signal a PID/process group. The fixed integration
fixture installs a WINCH trap before sending its readiness byte; the trap invokes
`stty size` and exits. Two owned sessions verify changed dimensions and signal
isolation with deadlines, bounded output, FD accounting and normal child reaping.
This is Linux PTY verification, not GUI resize, Wayland or Fcitx5 acceptance.


# Dependency review — TASK-026 (2026-10-29)

新增 `alacritty_terminal = 0.26.0`，停用預設 serde feature。用途係重用
`Term` grid 同 re-export 嘅 `vte::ansi::Processor`，唔自行重寫 ANSI parser。
Ptyra 只呼叫 core API，唔建立 upstream PTY、event loop 或 thread。
冇新增 GTK、Qt、X11 或其他 GUI runtime；upstream 嘅 Linux/native dependencies
仍會納入 build，唔代表零 native dependencies。

## 版本、維護同授權

官方 Cargo registry index 記錄 `alacritty_terminal 0.26.0` 於
2026-04-06 發佈，最低 Rust 1.85，Apache-2.0；`vte 0.15.0` 於
2025-02-02 發佈，最低 Rust 1.62.1，Apache-2.0 OR MIT。兩者均未 yanked。
專案既有 KBVM 要求 Rust 1.95；本次使用 Rust 1.97.1。

[Alacritty upstream](https://github.com/alacritty/alacritty) 未 archived，
查核時最後 push 為 2026-10-26；[VTE upstream](https://github.com/alacritty/vte)
未 archived，最後 push 為 2026-10-25。呢啲係維護活動證據，唔係安全保證。
API 同 feature 依據 [0.26.0 manifest](https://docs.rs/crate/alacritty_terminal/0.26.0/source/Cargo.toml)
及已下載、核對 checksum 嘅 source。

Cargo.lock 新增 42 個 entries，包括非 Linux target 同 lockfile-only entries。
所有新 entries 嘅 archive SHA-256、registry index checksum 同 lockfile checksum
一致，亦未 yanked。原有 package 版本同 checksum 全部保留。
以下 license 來自各 package manifest；並非對所有 transitive source 嘅完整審計。

| Package | Version | License |
|---|---|---|
| aho-corasick | 1.1.5 | Unlicense OR MIT |
| alacritty_terminal | 0.26.0 | Apache-2.0 |
| atomic-waker | 1.1.2 | Apache-2.0 OR MIT |
| base64 | 0.22.1 | MIT OR Apache-2.0 |
| concurrent-queue | 2.5.0 | Apache-2.0 OR MIT |
| crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 |
| cursor-icon | 1.2.0 | MIT OR Apache-2.0 OR Zlib |
| errno | 0.3.14 | MIT OR Apache-2.0 |
| fastrand | 2.5.0 | Apache-2.0 OR MIT |
| futures-io | 0.3.34 | MIT OR Apache-2.0 |
| hermit-abi | 0.5.3 | MIT OR Apache-2.0 |
| home | 0.5.12 | MIT OR Apache-2.0 |
| linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| lock_api | 0.4.14 | MIT OR Apache-2.0 |
| log | 0.4.34 | MIT OR Apache-2.0 |
| miow | 0.6.1 | MIT OR Apache-2.0 |
| parking_lot | 0.12.5 | MIT OR Apache-2.0 |
| parking_lot_core | 0.9.12 | MIT OR Apache-2.0 |
| pin-project-lite | 0.2.17 | Apache-2.0 OR MIT |
| piper | 0.2.5 | MIT OR Apache-2.0 |
| polling | 3.11.0 | Apache-2.0 OR MIT |
| redox_syscall | 0.5.18 | MIT |
| regex-automata | 0.4.18 | MIT OR Apache-2.0 |
| regex-syntax | 0.8.11 | MIT OR Apache-2.0 |
| rustix | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| rustix-openpty | 0.2.0 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 |
| signal-hook | 0.4.5 | MIT OR Apache-2.0 |
| signal-hook-registry | 1.4.8 | MIT OR Apache-2.0 |
| vte | 0.15.0 | Apache-2.0 OR MIT |
| windows-link | 0.2.1 | MIT OR Apache-2.0 |
| windows-sys | 0.59.0 | MIT OR Apache-2.0 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 |
| windows_aarch64_gnullvm | 0.52.6 | MIT OR Apache-2.0 |
| windows_aarch64_msvc | 0.52.6 | MIT OR Apache-2.0 |
| windows_i686_gnu | 0.52.6 | MIT OR Apache-2.0 |
| windows_i686_gnullvm | 0.52.6 | MIT OR Apache-2.0 |
| windows_i686_msvc | 0.52.6 | MIT OR Apache-2.0 |
| windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 |
| windows_x86_64_gnullvm | 0.52.6 | MIT OR Apache-2.0 |
| windows_x86_64_msvc | 0.52.6 | MIT OR Apache-2.0 |

## Advisory 查核

重新取得完整、未截斷嘅官方 [RustSec tree 40f5be6](https://github.com/RustSec/advisory-db/tree/40f5be6fb12ed93fc591bf4ab23b7d793b3f2239)，
比對全部 locked package names。新增套件匹配到以下 records：

| Package | Advisory | Patched | Locked |
|---|---|---|---|
| base64 | [RUSTSEC-2017-0004](https://rustsec.org/advisories/RUSTSEC-2017-0004.html) | >=0.5.2 | 0.22.1 |
| crossbeam-utils | [RUSTSEC-2022-0041](https://rustsec.org/advisories/RUSTSEC-2022-0041.html) | >=0.8.7 | 0.8.23 |
| lock_api | [RUSTSEC-2020-0070](https://rustsec.org/advisories/RUSTSEC-2020-0070.html) | >=0.4.2 | 0.4.14 |
| miow | [RUSTSEC-2020-0080](https://rustsec.org/advisories/RUSTSEC-2020-0080.html) | ^0.2.2 或 >=0.3.6 | 0.6.1 |

其餘 matches 係前述已審核、版本未變嘅 hashbrown、nix 同 smallvec。
冇匹配 alacritty_terminal 或 vte 嘅 advisory。呢次手動查核未發現受影響版本；
冇執行 cargo-audit，亦唔保證冇未知漏洞。

## Untrusted input 同資源邊界

Source review 發現 VTE `std` feature 會用可增長 Vec 保存未終止 OSC；
`Term::input` 亦會將 zero-width characters 加入 cell Vec。使用者另行明確批准
T026 加入最小防護，並維持 T099 未完成。

- 每次 feed 最多 16 KiB。錯 TabId／超大 call 會在修改 parser 前拒絕。
- 每個 screen 最多 32,768 cells，至少一 row、兩 columns。
  T026 完成時 history 設為 0；T029 嘅 bounded policy 見下文。
- OSC 最多 4,096 bytes，跨 calls 累積。計入 separators 同被 core 忽略嘅 controls，
  以保守方式限制長度。Guard 只追蹤 ESC／OSC 邊界；真正 ANSI 解讀由 VTE 負責。
  BEL、CAN、SUB 或 ESC 結束當前 OSC，匹配 pinned VTE source。
- 每個 cell 最多保留 64 個 zero-width characters。逐 parser step 檢查 core
  目前可能附加 combining marks 嘅 cell，涵蓋 wide spacer 同 pending wrap。
  VTE REP 一次最多輸入 65,535 個字元，因此偵測前可短暫多出至多呢個數量嘅
  marks；唔會累積至下一個 step。呢個 cap 係保留狀態上限，唔係零暫存 allocation。
- OSC／combining 超額會釋放該 adapter 嘅 core，回傳 InvalidData；後續 feed
  回傳 NotConnected。唔會靜默截斷後繼續解析，唔會將 bytes 轉送其他 Tab。
  同一 call 嘅 prefix 可能已解析；caller 必須停止使用該 stream，唔可以重試。
  呢個 library API 本身唔關閉 PTY、唔殺 child。
- Core 內建 title stack 上限為 4,096 entries。每個 title／hyperlink 嘅來源
  已受 OSC cap 限制；兩個 grids 同 cell metadata 亦受以上固定尺寸限制。
- OSC 52 明確設 Disabled，Kitty keyboard 明確設 false。`VoidListener`
  丟棄 Clipboard、title、query response 等外部 events；呢次唔提供 PTY reply 接線。
- Sync update sequences 即時套用，唔建立 wall-clock timeout 或等待 buffer。
  VTE 仍預先配置約 2 MiB sync buffer；未宣稱支援 synchronized rendering。
- 新 adapter 冇 unsafe、FFI、thread、network、payload log 或系統設定改動。
  Upstream 仍有 native／unsafe code，同可能包含 payload 嘅 debug/trace statements。
  TASK-101 已透過 compile-time level 關閉呢啲 dependency logs；安全 metadata diagnostics 仍然保留。

Limits 係本次固定 guardrails，唔係已完成 config、performance budget 或 fuzz task。
Feed byte cap 唔係 CPU deadline：ANSI REP 等 sequence 會放大 parser 工作量。
未做 performance benchmark、完整 source audit 或 fuzz campaign。

## Scrollback allocation review — TASK-029 (2026-10-29)

重用現有 `alacritty_terminal 0.26.0`，冇新增 dependency 或 app unsafe。
`Config::scrolling_history` 設定 main grid 嘅 history 上限；alternate grid 維持零 history。
每個 `Terminal` 擁有獨立 core，唔另存文字或建立第二份 history buffer。

核對 pinned source 嘅 `grid::Storage::initialize`：history 按需配置，增長批次至少
1,000 rows，故 allocation 可以多過可讀嘅 history 行數。固定設定下（包括 reset），
spare rows 最多 1,000；本次將呢個上限計入預算。升級 core 時需要重新核對此常數。
無 history 時唔會進入呢條增長路徑。

Constructor 先驗證非零 rows、至少兩 columns、每 screen 最多 32,768 cells，
同 0–10,000 history lines，再檢查以下 cell slots 合計唔超過 2,000,000：

`2 × rows × columns + (history_lines + spare_rows) × columns`

兩個 screens 都計入；history 非零時 `spare_rows = 1,000`，否則為零。
行數限制在加法／乘法前檢查，`usize::MAX` 等設定直接回傳 InvalidInput。
已驗證嘅 rows／columns／history 範圍令計算在 32-bit 同 64-bit usize 都唔會 overflow。
超額設定唔會靜默縮減，亦唔會先配置 core 再報錯。

Core ring buffer 負責淘汰最舊可讀行，並重用已配置空間。Cached rows 可以暫時保留
已淘汰行嘅 metadata，仍然包含喺上述 spare-row 預算內；唔承諾每淘汰一行就即時
釋放 allocator memory。Cell slots cap 唔係 RSS／byte limit；row metadata、Vec capacity、
combining marks、hyperlinks、title stack 同 parser storage 仍有各自開銷及既有上限。
本次冇量度 PSS／RSS，亦未驗收整體 RAM budget。

## Runtime prompt redraw fix（2026-11-05）

重用 `nix =0.31.3` 嘅 `feature` feature，使用 `mkdtemp` 建立 0700 私有 terminfo directory；冇新增 package 或 app unsafe。
`assets/ptyra.terminfo.bin` 由現有 source 用 `tic` 生成，native test 會重新編譯並逐 byte 比較。
Runtime 唔需要 `tic`；每個 PTY session 寫入 embedded entry，只替 child 設 `TERM=ptyra` 同 `TERMINFO`。
Session drop 會刪除自己嘅 entry 同空 directory；異常強制終止可能留下幾百 bytes 暫存檔。
冇改全域環境、現有 terminfo database、Shell config 或 Sway 設定。

## Primary Selection protocol — TASK-153 (2026-11-06)

Enable the existing pinned `wayland-protocols =0.32.13` `unstable` feature for
`wp::primary_selection::zv1`. This only enables generated protocol bindings;
no package/version/lockfile change, new native library, app unsafe or thread.
License and maintenance remain those of the previously reviewed MIT crate.
The optional protocol is bound at version 1; absence never falls back to Clipboard.
This feature does not itself implement or claim acceptance of other unstable protocols.

## Runtime partial presentation — TASK-171

The pinned alacritty core's damage iterator feeds whole-cell-row raster bands.
The staging image persists; each of two SHM slots keeps one bounded stale band
and is repaired before its next attachment, only after release. Surface damage
uses the new frame's bar/content bands, rather than the larger buffer-repair band.
Resize, scale, and active-Tab changes force full composition. Selection, notice,
and paste overlays restore their old/new rows before painting; cursor movement
and the one-row preedit use the core's old/current cursor damage. The runtime
preedit check runs in the combined TASK-129 worktree; TASK-129 and desktop
candidate placement remain unchecked.

This deliberately redraws complete rows (including wide/combining/style ink),
not individual pixels. Separated changes can merge into a larger band. The grid
iterator is still scanned, but unrelated rows are not cleared/rasterized, and an
unchanged Tab strip is not regenerated. This is not a CPU/RAM benchmark claim.
Damage is inspected only after configure/frame/sync/free-slot gates and reset
after successful presentation. The compositor's release ownership is unchanged.
No new crate, native library, unsafe, FFI, thread, subprocess, payload log, network
access, installation, or global setting change. Desktop/Fcitx5/GPU acceptance is
separate; the existing font-parser maintenance/complexity advisory is unresolved.

## Basic palette configuration — TASK-172

`[colors]` accepts optional `foreground`, `background`, and `cursor` RGB strings
in exact `#RRGGBB` form (case-insensitive hex). `[colors.ansi]` accepts individual
`black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `white`, and the eight
`bright_` names. Omitted entries keep the current native defaults. For example:

```toml
[colors]
foreground = "#d3d7cf"
background = "#181818"
cursor = "#eeeeec"
[colors.ansi]
red = "#cc0000"
bright_blue = "#729fcf"
```

No alpha, shorthand, numeric coercion, unknown names, or silent clamping.
Programmatically supplied RGB integers must also fit 24 bits. Config diagnostics
retain field/reason metadata only; parsing does not rewrite the source file.
TASK-173 applies these defaults to native raster and color queries. No dependency,
unsafe, native library, or global setting change.


## Runtime palette — TASK-173

- The immutable parsed palette is shared by the window raster and defaults for every new Tab's color replies. Per-Tab OSC overrides take precedence over these defaults. Indexed 0–15 uses configured ANSI values; 16–231 retains the xterm cube and 232–255 the grayscale ramp; direct RGB is unchanged. DIM/inverse/underline resolve through the same function.
- OSC 4/10/11/12 changes and queries agree with pixels, including multiple pairs within one OSC 4 dispatch. OSC 104 (one entry or all indexed entries) and 110/111/112 reveal configured defaults again. RIS retains upstream color overrides; reset them explicitly with the OSC reset sequences. Overrides never modify the configuration or another Tab's palette.
- All cursor shapes use the resolved cursor color. A focused block now fills with cursor color and draws its glyph/decorations in resolved default-background ink; wide glyph blocks cover both columns. This deliberately replaces the old RGB inversion (the default empty block changes from `#e7e7e7` to `#eeeeec`). Blink-off restores underlying pixels, and unfocused outlines retain cursor color. User-chosen equal colors can still be indistinguishable.
- The tab strip, paste warning, and clipboard notices use configured ANSI values but never inherit untrusted child OSC overrides. Selection continues to invert composed RGB, preserving its existing contrast policy rather than introducing another configurable color. No theme reload or extra palette schema is added.
- Deterministic fixtures cover all 16 ANSI slots, cube/grayscale/direct RGB, text, overrides/reset and per-Tab defaults, cursor shapes/wide glyphs, and UI overlays. `PTYRA_TEST_PALETTE=1` verifies custom pixels and replies through owned headless Sway and private Fontconfig. Native desktop/Fcitx5/AMD/Mesa acceptance remains deferred; no performance comparison is claimed.

## Bounded configure refusal and recovery — TASK-174

- `xdg_toplevel.configure` only stages dimensions. The matching `xdg_surface.configure` is acknowledged before applying them. A nonzero dimension is used exactly; zero retains the last valid dimension. Negative sizes or a logical area above 4,194,304 pixels are refused before resizing or allocating. This same conservative refusal policy applies to normal, resizing, fullscreen and maximized states. In particular, a maximized configure is never answered with an illegally smaller buffer.
- Refusal acknowledges the serial but pauses all surface commits. The previous image may remain visible; existing Shells, PTYs, grids, history and bounded output processing remain alive. A metadata-only stderr message explains that presentation is paused and asks for a smaller size or leaving maximized/fullscreen mode. Identical consecutive failure reasons are not repeatedly logged. There is no automatic retry or shrink loop. A valid later configure resumes presentation; an initial refused configure does not spawn a Shell until a valid size arrives. If the compositor never supplies a valid size, presentation stays paused.
- A valid configure may require a commit while the compositor withholds a prior frame callback. That one response bypasses only the frame throttle, not buffer-release ownership or synchronized-output holds. The existing callback is retained rather than requesting more, so there is at most one outstanding frame callback. Even a same-size state change can commit without new raster damage. Ordinary redraws still await a callback.
- Logical and physical surfaces each stay within 4,194,304 pixels (16 MiB ARGB per image); two SHM slots and one CPU staging image use at most 48 MiB of pixel storage, excluding allocator/Wayland overhead. Preferred integer scale is lowered to 1–4 as needed, with raster cells at most 256x512 physical pixels. A refused configure retains the previous valid scale. No fractional-scale support or renderer benchmark is claimed.
- Surface size and terminal size are distinct. Pixel-valid requests may still exceed u16 row/column representation, 32,768 screen cells, the 2,000,000 per-Tab reservation, or 8,000,000 across Tabs. Existing grids and PTY dimensions are then retained and clipped to the viewport, with a deduplicated metadata warning. An initial over-budget grid starts at 24x80 or the requested smaller dimensions, respecting the configured history limit; no history setting is silently reduced. Subsequent valid resizes use the existing conservative high-water reservation policy, so shrinking does not lend retained core capacity to another Tab.
- Deterministic tests cover staging, invalid dimensions, no old-size commit eligibility, recovery despite a pending callback, active/hidden session retention, startup fallback, representational limits, per-Tab and combined reservations, and physical scale bounds. The opt-in `python3 tests/native_configure.py target/debug/ptyra` uses an owned minimal Wayland compositor and real PTY child to verify wire ordering/refusal/recovery. It is protocol integration evidence, not Sway/Fcitx5/AMD/Mesa desktop acceptance.
- No dependency, native library, unsafe, FFI, thread, production subprocess, network behavior, installation or global configuration changes. Desktop acceptance remains deferred.

## Actual runtime resource owners — TASK-177

These are application-owned payload/cell-capacity ceilings, not measured RSS/PSS,
allocator overhead guarantees, child-process limits, or completion of graphics
integration. Existing logical grid limits (32,768 cells/screen, 2,000,000 reserved
slots/Tab, 8,000,000/window) remain unchanged. All limits are checked before the
relevant allocation or upstream resize; a rejected resize keeps every grid and
PTY size, rather than trimming configured history or turning off reflow.

- **Clipboard/Primary:** each window has two current sources, at most four send
  jobs per selection, and one focus-bound receive/pending/queued paste transaction.
  Each source/send payload is at most configured `clipboard_bytes` C (1..16 MiB).
  Receive capacity grows geometrically only up to C. Selection copy counts the
  full UTF-8 text, hard breaks, combining marks and custom tab stops before one
  exact allocation; oversized text is rejected, never truncated. Source replacement
  cancels its sends. Eight sends, two sources, one paste and one in-flight copy
  conservatively total **12C**, plus at most 12 framing bytes per Tab. A receive or bracket-framing
  reallocation can temporarily add another C. OSC52 pending/parser storage has
  its separate existing 4 KiB sequence limit; a published source sheds spare
  decoder capacity. Clipboard text never appears in diagnostics.
- **PTY:** at most 64 owners retain 64 KiB regular input capacity each (**4 MiB**
  window total), even after draining. One complete paste moves into its original
  PTY without a clone. Focus/Tab change discards its remaining payload and retains
  at most 12 bytes of needed bracket framing on that PTY; further pastes cannot
  accumulate full payloads in hidden Tabs. Completion/cancel/owner drop reclaim
  their payloads. Queue-full behavior is unchanged here (TASK-178 remains open).
- **Fonts/glyphs:** one window Raster owns at most 16 faces, 32 MiB/face and
  **48 MiB combined raw font bytes**, shared by all Tabs. Startup bounded reads
  avoid `read_to_end` spare-capacity inflation and permit one overflow sentinel.
  Geometric growth/shrinking can temporarily retain an extra 32 MiB font buffer.
  Fontconfig discovery is limited to 128 KiB plus its sentinel and 64 candidates.
  One glyph cache uses configured 0..16 MiB payloads and at most 4096 metadata
  entries. Scale changes clear payloads; Tab creation/switch/close never clone
  fonts or the cache. Uncached glyph masks remain separately bounded by raster
  cell limits (2*256*512 bytes, with a 512-byte synthetic-style row); outline
  rasterization has its existing 1024x1024 bounds. Font parser/rasterizer and
  allocator bookkeeping are not claimed to be raw-font/cache payload bytes.
- **Frames:** exactly two window-owned SHM files and one CPU image, each at most
  4,194,304 pixels * 4 bytes: **48 MiB retained**. Busy SHM slots are never replaced;
  free resized slots drop their old file/proxy first. CPU growth uses exact reserve,
  not unbounded Vec doubling; shrink conservatively retains its <=16 MiB capacity.
  A moving CPU reallocation can temporarily add 16 MiB (64 MiB total). Compositor
  storage, protocol bookkeeping and GPU memory are not process-owned frame bytes.
- **Grids:** a new Terminal reserves its actual construction/history envelope;
  zero-history UI bars/notices/prompts do not prepay hypothetical resize spares.
  Changed resize additionally reserves at most **10,000,000 retained Cell capacity
  slots per Tab**, at most **20,000,000 during that Tab's reflow**, and **40,000,000
  window-wide including one in-flight resize**. High-water reserves survive
  shrinking/stopped cores until close. All prospective reservations and the peak
  are validated across Tabs before any core mutates. Failed spawn releases its
  Tab; close releases both its logical and actual reservations.

Pinned-core proof (alacritty_terminal 0.26.0): `grid/storage.rs::initialize` may
create 1000 spare rows for **either** screen on height growth, even with history=0.
Let R/W be high-water rows/columns and H configured history. Retained row Cell
capacity is bounded by `4W*(2R+H+2000)`: `Row::grow`/`split_off` retain capacity,
and `shrink_columns` can repeatedly `append_front` a buffered tail whose Vec was
already enlarged by a wide-character insertion. Thus 2W is insufficient; the
bounded tail plus original row never exceeds 2W length and allocation growth is
at most 4W. `shrink_columns` keeps reflown rows before history truncation, so a
narrow resize also checks a decreasing-tail sum. For old width O, new C<O,
`d=C-1`, `q=ceil(O/d)`, its conservative peak is
`(H+R)*(4W+2qO-dq(q-1)) + 4W*(R+1000)`, or the retained envelope if larger.
C-1 accounts for wide-character spacers; a carried prefix is included in the
first O-sized tail. Arithmetic is checked. Extreme 32768-to-2 reflow is refused
before entering the core. These bounds cover Cell Vec capacity, not just lengths.

Row-vector metadata is separate: each retained Storage Vec is bounded by its
high-water active/history/spare-row count with at most doubling capacity; reflow
uses bounded old/new/reversed vectors (new rows at most `(H+R)*(q+1)` plus alternate
storage). CellExtra/combining/hyperlink payloads remain under the existing parser,
per-cell and OSC limits; those and allocation bookkeeping are not Cell slots.
Tests exercise real configured receivers/sends, PTY queues, shared Raster, frame
image growth, multi-Tab creation/close/failed spawn/resize, pinned Grid spare-row
construction/drop, and real Row Vec capacities, rather than testing a detached
reservation counter. Image config limits remain validated but native image owners
are deliberately deferred to TASK-185/TASK-190.

The raw-font bound is not a malicious-font sandbox: local startup-selected fonts
can expand outline curves inside ab_glyph before the pixel-bound check. No font
upload/decoder integration or untrusted-font hardening is added by this task.

## Runtime input backpressure — TASK-178

- Keyboard, repeat, IME commits, mouse/focus reports and terminal replies use the
  originating Tab's existing 64 KiB regular FIFO. One window-wide owned paste
  retains its separate bounded segment and reservation barrier; later input never
  interleaves with its bytes. No new queue, thread or resource allowance is added.
- A full queue rejects an entire new input event, never a prefix. Keyboard/repeat
  rejection cancels automatic repeat and shows fixed `Input rejected` metadata;
  the user can retry after the child reads again. The native IME adapter consumes
  a rejected commit once, applies the transaction's overlay and shows the same
  notice, rather than replaying it after focus changes. That adapter remains in
  the separately unaccepted TASK-129 working tree, not this task's commit.
- Paste ownership/confirmation and queue-full retry remain on the original Tab.
  Protocol, mouse and focus reports retain their explicit visible-rejection policy.
  Accepted bytes survive short writes, EINTR and WouldBlock and resume through
  writable readiness, bounded to 16 KiB / four syscall attempts per flush.
- A blocked child leaves the other Tabs and Wayland dispatcher live. Input notices
  contain no key, clipboard or PTY payload, and repeated rejection does not log
  once per key while the same notice remains visible. General parser/PTY failure
  isolation belongs to TASK-179, not this backpressure change.
- `cargo test --workspace runtime_input_backpressure_preserves_order_without_global_exit`
  covers mixed producers, atomic rejection, fake short writes/WouldBlock, paste
  ordering and a second queue. `python3 -B tests/native_backpressure.py
  target/debug/ptyra` additionally saturates a real non-reading child, verifies
  a rendered notice and repeat cancellation, services another Tab and resize,
  then compares every accepted byte after recovery. Its optional `--ime` mode
  uses an owned input-method-v2 peer with the native text-input-v3 adapter.

## Runtime stream failure isolation — TASK-179

- Parser/resource violations (including oversized OSC and combining overflow),
  PTY read/write/resize failures and child-status/cleanup errors stop only their
  source session. Readiness remains bounded/fair and includes invalid descriptors;
  stale readiness for a stopped session cannot read or retry bytes.
- A failed Tab retains a fixed title and persistent readable diagnostic. Its old
  core/history, pending protocol replies, accepted input/paste, PTY FD and owned
  child are dropped. No partly consumed stream or partly written input is retried
  or sent to another Tab, and diagnostics never include terminal/input payloads.
- The stopped Tab has a minimal cursor-hidden, zero-history diagnostic core, with
  its own checked resize accounting. It stays present even when it is the last
  Tab; explicit Close closes it and New Tab starts a separate bounded session.
  Normal EOF retains the existing close-after-drain policy. Failed-Tab slots and
  diagnostic budgets are reclaimed on close; no automatic shell restart occurs.
- Focus epoch/repeat and source-bound pending paste are cancelled on active failure.
  The separate uncommitted TASK-129 adapter also disables IME on stopped sessions
  and discards stale commits; this does not complete TASK-129 or extend Tab-1 IME.
- Deterministic coverage: `cargo test --workspace runtime_bad_stream_does_not_stop_other_tabs`
  exercises fair ready batches, stopped-source budgets, actual runtime write/resize
  error handling, paste/repeat/focus invalidation, real owned child/FD disposal,
  partial-write non-replay, EOF error classification and replacement-shell sizing
  while an oversized viewport remains rejected.
- Owned native coverage: `python3 tests/native_failure.py target/debug/ptyra osc`
  and `combining` verify the rendered diagnostic, active/hidden failures,
  live sibling input/output/resize, repeated close/reopen, exact non-frame descriptor
  and child cleanup, bounded idle work, and final explicit close. These are isolated
  headless Sway fixtures, not user-desktop acceptance or a long soak.

## Windows Unicode Clipboard — TASK-236

- 沿用 windows-sys 0.61.2，新增 `Win32_System_DataExchange`、`Win32_System_Memory` features；無新 dependency 或版本變更。
- `src/clipboard/windows/native.rs` 嘅 FFI 只使用 UI thread 上仍存活嘅 HWND；UTF-8 limit 最多 16 MiB，UTF-16 包括 NUL 最多 `2 × (limit + 1)` bytes。先驗證及配置，再 Open／Empty／Set／Close。
- HGLOBAL 用 GMEM_MOVEABLE 配置，寫入後解鎖；SetClipboardData 成功先移交 ownership，失敗由 Drop 釋放。Close 失敗回報錯誤並只重試一次；不記錄 payload。
- [Microsoft SetClipboardData](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setclipboarddata) 定義移交 ownership；[GlobalUnlock](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-globalunlock) 嘅 zero＋NO_ERROR 視為成功。
- EmptyClipboard 成功後 SetClipboardData 若失敗，舊 Clipboard 可能已清空；無跨任意格式嘅原子 rollback。驗證、配置及 Open 失敗不清空 Clipboard。
- Native regression 喺獨立子 process 建立私人 window station／desktop，Clipboard 跟 station 隔離；不讀寫使用者 WinSta0 Clipboard。見 [SetProcessWindowStation](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setprocesswindowstation)。

## Windows Unicode Paste — TASK-237

- 沿用 TASK-236 已啟用嘅 windows-sys features，無新增 dependency／版本。`GetClipboardData` 只請求 CF_UNICODETEXT；借用系統 HGLOBAL，不釋放或修改，Close 前解鎖，成功／失敗均關閉 Clipboard。
- `GlobalSize` 驗至少 2 bytes 及完整 UTF-16 unit；只掃描最多 `clipboard_bytes + 1` units，第一個 NUL 係格式終止，之後 allocator padding 唔當文字。嚴格 decode surrogate pair、先算 UTF-8 長度再有界配置；無 terminator、超限或壞 UTF-16 明確拒絕，不 normalize 換行。
- Open 前後核對 owner／sequence；取得資料後核對 owner。相同 owner 延遲 render 引起嘅 sequence 更新唔當外部 owner 變更。讀完嘅 snapshot 綁原 focus epoch／Tab，確認期間外部 Clipboard 變更不替換已讀文字。
- 新 FFI 邊界依 [GetClipboardData](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getclipboarddata)、[GlobalSize](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-globalsize) 及 [GetClipboardSequenceNumber](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getclipboardsequencenumber)。
- 限制：GetClipboardData 係同步 API，延遲 render owner 可令 UI 暫停；無 busy retry loop、無背景 Clipboard polling，亦不存取無關格式。

# 獨立 Windows Rust Console 套件 — TASK-252（2026-12-10）

- 新本地 `rust-console` package 只沿用 `windows-sys =0.61.2`／`windows-link 0.2.1`，無新第三方版本。Microsoft windows-rs、MIT OR Apache-2.0 metadata／授權檔已核對；只啟用 Foundation、Security、Console、IO、Threading。consumer 獨立 workspace graph 無 Ptyra／UI，隔離編譯驗證唔依賴根 features。
- 根 lock 只新增本地 package；`rust-console/Cargo.lock` 同 consumer lock 固定最小獨立依賴。來源 commit、用途、MIT／upstream 聲明見 [套件 README](rust-console/README.md#task-252-套件邊界)。
- 沿用 TASK-228 RustSec snapshot `05e4504` 嘅查核記錄；今次刷新官方 tree 因代理 HTTP 502 失敗，未執行 cargo-audit，唔視為最新漏洞審計 PASS。
- TASK-251 FFI 原樣搬到 `rust-console/src/probe/native.rs`，只改授權相對路徑；handle／pending IO／child 清理及 safety comments 保留，無新增 unsafe。native module 私有；公開 API 明確只供隔離 probe，取消無法確認時可能終止 caller process，尚未接入 Ptyra runtime。

# Windows native handle ownership — TASK-253（2026-12-10）

- 沿用原有 windows-sys／windows-link、features 及三份 lock；無 dependency 更新，無重跑 RustSec 網絡查核。TASK-252 嘅舊 snapshot／刷新限制仍然適用。
- NT open／CreateEvent／raw adoption 移至私有 `rust-console/src/handles.rs`。`adopt` 明確為 unsafe，caller 必須移交獨佔、可由 CloseHandle 釋放嘅有效 handle；parent 以 BorrowedHandle 借用。標準 OwnedHandle 負責 close，標準 try_clone_to_owned 提供獨立 duplicate。
- `probe/native.rs` 仍持有 process／attribute list RAII；CreateProcess 成功後先建立 Child，才 duplicate 取消保護及 resume。Driver 所有 IO 需要 mutable borrow，維持單一 OVERLAPPED／event 使用者；ServerHandles 欄位順序保證 server 先於 events 關閉。
- Pending IO 始終借用有效 server／event／process handles；stack OVERLAPPED 同 payload 保持至 [GetOverlappedResult](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-getoverlappedresult) 確認完成或 process abort。`ERROR_IO_INCOMPLETE` 唔當完成，CancelIoEx 成功／失敗都要再確認，wait failure 保留原錯誤。各 FFI 呼叫就地列明安全前提。
- 新 native tests 只用本次建立嘅 events／ConDrv server／受控 child；無系統設定、使用者 Clipboard 或 payload logging。真 cancel completion／duplicate 正常路徑已驗；native duplicate 失敗及無法取消時嘅真 abort 未注入，fake 結果唔冒充原生故障驗收。

# Windows Console request／reply 邊界 — TASK-254（2026-12-10）

- 無 dependency／feature／lock 變更。私有 `rust-console/src/protocol.rs` 禁止 unsafe，將 descriptor 由 read_unaligned 改為安全 little-endian 解碼；process／object 仍只比較 opaque 整數。沿用 TASK-253 handle／cancel lifetime，不新增 native API。
- `probe/native.rs` 先驗 descriptor／client，再配置 ≤64 KiB input；接收完整 payload 後由 typed request 驗證 API／ABI／字串／encoding，再執行。input range checked 轉換及加法；IOCTL top-level 長度 likewise checked。Reply framing 以 command 語義驗 output 及 information，native 只建立本地 slice pointers，layout 加入 offset asserts。
- [固定上游 ConDrvDeviceComm](https://github.com/microsoft/terminal/blob/f88b209f1e57e1d8ca35977260c3cddacccaeb31/src/server/ConDrvDeviceComm.cpp) 忽略 READ_INPUT cbWritten；保留完整-buffer success 契約，唔捏造串流 partial-read 行為。[ApiDispatchers](https://github.com/microsoft/terminal/blob/f88b209f1e57e1d8ca35977260c3cddacccaeb31/src/server/ApiDispatchers.cpp) 容許 WriteConsole 部分消耗後失敗，reply 驗證保留該結果。
- 無 payload log、全域設定、Linux／WSL、Ptyra runtime 變更。只驗固定 x64 ABI 子集；最新 RustSec 刷新限制及 TASK-253 native 故障注入限制不變。

# Windows Console client ownership — TASK-255（2026-12-10）

- 無 dependency／feature／lock 變更。私有 `clients.rs` 使用 std BTreeMap、禁止 unsafe，限制 client／pending 數量；單調 token 及 generation ticket 只係 opaque 整數，唔轉成 pointer。
- 沿用固定 upstream `f88b209f1e57e1d8ca35977260c3cddacccaeb31` 嘅 per-process WaitQueue／WaitBlock 斷線清理契約。取消只移除自身 pending；adapter 嘗試回 STATUS_THREAD_IS_TERMINATING，容許已斷線 pipe completion 失敗，唔取消共用 server 上另一 client 嘅 request。
- 無新增 FFI API；既有 owned process duplicate 改為最多兩個 handles，未確認 host IO 取消時只終止自己建立嘅 children，再 abort 保留 kernel buffer lifetime。正常 DISCONNECT 唔觸發 server-wide CancelIoEx。
- 真雙 client 測試只驗正常 A 斷線後 B pending／新請求繼續，未注入強制終止 A 嘅 native pending 競態；完整 access／inheritance 屬 TASK-256。無 payload log、全域設定、Linux／WSL 或 Ptyra runtime 變更，既有 RustSec 刷新限制保留。

# Windows Console object／標準串流 — TASK-256（2026-12-10）

- 沿用 windows-sys =0.61.2／windows-link 0.2.1，只喺 Windows x64 dev-dependencies 啟用 FileSystem／Pipes 供 native fixture；library／consumer runtime features 不變，三份 lock 無變更。授權及 RustSec 刷新限制沿用 TASK-252，無新增 crate。
- 私有 `objects.rs` 禁止 unsafe，最多 1024 objects；token 只作 BTreeMap key。Process-owned defaults 與 driver-owned created objects 分開清理；duplicate／inherit 引用由 ConDrv 管理。CLOSE 可無 live process，仍經獨立有界 ticket／ID／generation 及 object existence 驗證；CREATE completion 失敗回滾。
- Native fixture 新 FFI 限於自己建立嘅 Console handles／匿名 pipe／delete-on-close 暫存檔，同步有界 buffer；OwnedHandle 接管新 handle，借用 GetStdHandle 不關閉。SetStdHandle 只改隔離 child，由 guard 還原。失敗診斷只含固定 fixture 錯誤 metadata，create_new 不覆寫既有檔案。
- Microsoft ConPTY reference probe 只作差異校準，無接入 Rust host 或加入 runtime fallback。Build 26100.7462 實測 duplicate desired READ 不會令原 RW Console object 拒寫；獨立 READ-only open 及其 duplicate 仍拒寫。完整 process security 屬 TASK-297，唔宣稱本次測試證明安全隔離。
- 無 Linux／WSL、全域設定、使用者 Clipboard、Ptyra runtime 或公開 API 變更。標準 handles 真 inheritance 已驗，額外 CREATE_OBJECT 跨代 inheritance 只由 fake driver aliases 覆蓋，未作原生多代驗收。

# Windows Console screen buffers — TASK-257（2026-12-10）

- 無新增 dependencies、features 或 lock 變更；沿用 Windows x64 native tests bindings。既有 alacritty Terminal／Cell 不足以無損保存 Win32 UTF-16 unit／WORD 及任意多個持久 buffers，Ptyra wrapper 亦綁 App 狀態；重用評估見 `rust-console/README.md` TASK-257。
- `screens.rs` 禁止 unsafe；最多 16 buffers／總共 1,048,576 個 4-byte cells，先做尺寸／總量／counter checks，再以 try_reserve_exact 配置，失敗不提交新 screen。Object share／引用按 buffer identity，original pin 及 active close fallback 依固定 upstream ObjectHeader／ObjectHandle／screenInfo。
- 新 Win32 呼叫只在隔離 native fixture：CreateConsoleScreenBuffer／SetConsoleActiveScreenBuffer、duplicate／close 由 OwnedHandle 管理，不新增 runtime FFI。只建立自己嘅 Console handles，無互動視窗、全域設定或 payload log；測試失敗只寫固定 metadata。
- Runtime 保留固定 probe viewport／modes／UTF-8 及輸出 sink；完整 screen-info／cell I/O／cursor／resize 不是本 TASK。沒有 Linux／WSL 或 Ptyra runtime 修改，既有 RustSec 刷新及原生 completion failure 故障注入限制保留。

# Dependency and unsafe-boundary review — TASK-238 (2026-12-03)

- 沿用 `windows-sys =0.61.2`，只增加 `Win32_UI_Input_Ime` feature，同步 feature allowlist；無新增 crate／版本／Cargo.lock 變更。沿用既有 Microsoft 維護、MIT OR Apache-2.0 授權及 RustSec 查核紀錄；本次未重跑完整漏洞審計。
- 使用 [IMM32 Unicode composition](https://learn.microsoft.com/en-us/windows/win32/intl/processing-the-wm-ime-composition-message) 接原生 HWND；`GCS_COMPSTR` 只畫共用 preedit，`GCS_RESULTSTR` 係唯一 IME commit 來源。`WM_IME_CHAR` 不再交畀 default procedure 產生重複文字；保留普通 `WM_CHAR`／VK_PACKET 路徑。
- 新 unsafe 僅限 `src/window/windows/ime.rs`：同 UI thread 借用 HIMC，RAII 配對 `ImmGetContext`／`ImmReleaseContext`；讀取 [ImmGetCompositionStringW](https://learn.microsoft.com/en-us/windows/win32/api/imm/nf-imm-immgetcompositionstringw) byte count，限制 UTF-16 buffer ≤8192 bytes、UTF-8 ≤4096 bytes，拒絕奇數長度、負值、長度變更、孤立 surrogate 及非法 cursor offset。
- 取消前先使 composition token 無效，再呼叫 `ImmNotifyIME(CPS_CANCEL)`；任何 RefCell borrow 不跨可能重入嘅 FFI。焦點 epoch 同取消 token 同時保護已排隊事件，組字結束保留已確認 commit；無 Wayland done serial。
- [WM_IME_SETCONTEXT](https://learn.microsoft.com/en-us/windows/win32/intl/wm-ime-setcontext) 只隱藏 default composition window，保留系統候選 UI；候選座標屬 TASK-239。無全域輸入法／registry 改動、網絡、額外 thread 或輸入內容 log。真機驗收指定 Microsoft 倉頡，未完成前不宣稱已驗證。
