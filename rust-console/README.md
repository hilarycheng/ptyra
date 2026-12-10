# Rust Console 相容性盤點

此目錄包含 TASK-250–257 嘅相容性清單、獨立 Rust 套件、原生接入、handle ownership、有界 request／reply、多 client 斷線隔離、Console object 路由及有界 screen buffer 狀態。**已驗證受控 Windows client 直接接入 Rust ConDrv host；未完成 Rust OpenConsole，亦未證明可以取代 Microsoft host。** pipe-only shell、轉交 Microsoft OpenConsole/conhost 或 fake adapter 都唔算原生接入證據。

## 固定來源與範圍

- Repository：[microsoft/terminal](https://github.com/microsoft/terminal)。
- 正式 release：[v1.25.3131.0](https://github.com/microsoft/terminal/releases/tag/v1.25.3131.0)。
- Commit：[f88b209f1e57e1d8ca35977260c3cddacccaeb31](https://github.com/microsoft/terminal/tree/f88b209f1e57e1d8ca35977260c3cddacccaeb31)。此係 tag 解引用後嘅 commit；annotated tag object `82b360d0e011a3d1a9ec4b4ef079518b5b2c1b26` 唔當 commit 使用。
- 授權：MIT；上游原文保留於 [LICENSE.upstream](LICENSE.upstream)。symbol 名稱、source 行號及少量宣告源自該固定版本。
- 首個原生驗收目標：Windows 11 x64；具體 OS build 由 TASK-251 實測記錄。未宣稱 x86、ARM64、其他 Windows 版本或 OneCore 可用。
- 目標包括 OpenConsole executable、server、host、ConDrv 接口、VT、傳統 Console 視窗及相關 ConPTY 元件；**不包括 Windows Terminal App UI**。

Windows Console driver、Win32／NT／COM／TSF、字型及 GPU APIs 仍係原生依賴。Rust 重寫唔等於重寫 OS driver，亦唔代表零 native dependencies。

## TASK-252 套件邊界

`rust-console` library 同 `rust-console-host` executable 由本目錄嘅自含 `Cargo.toml` 建立，`publish = false`。沒有 Ptyra、UI、TabId 或 runtime dependency；根 workspace 只納入共同檢查，預設 build／run 仍係 Ptyra。

- Library：`src/lib.rs` 只喺 Windows x64 公開 `probe::{Report, PairReport, run, run_pair, client}`；native module 私有，唔暴露 handle／FFI types。
- Host：`cargo run -p rust-console --bin rust-console-host --locked --offline`。只包裝已驗證 probe，其他平台入口明確失敗。
- 外部 consumer：`cargo run --manifest-path rust-console/fixtures/consumer/Cargo.toml --locked --offline`。fixture 自有 workspace／lock，唯一直接 dependency 係 `rust-console`，用另一組 child args 驗證 library contract。
- 可將整個 `rust-console/` 複製到 Ptyra workspace 外，再於該目錄 `cargo run --bin rust-console-host --locked --offline`。已實際驗證獨立 build、host／client 往返及 native tests，唔需要根 `Cargo.toml`、`src/` 或 UI dependencies；`--offline` 要求本機已有兩個 Windows crates。
- repo 內 Cargo 使用根 `Cargo.lock`；本目錄嘅最小 `Cargo.lock` 供獨立複製使用，consumer 亦有獨立 lock。更新依賴時要同步三者並重跑隔離 build，避免 workspace feature 合併掩蓋缺項。

`probe::run(args)` 會啟動**目前 executable**；caller 必須識別該組 args、呼叫 `probe::client()` 並以成功／失敗 exit code 結束。只供隔離 probe 使用：固定 modes／UTF-8、輸出 sink 等限制維持；IO 無法確認取消時可能終止目前 process，唔應喺互動 app 主 process 呼叫。完整嵌入 API 尚未建立。

程式採用本目錄 [MIT LICENSE](LICENSE)；上游 ABI 宣告來源保留 [LICENSE.upstream](LICENSE.upstream)。沿用 Microsoft [windows-rs](https://github.com/microsoft/windows-rs) 嘅 `windows-sys =0.61.2` 及 `windows-link 0.2.1`（MIT OR Apache-2.0），無新增第三方版本。本地 package metadata／授權檔已核對；來源 commit 為 [sys 32c3144](https://github.com/microsoft/windows-rs/tree/32c3144490c016fe496a0aed769bce60987a2e9d/crates/libs/sys)／[link d468916](https://github.com/microsoft/windows-rs/tree/d468916ac27a36fb8a12bafc1bf5c0ec2fe92238/crates/libs/link)。只啟用 Foundation、Security、Console、IO、Threading bindings，獨立 consumer graph 亦只有上述 crates。

RustSec 沿用 TASK-228 嘅完整 [snapshot 05e4504](https://github.com/RustSec/advisory-db/tree/05e4504a7e156a2c313ce29dd5b4c15cd76ce1dc) 對兩個 crate 無 entry 嘅記錄；2026-12-10 刷新官方 tree 因代理 HTTP 502 失敗，未執行 cargo-audit，唔宣稱最新漏洞審計通過。官方來源仍可讀，但快取頁面唔足以確認最新維護日期。

## TASK-253 handle ownership

- 私有 `src/handles.rs` 集中 NT open、event 建立及 raw handle 接管；使用標準 `OwnedHandle`／`BorrowedHandle`，由標準庫關閉一次。parent 只借用；process／thread 由成功嘅 CreateProcess 轉移 ownership，唔對外公開裸 handle。
- Server 先於兩個 event 關閉；Reference 保留至 child／DISCONNECT 完結。取消保護保存獨立 owned process duplicate；duplicate／resume 失敗會觸發已建立嘅 Child 清理，唔保存可能失效嘅裸 process handle。
- `src/pending.rs` 共用等待／取消控制流程；`Driver` 使用獨佔 mutable borrow，唔容許兩個 IO 共用同一 event。CancelIoEx 返回值唔代表完成；仍須 [GetOverlappedResult](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-getoverlappedresult) 確認，同一有效 handle 上 `ERROR_IO_INCOMPLETE` 仍屬 pending。額外 2 秒後仍未確認就 abort，唔 unwind 或釋放 kernel 仍引用嘅 buffer。
- Fake 測試逐階注入兩組共六個 handle acquisition 失敗，驗借用／轉移及每個已取得 handle 只關閉一次；亦驗完成競態、等待錯誤及未確認取消。原生測試驗 event duplicate 獨立生命週期，以及兩次真 ConDrv `ERROR_IO_PENDING → cancel → OS995` 後重用 event／buffer。
- Native process duplicate 失敗、driver 拒絕取消嘅真 abort 未作故障注入；fake abort 只驗控制流程。沒有新增 dependency、Linux 路徑或 Ptyra runtime 接線；TASK 完成狀態以根 `TASKS.md` 為準。

## TASK-254 有界 request／reply

- 私有 `src/protocol.rs` 使用 `forbid(unsafe_code)`：40-byte x64 descriptor 逐欄 little-endian 解碼，接受未對齊 byte slice；驗 input／output ≤64 KiB、reserved、完整 payload、API layer／opcode／結構尺寸、UTF-16 byte alignment、CONNECT 字串容量及終止符。ConDrv 冇獨立 version 欄位，未知 ABI 由上述尺寸／API 邊界拒絕。
- Process／object 只係 opaque 整數 token。原生 adapter 先核對 CONNECT PID／TID 或既有 session token，再配置有界 payload；decoder 驗證後先執行 typed command。TASK-255 分配每 client 獨立 defaults；TASK-256 另外查 object table，配合 ConDrv 管理額外 Console handles。
- READ_IO 可以帶 inline bytes，唔要求恰好 40 bytes；READ_INPUT 按 request ID／絕對 offset 取得完整 input，空 input 跳過。沿用上游成功契約，唔將其未使用嘅 `cbWritten` 當成串流短讀。測試拒絕截斷／多餘 payload，未注入 driver 回報成功但只寫部分 buffer 嘅故障。
- Reply 先驗證 output 長度及各 API 嘅 Information 語義，再由 adapter 建立本地 FFI pointers；input range 使用 checked conversion／addition，FFI layout 有 size／offset asserts。RawWrite／WriteConsole 嘅 Information 係消耗 input bytes，可以大過 reply 大小，錯誤時亦保留合法 partial progress；Unicode 消耗量須為偶數。WriteConsole 輸入 NumBytes 係 OUT 欄位，唔用作 input 長度。
- 未知 verb／API 回 `STATUS_NOT_SUPPORTED` 後結束 probe；畸形 payload 回 `STATUS_INVALID_PARAMETER` 後結束。已識別 LANGID／screen capability 查詢繼續回 unsupported，保留 loader／libtest 行為。Descriptor／client 身份未通過則直接失敗，唔使用未驗證 request 作成功回覆。

Wire 來源為固定上游 [condrv.h](https://github.com/microsoft/terminal/blob/f88b209f1e57e1d8ca35977260c3cddacccaeb31/dep/Console/condrv.h)、[conmsgl1.h](https://github.com/microsoft/terminal/blob/f88b209f1e57e1d8ca35977260c3cddacccaeb31/dep/Console/conmsgl1.h)、[ConDrvDeviceComm.cpp](https://github.com/microsoft/terminal/blob/f88b209f1e57e1d8ca35977260c3cddacccaeb31/src/server/ConDrvDeviceComm.cpp) 及 [ApiDispatchers.cpp](https://github.com/microsoft/terminal/blob/f88b209f1e57e1d8ca35977260c3cddacccaeb31/src/server/ApiDispatchers.cpp)。本 TASK 無新增 dependency 或公開 API；完整 Console／多 OS build 相容性尚未驗收。

## TASK-255 client 連接及斷線

- 私有 `src/clients.rs` 禁止 unsafe；每個預先登記嘅 PID／TID 分配三個單調、不重用嘅 process／input／output tokens。重複 CONNECT、未知身份、已斷線 process token 同過期 reply 都拒絕；TASK-256 object lookup 容許 ConDrv 合法傳入嘅共享 object token。
- Registry 最多 16 clients、256 一般 pending requests，另為每 client 保留一個 DISCONNECT 控制槽。Reply 必須同時匹配 owner、request ID 及 generation；成功原生 completion 後先移除 ticket。重用 request ID 唔會接受舊 ticket。
- DISCONNECT 撤銷該 client 同其他自身 pending，保留 DISCONNECT 自己嘅 reply ticket；其他 client 嘅 pending／tokens 不變。已撤銷請求嘗試回 `STATUS_THREAD_IS_TERMINATING`，沿用上游 WaitBlock 對斷線 pipe completion 失敗嘅處理；唔以 server-wide CancelIoEx 清另一 client 嘅工作。
- `probe::run_pair(args)` 使用同一 ConDrv server 啟動兩個受控 native clients。Request barrier 令 A、B 同時有 pending GetMode；先放行 A，待 A 正常 DISCONNECT 完成後先回 B，再要求 B 提交新 GetMode 並正常退出。`PairReport::verify` 核對上述證據及不同 PID；沿用 `run` 嘅隔離 executable／child args contract。
- Fake tests 驗自身取消、跨 owner／ID／generation 拒絕、queue 滿時斷線及 counter overflow。原生測試驗 B pending 跨過 A 正常斷線；未注入 A 有 native pending 時被強制終止嘅競態。Child ownership／abort 只涉及 probe 自行建立嘅最多兩個 processes。

此係受控 client registry，未實作任意 process attach、process groups 或完整 Console runtime。Console handle 路由見 TASK-256；所有限制及完成狀態以根 `TASKS.md`／`VERIFICATION.md` 為準。

## TASK-256 Console object 及標準串流

- 私有 `src/objects.rs` 禁止 unsafe，最多 1024 objects。Process defaults 用低半 tokens、隨 DISCONNECT 清理；CREATE_OBJECT 用高半單調 tokens，只喺 driver 最終 CLOSE 後移除。DuplicateHandle／inheritance 無獨立 wire verb，唔喺 host 假造 OS handle refcount。
- CREATE_OBJECT 驗 12-byte type／share／access；成功 token 放 Information，payload 空，completion 失敗會回滾。NEW_OUTPUT 使用 24-byte framing，建立／選取見 TASK-257。CLOSE_OBJECT 用獨立、有界 driver ticket，容許 Process=0，仍核對 request ID／generation 同 object existence。
- Object lookup 先驗完整 access mask 再驗 input／output kind；GetMode 要 READ、WriteConsole／raw write 要 output＋WRITE。Share mode 按固定上游作雙向衝突檢查；global queries 保留 object=0。Access／handle 錯誤回覆後繼續服務。
- Native fixture 驗標準 handles 繼承、CONIN$／CONOUT$、duplicate 後關原 handle、readonly duplicate 保留拒寫、readonly／writeonly、closed handle、stdout→pipe／file bytes 往返，以及重導時 stdin／stderr 同 CONOUT$ 仍可用。只改隔離 child 嘅標準 handle，暫存資料檔使用 delete-on-close；失敗診斷只寫固定 fixture 嘅錯誤 metadata。
- Windows 11 24H2 build 26100.7462 嘅 Microsoft ConPTY 差異 probe 確認：RW Console object duplicate 即使要求 READ，WriteConsoleW 仍成功；另行 READ-only 開啟則拒寫。CONOUT$ share=0 仍開啟成功，Rust host 觀測 wire share=3。GetConsoleMode 對 pipe／file 回 OS6，WriteConsoleW 分別回 OS1／OS6；正式 fixture 按實測驗證，唔將 duplicate desired access 當安全隔離。
- 僅 native tests 額外啟用現有 windows-sys 嘅 FileSystem／Pipes bindings；library／獨立 consumer 保留原五組 features，無新 crate 版本或 lock 變更。額外 object 跨代繼承、完整 process tree／可變 modes 尚未驗收。

## TASK-257 有界 screen buffer 狀態

- 先評估既有 core：Ptyra `Terminal` 綁 TabId／VT／Clipboard／graphics；alacritty 0.26 嘅 `Term` 只有主／alternate grids，`Cell` 用 Rust `char`／Color／VT Flags，不能無損保存單個 UTF-16 surrogate 或 Win32 WORD attributes。通用 Grid 亦帶 cursor／history；今次用小型獨立 `screens.rs`，無移植 parser 或新增 dependency。
- 每 cell 兩個 u16（UTF-16 code unit、attributes）；建立時填空白及 active default attributes。建立唔自動選取，切換保留各 buffer 內容。Model 可存原始 u16 唔代表已實作全部 Win32 attribute／Unicode API 轉換。
- 上限 16 buffers（包括 original）、總計 1,048,576 cells（4 MiB cell payload），屬本專案 budget。尺寸須為正 i16 範圍；checked counters／總量及 fallible Vec allocation 先通過，再提交狀態。ID 單調不重用；關閉回收 cell budget。
- Output objects 綁建立當時 active screen，share checks 只比較同 screen；舊 handles 唔隨 active 改指向。最後一個 host object 釋放先回收 screen，OS duplicates 共用原 token。Original screen 依上游固定 RW／share3 引用保留；active 被關閉時選最新建立而仍存活嘅 screen。
- NEW_OUTPUT 解 flags，依固定上游只容許 bit 0；BitmapInfoLength／Usage 保留 framing 並沿用上游忽略行為。SetActive `0x02000002` 要 WRITE output，成功回 empty completion。無效／欠權／超限結果明確失敗；CREATE completion 失敗沿用 object close 回滾。
- [Microsoft CreateConsoleScreenBuffer](https://learn.microsoft.com/en-us/windows/console/createconsolescreenbuffer) 指定新 buffer 使用 active window size／default attributes。今次 probe 初始 viewport 固定 80×25、attributes 7，buffer 與 viewport 尚未分離；cursor／attributes API、screen-info／cell I/O、resize、VT 輸出依 TASK-258–273 另行交付。原生 fixture 以不同 share 行為觀察 active identity，唔以畫面或 screen-info 查詢冒充已交付內容。
- Windows build 26100.7462 原生 lifecycle 通過；Microsoft ConPTY 差異 probe 確認相同 sharing／last-close fallback。無效 flags=2／NULL 在兩個 hosts 都令 client AV；native fixture 改用實測正常拒絕 OS87 嘅 flags=4，pure tests 仍驗 flags=2 拒絕。無加入 Microsoft runtime fallback，其他 Windows build 未驗。

## TASK-251 接入 probe（現已搬入套件）

由 repository 根目錄執行上述 host 命令。只支援 Windows x64；本機實測 Windows 11 24H2、build `26100.7462`。舊 `rust_console_probe` example 已由獨立 host 取代。

- `src/probe/native.rs` 直接開啟 `\Device\ConDrv\Server`，用 `PROC_THREAD_ATTRIBUTE_CONSOLE_REFERENCE` 啟動同一 executable 嘅受控 client；沒有呼叫 `CreatePseudoConsole`、Microsoft OpenConsole／conhost 或 Shell。
- CONNECT 核對實際 child PID／TID，之後只接受該 session 分配嘅 opaque tokens；client 真正呼叫輸入及輸出 `GetConsoleMode`，host 完成回覆後計數。兩種 mode 都成功、DISCONNECT 回覆完成及 child exit 0，先會返回有效 Report。
- mode 固定為 input `7`／output `3`；呢兩個值唔係 host 識別碼。接入證據來自本 process 擁有嘅 server handle、匹配嘅 CONNECT 及後續 request 路由。
- 測試 harness 所需嘅 `GetConsoleCP` 固定回覆 UTF-8；`GetConsoleLangId`／`GetConsoleScreenBufferInfo` 明確回覆 `STATUS_NOT_SUPPORTED`。WriteConsole／raw write 只進有界 sink，唔儲存內容、唔實作畫面。其餘未知 API／錯誤 ABI 令 probe 失敗。
- 原生自動驗收 `cargo test -p rust-console --test native_probe --locked --offline` 預設執行 controller；標記 ignored 嘅 child helper 只由 controller 喺隔離 Console 中啟動，唔代表跳過原生測試。

FFI 只涉及固定 x64 layout、NT open、ConDrv IOCTL 同 Win32 process／event APIs；來源為固定 upstream 嘅 `dep/Console/condrv.h`、`conmsgl1.h`、`conmsgl2.h`、`src/server/Entrypoints.cpp` 同 `ConDrvDeviceComm.cpp`。上游 header 公開唔代表 Windows 保證 ABI 穩定；不同 OS build／架構須重新驗證，未知 request 唔會靜默 fallback。

每個 payload 最多 64 KiB、session 最多 256 requests，IO 共用 10 秒 deadline。每次 overlapped I/O 都維持本地 buffer 至完成或取消確認；取消超過額外 2 秒仍未確認時，probe 終止自身，避免返回懸空 pointer。OwnedHandle 管理回收，Reference 保留至 DISCONNECT 回覆完成，錯誤路徑只終止自己建立嘅 child；無 registry／預設 host／Clipboard 修改，唔記錄 payload。

此結果證明最小 driver/server 握手、API 往返及受控雙 client 斷線隔離；cmd／PowerShell、完整 Console state、ConPTY、UI、其他 Windows build／架構仍未驗收。

## 清單格式與驗證界線

[upstream-surfaces.tsv](upstream-surfaces.tsv) 每行係 `id`、上游相對路徑、1-based 行號、native symbol，共四欄。行號只適用上述 commit；官方來源連結格式係 `https://github.com/microsoft/terminal/blob/f88b209f1e57e1d8ca35977260c3cddacccaeb31/<path>#L<line>`。

[compatibility.toml](compatibility.toml) 將每個 catalog ID 歸入一個 surface。每組記錄行為、ABI 類別、可重用候選、邊界、所需驗證及永久 TASK ID。`classified-not-implemented` 只表示已分類，唔表示功能、API 或測試通過。

清單以固定上游宣告機械列出以下項目，再加入啟動、原生依賴、UI／COM／TSF／設定及 feature 差異定位：

| 表面 | 項目 | 來源 |
|---|---:|---|
| Console API slots | 77；51 live、26 deprecated | `src/server/ApiSorter.cpp`，L1=10、L2=22、L3=45 |
| Console I/O verbs | 8 | `src/server/IoSorter.cpp` |
| ConDrv IOCTL 定義 | 14 | `dep/Console/condrv.h` |
| ConPTY exports／aliases | 14；9 Conpty exports、5 aliases | `src/winconpty/dll/winconpty.def` |
| host virtual routines | 78，包含 A/W 分支 | `src/server/IApiRoutines.h` |
| VT dispatch callbacks | 121，不計 C++ destructor | `src/terminal/adapter/ITermDispatch.hpp` |

另外逐項列出 `condrv.h` 及 `conmsgl1/2/3.h` 嘅 110 項具名 struct／enum／union layout 宣告；同名 C／C++ 條件宣告以 source 行號分辨。layout 只分類 wire ABI；操作行為由 API slot／host routine 另外映射。整份 catalog 共 517 項，歸入 34 個 surface。

inventory test 檢查固定基線、重複／未知／未分類 catalog ID、缺 TASK 及無效 ABI。**catalog 本身唔係完整行為證明**：參數組合、flag 值、錯誤狀態、IOCTL/struct layout、build feature、所有分支及 callback 喺 host 實際可達性，仍要由相應 TASK 差異測試與 TASK-283 coverage gate 查核。升級上游版本時須重新比對原始宣告，唔可只改 commit 字串後沿用舊清單。

## 元件與重用邊界

| 元件 | 上游範圍 | Ptyra／Rust 候選及限制 |
|---|---|---|
| 啟動、server、ConDrv | `src/host/exe/`、`src/server/`、`dep/Console/` | `windows-sys` 已存在；`src/pty/windows_native.rs` 只係既有 ConPTY consumer，無 Rust server 可直接重用 |
| Console state／input／output | `src/host/`、`src/buffer/out/` | `alacritty_terminal` 0.26.0、`src/terminal.rs` 可評估；未證明可表示 Win32 多 buffer、CHAR_INFO、cooked input 同錯誤契約 |
| VT parser／adapter／input | `src/terminal/{parser,adapter,input}/` | 優先評估現有 parser；唔自動授權重寫完整 ANSI parser。Sixel、soft fonts、macros、pages 另外拆 TASK |
| VT stream／session | `src/host/VtIo.*`、`VtInputThread.*`、`src/winconpty/` | 現有 Windows bounded I/O 可參考；state-to-VT encoder 仍需另做，唔承諾原始 escape bytes 透傳 |
| 傳統 UI／render | `src/interactivity/win32/`、`src/renderer/{base,atlas,gdi}/` | `src/window/windows.rs`、`src/renderer.rs`、`glow`、現有 font cache 可評估抽取；獨立套件不得反向依賴 Ptyra App、TabId 或 runtime |
| Clipboard／selection／輸入 | `src/interactivity/win32/`、`src/host/selection*` | `src/clipboard/windows.rs`、`src/selection.rs`、`src/input/windows.rs` 可參考，唔等於 Console API／UI 已完成 |
| TSF／accessibility | `src/tsf/`、Win32 UIA providers、`src/types/*Uia*` | 現有 IME commit/focus 邏輯可評估；未有等價 TSF／UIA text provider |
| 設定／properties／delegation | `src/propslib/`、`src/propsheet/`、`src/host/proxy/` | Ptyra TOML 設定唔等於 Console registry／shortcut／COM；必須獨立實作及驗收 |

上述都係重用候選，唔係已驗證可直接抽取嘅 public API。依賴版本來自目前根目錄 `Cargo.toml`；本次冇新增依賴。新套件採用或搬移依賴前，仍須核對所用版本嘅授權、維護狀態、漏洞及 `Cargo.lock`。上游含其他第三方元件；根 MIT 聲明唔代替佢哋個別授權，本次亦冇搬入 C++／第三方實作。

## 原生與安全差異

- `src/common.build.pre.props` 包含 Win32/x86、x64、ARM64 build；Windows SDK 預設 `10.0.26100.0`、MinVersion `10.0.18362.0`。呢啲係 build 設定，唔係各 OS／架構已通過驗收嘅證據；亦唔將 Windows Terminal README 嘅系統要求誤當 ConDrv ABI 保證。
- ConDrv 公開於上游嘅 header 唔代表穩定公開 OS contract。`NtOpenFile`、`NtOpenProcess`、`NtQueryInformationProcess`、`NtClose`、user32 `ConsoleControl`／`EnterReaderModeHelper`／`TranslateMessageEx` 嘅可用性及行為要按 OS build 記錄。driver tokens 不可當未驗證 Rust pointer 使用。
- `features.xml` 啟用 OpenConsole incoming handoff；outgoing inbox handoff 同 `ConhostV1.dll` fallback 只對 WindowsInbox branding 啟用。OneCore／inbox 元件要保留分類及理由，唔聲稱普通 OpenConsole build 執行所有替代平台路徑。
- `src/internal/stubs.cpp` 嘅 AppModel／integrity policy checks 直接允許。TASK-297 要獨立驗證權限及隔離，唔把 stub 當安全保證。
- 上游 `AdaptDispatch` 預設 `ClipboardWrite`；Ptyra 規格係 OSC 52 Read／Write 預設拒絕。此差異必須明列並驗證，唔覆寫產品安全規則或宣稱逐行為完全相同。
- 未授權改 PATH、registry、系統預設 Console host 或全域設定。delegation／properties／shortcut 嘅盤點唔等於批准註冊或寫入。
- Telemetry／payload logging 不隨上游搬入。native probing／差異測試只保存必要 metadata，唔記錄使用者輸入、Clipboard 或 PTY 內容。

TASK-290–304 只係補齊本次盤點發現嘅規劃缺口；未批准或開始實作。TASK-250 清單測試、TASK-251 真機接入、完整 host 差異測試及最終替代驗收係不同結果，唔可以互相代替；實際執行紀錄以根目錄 `TASKS.md` 同驗證報告為準。
