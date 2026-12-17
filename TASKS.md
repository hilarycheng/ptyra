# Ptyra — TASKS.md

> **原始規劃 v0.2 · 2026-10-27；2026-12-03 整理雙平台 TASK。** Checkbox 只代表列出嘅 TASK 範圍；整體產品狀態見 README 同下方 Acceptance Matrix。

## Rules / 使用方法

- 每個 TASK 用標準 Markdown checkbox：`- [ ]`；**只有完成測試同驗收後**先改成 `- [x]`。
- `TASK-XXX` 係永久識別碼，**唔係 Priority、Phase 或必須依次執行嘅次序**。
- 每個 TASK 只處理一個可獨立驗證嘅行為；Dependencies 完成後，單獨實作同測試。
- 每個 TASK 都列出一個確定性 **Unit Test** 名稱。平台 API 透過 fake/mock adapter 驗證。
- Sway、Fcitx5、Firefox 互通必須另外進行真機 Integration / Acceptance Tests。Unit Test 不能代替真機測試。
- 完成一項 TASK，必須提交 source、unit test、驗收證據；不得順手修改其他 TASK。
- 每次只把經使用者明確 **APPROVE** 嘅 TASK 交畀 Coding Agent 實作。
- 新增 TASK 一律以 `[ ]` 起始，表示尚未實作、未通過測試。
- 2026-12-03 起新增或未完成嘅 TASK 標示 **Platform**：`雙平台共用`、`Linux Only` 或 `Windows Only`；共用 TASK 另列 Windows 影響，未有 Windows 證據唔當作 Windows 已完成。

**Total:** 348 atomic TASKS（265 已勾選）。整體 Integration / Acceptance gates 仍按下方 Matrix 獨立驗收。

## A. Foundation / 測試基礎

- [x] **TASK-001 — 建立最小 Rust executable + library**
  - **Dependencies:** —  |  **Unit Test:** `workspace_smoke`
  - **Done:** `cargo test` 可執行一個簡單 unit test；無 GTK/Qt dependency

- [x] **TASK-002 — 建立 `TabId` / `WindowId` 強型別**
  - **Dependencies:** `TASK-001`  |  **Unit Test:** `typed_ids_are_distinct`
  - **Done:** 不同 ID 類型不可混用；ID 比較結果正確

- [x] **TASK-003 — 定義 `AppEvent` 與事件來源**
  - **Dependencies:** `TASK-002`  |  **Unit Test:** `app_event_routes_by_source`
  - **Done:** 可區分 Wayland、PTY、IME、Clipboard events

- [x] **TASK-004 — 定義 pure event reducer 與 `AppEffect`**
  - **Dependencies:** `TASK-003`  |  **Unit Test:** `reducer_emits_expected_effect`
  - **Done:** 輸入 event 只產生可核對效果；無隱藏 I/O

- [x] **TASK-005 — 建立測試用 Wayland/PTY fake adapters**
  - **Dependencies:** `TASK-004`  |  **Unit Test:** `fake_adapter_records_calls`
  - **Done:** Unit test 不需要 Sway、Shell 或真 Clipboard

- [x] **TASK-006 — 建立可注入 clock / timer abstraction**
  - **Dependencies:** `TASK-005`  |  **Unit Test:** `fake_clock_advances_deterministically`
  - **Done:** Key Repeat、frame scheduling 可重現

- [x] **TASK-007 — 統一 error 類型與 context**
  - **Dependencies:** `TASK-001`  |  **Unit Test:** `error_preserves_context_without_secret`
  - **Done:** 錯誤包含 component 名稱但不包含敏感文字

## B. Native Wayland / Window / Input

- [x] **TASK-008 — 將 registry globals 轉為 `Capabilities`**
  - **Dependencies:** `TASK-005`  |  **Unit Test:** `capabilities_detect_protocols`
  - **Done:** 缺少 protocol 時回報功能不可用，不 crash

- [x] **TASK-009 — 產生 xdg-toplevel 建立 requests**
  - **Dependencies:** `TASK-008`  |  **Unit Test:** `toplevel_request_order`
  - **Done:** 可獨立建立 Window 命令序列

- [x] **TASK-010 — 處理 configure + ack state**
  - **Dependencies:** `TASK-009`  |  **Unit Test:** `configure_ack_matches_serial`
  - **Done:** 正確保存 width/height/serial

- [x] **TASK-011 — 處理 wl_keyboard enter/leave 狀態**
  - **Dependencies:** `TASK-002`, `TASK-005`  |  **Unit Test:** `keyboard_focus_transitions`
  - **Done:** 失焦後無 key event 送到 PTY

- [x] **TASK-012 — 轉換 keysym 與實體 key code**
  - **Dependencies:** `TASK-011`  |  **Unit Test:** `keymap_translates_modifiers`
  - **Done:** 保留 Ctrl/Shift/Alt 與 key repeat flag

- [x] **TASK-013 — 純邏輯 key-repeat scheduler**
  - **Dependencies:** `TASK-006`, `TASK-012`  |  **Unit Test:** `key_repeat_stops_on_release`
  - **Done:** 按鍵放開或失焦後停止 repeat

- [x] **TASK-014 — 轉換 pointer 座標及 click event**
  - **Dependencies:** `TASK-010`  |  **Unit Test:** `pointer_coordinates_are_scaled`
  - **Done:** click 路由結果具備 surface/local coordinates

- [x] **TASK-015 — 轉換 logical / physical scale**
  - **Dependencies:** `TASK-010`  |  **Unit Test:** `scale_roundtrip_pixel_bounds`
  - **Done:** scale 變更唔會造成負數尺寸或 overflow

- [x] **TASK-016 — 記錄 dirty rectangles**
  - **Dependencies:** `TASK-010`  |  **Unit Test:** `damage_is_clipped_to_surface`
  - **Done:** 輸出 dirty rect 不超出 Window

- [x] **TASK-017 — frame callback 狀態機**
  - **Dependencies:** `TASK-016`, `TASK-006`  |  **Unit Test:** `frame_callback_does_not_busy_loop`
  - **Done:** 無 dirty state 唔要求新 frame

- [x] **TASK-018 — Wayland 連線中斷事件映射**
  - **Dependencies:** `TASK-008`  |  **Unit Test:** `disconnect_reports_typed_error`
  - **Done:** 可清楚停止 render 同回報連線錯誤

## C. PTY / Terminal Core

- [x] **TASK-019 — 建立 Shell argv，不用字串拼 shell command**
  - **Dependencies:** `TASK-007`  |  **Unit Test:** `shell_argv_is_not_reinterpreted`
  - **Done:** 特殊字元維持 argv 元素

- [x] **TASK-020 — 建立 terminal environment map**
  - **Dependencies:** `TASK-019`  |  **Unit Test:** `term_env_matches_supported_features`
  - **Done:** `TERM` / `COLORTERM` 不宣稱未支援能力

- [x] **TASK-021 — 透過 PTY adapter 啟動 Shell**
  - **Dependencies:** `TASK-005`, `TASK-019`, `TASK-020`  |  **Unit Test:** `pty_spawn_failure_is_isolated`
  - **Done:** Spawn 成功/失敗都有 typed result

- [x] **TASK-022 — 讀取 PTY output chunk stream**
  - **Dependencies:** `TASK-021`  |  **Unit Test:** `pty_read_preserves_byte_order`
  - **Done:** 分段讀取唔會遺失或重排 bytes

- [x] **TASK-023 — 向 PTY 送出 byte queue**
  - **Dependencies:** `TASK-021`  |  **Unit Test:** `pty_write_handles_partial_writes`
  - **Done:** partial write 後保留未寫 bytes

- [x] **TASK-024 — 處理 row/column resize**
  - **Dependencies:** `TASK-021`  |  **Unit Test:** `pty_resize_sends_correct_dimensions`
  - **Done:** 只在尺寸有效或改變時送 resize request

- [x] **TASK-025 — 將 child exit 映射到 Tab event**
  - **Dependencies:** `TASK-021`, `TASK-003`  |  **Unit Test:** `pty_exit_does_not_exit_app`
  - **Done:** 一個 child exit 唔影響其他 child

- [x] **TASK-026 — PTY byte stream → terminal core adapter**
  - **Dependencies:** `TASK-022`  |  **Unit Test:** `term_feed_handles_split_utf8`
  - **Done:** 分段 ANSI/UTF-8 input 產生一致 terminal state

- [x] **TASK-027 — 讀取 alt-screen / bracketed-paste mode**
  - **Dependencies:** `TASK-026`  |  **Unit Test:** `terminal_modes_track_sequences`
  - **Done:** 可查詢 core 當前 mode，供 clipboard/render 使用

- [x] **TASK-028 — 驗證 CJK、combining 字元 cell width**
  - **Dependencies:** `TASK-026`  |  **Unit Test:** `cjk_combining_cells_align`
  - **Done:** 全形中文字/組合字不錯位

- [x] **TASK-029 — 限制每 Tab scrollback lines**
  - **Dependencies:** `TASK-026`  |  **Unit Test:** `scrollback_discards_oldest_lines`
  - **Done:** 超額只淘汰最舊行，Memory 有界

## D. Rendering / Font

- [x] **TASK-030 — 定義 renderer 輸入/輸出資料結構**
  - **Dependencies:** `TASK-010`, `TASK-026`  |  **Unit Test:** `renderer_accepts_terminal_snapshot`
  - **Done:** renderer 與 PTY/Wayland I/O 解耦

- [x] **TASK-031 — cell coordinates 轉 pixel rectangles**
  - **Dependencies:** `TASK-030`, `TASK-015`  |  **Unit Test:** `cell_rect_rounding_is_stable`
  - **Done:** window size 改變後仍不重疊、不 overflow

- [x] **TASK-032 — 計算 monospace cell metrics**
  - **Dependencies:** `TASK-031`  |  **Unit Test:** `font_metrics_validate_dimensions`
  - **Done:** 無效 font size 會回報錯誤

- [x] **TASK-033 — 建立缺字 fallback 選擇邏輯**
  - **Dependencies:** `TASK-032`  |  **Unit Test:** `font_fallback_uses_cjk_candidate`
  - **Done:** 繁體中文字可選擇支援嘅 fallback font

- [x] **TASK-034 — 實作可限定大小嘅 glyph cache**
  - **Dependencies:** `TASK-032`  |  **Unit Test:** `glyph_cache_evicts_by_limit`
  - **Done:** cache 超過 budget 會淘汰舊項

- [x] **TASK-035 — Grid cell → draw command**
  - **Dependencies:** `TASK-030`, `TASK-034`  |  **Unit Test:** `draw_commands_preserve_colors`
  - **Done:** 文字、前景、背景不交換

- [x] **TASK-036 — Cursor draw command**
  - **Dependencies:** `TASK-035`  |  **Unit Test:** `cursor_shape_matches_mode`
  - **Done:** Block / Beam / Underline 位置正確

- [x] **TASK-037 — 獨立 selection/preedit overlay layer**
  - **Dependencies:** `TASK-035`  |  **Unit Test:** `overlay_does_not_change_grid`
  - **Done:** Preedit 顯示但不修改 PTY Grid

- [x] **TASK-038 — 只繪製可見 dirty content**
  - **Dependencies:** `TASK-017`, `TASK-035`  |  **Unit Test:** `hidden_or_clean_view_skips_draw`
  - **Done:** Idle 不反覆 Render；隱藏 Tab 不 Render

## E. Selection / 文字抽取

- [x] **TASK-039 — Mouse pixel → terminal cell 映射**
  - **Dependencies:** `TASK-031`, `TASK-014`  |  **Unit Test:** `hit_test_maps_cell_boundaries`
  - **Done:** Click 落在正確 row/col

- [x] **TASK-040 — Mouse drag selection range reducer**
  - **Dependencies:** `TASK-039`  |  **Unit Test:** `drag_selection_normalizes_direction`
  - **Done:** 由左至右／反向拖曳結果一致

- [x] **TASK-041 — Double-click word selection**
  - **Dependencies:** `TASK-040`  |  **Unit Test:** `double_click_selects_unicode_word`
  - **Done:** 中文及 ASCII 有清楚 word-boundary 策略

- [x] **TASK-042 — Triple-click line selection**
  - **Dependencies:** `TASK-040`  |  **Unit Test:** `triple_click_selects_logical_line`
  - **Done:** 完整選取對應 terminal line

- [x] **TASK-043 — Copy 時合併 soft-wrapped lines**
  - **Dependencies:** `TASK-040`, `TASK-026`  |  **Unit Test:** `copy_soft_wrap_does_not_add_newline`
  - **Done:** 軟折行唔額外加入 `\n`

- [x] **TASK-044 — Copy 時保留 hard line breaks**
  - **Dependencies:** `TASK-040`, `TASK-026`  |  **Unit Test:** `copy_hard_break_preserves_newline`
  - **Done:** 真實換行保留 `\n`

- [x] **TASK-045 — Selection 不切開 wide glyph**
  - **Dependencies:** `TASK-040`, `TASK-028`  |  **Unit Test:** `selection_preserves_fullwidth_glyph`
  - **Done:** 選中文字不產生半個 cell 或破字

- [x] **TASK-046 — Selection 狀態與 Screen/Tab 隔離**
  - **Dependencies:** `TASK-040`, `TASK-002`  |  **Unit Test:** `selection_is_scoped_to_tab`
  - **Done:** 不同 Tab 選區互不影響

## F. Clipboard / Copy & Paste

- [x] **TASK-047 — 定義 Clipboard state、owner、offer ID**
  - **Dependencies:** `TASK-002`, `TASK-005`  |  **Unit Test:** `clipboard_state_rejects_stale_offer`
  - **Done:** 舊 offer 唔覆蓋新 owner

- [x] **TASK-048 — 建立 text MIME selection 規則**
  - **Dependencies:** `TASK-047`  |  **Unit Test:** `mime_prefers_utf8_text`
  - **Done:** 優先用 UTF-8 text，缺少時可 fallback

- [x] **TASK-049 — 處理 Wayland seat serial validity**
  - **Dependencies:** `TASK-047`, `TASK-011`  |  **Unit Test:** `clipboard_serial_requires_input_event`
  - **Done:** 無有效 serial 時不可假裝成功 set_selection

- [x] **TASK-050 — 建立 wl_data_source request sequence**
  - **Dependencies:** `TASK-048`, `TASK-049`  |  **Unit Test:** `data_source_advertises_text_mime`
  - **Done:** Copy 時對外提供正確 MIME

- [x] **TASK-051 — 向 Clipboard FD 寫資料**
  - **Dependencies:** `TASK-050`  |  **Unit Test:** `clipboard_write_handles_short_write`
  - **Done:** partial write、EINTR 和 peer-close 安全處理

- [x] **TASK-052 — 從 wl_data_offer event 建立可接收 offer**
  - **Dependencies:** `TASK-047`  |  **Unit Test:** `data_offer_tracks_formats`
  - **Done:** 能保存 clipboard format / cancellation

- [x] **TASK-053 — 從 Clipboard FD 讀取文字**
  - **Dependencies:** `TASK-052`, `TASK-048`  |  **Unit Test:** `clipboard_read_handles_partial_utf8`
  - **Done:** 分段 UTF-8 唔會被錯誤切開

- [x] **TASK-054 — 限制 Paste input size 並回報錯誤**
  - **Dependencies:** `TASK-053`  |  **Unit Test:** `clipboard_read_limit_is_explicit`
  - **Done:** 超額拒絕而非靜默截斷

- [x] **TASK-055 — 取消或失效 offer 時停止讀取**
  - **Dependencies:** `TASK-053`  |  **Unit Test:** `clipboard_cancel_drops_pending_transfer`
  - **Done:** 舊 FD 不再寫入 active Tab

- [x] **TASK-056 — Ctrl+Shift+C 只在有 selection 時複製**
  - **Dependencies:** `TASK-046`, `TASK-050`  |  **Unit Test:** `copy_shortcut_requires_selection`
  - **Done:** 冇 selection 時不產生錯誤 clipboard ownership

- [x] **TASK-057 — Ctrl+Shift+V 產生 PasteIntent**
  - **Dependencies:** `TASK-052`, `TASK-011`  |  **Unit Test:** `paste_shortcut_routes_to_focused_tab`
  - **Done:** Shortcut 不會當作 Shell 普通文字

- [x] **TASK-058 — Paste 保留 UTF-8、多行與空格**
  - **Dependencies:** `TASK-053`, `TASK-023`  |  **Unit Test:** `paste_preserves_utf8_and_newlines`
  - **Done:** 繁體中文、LF、tabs 不被無意改寫

- [x] **TASK-059 — Paste target 綁定發起時嘅 TabId**
  - **Dependencies:** `TASK-057`, `TASK-002`  |  **Unit Test:** `paste_never_switches_target_mid_transfer`
  - **Done:** 切 Tab 時唔將 Paste 送錯 Shell

- [x] **TASK-060 — Tab close / focus lost 後取消 pending Paste**
  - **Dependencies:** `TASK-059`  |  **Unit Test:** `paste_to_closed_tab_is_cancelled`
  - **Done:** 不向已關閉 Tab 或新 Tab 發送殘留輸入

- [x] **TASK-061 — 只在 terminal mode 開啟時包 bracketed paste**
  - **Dependencies:** `TASK-027`, `TASK-058`  |  **Unit Test:** `bracketed_paste_wraps_exactly_once`
  - **Done:** 啟用輸出前後 delimiter；無啟用時不亂加

- [x] **TASK-062 — 無 bracketed mode 時對多行 Paste 作安全提示**
  - **Dependencies:** `TASK-058`, `TASK-027`  |  **Unit Test:** `multiline_paste_requires_confirmation`
  - **Done:** 避免未經確認嘅多行 Paste；不聲稱能阻止所有 Shell 執行

- [x] **TASK-063 — 偵測 primary-selection protocol 可用性**
  - **Dependencies:** `TASK-008`  |  **Unit Test:** `primary_selection_capability_is_optional`
  - **Done:** 缺少 protocol 時正常使用一般 Clipboard

- [x] **TASK-064 — Primary Selection state 與 Clipboard 分離**
  - **Dependencies:** `TASK-063`, `TASK-047`  |  **Unit Test:** `primary_selection_does_not_replace_clipboard`
  - **Done:** Mouse selection / Copy 兩套 owner 狀態互不覆寫

- [x] **TASK-065 — Middle-click 產生 Primary PasteIntent**
  - **Dependencies:** `TASK-064`, `TASK-014`  |  **Unit Test:** `middle_click_reads_primary_only`
  - **Done:** Middle-click 唔讀錯一般 Clipboard

- [x] **TASK-066 — 拒絕預設 OSC 52 Clipboard Read**
  - **Dependencies:** `TASK-026`  |  **Unit Test:** `osc52_read_is_denied_by_default`
  - **Done:** PTY 輸出唔可偷偷讀系統 Clipboard

- [x] **TASK-067 — OSC 52 Write 經 opt-in policy**
  - **Dependencies:** `TASK-026`  |  **Unit Test:** `osc52_write_needs_explicit_opt_in`
  - **Done:** 未 opt-in 時不覆寫 Clipboard

- [x] **TASK-068 — OSC 52 Base64 payload 設上限**
  - **Dependencies:** `TASK-067`  |  **Unit Test:** `osc52_rejects_oversized_base64`
  - **Done:** 超額/壞編碼不造成無界 allocation

## G. Fcitx5 / Wayland `text-input-v3`

- [x] **TASK-069 — 偵測 text-input-v3，建立 seat-scoped state**
  - **Dependencies:** `TASK-008`  |  **Unit Test:** `ime_capability_does_not_require_gtk`
  - **Done:** 冇 protocol 時仍可普通英文輸入

- [x] **TASK-070 — IME enter/leave focus reducer**
  - **Dependencies:** `TASK-069`, `TASK-011`  |  **Unit Test:** `ime_focus_matches_surface`
  - **Done:** 只接受持有 focus 嘅 Surface IME events

- [x] **TASK-071 — `enable/disable` 與 commit request 排序**
  - **Dependencies:** `TASK-070`  |  **Unit Test:** `ime_enable_disable_requests_ordered`
  - **Done:** 正確發出 Wayland text-input state changes

- [x] **TASK-072 — 累積 Preedit/Commit，`done` 時原子套用**
  - **Dependencies:** `TASK-071`  |  **Unit Test:** `ime_done_applies_staged_events`
  - **Done:** `done` 前唔送半套更新入 PTY

- [x] **TASK-073 — 保存 preedit text，不送 PTY**
  - **Dependencies:** `TASK-072`, `TASK-037`  |  **Unit Test:** `preedit_never_writes_to_pty`
  - **Done:** 候選字前文字只畫 overlay

- [x] **TASK-074 — commit_string UTF-8 寫入 PTY 一次**
  - **Dependencies:** `TASK-072`, `TASK-023`  |  **Unit Test:** `ime_commit_is_written_once`
  - **Done:** 同一 commit 不重複、不漏寫

- [x] **TASK-075 — 安全處理 delete_surrounding_text**
  - **Dependencies:** `TASK-072`  |  **Unit Test:** `ime_delete_does_not_inject_backspace`
  - **Done:** 未設定 surrounding text 時唔注入 Backspace

- [x] **TASK-076 — 計算 cursor rectangle (surface-local)**
  - **Dependencies:** `TASK-031`, `TASK-073`  |  **Unit Test:** `ime_cursor_rect_tracks_text_cell`
  - **Done:** IME candidate anchors 對應目前 Cursor

- [x] **TASK-077 — Scale/Resize 時更新 cursor rectangle**
  - **Dependencies:** `TASK-076`, `TASK-015`  |  **Unit Test:** `ime_cursor_rect_recomputes_after_resize`
  - **Done:** 視窗變更後 IME 座標正確

- [x] **TASK-078 — focus epoch 擋掉舊 IME transaction**
  - **Dependencies:** `TASK-070`, `TASK-074`  |  **Unit Test:** `stale_ime_transaction_is_ignored`
  - **Done:** 焦點已轉移時不可誤 Commit 去其他 Tab

- [x] **TASK-079 — 分離 IME 消費 key 與一般 PTY key**
  - **Dependencies:** `TASK-012`, `TASK-072`  |  **Unit Test:** `ime_key_is_not_sent_twice`
  - **Done:** 中文組字唔重複輸入 key/character

- [x] **TASK-080 — Tab 切換時取消舊 preedit**
  - **Dependencies:** `TASK-078`, `TASK-002`  |  **Unit Test:** `ime_preedit_does_not_cross_tab`
  - **Done:** 轉 Tab 後唔保留舊 Tab 組字

- [x] **TASK-081 — IME unavailable/restart 狀態復原**
  - **Dependencies:** `TASK-071`  |  **Unit Test:** `ime_restart_keeps_normal_keyboard`
  - **Done:** Fcitx5 重啟唔令一般 keyboard 失效

- [x] **TASK-082 — 保留正常 IME switch shortcut 路徑**
  - **Dependencies:** `TASK-079`  |  **Unit Test:** `ime_toggle_key_is_not_swallowed`
  - **Done:** 按輸入法切換鍵唔被 Terminal 自行佔用

## H. Native GUI Tabs

- [x] **TASK-083 — Tab registry 保存不同 `TabId` 狀態**
  - **Dependencies:** `TASK-002`  |  **Unit Test:** `tab_registry_keeps_unique_entries`
  - **Done:** 每 Tab 有獨立 Terminal/PTY/Selection state

- [x] **TASK-084 — New Tab event 建立唯一 state + spawn effect**
  - **Dependencies:** `TASK-083`, `TASK-021`  |  **Unit Test:** `new_tab_emits_single_spawn`
  - **Done:** 按一次只開一個 Tab

- [x] **TASK-085 — Active Tab 變更 reducer**
  - **Dependencies:** `TASK-083`  |  **Unit Test:** `tab_switch_updates_active_id`
  - **Done:** 只更改目標 Tab，其他 state 原樣保留

- [x] **TASK-086 — Next/Previous Tab wrap-around**
  - **Dependencies:** `TASK-085`  |  **Unit Test:** `tab_cycle_wraps_at_ends`
  - **Done:** 切換順序有確定結果

- [x] **TASK-087 — Close Tab 只清理所屬 PTY**
  - **Dependencies:** `TASK-083`, `TASK-025`  |  **Unit Test:** `close_tab_does_not_kill_other_pty`
  - **Done:** 退出一個 Tab 不影響其餘 Shell

- [x] **TASK-088 — Tab Bar item rectangles + hit test**
  - **Dependencies:** `TASK-031`, `TASK-083`  |  **Unit Test:** `tab_bar_hit_test_selects_correct_tab`
  - **Done:** Mouse click 可正確識別 Tab

- [x] **TASK-089 — Tab Title 顯示與安全長度截斷**
  - **Dependencies:** `TASK-083`  |  **Unit Test:** `tab_title_is_sanitized`
  - **Done:** 不可信 Escape/控制字元不直接顯示

- [x] **TASK-090 — Inactive Tab 持續更新 PTY/Terminal state**
  - **Dependencies:** `TASK-085`, `TASK-026`  |  **Unit Test:** `inactive_tab_drains_output`
  - **Done:** 隱藏 Tab 不阻塞 child process

- [x] **TASK-091 — 只 Render Active Tab**
  - **Dependencies:** `TASK-085`, `TASK-038`  |  **Unit Test:** `only_active_tab_is_rendered`
  - **Done:** 切 Tab 時刷新，Idle 隱藏 Tab 不 repaint

- [x] **TASK-092 — Tab switch 時 Clipboard route 保持隔離**
  - **Dependencies:** `TASK-085`, `TASK-059`  |  **Unit Test:** `copy_paste_targets_original_tab`
  - **Done:** Pending Paste 唔混入另一個 Tab

- [x] **TASK-093 — Tab switch 時 IME route 保持隔離**
  - **Dependencies:** `TASK-085`, `TASK-080`  |  **Unit Test:** `ime_commit_targets_correct_tab`
  - **Done:** Preedit/Commit 唔跨 Tab

## I. Configuration / Resource Policy

- [x] **TASK-094 — TOML Config default values**
  - **Dependencies:** `TASK-001`  |  **Unit Test:** `config_defaults_are_valid`
  - **Done:** 無 config file 仍能啟動

- [x] **TASK-095 — Font family/size config 驗證**
  - **Dependencies:** `TASK-094`  |  **Unit Test:** `config_rejects_invalid_font_size`
  - **Done:** 無效數值明確報錯

- [x] **TASK-096 — Keyboard bindings conflict 驗證**
  - **Dependencies:** `TASK-094`  |  **Unit Test:** `config_detects_duplicate_shortcuts`
  - **Done:** Paste、IME、Tab shortcut 不意外重疊

- [x] **TASK-097 — Scrollback / Clipboard / Glyph budgets**
  - **Dependencies:** `TASK-094`  |  **Unit Test:** `config_limits_are_bounded`
  - **Done:** 無效/極端值回報錯誤

- [x] **TASK-098 — 損壞 Config 唔令 App 無提示退出**
  - **Dependencies:** `TASK-094`  |  **Unit Test:** `invalid_config_returns_diagnostic`
  - **Done:** 指出設定檔與錯誤，但不自動改檔

## J. Security / Reliability / Performance

- [x] **TASK-099 — 限制不可信 OSC payload 長度**
  - **Dependencies:** `TASK-026`  |  **Unit Test:** `oversized_osc_is_rejected_safely`
  - **Done:** 過長 sequence 不引致無界 allocation

- [x] **TASK-100 — Hyperlink 只經 user action 開啟**
  - **Dependencies:** `TASK-026`  |  **Unit Test:** `hyperlink_does_not_auto_execute`
  - **Done:** PTY 輸出唔可直接執行指令或開網址

- [x] **TASK-101 — Logs 對 Keyboard/Clipboard/PTY text 進行 redaction**
  - **Dependencies:** `TASK-007`  |  **Unit Test:** `logs_do_not_include_sensitive_content`
  - **Done:** 預設日誌不洩漏輸入字串

- [x] **TASK-102 — PTY flood 事件處理設 batching/budget**
  - **Dependencies:** `TASK-022`, `TASK-017`  |  **Unit Test:** `pty_flood_is_bounded_per_tick`
  - **Done:** 大量輸出不令 UI 永遠無機會處理輸入

- [x] **TASK-103 — 非預期 child 退出只更新對應 Tab**
  - **Dependencies:** `TASK-025`, `TASK-083`  |  **Unit Test:** `unexpected_exit_is_per_tab`
  - **Done:** 單個 Shell crash 不會令 App crash

- [x] **TASK-104 — 無 dirty output 時禁止固定頻率 redraw**
  - **Dependencies:** `TASK-017`, `TASK-038`  |  **Unit Test:** `idle_does_not_schedule_unneeded_frames`
  - **Done:** event-loop 無 busy spin

- [x] **TASK-105 — 資源計算按 Tab 分配、有上限**
  - **Dependencies:** `TASK-083`, `TASK-097`  |  **Unit Test:** `tab_budget_rejects_overallocation`
  - **Done:** 新增 Tab 不造成無界 cache

- [x] **TASK-106 — Terminal/Clipboard/IME parser fuzz fixtures**
  - **Dependencies:** `TASK-099`, `TASK-048`, `TASK-072`  |  **Unit Test:** `malformed_input_never_panics`
  - **Done:** 預設 fuzz seed + property unit tests 無 panic

- [x] **TASK-107 — App side network/telemetry capability invariant**
  - **Dependencies:** `TASK-001`  |  **Unit Test:** `app_telemetry_is_disabled_by_design`
  - **Done:** Terminal 自身不主動上報資料；child process 不在此保證內

## K. Kitty Keyboard Protocol（基本功能完成後）

- [x] **TASK-108 — 定義 Kitty keyboard enhancement flags**
  - **Dependencies:** `TASK-027`  |  **Unit Test:** `kitty_flags_roundtrip`
  - **Done:** flags 可解析與序列化

- [x] **TASK-109 — 處理 Kitty keyboard query/response**
  - **Dependencies:** `TASK-108`  |  **Unit Test:** `kitty_query_reports_current_flags`
  - **Done:** query 只回報已支援 modes

- [x] **TASK-110 — 編碼普通及 modified key events**
  - **Dependencies:** `TASK-108`, `TASK-012`  |  **Unit Test:** `kitty_encoder_handles_modified_enter`
  - **Done:** 不破壞 legacy keyboard 兼容

- [x] **TASK-111 — 編碼 press/repeat/release**
  - **Dependencies:** `TASK-110`  |  **Unit Test:** `kitty_key_event_types_are_distinct`
  - **Done:** Mode 開啟時分清 press/repeat/release

- [x] **TASK-112 — push/pop keyboard mode stack + cap**
  - **Dependencies:** `TASK-108`  |  **Unit Test:** `kitty_stack_is_bounded`
  - **Done:** 不能用 Escape 無限增長

- [x] **TASK-113 — Main/Alternate Screen 各自 mode stack**
  - **Dependencies:** `TASK-112`, `TASK-027`  |  **Unit Test:** `kitty_mode_stack_is_screen_scoped`
  - **Done:** 兩個 Screen 切換時狀態不污染

- [x] **TASK-114 — Kitty encoder 不重發 IME commit**
  - **Dependencies:** `TASK-110`, `TASK-079`  |  **Unit Test:** `kitty_encoder_skips_ime_consumed_text`
  - **Done:** 中文輸入不重複

## L. Kitty Graphics Protocol（Keyboard 之後）

- [x] **TASK-115 — 有界 Kitty APC header parser**
  - **Dependencies:** `TASK-099`  |  **Unit Test:** `kitty_apc_parser_rejects_invalid_header`
  - **Done:** 壞 header / 超長序列無 panic

- [x] **TASK-116 — 合併 direct transmission chunks**
  - **Dependencies:** `TASK-115`  |  **Unit Test:** `kitty_chunks_reassemble_in_order`
  - **Done:** 不完整 chunk 不 Render

- [x] **TASK-117 — 解碼 Direct PNG / RGBA payload**
  - **Dependencies:** `TASK-116`  |  **Unit Test:** `kitty_direct_payload_checks_dimensions`
  - **Done:** 拒絕非法 dimensions / formats

- [x] **TASK-118 — 限制 image bytes / pixel count**
  - **Dependencies:** `TASK-117`, `TASK-097`  |  **Unit Test:** `kitty_image_budget_limits_allocations`
  - **Done:** 超額拒絕而非 OOM

- [x] **TASK-119 — Image ID 與 Placement state**
  - **Dependencies:** `TASK-118`  |  **Unit Test:** `kitty_image_ids_do_not_collide`
  - **Done:** 不同 images/placements 不互相覆蓋

- [x] **TASK-120 — 刪除 image/placement 並釋放資源**
  - **Dependencies:** `TASK-119`  |  **Unit Test:** `kitty_delete_releases_memory`
  - **Done:** 刪除後 budget 可回收

- [x] **TASK-121 — 預設拒絕 file/temp/shared-memory transport**
  - **Dependencies:** `TASK-115`  |  **Unit Test:** `kitty_file_transport_is_disabled`
  - **Done:** PTY output 不可令 Terminal 讀取本機檔案

## M. Packaging / Public Verification

- [x] **TASK-122 — 產生可逆 user-local / `/usr/local` install paths**
  - **Dependencies:** `TASK-094`  |  **Unit Test:** `install_paths_do_not_overwrite_system_files`
  - **Done:** 安裝/移除範圍限 Ptyra 自己檔案

- [x] **TASK-123 — 生成與已實作能力一致嘅 terminfo**
  - **Dependencies:** `TASK-027`  |  **Unit Test:** `terminfo_does_not_claim_unsupported_features`
  - **Done:** Kitty 未完成前不宣稱 Kitty 全功能

- [x] **TASK-124 — Desktop entry schema/command 檢查**
  - **Dependencies:** `TASK-122`  |  **Unit Test:** `desktop_entry_points_to_ptyra`
  - **Done:** Desktop launcher 無任意 Shell evaluation

## N. Native Runtime Integration（2026-11-05 已批准）

- [x] **TASK-125 — 啟動真正 Wayland 視窗並正常關閉**
  - **Dependencies:** `TASK-009`, `TASK-010`, `TASK-017`, `TASK-018`, `TASK-094` | **Unit Test:** `runtime_window_waits_for_configure`
  - **Done:** main 連接 compositor；configure/ack 後提交有界 SHM buffer；無 dirty state 時阻塞等待；close/disconnect 正常退出；隔離 compositor 驗證真正視窗。

- [x] **TASK-126 — 將字形與 terminal grid 畫到視窗**
  - **Dependencies:** `TASK-125`, `TASK-028`, `TASK-032`, `TASK-033` | **Unit Test:** `runtime_raster_draws_terminal_cells`
  - **Done:** 載入實際字型，bounded rasterization 呈現 grid、顏色及 cursor；真 compositor screenshot 驗證可見文字。

- [x] **TASK-127 — Shell PTY output 接入 runtime 畫面**
  - **Dependencies:** `TASK-126`, `TASK-021`, `TASK-022`, `TASK-024`, `TASK-025`, `TASK-026` | **Unit Test:** `runtime_pty_output_updates_grid`
  - **Done:** 啟動 Shell；event-driven PTY read 更新畫面；resize 同步 grid/PTY；退出時回收 child；真 PTY 與 compositor 驗證。

- [x] **TASK-128 — Keyboard 輸入接入互動 Shell**
  - **Dependencies:** `TASK-127`, `TASK-011`, `TASK-012`, `TASK-013`, `TASK-023`, `TASK-110` | **Unit Test:** `runtime_keyboard_routes_to_shell`
  - **Done:** 真 Wayland keymap/focus/modifiers/repeat 接駁現有 encoder 同 PTY queue；失焦停止輸入；Enter、Backspace、arrows、Ctrl+C 可用；真 compositor/PTY 驗證互動指令。

呢四項只交付單視窗、單 Shell 嘅 runtime；Clipboard、IME、Tabs、Kitty graphics runtime 接線仍須另外驗收。

- [x] **TASK-129 — 接通單視窗 Fcitx5 中文輸入（2026-11-13 完成單 Tab 驗收）**
  - **Dependencies:** `TASK-069`–`TASK-082`, `TASK-126`, `TASK-128` | **Unit Test:** `runtime_ime_commits_to_shell`
  - **Done:** 綁定 seat-scoped text-input-v3；focus 控制 enable/disable；done 後只送一次 UTF-8 commit 到原本 PTY；preedit 只畫 overlay；候選字 anchor 跟 cursor/resize；保留 compositor/IME shortcut ownership；失焦清除 pending/preedit；無 IME 時英文輸入正常。Mock sequence、workspace regression 同隔離 Sway/Fcitx5 integration 分開報告；實際 desktop 候選視窗位置仍須人工驗收。
  - **Expected files:** `src/runtime.rs`, `src/runtime/ime.rs`, `src/runtime/keyboard.rs`, `src/runtime/raster.rs`, `Cargo.toml`, `Cargo.lock`, dependency invariant test、native IME test 同 verification docs。重用現有 IME/PTY/overlay 模組；不修改系統設定。

## Missing Feature / Runtime Backlog（2026-11-06 核對）

以下係按 `SCOPE.md` 同目前 source 補回嘅缺漏，**只批准記錄，唔代表已批准實作或完成驗收**。`TASK-001`–`TASK-128` 嘅 `[x]` 保留原本列明嘅 library / runtime 範圍；唔可以將 pure model、fake test 或獨立 adapter 當成整個產品已接通。當時 `TASK-129` 有未提交實作同隔離測試紀錄，但 desktop 候選視窗未驗收。2026-11-13 使用者確認第一個 Tab 全部正常，完整 regression 通過後改為 `[x]`；新 Tab 中文輸入問題仍由 TASK-175 處理。

**核對依據 / Coverage：**

- `src/runtime.rs` 仍持有單一 `Terminal` / `PtySession`，固定 `TabId(1)`；未接 `TabRegistry`、pointer、Clipboard 或 output scale。對應 O、P、Q、T。
- `src/runtime/keyboard.rs` 未使用 config bindings，encoder flags 固定為 empty；`src/terminal.rs` 未接 terminal reply events，runtime 未取走 `take_keyboard_reply()`。對應 O、S、W。
- `src/selection.rs` / `src/clipboard*.rs` / `src/tabs*.rs` 已有 reducers、FD helpers 同 routing policy，但未連到真 GUI events；`PendingPaste::cancel_for_tab` 有 partial framing 未解決註記。對應 P、Q。
- `src/terminal.rs` 有 history cap，未提供 runtime scroll 操作；`src/runtime/raster.rs` 未按 display offset 畫 history。對應 R。
- `src/runtime/raster.rs` 使用 scale=1、regular font、固定 palette，同整幅 buffer redraw；`src/renderer/overlay.rs` / runtime preedit 只畫一行。對應 T、U。
- `src/config.rs` 已載入 fonts / bindings / caps，但未有 basic colors 或 OSC 52 write opt-in；部分 caps 未有對應 runtime consumer。對應 Q、T、V。
- `src/kitty/protocol.rs` 支援旗標仍為空，reply queue 有 32 項上限；`src/kitty/graphics/*` 未連到 PTY stream、command dispatcher 或 renderer。對應 W、X。
- `src/install.rs` 只產生 paths / preflight / uninstall plan；assets 已存在，未有真正安裝及回滾 adapter。對應 Y。
- `README.md` 嘅 headless Sway/Fcitx5 證據有平台限制；實際 Ubuntu/Sway/Fcitx5、Firefox/Kitty、多 Tabs、AMD/Mesa、效能及 soak gates 未完成。對應 Z 同下面 Acceptance Matrix，唔另造「unit test 已驗收」狀態。

每個新增 TASK 只交付列明行為，重用現有模組；Unit Test 名稱係待實作測試，**唔係已存在或已通過**。Dependencies 係必要條件，唔係批量實作授權。涉及 native 路徑嘅 Done 同時需要對應隔離 integration evidence；最終 desktop gates 仍獨立保留。Kitty Keyboard / Graphics 依 `SCOPE.md` 喺基本 Terminal、Clipboard、IME 同 Tabs 完成後先實作，唔阻擋基本功能交付。

TASK-130–140 其後獲使用者明確 APPROVE 實作、更新 checkbox 同逐項 commit；驗證紀錄見 `VERIFICATION.md`。TASK-129 保持未完成。TASK-141–199 其後亦獲使用者明確 APPROVE 實作、更新 checkbox 同逐項 commit；只在各自依賴同驗證完成後勾選，真 desktop acceptance 仍獨立保留。

## O. Runtime Shortcuts / Native GUI Tabs

- [x] **TASK-130 — 將已設定 shortcuts 接入 runtime action router**
  - **Dependencies:** `TASK-096`, `TASK-128` | **Unit Test:** `runtime_bindings_route_actions_once`
  - **Done:** 使用 config bindings 產生 Copy/Paste/New/Close/Next/Previous action；press 只觸發一次，相關 release/repeat 唔漏入 Shell；未匹配按鍵保留原路徑；IME toggle 仍由 compositor/IME 擁有。未接通 action 要明確不可用，唔假裝成功。

- [x] **TASK-131 — Runtime 新 Tab 建立獨立 Shell session**
  - **Dependencies:** `TASK-084`, `TASK-105`, `TASK-127`, `TASK-130` | **Unit Test:** `runtime_new_tab_spawns_one_session`
  - **Done:** 由 `TabRegistry` 管理 runtime，包括第一個 Tab；一次 NewTab 只 spawn 一個 PTY，獨立 grid/history/selection/title；套用 scrollback/tab caps，spawn 失敗只回滾新 Tab，唔影響原 Shell。

- [x] **TASK-132 — 將多個 PTY 接入同一 poll loop**
  - **Dependencies:** `TASK-090`, `TASK-102`, `TASK-131` | **Unit Test:** `runtime_multi_pty_poll_is_fair`
  - **Done:** 依 ready FD 同 TabId drain/flush 對應 session；inactive Tab 繼續收 output；設每輪總 budget 同公平輪轉，flood 唔餓死 keyboard/Wayland/其他 PTY，idle 唔忙等。

- [x] **TASK-133 — Runtime 切換 active Tab 同 keyboard target**
  - **Dependencies:** `TASK-085`, `TASK-086`, `TASK-091`, `TASK-130`, `TASK-131` | **Unit Test:** `runtime_tab_switch_retargets_keyboard`
  - **Done:** Next/Previous/direct activation 更新唯一 active Tab；取消舊 repeat，重新綁定 focus epoch；keyboard 只寫新 target，renderer 只畫 active grid；保留其他 Tab state，切換唔新開 Shell。

- [x] **TASK-134 — Runtime 關 Tab 只清理所屬 session**
  - **Dependencies:** `TASK-087`, `TASK-131`, `TASK-133` | **Unit Test:** `runtime_close_tab_preserves_other_sessions`
  - **Done:** CloseTab 移除對應 FD、回收 child 同該 Tab resources；只選一個有效 successor；last Tab 關閉有明確退出行為；重複/stale close 唔誤殺其他 Shell，ID 不重用。

- [x] **TASK-135 — Child exit / EOF 只更新對應 runtime Tab**
  - **Dependencies:** `TASK-103`, `TASK-132`, `TASK-134` | **Unit Test:** `runtime_child_exit_is_per_tab`
  - **Done:** drain 最後 output 後按已記錄 exit policy 處理該 Tab，保留 exit metadata；唔再以任何一個 EOF 停止整個 app；其餘 Shell、pending output 同 UI 繼續運作。

- [x] **TASK-136 — Resize 同步每 Tab grid / PTY / reservation**
  - **Dependencies:** `TASK-024`, `TASK-105`, `TASK-131` | **Unit Test:** `runtime_resize_updates_tab_budgets`
  - **Done:** 以實際 terminal content area 計算 rows/columns，扣除 Tab Bar；active/inactive Tab 尺寸及 cell reservation 一致；超額 resize 不造成無界 allocation 或污染其他 Tab，保留有效狀態並回報 metadata。

- [x] **TASK-137 — 畫出真正 GUI Tab Bar**
  - **Dependencies:** `TASK-088`, `TASK-089`, `TASK-126`, `TASK-131`, `TASK-136` | **Unit Test:** `runtime_tab_bar_layout_reserves_content_area`
  - **Done:** 一個 native Window 畫出 labels 同 active 狀態，唔用 Sway tabbed/tmux 代替；Tab Bar 唔覆蓋 terminal rows；窄視窗/多 Tabs 有有界顯示策略，全部 Tabs 仍可透過切換操作到達。

- [x] **TASK-138 — Tab Bar pointer click 切換目標 Tab**
  - **Dependencies:** `TASK-133`, `TASK-137`, `TASK-140` | **Unit Test:** `runtime_tab_bar_click_selects_exact_tab`
  - **Done:** 實際 pointer press 經同一 layout hit-test 只選中一個 Tab；Tab Bar click 唔變成 terminal selection/mouse report；resize 或 stale target 唔切錯 Tab。

- [x] **TASK-139 — OSC title 接入 Tab label 同 window title**
  - **Dependencies:** `TASK-089`, `TASK-131`, `TASK-137` | **Unit Test:** `runtime_titles_are_sanitized_and_tab_scoped`
  - **Done:** drain 各 terminal title/reset events，過濾控制字元同長度後更新所屬 label；active Tab title 更新 toplevel；hidden Tab 唔改 active title，output 永不成為可執行指令。

## P. Pointer / Selection Runtime

- [x] **TASK-140 — 綁定 Wayland pointer 並保留事件 serial**
  - **Dependencies:** `TASK-014`, `TASK-049`, `TASK-125` | **Unit Test:** `runtime_pointer_lifecycle_preserves_serials`
  - **Done:** seat pointer capability 加入/移除、enter/leave、motion/button/axis 轉成有 target 嘅 events；保留有效 input serial，正確轉換 surface coordinates；移除/失焦取消 drag，stale surface event 不操作新 target。

- [x] **TASK-141 — 拖曳選取接入目前 Tab / Screen**
  - **Dependencies:** `TASK-039`, `TASK-040`, `TASK-045`, `TASK-046`, `TASK-140` | **Unit Test:** `runtime_drag_selects_whole_glyphs`
  - **Done:** 真 press/motion/release 更新原 target selection，正反方向同 CJK/combining 結果一致；拖出邊界有明確 clip/cancel 行為，唔產生 PTY text 或跨 Tab 選區。

- [x] **TASK-142 — Double / Triple click 接入選字選行**
  - **Dependencies:** `TASK-006`, `TASK-041`, `TASK-042`, `TASK-141` | **Unit Test:** `runtime_click_count_selects_word_or_line`
  - **Done:** 可注入 clock 嘅 click-count 判斷驅動現有 word/logical-line selection；超時、位移、Tab/Screen 改變重設 count；真操作測中文、ASCII 同 soft-wrapped line。

- [x] **TASK-143 — 將 runtime selection 畫成獨立 overlay**
  - **Dependencies:** `TASK-037`, `TASK-126`, `TASK-141` | **Unit Test:** `runtime_selection_overlay_matches_range`
  - **Done:** 真選區可見，wide glyph highlight 完整；選區改變/清除只更新畫面，唔改 terminal text；選區 state 同 renderer snapshot 接通，唔只測獨立 reducer。

- [x] **TASK-144 — Selection 跟隨 screen / resize / output lifecycle**
  - **Dependencies:** `TASK-046`, `TASK-131`, `TASK-136`, `TASK-141` | **Unit Test:** `runtime_selection_survives_only_valid_anchors`
  - **Done:** main/alt screen 各自隔離；resize/reflow、內容淘汰、Tab close 按明確 anchor policy 更新或失效選區；唔將舊 row/column 選區套到無關文字，stale drag 不可重建已清除選區。

## Q. Wayland Clipboard / Primary Selection Runtime

- [x] **TASK-145 — 綁定 seat-scoped Wayland data device**
  - **Dependencies:** `TASK-047`, `TASK-049`, `TASK-125`, `TASK-140` | **Unit Test:** `runtime_data_device_tracks_seat_lifecycle`
  - **Done:** 建立/銷毀 `wl_data_device_manager` / device，同 protocol objects 對應 library IDs；保留 keyboard/pointer 有效 serial；seat/global 移除清理 pending state，缺 protocol 時唔 crash 或宣稱 Clipboard 可用。

- [x] **TASK-146 — Copy shortcut 發佈真 Wayland selection owner**
  - **Dependencies:** `TASK-043`, `TASK-044`, `TASK-050`, `TASK-056`, `TASK-130`, `TASK-141`, `TASK-145` | **Unit Test:** `runtime_copy_publishes_selected_text_only`
  - **Done:** 有有效選區/serial 先建立 `wl_data_source`、宣告 text MIME 同 set_selection；UTF-8、tabs、空格、hard/soft wrap 照原文抽取；冇選區唔清空外部 Clipboard，source cancellation 撤銷相應 ownership。

- [x] **TASK-147 — Clipboard send FD 接入非阻塞 event loop**
  - **Dependencies:** `TASK-051`, `TASK-146` | **Unit Test:** `runtime_clipboard_send_resumes_partial_writes`
  - **Done:** source send request 用現有 bounded writer，poll writable FD；處理 short write/EINTR/EAGAIN/EPIPE/cancel；限制同時 transfer 數量同 work budget，結束時關 FD，Clipboard client 唔可卡住 UI。

- [x] **TASK-148 — 接收真 data offer / selection lifecycle**
  - **Dependencies:** `TASK-048`, `TASK-052`, `TASK-055`, `TASK-145` | **Unit Test:** `runtime_clipboard_offers_ignore_stale_objects`
  - **Done:** MIME events、selection replacement/None、owner 消失同 object destroy 更新正確 offer ID；用固定 text MIME 次序；未知、非文字或 stale offer 不誤當新 Clipboard。

- [x] **TASK-149 — Paste receive FD 接入有界非阻塞讀取**
  - **Dependencies:** `TASK-053`, `TASK-054`, `TASK-055`, `TASK-148` | **Unit Test:** `runtime_clipboard_receive_is_bounded_and_cancellable`
  - **Done:** 發出正確 offer.receive，FD 由 poll 驅動；partial UTF-8/EOF/EINTR/EAGAIN、失效 offer 同 owner 消失有確定結果；使用 config clipboard cap，超額拒絕唔靜默截斷，取消後釋放 FD/payload。

- [x] **TASK-150 — Paste action 寫入原 Tab PTY queue**
  - **Dependencies:** `TASK-057`, `TASK-058`, `TASK-059`, `TASK-061`, `TASK-130`, `TASK-131`, `TASK-149` | **Unit Test:** `runtime_paste_preserves_payload_and_target`
  - **Done:** Paste 開始時捕捉 TabId/focus token，完成後只向原有效 target enqueue；不 trim/normalize/補 newline；按該 terminal mode 加一次 bracketed framing，queue backpressure 唔遺失、重複或重排 payload。

- [x] **TASK-151 — 非 bracketed 多行 Paste 顯示安全確認 UI**
  - **Dependencies:** `TASK-062`, `TASK-150` | **Unit Test:** `runtime_multiline_paste_waits_for_user_decision`
  - **Done:** 無 bracketed mode 嘅多行 payload 先保留，任何 bytes 都唔送 Shell；native prompt 只顯示必要 metadata，明確接受先繼續；取消/Escape/focus 或 target 失效即丟棄，舊決定唔批准新 paste；唔承諾 bracketed paste 係 sandbox。

- [x] **TASK-152 — 取消 partial Paste 時維持 queue / framing 一致**
  - **Dependencies:** `TASK-060`, `TASK-092`, `TASK-134`, `TASK-150`, `TASK-151` | **Unit Test:** `runtime_partial_paste_cancel_never_crosses_tabs`
  - **Done:** 區分未排隊、已排隊、已寫入同 Tab 已關閉；focus/Tab change 取消未送內容，必要嘅結束 framing 只可送原仍存在 PTY，唔轉送新 Shell；已寫 bytes 不聲稱可撤回；測所有 partial-write 邊界同 pending confirmation。

- [x] **TASK-153 — 接通獨立 Primary Selection / Middle-click**
  - **Dependencies:** `TASK-063`, `TASK-064`, `TASK-065`, `TASK-140`, `TASK-141`, `TASK-147`, `TASK-149`, `TASK-150`, `TASK-152` | **Unit Test:** `runtime_primary_selection_never_uses_clipboard_offer`
  - **Done:** 有 protocol 時用獨立 source/offer/state 發佈選區同 middle-click paste，重用 bounded FD pump 同 paste safety；唔覆寫或 fallback 到一般 Clipboard；缺 protocol 時一般 Copy/Paste 繼續正常。

- [x] **TASK-154 — OSC 52 write opt-in 接入 config 同 Clipboard adapter**
  - **Dependencies:** `TASK-066`, `TASK-067`, `TASK-068`, `TASK-094`, `TASK-145`, `TASK-147`, `TASK-153` | **Unit Test:** `runtime_osc52_respects_explicit_write_policy`
  - **Done:** 明確 config opt-in 才 drain/發佈 bounded OSC 52 writes，仍需有效 seat serial 同正確 selection kind；缺 serial/能力有明確拒絕策略；read 永遠預設拒絕，PTY output 不能自授權；撤銷 opt-in 清理 pending writes。

- [x] **TASK-155 — Clipboard 可恢復錯誤顯示 metadata 提示**
  - **Dependencies:** `TASK-101`, `TASK-147`, `TASK-149`, `TASK-151` | **Unit Test:** `runtime_clipboard_errors_do_not_leak_or_exit`
  - **Done:** empty/non-text offer、size limit、owner 消失、FD failure 同取消各有明確結果；需要提醒嘅錯誤可見，但無 Clipboard text/key/PTY payload；只取消該 transfer，其他 Shell 同下一次 Copy/Paste 仍可用。

## R. Scrollback View / History Interaction

- [x] **TASK-156 — Terminal adapter 暴露有界 viewport scroll**
  - **Dependencies:** `TASK-029`, `TASK-030` | **Unit Test:** `terminal_viewport_scroll_clamps_to_history`
  - **Done:** 以 core API 移動 display offset，page/top/bottom 操作有確定邊界；history=0、alt screen 同淘汰舊行唔越界；操作只移 viewport，唔改 Shell cursor 或 PTY bytes。

- [x] **TASK-157 — Wheel / scroll shortcuts 驅動 viewport**
  - **Dependencies:** `TASK-130`, `TASK-133`, `TASK-140`, `TASK-156` | **Unit Test:** `runtime_scroll_input_targets_active_viewport`
  - **Done:** 無 application mouse ownership 時 wheel 同明確可設定 scroll bindings 操作 active history；新增 bindings 參與 conflict 驗證；按鍵輸入/新 output 時 follow-bottom policy 有記錄，其他 Tab offset 不變。

- [x] **TASK-158 — Raster 正確呈現歷史 viewport**
  - **Dependencies:** `TASK-126`, `TASK-156` | **Unit Test:** `runtime_history_rows_use_display_offset`
  - **Done:** 負 history row 依 display offset 映射可見 row，唔全部畫到第零行；cursor 離開 viewport 時不誤畫；resize/reflow、CJK 同 soft wrap 在真視窗可見且無殘影。

- [x] **TASK-159 — 從 scrollback 選取同 Copy 正確文字**
  - **Dependencies:** `TASK-144`, `TASK-146`, `TASK-156`, `TASK-158` | **Unit Test:** `runtime_history_selection_copies_original_lines`
  - **Done:** pointer hit-test/selection anchor 同 history offset 一致，跨可見頁選區按已定義策略保留或明確失效；保留 hard/soft wrap、CJK/combining 同空格；history eviction 唔複製成另一段文字。

## S. Terminal Protocol / Daily TUI Runtime

- [x] **TASK-160 — 將 terminal core replies 送回來源 PTY**
  - **Dependencies:** `TASK-023`, `TASK-026`, `TASK-132` | **Unit Test:** `runtime_terminal_replies_return_to_source_pty`
  - **Done:** 接住目前忽略嘅 `Event::PtyWrite`，建立有界、按 Tab 排序嘅 reply queue；DA/DSR/CPR 等 core 回覆透過該 PTY write path 發送一次；處理 partial writes/overflow，唔經 active focus routing 或顯示成文字。

- [x] **TASK-161 — 回覆實際 palette / terminal geometry queries**
  - **Dependencies:** `TASK-136`, `TASK-160` | **Unit Test:** `runtime_queries_report_actual_colors_and_geometry`
  - **Done:** 處理 core `ColorRequest` 同 `TextAreaSizeRequest`，由實際 palette、content rows/columns/cell pixels 格式化回覆來源 Tab；未知 query 不虛報能力，queue 有上限，唔將 ClipboardLoad 夾帶成可讀 Clipboard 授權。

- [x] **TASK-162 — 接通 application mouse reporting**
  - **Dependencies:** `TASK-027`, `TASK-140`, `TASK-141`, `TASK-157`, `TASK-160` | **Unit Test:** `runtime_mouse_reports_only_enabled_modes`
  - **Done:** 按 terminal 已啟用嘅 button/motion/SGR 等已支援 modes 編碼 click/release/wheel/cell coordinates；明確 selection override 同 Tab Bar/Primary ownership，避免同一事件既 paste 又 report；未支援模式唔宣稱可用。

- [x] **TASK-163 — 接通 terminal focus-in / focus-out reports**
  - **Dependencies:** `TASK-027`, `TASK-133`, `TASK-160` | **Unit Test:** `runtime_focus_reports_follow_tab_focus`
  - **Done:** 只喺 application 啟用 focus-report mode 時對應來源 Tab 發送正確 focus transition；切 Tab、window leave、seat 移除無重複或 stale report；disabled mode 完全唔發送。

- [x] **TASK-164 — 補齊日常 legacy keypad / key mode coverage**
  - **Dependencies:** `TASK-012`, `TASK-027`, `TASK-128`, `TASK-130` | **Unit Test:** `legacy_keypad_obeys_terminal_modes`
  - **Done:** 針對現有 encoder 未處理嘅 keypad keys/APP_KEYPAD、NumLock 同 modified navigation 建立明確 mapping；不改已驗證 Enter/arrows/Ctrl+C/F-keys；unsupported keys 明確記錄，普通 legacy Shell 唔意外收到 Kitty-only sequences。

- [x] **TASK-165 — 明確使用者 click 才執行 hyperlink opener**
  - **Dependencies:** `TASK-100`, `TASK-140`, `TASK-158` | **Unit Test:** `runtime_hyperlink_open_requires_explicit_click`
  - **Done:** 將既有 Ctrl+click HTTP(S) gate 接到 adapter，以 literal argv 開啟連結，唔經 shell 字串；scrollback hit-test 正確，普通 output/hover 唔執行；失敗只回報 metadata，無 URI payload logs。

- [x] **TASK-166 — Synchronized update 使用有界 runtime timeout**
  - **Dependencies:** `TASK-006`, `TASK-017`, `TASK-026`, `TASK-127` | **Unit Test:** `runtime_sync_update_timeout_releases_frame`
  - **Done:** 解決 `NoSync` 註記：支援 core 同步更新時延後 presentation 至結束或有界 deadline，缺結束 sequence 亦唔永久凍結畫面；不停止 keyboard/PTY drain，唔用固定 busy polling；未接通前不宣稱支援。

## T. HiDPI / Rendering / Basic Colors

- [x] **TASK-167 — Runtime 套用 output scale 同 buffer geometry**
  - **Dependencies:** `TASK-015`, `TASK-031`, `TASK-125`, `TASK-126`, `TASK-140` | **Unit Test:** `runtime_scale_keeps_logical_and_buffer_coordinates_consistent`
  - **Done:** 綁定 output/surface scale lifecycle，移動視窗或 scale=1↔2 後更新 buffer scale、pixel size、字型 metrics 同 hit-test；logical/physical 唔混用；較新 scale protocol 缺席時有一致 fallback，分配先檢查上限。

- [x] **TASK-168 — 真字型 fallback 依 glyph coverage 選擇**
  - **Dependencies:** `TASK-028`, `TASK-033`, `TASK-034`, `TASK-126` | **Unit Test:** `runtime_font_fallback_covers_cjk_and_combining`
  - **Done:** 唔只用單一「繁」字揀 fallback；以 bounded 候選/實際 coverage 處理繁體中文、combining、wide glyph；缺字有明確 fallback，baseline/cell width 對齊；用可信 font fixtures 做 pixels/metrics 回歸，唔擴張成完整 shaping 承諾。

- [x] **TASK-169 — Raster 呈現已支援 SGR 文字樣式**
  - **Dependencies:** `TASK-035`, `TASK-126`, `TASK-168` | **Unit Test:** `runtime_sgr_styles_match_terminal_cells`
  - **Done:** 明確支援並測試 bold/dim/italic、underline variants、strikeout 同 inverse/hidden 嘅畫面效果；cache key 分辨需要嘅 face/style/size，唔錯用 regular mask；不支援樣式列明，terminfo 唔虛報。

- [x] **TASK-170 — Cursor blink 跟 mode / focus 事件驅動**
  - **Dependencies:** `TASK-006`, `TASK-036`, `TASK-104`, `TASK-126` | **Unit Test:** `runtime_cursor_blink_has_no_idle_busy_loop`
  - **Done:** 消費 core cursor-blink state，fake clock 驗證有限 deadline；Hidden/unfocused/非 active view 不持續 blink，Block/Beam/Underline 正確恢復；只有 cursor dirty 時才排 frame，唔靠高頻輪詢。

- [x] **TASK-171 — Runtime 採用正確 dirty-region presentation**
  - **Dependencies:** `TASK-016`, `TASK-038`, `TASK-091`, `TASK-126`, `TASK-143`, `TASK-158` | **Unit Test:** `runtime_partial_damage_preserves_other_pixels`
  - **Done:** terminal/selection/preedit/cursor damage 接到 raster 同 surface damage；double-buffer reuse 保留未更新 pixels，resize/Tab switch 需要時完整重畫；一格更新唔無條件重畫整窗，idle/hidden view 不新增 frame。

- [x] **TASK-172 — TOML basic color palette schema 同驗證**
  - **Dependencies:** `TASK-094`, `TASK-098` | **Unit Test:** `config_palette_validates_and_defaults`
  - **Done:** 提供 scope 內 basic foreground/background/cursor/ANSI colors，缺省維持有效 palette；無效格式/範圍明確報錯，唔自動改設定檔；測部分 override 同 malformed input。

- [x] **TASK-173 — Runtime 套用設定 palette 同 core color overrides**
  - **Dependencies:** `TASK-161`, `TASK-172`, `TASK-126` | **Unit Test:** `runtime_palette_changes_pixels_and_query_replies`
  - **Done:** raster、cursor/overlay 同 color query 共用已解析 palette；設定、SGR index、OSC color/reset precedence 有一致結果；唔只 parse 但仍使用硬編碼 colors。

- [x] **TASK-174 — 超額 configure / buffer request 安全退讓**
  - **Dependencies:** `TASK-010`, `TASK-136`, `TASK-167` | **Unit Test:** `runtime_oversized_configure_keeps_valid_sessions`
  - **Done:** 當視窗/HiDPI 尺寸超過目前 surface 或 terminal cap，使用符合 xdg configure 規則嘅有界尺寸/錯誤策略；唔 overflow、OOM 或因普通 resize 無提示殺掉所有 Shell；清楚記錄可支援上限同實際退讓行為。

## U. IME Remaining Runtime Integration

- [x] **TASK-175 — IME focus / commit 接入真多 Tabs**
  - **Dependencies:** `TASK-093`, `TASK-129`, `TASK-133`, `TASK-134` | **Unit Test:** `runtime_ime_tab_switch_invalidates_old_batches`
  - **Done:** 移除 IME 固定 `TabId(1)`，switch/close 時取消舊 preedit/pending batch、更新 enable/disable transaction；commit 只寫原有效 Tab，延遲 done 不跨 Tab；真多 Tabs integration 同單窗 TASK-129 驗收分開記錄。

- [x] **TASK-176 — IME overlay / candidate anchor 跟實際 viewport**
  - **Dependencies:** `TASK-076`, `TASK-077`, `TASK-129`, `TASK-137`, `TASK-158`, `TASK-167`, `TASK-175` | **Unit Test:** `runtime_ime_anchor_tracks_viewport_and_long_preedit`
  - **Done:** 用同一 content origin/scale 計算 overlay 同 surface-local cursor rectangle；長 preedit 喺右/下邊界有明確有界換行或可視 caret 策略，唔再無說明只 clip 一行；scroll、resize、Tab Bar、CJK 同 byte-offset selection 唔錯位，grid/PTY 不受 preedit 改寫。真候選視窗仍須 desktop 驗收。

## V. Runtime Resource / Failure Boundaries

- [x] **TASK-177 — Runtime budgets 接入所有資源 owner**
  - **Dependencies:** `TASK-097`, `TASK-105`, `TASK-131`, `TASK-149`, `TASK-168` | **Unit Test:** `runtime_resource_caps_apply_to_actual_owners`
  - **Done:** 核對並接通 config caps 同跨 Tab reservation，glyph/font cache 按 Window 共用；clipboard payload/transfer count、PTY queues、grid/history 同 frame buffers 有明確總上限；新增/關閉/resize 會正確保留或回收 budget，不只測孤立 counter。

- [x] **TASK-178 — PTY input backpressure 唔令整個 app 退出**
  - **Dependencies:** `TASK-023`, `TASK-132`, `TASK-150`, `TASK-160` | **Unit Test:** `runtime_input_backpressure_preserves_order_without_global_exit`
  - **Done:** keyboard、IME commit、paste 同 protocol reply 共用來源 Tab 嘅有界 ordered write policy；queue full/partial write 有明確 retry 或可見拒絕結果，不靜默遺失或重複 bytes；一個慢 child 唔令其他 Tabs/Wayland 停止。

- [x] **TASK-179 — 不可信 stream failure 隔離到來源 Tab**
  - **Dependencies:** `TASK-099`, `TASK-101`, `TASK-106`, `TASK-132`, `TASK-135` | **Unit Test:** `runtime_bad_stream_does_not_stop_other_tabs`
  - **Done:** parser resource violation、oversized OSC 同 PTY I/O failure 只停止/標記所屬 session，保留可讀 metadata 同其他 Tabs；唔 retry 已部分消費嘅 bytes、唔轉送新 Tab；close/cleanup 後 budgets/FD/child 正確釋放。

## W. Kitty Keyboard Runtime（獨立交付）

- [x] **TASK-180 — Drain Kitty query replies 避免 queue 飽和**
  - **Dependencies:** `TASK-109`, `TASK-127`, `TASK-160` | **Unit Test:** `runtime_kitty_queries_drain_before_reply_queue_fills`
  - **Done:** `take_keyboard_reply()` 接入來源 PTY，包括同一 read chunk 多次 query；即使 enhancement 尚未啟用亦回覆真實 0 flags；重複 query 不因 runtime 漏 drain 而令第 33 次關閉 terminal；queue/backpressure 有界、錯誤不跨 Tab。

- [x] **TASK-181 — 定義可宣告 Kitty flags 嘅完整 key coverage**
  - **Dependencies:** `TASK-108`, `TASK-110`, `TASK-111`, `TASK-164` | **Unit Test:** `kitty_supported_flags_match_complete_encoder_coverage`
  - **Done:** 對擬宣告 subset 建立 printable/control/function/keypad/modified press-repeat-release byte fixtures，包括 Shift+Enter；補齊該 flags 要求嘅 encoding，未完成旗標仍拒絕/不宣告；唔因已有 bit definition 就開啟全 flags。

- [x] **TASK-182 — Negotiated Kitty mode 驅動 active Tab encoder**
  - **Dependencies:** `TASK-112`, `TASK-113`, `TASK-130`, `TASK-133`, `TASK-180`, `TASK-181` | **Unit Test:** `runtime_kitty_negotiation_controls_active_encoder`
  - **Done:** 將每 Tab main/alt stack current flags 提供 runtime key encoder；set/push/pop/query/reset 都一致；只宣告已測 subset，legacy apps 維持原輸入；Tab/screen switch 不混入另一個 mode stack。

- [x] **TASK-183 — Enhanced keyboard 保持 IME / shortcut ownership**
  - **Dependencies:** `TASK-114`, `TASK-175`, `TASK-182` | **Unit Test:** `runtime_kitty_ime_ownership_never_duplicates_text`
  - **Done:** 真 runtime 下 shortcut/IME-consumed key、press/repeat/release 同 commit 有單一 owner；中文 commit 唔再被 Kitty encoder 重送，focus/tab/IME restart 不洩漏舊事件；legacy 同 enhanced native probes 分開通過。

## X. Kitty Graphics Runtime（Direct Only，Keyboard 之後）

- [x] **TASK-184 — PTY APC stream 接入 bounded Graphics parser**
  - **Dependencies:** `TASK-115`, `TASK-121`, `TASK-132`, `TASK-183` | **Unit Test:** `runtime_graphics_apc_handles_split_streams`
  - **Done:** 每 Tab 有持續 parser state；ESC/APC/header/payload 任意 split 同混合正常 ANSI output 都正確路由；malformed/超長序列有界；file/temp/shared-memory transport 明確拒絕，唔讀取任何指定本機檔案。

- [x] **TASK-185 — Direct chunks 解碼後存入來源 Tab image store**
  - **Dependencies:** `TASK-116`, `TASK-117`, `TASK-118`, `TASK-119`, `TASK-177`, `TASK-184` | **Unit Test:** `runtime_graphics_transfer_decodes_once_with_limits`
  - **Done:** dispatcher 將 direct PNG/RGBA chunks 經 assembler/decode/store 串起；完整 payload 才存入一次，config byte/pixel caps 於 allocation 前生效；取消/壞資料不留下半張 image，Tab 之間 image ID 隔離。

- [x] **TASK-186 — Graphics commands 產生正確 placement**
  - **Dependencies:** `TASK-119`, `TASK-185` | **Unit Test:** `runtime_graphics_placement_uses_current_screen_geometry`
  - **Done:** 對宣告子集處理 transmit-and-display/place，以 cursor/content geometry 建立 screen-scoped placements；支援字段嘅 cell/pixel/crop/cursor 行為有 fixtures，未支援組合明確拒絕；唔只建立 image 而冇位置。

- [x] **TASK-187 — Raster 畫出可見 image placements**
  - **Dependencies:** `TASK-126`, `TASK-158`, `TASK-167`, `TASK-186` | **Unit Test:** `runtime_graphics_pixels_respect_clipping_and_layers`
  - **Done:** active screen placements 經有界 alpha composition 呈現；scale、clip、viewport offset 同宣告 layering 一致，唔畫 hidden Tab；固定 PNG/RGBA fixture 以 compositor pixels 驗證，文字/cursor/overlay 不意外消失。

- [x] **TASK-188 — Graphics query / success / error 回覆來源 PTY**
  - **Dependencies:** `TASK-160`, `TASK-184`, `TASK-185`, `TASK-186` | **Unit Test:** `runtime_graphics_replies_follow_query_and_quiet_policy`
  - **Done:** 為宣告嘅 direct subset 產生正確 ID、success/error/query replies，遵從 quiet policy；query 不意外留下 image/placement；malformed/unsupported/limit cases 有 bounded 回覆，唔包含 payload 或跨 Tab。

- [x] **TASK-189 — Graphics delete / reset / Tab close 回收資源**
  - **Dependencies:** `TASK-120`, `TASK-134`, `TASK-185`, `TASK-187` | **Unit Test:** `runtime_graphics_lifecycle_reclaims_owned_resources`
  - **Done:** 真 delete dispatcher 移除正確 image/placement 並 repaint；screen/reset/scroll 淘汰/Tab close 清理符合已記錄 subset 嘅 ownership，保留仍被引用資源；pending chunks、cache 同 budget 可回收，ID 唔影響別 Tab。

- [x] **TASK-190 — Graphics 跨 Tab 總 budget 同 decode work 限制**
  - **Dependencies:** `TASK-118`, `TASK-177`, `TASK-185`, `TASK-189` | **Unit Test:** `runtime_graphics_flood_stays_within_global_budget`
  - **Done:** image cache、placements、pending/decoded buffers 同時存在時計入跨 Tab 總額；reject/replace/delete 正確回收；大量 chunks/decode 唔無界佔用 RAM 或令 UI 永遠收唔到 input；malicious PNG/尺寸/數量 fixtures 驗證。

## Y. Packaging / Operator Documentation

- [x] **TASK-191 — 執行可回滾 user-local / staged install plan**
  - **Dependencies:** `TASK-122`, `TASK-124` | **Unit Test:** `install_adapter_rolls_back_only_created_files`
  - **Done:** filesystem adapter 安裝 binary/terminfo/desktop entry，用 exclusive creation 同 symlink-race 防護；記錄本次建立檔案，途中失敗只回滾自己產物；測 fake FS 同臨時 prefix。`/usr/local` 只提供可審核路徑，實際系統寫入仍需另行授權。

- [x] **TASK-192 — 安全執行 uninstall / rollback receipt**
  - **Dependencies:** `TASK-191` | **Unit Test:** `uninstall_preserves_unowned_or_changed_files`
  - **Done:** 只接受成功 install receipt 內 Ptyra-owned paths；核對檔案身份，遇到替換/外部修改/符號連結唔誤刪，唔刪 parent 或其他程式；重複 uninstall 可安全處理，真正系統移除仍需授權。

- [x] **TASK-193 — 驗證 packaged launcher / terminfo 同 binary 一致**
  - **Dependencies:** `TASK-020`, `TASK-123`, `TASK-124`, `TASK-191` | **Unit Test:** `packaged_capabilities_match_runtime_support`
  - **Done:** source terminfo、compiled asset、private runtime TERMINFO 同 install entry 有可重現檢查；desktop launcher 可找到正確 binary；僅按實際已通過功能增補 TUI capabilities，未完成 Kitty/mouse/render 特性唔虛報；臨時 prefix 啟動不依賴 repo cwd。

- [x] **TASK-194 — 提供同實際功能一致嘅 config / 使用文件**
  - **Dependencies:** `TASK-130`, `TASK-154`, `TASK-172`, `TASK-193` | **Unit Test:** `documented_config_examples_parse_with_defaults`
  - **Done:** 提供可解析 default/example config、shortcut、paste 安全策略、caps、安裝/移除同必要 native dependencies 說明；README/task count/能力表以 TASKS 狀態更新，明列未驗收項；不聲稱零 native dependencies、full Kitty 或已比其他 terminal 快。

## Z. Repeatable Verification / Performance Tooling

- [x] **TASK-195 — 建立固定 workload 嘅資源量測 harness**
  - **Dependencies:** `TASK-132`, `TASK-137`, `TASK-177` | **Unit Test:** `benchmark_samples_report_single_core_cpu_and_pss`
  - **Done:** 固定 window/font/scale/workload，量測 1/5/10 Tabs 嘅 CPU（單核基準）、PSS/RSS、frame count 同可用 GPU memory；metadata 包含版本/時間/平台，區分 Ptyra 同 child；缺值標 NOT AVAILABLE，結果唔偽裝 PASS，schema/計算用 fixture 驗證。

- [x] **TASK-196 — 建立可比較 renderer 嘅同輸入 benchmark driver**
  - **Dependencies:** `TASK-030`, `TASK-195` | **Unit Test:** `renderer_benchmark_replays_identical_frames`
  - **Done:** 現有 SHM backend 同候選 backend 接收相同 grid/dirty/scale/workload 同 correctness fixtures；記錄 CPU/PSS/RSS/GPU、frame timings 同 failure，結果可重跑；不以不同字型/視窗/工作量冒充比較。

- [x] **TASK-197 — 建立最小 EGL/GLES renderer 比較 PoC**
  - **Dependencies:** `TASK-126`, `TASK-167`, `TASK-196` | **Unit Test:** `gpu_renderer_probe_preserves_frame_and_resource_bounds`
  - **Done:** 只為 `SCOPE.md` 尚未決定嘅 backend 比較提供最小候選 adapter，使用相同 frame fixtures 同資源上限；fake context 驗證 lifecycle，真 AMD/Mesa 測 correctness/穩定性/量測；唔未經結果就替換預設 renderer。新增 native dependency/unsafe 須依 AGENTS 評審。

- [x] **TASK-198 — 建立多 Tabs 長時間 soak runner**
  - **Dependencies:** `TASK-135`, `TASK-152`, `TASK-175`, `TASK-179`, `TASK-195` | **Unit Test:** `soak_runner_records_failures_and_cleanup`
  - **Done:** 可設定時長/固定 seed，重複 output、resize、switch、close/reopen 同已接通 input/clipboard/IME scenarios；fake process 測 runner 停止/timeout/紀錄，真執行追蹤 crash/FD/child/resource 趨勢；只存測試 metadata，完成報告區分未跑場景同失敗。

- [x] **TASK-199 — 將 malformed fixtures 擴展到 runtime boundaries**
  - **Dependencies:** `TASK-106`, `TASK-149`, `TASK-160`, `TASK-175`, `TASK-179` | **Unit Test:** `runtime_malformed_events_remain_bounded_and_isolated`
  - **Done:** 固定 seed/property tests 覆蓋 Wayland object/serial lifecycle、Clipboard FD cancellation、IME stale done、PTY query flood 同 parser 限額；驗證不 panic/無界 allocation/busy loop/跨 Tab 輸入；Kitty query flood 另見 TASK-180，Graphics APC/decode/store 限額另見 TASK-184/TASK-190，唔令基本安全 gate 依賴後續 Kitty 交付；未接通部分明確標示，唔以幾個 fixture 宣稱全面 fuzz 完成。

## Application launcher（2026-11-13 使用者 APPROVE 實作）

- [x] **TASK-200 — 透過 install.sh 安裝 application icon 同 fuzzel launcher**
  - **Dependencies:** `TASK-124`, `TASK-191`, `TASK-192`, `TASK-193` | **Unit Test:** `launcher_icon_is_installed_and_rolled_back`
  - **Done:** POSIX `install.sh` 使用已安裝 binary，或安裝 repo 內預先 build 好嘅 artifact；唔需要 Cargo；建立 desktop entry 同 SVG icon，支援 `XDG_DATA_HOME`；launcher 使用 absolute paths；衝突唔覆寫；拒絕 sudo；暫存 prefix 驗證 script 同 launcher。真 desktop fuzzel 搜尋／啟動另作驗收。

## Selection snapshot（2026-11-13 使用者 APPROVE 實作，hint 使用英文）

- [x] **TASK-201 — 持續刷新期間保留 selection 同 Copy 內容**
  - **Dependencies:** `TASK-141`, `TASK-142`, `TASK-143`, `TASK-144`, `TASK-146`, `TASK-153`, `TASK-155`, `TASK-159` | **Unit Test:** `runtime_selection_snapshot_survives_output`
  - **Done:** 拖曳使用有界可見畫面 snapshot；PTY 繼續處理 output；放手恢復即時畫面並保留原選取文字供 Copy／Primary 使用；英文 hint 顯示 selecting、saved、copied 同錯誤；失敗可重試，唔記錄文字；中文、soft/hard wrap、Tab／focus／resize lifecycle 有 regression coverage。真 byobu／Sway 操作另作驗收。
  - **Source / tests:** `src/terminal.rs`, `src/tabs/selection.rs`, `src/runtime/selection.rs`, `src/runtime/selection_overlay.rs`, `src/runtime/clipboard.rs`, `src/runtime/notice.rs` 及其 runtime callers；native selection probe、README 同 VERIFICATION。

## Release automation

- [ ] **TASK-202 — GitHub Actions build 同上載 Linux release artifact**
  - **Platform:** Linux Only。Windows artifact 由 `TASK-243` 處理。
  - **Dependencies:** `TASK-193`, `TASK-194` | **Unit Test:** `release_workflow_config_is_valid`
  - **Done:** Push `v*` tag 後，Ubuntu 24.04 workflow 確認 tag 同 Cargo package version 一致，執行 fmt、Clippy、workspace tests 同 locked release build；全部通過先建立 draft Release，上載 Linux x86_64 tarball 同 SHA-256；Actions 使用 pinned commit，token 權限只限 `contents: write`，不加 Cargo dependency。
  - **Source / tests:** `.github/workflows/release.yml`, `tests/release_workflow.rs`
  - **2026-11-27:** 本機 workflow、locked release build、tarball 同 checksum 驗證通過。GitHub 未有呢個 workflow 嘅 run，實際 tag → draft upload 待驗證。

## Right-click menu / Settings / SSH Session / Help（2026-11-15 規劃，2026-11-27 批准實作）

使用者於 2026-11-27 批准逐項完成餘下工作，由 agent 按 dependencies 決定次序。UI 使用英文，沿用 Native Wayland renderer，唔加入 GTK、Qt 或 WebView。SSH 操作由 user 主動決定；唔自動 query、選擇 TERM、fallback、重連、安裝 software 或儲存 host 設定。

- [x] **TASK-203 — Right-click context menu 同 input ownership**
  - **Dependencies:** `TASK-130`, `TASK-133`, `TASK-134`, `TASK-140`, `TASK-158`, `TASK-162`, `TASK-175` | **Unit Test:** `runtime_context_menu_preserves_input_ownership`
  - **Done:** Native UI 提供 Settings、SSH Session、Help、About 入口；未完成入口標示 unavailable，唔執行 placeholder action。冇 mouse reporting 時普通右鍵開選單；有 mouse reporting 時普通右鍵交畀程式；Shift + right-click 開本機選單。支援 mouse、keyboard navigation、Enter 同 Escape；選單限制喺可見範圍，切 Tab／失焦／關 Tab 時關閉。開選單唔發送 shell command；選單消耗嘅 press/release/repeat／IME input 唔漏入 PTY，唔重複觸發 selection、Paste 或 mouse report。
  - **Verification:** Fake pointer/key/focus sequences 驗證上述 ownership 同 lifecycle；加跑 Selection、Clipboard、IME、Tabs 同 mouse reporting regression。真 Sway 驗證選單位置、操作同 TUI mouse reporting。

- [x] **TASK-204 — Settings UI 編輯現有設定**
  - **Dependencies:** `TASK-095`, `TASK-096`, `TASK-097`, `TASK-098`, `TASK-130`, `TASK-172`, `TASK-173`, `TASK-203` | **Unit Test:** `settings_draft_validates_before_apply`
  - **Done:** 顯示目前有效設定；初版只編輯現有 schema 嘅 font family/size、shortcuts、scrollback limit 同 basic palette，唔新增設定種類。Draft 同有效設定分開；Apply 前沿用現有 validators，錯誤保留 draft 並標示欄位，Cancel 放棄未套用變更。每個欄位清楚標示即時生效、新 Tab 生效或 Save 後重開生效；只即時套用已有安全 runtime 路徑嘅欄位，唔假裝未支援熱更新已成功。呢個 TASK 唔寫 config file。
  - **Verification:** Pure draft tests 覆蓋有效／無效輸入、shortcut conflict、Apply／Cancel 同生效範圍；fake runtime 驗證只套用已確認設定。真 UI 驗證 keyboard／IME 編輯同錯誤顯示。

- [ ] **TASK-205 — 明確 Save 後安全儲存 Settings**
  - **Platform:** 雙平台共用。Windows 儲存路徑依 `TASK-240`；完成前 Windows Save 標示 unavailable，唔寫入猜測路徑。
  - **Dependencies:** `TASK-098`, `TASK-194`, `TASK-204` | **Unit Test:** `settings_save_preserves_unedited_config_and_original_on_failure`
  - **Done:** 只喺 user 按 Save 後寫入既有 config loader 使用嘅 user config 路徑；UI 顯示目的地。只更新已編輯欄位，保留其他設定同 comments；原檔無法安全解析、被外部修改或路徑係不安全 symlink 時報錯，唔靜默覆寫。使用同目錄暫存檔同 atomic replacement；失敗保留原檔，成功後 loader 可重新解析；唔寫 system-wide config。冇 config 時可建立 user config；清楚區分已套用、已儲存同待重開狀態。
  - **Verification:** Fake filesystem 注入 write／replace failure；臨時目錄測首次儲存、保留未編輯內容、外部修改、symlink 同 load round-trip。唔用真 user config 作測試。

- [ ] **TASK-206 — User 主動查詢目前 SSH session 嘅 TERM entries**
  - **Platform:** 雙平台共用 UI；驗收以 Linux 為準。Windows `ssh.exe` 經 ConPTY 未有證據前，Windows 入口標示 unavailable。
  - **Dependencies:** `TASK-006`, `TASK-132`, `TASK-133`, `TASK-134`, `TASK-135`, `TASK-160`, `TASK-193`, `TASK-203` | **Unit Test:** `ssh_term_query_is_explicit_bounded_and_tab_bound`
  - **Done:** SSH Session → Check TERM 顯示將執行嘅固定查詢同限制；user 確認目前係 remote POSIX-compatible shell prompt 後先發送。利用 remote 已有 `infocmp` 檢查固定候選 `ptyra`、`xterm-256color`、`xterm`、`vt100`，唔聲稱列出全部 TERM；唔安裝 software、寫 remote 檔案或修改 `.profile`。用每次查詢獨立 marker 同有界 parser 識別結果；區分 entry 存在、不存在、工具缺席、無法判定同 timeout。結果只代表 database entries，唔係 SSH 身份或 terminal compatibility 證明；唔自動選取或 Apply。
  - **Verification:** Fake PTY stream／clock 覆蓋 split chunks、echo／混合 output、舊 marker、malformed／超量結果、timeout 同重複操作；pending query 綁定原 Tab 同 lifecycle，切 Tab／失焦／關 Tab／child exit 取消待處理結果，唔向其他 session 發送內容或自動發送取消鍵。唔記錄 PTY 內容；真 SSH 另驗證有／無 infocmp、舊 Unix 同不支援 shell 嘅明確失敗行為。

- [ ] **TASK-207 — User 選擇並 Apply TERM 到目前 remote shell**
  - **Platform:** 雙平台共用 UI；驗收以 Linux 為準。Windows 同 `TASK-206` 限制。
  - **Dependencies:** `TASK-020`, `TASK-133`, `TASK-134`, `TASK-160`, `TASK-164`, `TASK-193`, `TASK-206` | **Unit Test:** `ssh_term_apply_requires_user_choice_and_matching_query`
  - **Done:** 列出查詢結果但唔預選；只容許 user 選擇已有 entry、且 Ptyra 已有對應 capabilities／key encoding fixtures 驗證嘅 TERM。未知或未驗證選項顯示原因並停用；唔為咗提供選項虛報 xterm／VT100 compatibility，發現需要新增 emulation 行為時另提 TASK，唔順手擴大實作。明確 Apply 同 shell prompt 確認後，先向原 session 發送由固定 allowlist 產生嘅 POSIX `export TERM=...` 指令；唔將 remote output 拼入 command。以有界 acknowledgment 區分完成、失敗同未知，唔只憑成功 enqueue 宣稱已套用。唔改 remote software／檔案／`.profile`，唔改本機預設 TERM 或儲存 host 設定；提示只影響目前 shell 同之後啟動嘅程式。
  - **Verification:** Fake adapters 覆蓋未選擇、未確認、不支援候選、stale query、重複 Apply、partial write、timeout 同 Tab／focus／child lifecycle；失去原 target 後禁止發送，唔自動重試或重連。Compatibility fixtures 核對宣告 capabilities 同實際行為；真 SSH 驗證 export、後續程式同既有程式嘅差別，另跑 Tabs／keyboard／IME regression。

- [ ] **TASK-208 — Help UI 同簡單 User Guide**
  - **Platform:** 雙平台共用。內容只列該平台實際可用 action，Windows 無 Primary Selection 要寫明。
  - **Dependencies:** `TASK-194`, `TASK-203`, `TASK-204`, `TASK-205`, `TASK-206`, `TASK-207` | **Unit Test:** `help_guide_covers_available_actions_and_limits`
  - **Done:** Help 開啟 bundled、離線可讀嘅簡單 User Guide，使用英文 UI 名稱同短步驟；涵蓋 Tabs、Copy/Paste、多行 Paste、selection、右鍵／Shift + right-click、Settings Apply／Save／生效範圍，同 SSH Query／Apply。明確寫出 shell prompt 前提、POSIX shell／infocmp 限制、Query 唔改設定、Apply 只改目前 shell、已開啟程式要重開，同 timeout／unsupported 排查；唔聲稱自動 SSH negotiation。支援 scrolling、keyboard navigation 同關閉，輸入唔漏入 PTY；guide 跟實際可用 action 同 default bindings 一致。
  - **Verification:** Deterministic content/action fixtures 檢查必要章節、限制同 shortcut 一致性；真 Sway 驗證長文閱讀、resize 同返回 terminal focus。

- [ ] **TASK-209 — About UI 顯示實際版本同授權**
  - **Platform:** 雙平台共用。
  - **Dependencies:** `TASK-165`, `TASK-194`, `TASK-203` | **Unit Test:** `about_uses_package_metadata_without_network_side_effects`
  - **Done:** About 顯示 Ptyra 名稱、由 build/package metadata 取得嘅實際版本、repo 現有授權資料同已核實 project link；唔虛構 license、build revision 或兼容聲明。內容隨 release metadata 更新，唔另寫死版本；開啟 About 唔連網。只有 user 明確按 project link 先沿用現有安全 opener；支援 keyboard 同 Escape，關閉後正確恢復 focus。
  - **Verification:** Metadata fixtures 同 fake opener 驗證版本／授權來源、開啟視窗零網絡副作用，同連結只喺明確操作後開啟；真 UI 驗證文字完整可讀。

## Selection auto-scroll / Reset（2026-11-15 使用者批准修正）

- [x] **TASK-210 — Selection edge auto-scroll 支援可變速度**
  - **Dependencies:** `TASK-006`, `TASK-141`, `TASK-143`, `TASK-144`, `TASK-156`, `TASK-158`, `TASK-159` | **Unit Test:** `runtime_selection_autoscroll_is_bounded_and_variable_speed`
  - **Done:** 左鍵拖出內容區上下邊緣時按距離加速；靜止 pointer 仍捲動；邊界、放手、失焦、切 Tab、resize/reset 停止；有界 snapshot 保留跨頁文字同持續 output 隔離；Copy 保留 Unicode/soft wrap；只喺有工作時安排 timer。兼容 TASK-201 現有實作，該 TASK 真機驗收仍獨立保留。
  - **Source / tests:** `src/runtime/selection.rs`, `src/runtime.rs`, `src/runtime/pointer.rs`, `src/runtime/raster.rs`, `src/terminal.rs`, `src/tabs/selection.rs`；fake clock 同 snapshot/render regression，2026-11-27 headless Sway 已量度捲速，實體滑鼠手感未評估。

- [x] **TASK-211 — Reset 清除目前 Tab 畫面同 scrollback**
  - **Dependencies:** `TASK-141`, `TASK-144`, `TASK-159`, `TASK-189`, `TASK-193` | **Unit Test:** `terminal_reset_clears_history_modes_and_saved_selection`
  - **Done:** terminfo reset sequence 接通完整 reset；清除 main/alt grid、history、graphics、selection snapshot/saved text；恢復 cursor/styles/modes，保留 shell process、其他 Tabs、config 同系統 Clipboard；重畫後不可捲回舊 history。測試 compiled terminfo 同真正 reset utility，唔修改全域 terminfo。

## Color profile urgent fix（2026-11-15 使用者 APPROVE）

- [x] **TASK-212 — Child applications 使用一致嘅 color profile**
  - **Dependencies:** `TASK-020`, `TASK-172`, `TASK-173`, `TASK-193` | **Unit Test:** `terminal_color_profile_matches_palette`
  - **Done:** TERM 保留 ptyra；terminfo 宣告已支援嘅 256 colors；COLORTERM 宣告 truecolor；COLORFGBG 按設定 palette 提供 light/dark startup hint。Vim defaults 唔誤判深色背景；dircolors/ls 輸出顏色；保留 ANSI black、explicit app colors 同 user config。驗證 compiled entry、core/raster colors、真 PTY Vim/ls；真 Sway 畫面另驗收。
  - **Source / tests:** `src/shell.rs`, `src/pty.rs`, spawn callers/fixtures, `assets/ptyra.terminfo*`, `src/terminfo.rs`, palette tests, PTY/native color tests。

## Terminfo 缺漏（2026-11-16 批准 TASK-213；2026-11-17 批准實作 TASK-214–220）

以下係 11 月 17 日嘅初步 audit。當時 確認 source 經 `tic` 編譯後同 bundled `.bin` 一致；問題係能力未宣告，唔係 compiled asset 過期。Core／encoder／renderer 有相關 source 路徑，唔代表所有 capability 已完成 Ptyra 整合驗證。除 TASK-213 嘅 warning 已重現外，下列項目仍需逐項驗證；失敗項目記錄為未支援，另提實作 TASK，唔直接虛報支援。

共同要求：改動限 `assets/ptyra.terminfo*`、`src/terminfo.rs` 同對應既有 tests；每項先做 deterministic core／encoder／raster test，再驗證 compiled capability bytes。沿用 TASK-193 嘅 source／compiled／runtime／install 一致性檢查。TERM 保留 `ptyra`，唔繼承整份 xterm entry，唔修改全域 terminfo。每次只實作一個指定 TASK。既有 TASK-123／193 嘅 `[x]` 唔代表呢批缺漏已完成；TASK-211 reset 同 TASK-212 colors 狀態獨立保留。

- [x] **TASK-213 — 宣告 less 所需嘅反向捲動能力**
  - **Dependencies:** `TASK-027`, `TASK-193` | **Unit Test:** `terminfo_reverse_scroll_matches_core`
  - **Original gap:** `ri`、`il1` 未宣告。本機 `less 590` 配修正前 compiled entry 會顯示 fully functional warning；暫存 entry 單獨補其中一項後 warning 消失。
  - **Done:** 驗證 `ri` reverse index 同 `il1` insert line 喺頂行、scroll region 邊界同一般位置嘅 core 行為，再宣告通過項目；最少提供一項已驗證能力。真 PTY 執行 `less`，確認無 warning、向前／向後捲動正常。唔用隱藏 warning 選項代替修正；真 Sway 畫面另驗收。
  - **Implementation evidence（2026-11-16）:** 已補 `ri=\EM` 同 `il1=\E[L`，重新生成 compiled entry；core fixtures 同真 PTY `less` 前後捲動 PASS，workspace／fmt／Clippy PASS。Checkbox 保持 `[ ]`；詳見 `VERIFICATION.md` TASK-213 記錄。2026-11-17 使用者確認 TASK-213「係 work」，記錄為使用者真機驗收通過；2026-11-27 使用者批准完成餘下工作，目標測試同 workspace 檢查再次通過，更新為 `[x]`。

- [x] **TASK-214 — Terminfo key definitions 同 keyboard modes 一致**
  - **Dependencies:** `TASK-164`, `TASK-193` | **Unit Test:** `terminfo_keys_match_legacy_encoder_modes`
  - **Original gap:** `kcuu1`、`kcud1`、`kcub1`、`kcuf1`、`khome`、`kend`、`kich1`、`kdch1`、`kpp`、`knp`、`kf1`–`kf12`、`kbs`、`kcbt`、`kent`，以及 `smkx`／`rmkx`。
  - **Done:** 用 fake translated keys 對照 legacy encoder bytes；驗證 keypad 開／關、application cursor、NumLock 同 Shift/Ctrl 情況。只宣告對應 mode 下確實輸出嘅 sequences，模式切換同 key definitions 一齊驗證；Kitty negotiation 唔改壞 legacy contract。真 PTY ncurses keypad probe 確認 key codes，另跑 keyboard／IME ownership regression。
  - **Implementation evidence（2026-11-17）:** 已宣告 key definitions 同 smkx／rmkx；fake encoder modes／NumLock、既有 Shift/Ctrl／IME regression、真 PTY ncurses key decoding PASS。未新增 Kitty flags。 Workspace／fmt／Clippy PASS；checkbox 保持 `[ ]`，詳見 `VERIFICATION.md`。

- [x] **TASK-215 — 宣告 cursor 顯示同隱藏能力**
  - **Dependencies:** `TASK-170`, `TASK-193` | **Unit Test:** `terminfo_cursor_visibility_matches_raster`
  - **Original gap:** `civis`／`cnorm`；core 同 raster 有 cursor visibility 路徑。
  - **Done:** Capability sequences 對應 core mode 同 deterministic raster pixels；顯示／隱藏唔改 grid，切 focus 同 blink 後仍一致。唔將 normal visibility 當成未驗證嘅 cursor shape／高亮模式；真 Sway TUI 退出後驗證 cursor 恢復。
  - **Implementation evidence（2026-11-17）:** 已宣告 civis／cnorm；core visibility、scale 1／2、focus／blink 同 deterministic raster pixels PASS。真 desktop TUI 退出後 cursor 驗收待完成。 Workspace／fmt／Clippy PASS；checkbox 保持 `[ ]`，詳見 `VERIFICATION.md`。

- [x] **TASK-216 — 宣告已支援嘅文字樣式**
  - **Dependencies:** `TASK-169`, `TASK-193` | **Unit Test:** `terminfo_text_styles_match_raster`
  - **Original gap:** `smso`／`rmso`、`smul`／`rmul`、`dim`、`sitm`／`ritm`、`invis`。現有 `rev` 唔代替 standout mode 定義。
  - **Done:** 每項 entry 驗證 core flags、固定 raster 結果同退出樣式後嘅狀態；組合 bold／inverse／underline／italic 時唔錯誤清除其他 attributes。未驗證嘅 blink、extended underline 或其他樣式唔順手宣告；真 TUI highlight／underline 另驗收。
  - **Implementation evidence（2026-11-17）:** 已宣告 smso／rmso、smul／rmul、dim、sitm／ritm、invis；core flags、raster 同組合樣式退出 PASS。未新增 blink 或 extended underline 宣告。 Workspace／fmt／Clippy PASS；checkbox 保持 `[ ]`，詳見 `VERIFICATION.md`。

- [x] **TASK-217 — 宣告 scrolling region 同刪行能力**
  - **Dependencies:** `TASK-213`, `TASK-193` | **Unit Test:** `terminfo_line_operations_respect_scroll_region`
  - **Original gap:** `csr`、`dl1`、`il`、`dl`、`indn`、`rin`；`ri`／`il1` 由 TASK-213 處理。
  - **Done:** 驗證上下邊界、參數展開、region 外內容、main／alt screen 同 cursor 結果；只宣告通過嘅行操作。固定 grid fixtures 覆蓋超出 region 嘅計數；真 PTY TUI redraw／scroll 另驗證。
  - **Implementation evidence（2026-11-17）:** 按使用者批准嘅 TASK-213 dependency 例外執行；其後使用者亦確認 TASK-213 運作正常。已宣告 csr、dl1、il、dl、indn、rin；main／alt、region 邊界保留、超量計數、cursor 同 ncurses tparm PASS。 Workspace／fmt／Clippy PASS；checkbox 保持 `[ ]`，詳見 `VERIFICATION.md`。

- [x] **TASK-218 — 宣告增刪同清除字元能力**
  - **Dependencies:** `TASK-193` | **Unit Test:** `terminfo_character_operations_preserve_cell_boundaries`
  - **Original gap:** `ich1`、`dch1`、`ich`、`dch`、`ech`。
  - **Done:** 用固定 grid 驗證插入、刪除、erase 嘅參數化結果、行尾截斷、CJK wide cells 同 combining 內容；只宣告符合 core 行為嘅 sequences。加跑 CJK／selection regression，唔喺本 TASK 擴大 parser 實作。
  - **Implementation evidence（2026-11-17）:** BLOCKED：ich1／ich 插入後行尾可以剩下孤立 wide-cell leading half；dch1／dch／ech 操作 wide-cell leading half 後可以剩下孤立 spacer。五項保持未宣告；新增 deterministic reproducer 同防止誤宣告嘅 assertion。保護測試 PASS 唔代表字元操作已修復。 Workspace／fmt／Clippy PASS；checkbox 保持 `[ ]`，詳見 `VERIFICATION.md`。
  - **2026-11-27:** 已修正 core，涵蓋 wide cells、combining、過量 count、soft wrap 同 Copy，五項能力已宣告。見 `VERIFICATION.md`。
  - **原有跟進方案（已實作）:** 獨立修正 core adapter 嘅 ICH／DCH／ECH wide-cell 邊界、行尾截斷及 combining 保留；加跑 selection／Copy／raster tests，通過後先回到本 TASK 宣告能力。唔以 parser rewrite 或未驗證 dependency upgrade 解決。

- [x] **TASK-219 — 宣告 cursor 定位、保存同 tab navigation 能力**
  - **Dependencies:** `TASK-193` | **Unit Test:** `terminfo_cursor_operations_match_core_state`
  - **Original gap:** `home`、`hpa`／`vpa`、`sc`／`rc`、`el1`、`ht`／`cbt`；部分操作目前可由 `cup` 等替代。
  - **Done:** 固定 event sequences 驗證 absolute position、save／restore 嘅 cursor／attributes 語義、清除行左側、default／自訂 tab stops 同畫面邊界；只補有明確行為證據嘅項目。唔假設 tab 永遠係八格，compiled 參數展開須同 core fixtures 一致。
  - **Implementation evidence（2026-11-17）:** PARTIAL：home、hpa／vpa、sc／rc、el1、ht 已宣告並通過 core／compiled tests。cbt 保持未宣告：清除 tab stops，只設 columns 5、11（zero-based），由 column 5 執行 CBT 後仍停喺 5，預期應退到左邊界 0。保留 reproducer 同未宣告 assertion。 Workspace／fmt／Clippy PASS；checkbox 保持 `[ ]`，詳見 `VERIFICATION.md`。
  - **2026-11-27:** 已完成 core 同 compiled entry 修正，見最新驗證紀錄。
  - **原有跟進方案（已實作）:** 獨立修正 CBT 喺冇較早 tab stop 時退到 column 0；覆蓋 default／自訂／全清 tab stops 同左右邊界，通過後先宣告 cbt。

- [x] **TASK-220 — 驗證 background-color erase 宣告**
  - **Dependencies:** `TASK-173`, `TASK-193` | **Unit Test:** `terminfo_background_erase_matches_core_and_raster`
  - **Original gap:** `bce`。已見 core 清除行時使用目前背景色；其他 erase／scroll paths 尚未逐項驗證。
  - **Done:** 驗證 clear line／screen、erase chars、insert／delete line 同 scroll 新空白格嘅 default／indexed／RGB 背景；包含 inverse、main／alt screen 同固定 raster 結果。全部符合 bce 語義先宣告；否則保持未宣告並記錄差異，另提修正 TASK。真 ncurses colored-background redraw 另驗收。
  - **Implementation evidence（2026-11-17）:** 已宣告 bce；120 組 core／raster cases 覆蓋 default／indexed／RGB、inverse、main／alt 同 erase／insert／delete／scroll 空白格。Compiled bce flag 同 headless Sway ncurses colors regression PASS。 Workspace／fmt／Clippy PASS；checkbox 保持 `[ ]`，詳見 `VERIFICATION.md`。

## 整體驗收重現嘅問題（2026-11-27）

本輪使用者指定只用 headless 測試。桌面手感同實體顯示器驗收另外記錄。

- [ ] **TASK-221 — Ptyra Copy 跨硬換行時排除未寫入嘅行尾空格**
  - **Platform:** 雙平台共用 selection 邏輯；Windows Clipboard 端到端依 `TASK-236`。
  - **Dependencies:** `TASK-043`, `TASK-044`, `TASK-146` | **Unit Test:** `linear_copy_preserves_written_spaces_without_grid_padding`
  - **Done:** 普通跨行 selection 只喺中間硬行尾略過未寫入嘅空格。保留實際輸出嘅尾部空格、Tab、combining、CJK 同 soft wrap，支援 snapshot、history 同重畫。真 Firefox／Kitty 客戶端核對 UTF-8 bytes。

- [ ] **TASK-222 — PTY window size 提供實際 terminal 像素尺寸**
  - **Platform:** 雙平台共用語義；Linux 用 `TIOCGWINSZ`。ConPTY 無像素欄位，Windows 只同步 rows／columns，唔宣稱像素尺寸。
  - **Dependencies:** `TASK-021`, `TASK-024`, `TASK-167` | **Unit Test:** `pty_window_pixels_match_terminal_content`
  - **Done:** 建立／resize PTY 時更新 TIOCGWINSZ 嘅 grid 同 pixel 數值，沿用 terminal query 所報嘅完整 cell 範圍。測新舊 Tab、resize 同 Kitty 官方 direct image probe。

- [ ] **TASK-223 — Direct Kitty Graphics 接收無 padding 嘅最後一個 base64 chunk**
  - **Platform:** 雙平台共用 parser；Windows 端到端受 ConPTY 轉譯限制（見 `TASK-248`），唔宣稱 Windows Kitty Graphics 可用。
  - **Dependencies:** `TASK-185`, `TASK-187` | **Unit Test:** `graphics_final_chunk_accepts_canonical_unpadded_base64`
  - **Done:** 現有 byte/pixel 限額同輸入檢查繼續有效；最後 chunk 接受正確嘅有 padding／無 padding base64。驗證實際官方 `kitten icat` direct PNG 像素，另外記錄未支援嘅 RGB24 probe 同 file/SHM transport。

## OpenGL Renderer（2026-11-30 批准實作）

- [x] **TASK-224 — Linux 只用 OpenGL terminal renderer，保留跨平台繪圖**
  - **Dependencies:** `TASK-030`, `TASK-126`, `TASK-167`, `TASK-196`, `TASK-197`
  - **Done:** Wayland/EGL 用有界 atlas 同 batch 畫 terminal、tabs、選取、IME、menu、notice、paste prompt 同 Kitty 圖像；凍結選取留喺 GPU；冇 CPU frame upload／readback。EGL 不可用時清楚報錯退出，唔靜默切返 CPU。共用 OpenGL 3.3/GLES 3.0 draw code 唔依賴 Wayland；唔包含 Windows runtime。
  - **Verification:** `opengl_profiles_match_cpu_terminal_pixels`、atlas bounds、Linux EGL unavailable、真 AMD headless Sway/Screenshots、Fcitx5、workspace 同 Windows library target。
  - **Status review 2026-11-30:** 使用者批准核對並更新狀態；已核對 `47d9380` 實作及 `VERIFICATION.md` 原有 AMD／Sway／Fcitx5 驗證記錄，dependencies 全部 `[x]`。本次重跑雙平台 workspace／fmt／Clippy、Linux GLES／GL 共用像素比對通過；原有真機記錄沿用，唔聲稱今次重跑 Sway／Fcitx5。

## Linux / Windows 同時兼容（2026-11-30 規劃；實作逐項批准）

以下原先只批准寫入 TASK 規劃；實作仍需逐項指定同 APPROVE。2026-11-30 使用者另行批准 TASK-225 實作，build job／test thread 及驗證程序 CPU affinity 限為 1；其他 TASK 未因此獲授權。目標係同一套 Rust core 同時支援 Linux 原生 Wayland 同 Windows 原生視窗，共用 OpenGL 繪圖；Windows 唔依賴 WSL、XWayland、GTK、Qt、Electron 或 WebView。Linux 保留 Sway/Fcitx5、Wayland Clipboard 同 Primary Selection。首個 Windows 驗收基線暫定 Windows 11 x64；其他版本／架構未驗收前唔宣稱支援。

`TASK-224` 保留原有 Linux 交付邊界，經使用者批准核對後已更新完成狀態；Windows context 另由 `TASK-227` 負責。既有 `[x]` 唔代表 Windows app 已完成，亦唔代表 Linux 真機 gates 已全部通過。`SCOPE.md`／`AGENTS.md` 嘅平台定位由 `TASK-225` 同步。

| 類別 | 工作邊界 |
|---|---|
| 雙平台共用 | Terminal core、TabId／Tabs、selection、Paste policy、IME target ownership、OpenGL draw code、config schema、資源上限 |
| Windows Only | 原生視窗／事件／DPI、OpenGL context、ConPTY、Windows 鍵鼠／Clipboard／IME、字型來源、系統路徑／URL opener、Windows artifact |
| Linux 保留 | Wayland/EGL、Unix PTY、Fontconfig、Fcitx5 text-input-v3、Wayland Clipboard／Primary、現有安裝路徑 |

**狀態註記 2026-12-03：** `TASK-236`–`TASK-238` 實作時 `TASK-234`／`TASK-235` 仍係 `[ ]`；標記前述 TASK `[x]` 前，須先處理其 Dependencies 狀態，唔可跳過。ConPTY 唔再另設 VT 能力驗證 TASK，改按 WezTerm／Windows Terminal 做法自帶 OpenConsole（`TASK-248`）；ConPTY 已知轉譯限制照樣存在，Windows 只宣稱有證據嘅能力。

只抽離兩邊實際需要共用嘅邏輯，沿用 `TabPty`、現有 reducers、renderer 同測試 fixtures；唔複製成兩套 Terminal／Tabs／安全策略，唔為移植建立通用插件框架。新 dependency／FFI 依既有授權、安全邊界同資源規則處理。以下測試名稱係驗收要求，實際執行結果見 `VERIFICATION.md`，唔因列出名稱就當成 PASS。

- [x] **TASK-225 — 雙平台共用：隔離平台編譯邊界**
  - **Dependencies:** `TASK-001`, `TASK-004`, `TASK-005` | **Unit Test:** `platform_boundaries_preserve_shared_core`
  - **Done:** 同步 SCOPE／AGENTS 嘅雙平台定位；盤點 Cargo dependencies、module exports、entry point、examples 同 Unix-only fixtures。共用 library 可喺 Linux／Windows native target 編譯及測試，Windows 共用部分唔要求 Wayland、Unix FD 或 fc-match；保留 Linux runtime。沿用現有 API，新增平台入口只提供所需邊界；Windows GUI 接線留畀 TASK-233，唔用空殼 executable 冒充支援。
  - **Source / verification:** `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/main.rs`, `src/tabs.rs` 同實際受影響 callers／fixtures；fake 平台事件比較共用 reducer 結果，另做雙 native target library checks。
  - **Execution 2026-11-30:** 已批准實作；Windows／Linux native 目標測試、workspace、fmt 同 all-targets／all-features Clippy 通過，全程單一 CPU／job／test thread。SCOPE／AGENTS 已同步；無新 Cargo dependency，Windows 原生 runtime 仍未提供。完整結果及既有 ignored 見 `VERIFICATION.md` TASK-225；使用者已明確批准標記 [x]、git commit 同 push。

- [x] **TASK-226 — Windows Only：原生視窗事件及 DPI lifecycle**
  - **Dependencies:** `TASK-225`, `TASK-010`, `TASK-015` | **Unit Test:** `windows_window_events_preserve_focus_and_geometry`
  - **Done:** 建立及銷毀原生視窗，將 close、focus、resize、minimize／restore、DPI 變更轉成有界 app events；正確區分 client logical／physical coordinates，零尺寸唔配置 framebuffer，失焦清理 pending input。事件迴圈可阻塞等待並被工作喚醒，唔固定高頻 polling；不自行修改系統 DPI 設定。
  - **Verification:** Fake message sequence 驗證事件次序、重複 close、超額尺寸同跨螢幕 DPI；真 Windows 視窗移動／最小化另驗收。
  - **Headless:** Windows 預設 workspace regression 包含獨立、非 input Win32 desktop 嘅原生視窗 lifecycle 測試；不切換使用者畫面，測試後釋放 desktop。可見視窗同實體跨螢幕 DPI 結果另行記錄。
  - **Execution 2026-11-30:** 共用 fake sequence、Windows native headless、可見原生視窗移動／最小化驗收通過；Windows／Linux workspace、fmt、all-targets／all-features Clippy 通過，全程單 CPU／job／test thread。實體跨螢幕 DPI 未驗；OpenGL／完整 runtime 接線留畀後續 TASK。詳見 `VERIFICATION.md` TASK-226；使用者已批准完成後標記 [x]、git commit 同 push。

- [x] **TASK-227 — Windows Only：接通共用 OpenGL renderer**
  - **Dependencies:** `TASK-224`, `TASK-226` | **Unit Test:** `windows_gl_context_preserves_renderer_lifecycle`
  - **Done:** Windows 建立符合共用 desktop OpenGL 3.3 路徑嘅 context，處理 current thread、resize、swap 同釋放；沿用共用 glyph atlas／batch／overlay／graphics，唔重寫 draw code。無 dirty state 或視窗最小化時唔持續繪圖；context／driver 不可用時清楚報錯，唔靜默換 CPU backend。失敗途中釋放已建立資源。
  - **Source / verification:** `src/renderer/opengl.rs` 同 Windows context adapter；fake lifecycle／failure injection 加真 Windows GPU 畫面驗收。Linux GLES 3.0 同 Windows GL 3.3 使用相同 scene fixtures；唔以 context 建立成功代替像素正確性。
  - **Execution 2026-11-30:** WGL 3.3 core 接通共用 renderer；Intel UHD 630 隱藏原生視窗 headless 像素／resize／swap／context 還原／部分失敗清理通過，納入 Windows 預設 workspace。Fake 驗證 idle／最小化抑制及失敗鎖定；Linux GLES／GL 共用 fixture、雙平台 workspace／fmt／Clippy 通過，全程單 CPU／job／test thread。此驅動喺非 input desktop 嘅 WGL make-current 失敗，GPU fixture 改用完全隱藏 HWND；真機可見畫面、長時間 soak 同完整 Windows runtime 不作完成聲稱。詳見 `VERIFICATION.md`；使用者已批准完成後標記 [x]、commit／push。

- [x] **TASK-228 — Windows Only：載入系統字型及 CJK fallback**
  - **Dependencies:** `TASK-225`, `TASK-032`, `TASK-033`, `TASK-034`, `TASK-168` | **Unit Test:** `windows_font_discovery_preserves_coverage_and_limits`
  - **Done:** 按現有 font family／size 設定從 Windows 字型來源取得可用 faces，支援 collection index、Unicode 路徑同繁體中文 fallback；共用可用 rasterizer、metrics 同 glyph cache，唔要求 Fontconfig 或寫死 Linux 字型路徑。候選數、字型 bytes 同總 cache 有界，缺字／壞檔有明確結果。
  - **Source / verification:** `src/runtime/fonts.rs`, `src/font/`, `src/renderer/raster.rs` 同 Windows 字型 adapter；fake font inventory 驗 coverage、缺檔、collection、限額；真 CJK／combining 畫面另驗。
  - **Execution 2026-11-30:** 唯讀 Windows 已安裝字型 registry，按真 family metadata／TTC index 載入共用 FontVec；沿用 raster／metrics／glyph cache。Fake inventory、真 Unicode 檔案／超限檔、Windows 系統繁中／combining coverage、隱藏視窗 GPU 像素通過；雙平台 workspace／fmt／Clippy 同 Linux EGL regression 通過，全程單 CPU／job／test thread。`ttf-parser 0.25.1` 既有停止維護風險未消除；未驗可見桌面，完整 Windows runtime 留畀 TASK-233。詳見 `VERIFICATION.md`／`DEPENDENCIES.md`；使用者已批准完成後標記 [x]、commit／push。

- [x] **TASK-229 — Windows Only：ConPTY 啟動獨立 Shell**
  - **Dependencies:** `TASK-225`, `TASK-020`, `TASK-021`, `TASK-131` | **Unit Test:** `windows_conpty_spawn_is_tab_owned`
  - **Done:** 每個 Tab 建立獨立 ConPTY 同 child；明確 Windows 預設 Shell、工作目錄、環境及參數傳遞規則，唔依賴 Unix SHELL／terminfo 安裝路徑，唔虛報能力。保留含空格／中文路徑，唔將不可信文字拼成 Shell 指令；child 只繼承所需 handles。API 不可用或啟動失敗時回報錯誤並回收部分資源。
  - **Verification:** Fake process／handle adapter 驗 TabId、argv、environment、cwd、啟動各步失敗；真 PowerShell 同 cmd 啟動另驗，WSL 唔係必要 runtime。
  - **Execution 2026-11-30:** 已批准實作及標記；共用 fake spawn／失敗回收測試喺 Windows／Linux 通過。Windows 原生 headless 驗 cmd、PowerShell、Unicode executable／cwd／argv／environment、獨立 ConPTY／child、handle 不外洩同直接 child 清理；兩平台 workspace、fmt、all-targets／all-features Clippy 全部通過，全程單 CPU／job／test thread。資料流同 runtime 接線保留後續 TASK；完整結果見 `VERIFICATION.md` TASK-229。使用者已批准 git commit／push。

- [x] **TASK-230 — Windows Only：ConPTY 有界雙向資料流**
  - **Dependencies:** `TASK-229`, `TASK-022`, `TASK-023`, `TASK-026`, `TASK-178` | **Unit Test:** `windows_conpty_io_handles_partial_progress_and_backpressure`
  - **Done:** ConPTY bytes 接入現有 terminal parser 同 input queue；處理 partial read／write、UTF-8 跨 chunk、EOF、broken pipe、取消同 queue backpressure。阻塞 pipe I/O 唔卡住 GUI；若需要 worker，先記錄必要性、數量上限、wake 同 shutdown 設計。唔為每個 Tab 加無界 threads／queues；每輪處理有 budget，唔記錄 payload。
  - **Verification:** Fake pipe 注入分段、零進度、錯誤、取消同超量 stream；驗 bytes 次序、GUI 可繼續處理事件同原 Tab 路由。
  - **Execution 2026-11-30:** 已批准實作及標記；overlapped pipes 接共用 parser／input queue，無新增 worker。兩平台 fake partial／backpressure／UTF-8／Tab routing 通過；Windows 原生 headless 驗 completion events、64 KiB 次序、取消及 PowerShell 繁中 roundtrip。兩平台 workspace、fmt、all-targets／all-features Clippy 全部通過，全程單 CPU／job／test thread。完整退出及 GUI runtime 仍屬後續 TASK；完整結果見 `VERIFICATION.md` TASK-230。使用者已批准 git commit／push。

- [x] **TASK-231 — Windows Only：同步 ConPTY 尺寸**
  - **Dependencies:** `TASK-229`, `TASK-024`, `TASK-136` | **Unit Test:** `windows_conpty_resize_tracks_tab_grid`
  - **Done:** 依已驗證 rows／columns 同步各 Tab grid 同 ConPTY；DPI／font／視窗 resize 只用實際 terminal 區域。拒絕無效／超額尺寸，處理 API 失敗同已退出 session，唔將失敗當成功或改錯 Tab。
  - **Verification:** Fake resize 驗最小／最大尺寸、重複 resize、失敗同多 Tab 對應；真 Shell size query 另驗。
  - **Execution 2026-11-30:** 已批准實作及標記；共用 resize state／Tab grid routing，Windows 使用有界 COORD、child liveness 同 ResizePseudoConsole，失敗保留舊尺寸。兩平台 fake 邊界／重複／失敗／退出／Tab 隔離通過；Windows 兩個 PowerShell sessions 真 headless size queries 驗放大、縮小同隔離。兩平台 workspace、fmt、all-targets／all-features Clippy 全部通過，全程單 CPU／job／test thread。GUI event 接線保留 TASK-233；完整結果見 `VERIFICATION.md` TASK-231。使用者已批准 git commit／push。

- [x] **TASK-232 — Windows Only：ConPTY 退出及關閉回收**
  - **Dependencies:** `TASK-230`, `TASK-025`, `TASK-134`, `TASK-135` | **Unit Test:** `windows_conpty_shutdown_is_bounded_and_tab_isolated`
  - **Done:** 區分 child exit、EOF、user 關 Tab 同 app shutdown；關閉順序容許輸出 drain／取消，同時避免 ConPTY close、pipe worker 同 GUI 互相等待。回收所屬 handles／workers／child，唔清理其他 Tab 或無關 process；重複 close 安全，無法完成清理明確報錯。
  - **Verification:** Fake exit／EOF 次序、持續輸出時關閉、啟動部分失敗同 pending write；真 repeated open／close、退出碼同 handle／child 洩漏另驗。
  - **Execution 2026-11-30:** 已批准實作及標記；child exit 事件同 output drain 分離，明確取消後以 bounded poll 確認 I/O／child 完成再回收。Fake 次序／timeout／retry／隔離及 Windows 真退出碼 259、post-exit drain、持續輸出／pending write、6 次開關 handle 基線、其他 child 存活均通過。兩平台 workspace、fmt、all-targets／all-features Clippy 通過，全程單 CPU／job／test thread；詳見 `VERIFICATION.md` TASK-232。使用者已批准 commit／push。

- [x] **TASK-233 — 雙平台共用：接通 Windows runtime 同現有 Tabs**
  - **Dependencies:** `TASK-226`, `TASK-227`, `TASK-228`, `TASK-230`, `TASK-231`, `TASK-232`, `TASK-137`, `TASK-139` | **Unit Test:** `shared_runtime_routes_windows_and_linux_tabs_identically`
  - **Done:** Windows executable 接通視窗、ConPTY output、共用 Terminal／Tabs 同 renderer，顯示真 Shell output、Tab bar、title 同既有 overlays。只抽離 Linux runtime 內實際共用部分，沿用 TabPty／TabId；active-only render、hidden output、core replies、資源上限同失敗隔離一致。新增／切換／關閉 actions 可由 fake input 驅動；真鍵鼠分別依 TASK-234／235 接入。保留 Linux entry point 同完整原有行為。
  - **Source / verification:** `src/main.rs`, `src/runtime.rs`, `src/runtime/sessions.rs`, `src/tabs.rs`, `src/tabs/output.rs` 同必要 callers；同一 fake event sequence 跑兩種 adapters，驗 5–10 Tabs 隔離同 redraw suppression；雙平台 executable build 另驗。
  - **Execution 2026-11-30:** 已接 Windows native window／WGL／ConPTY、共用 Tabs／parser／core replies／bar／title／selection／notice；抽離共用 session／preedit／selection draw code，Linux 原有路徑保留。十 Tabs fake sequence、五個真 Shell＋隱藏視窗、192 waits／超額 rollback、退出／關閉／idle suppression 通過；Windows 247 unit／1 integration／2 doc，Linux 357 unit／18 integration／2 doc，兩平台 build／fmt／Clippy 同 Linux EGL 通過，全程單 CPU／job／test thread。實體桌面、fractional font scale、真鍵鼠／Clipboard／IME 仍未交付或驗收；界線及 fixture 修正證據見 `VERIFICATION.md` TASK-233。依使用者批准標記 [x]、commit／push。

- [x] **TASK-234 — Windows Only：鍵盤事件接入共用輸入路由**
  - **Dependencies:** `TASK-233`, `TASK-130`, `TASK-164`, `TASK-183` | **Unit Test:** `windows_keyboard_preserves_shortcuts_and_text_ownership`
  - **Done:** Windows key／text events 映射現有 modifiers、shortcuts、legacy／Kitty encoder，區分 press／repeat／release、實體鍵同文字。支援 keyboard layout、AltGr、dead keys 同 UTF-16 supplementary characters，唔重複發送 key 同 text；失焦釋放 ownership，menu／paste prompt 消耗嘅輸入唔漏入 PTY。為 TASK-238 保留 IME consumption 路徑，唔虛報未驗證 Kitty flags。
  - **Verification:** Fake key／text sequences 驗 Ctrl／Alt／Shift、repeat、layout、surrogate、shortcut 同 focus；真 PowerShell／cmd 編輯、Ctrl+C、navigation 同中文 IME 回歸另驗。
  - **Execution 2026-12-01:** 使用者已 APPROVE 實作；Dependencies 均為 `[x]`。已完成 Windows window／keyboard adapter、純輸入 router、共用 bindings matcher 同 runtime 接線；目標測試先 RED 後 PASS。Windows／Linux 序列 workspace 分別 268／406 項通過，兩平台 fmt／Clippy 通過；隱藏視窗 cmd／PowerShell debug、release 各連續五次及 MSYS2 Bash release 通過，已更新 `ptyra.exe`。實體鍵盤、多 layout／dead-key／AltGr 同中文 IME 桌面驗收未跑；維持 `[ ]`，狀態更新另待批准。詳見 `VERIFICATION.md`。

- [x] **TASK-235 — Windows Only：滑鼠事件接入選取及 Tabs**
  - **Dependencies:** `TASK-233`, `TASK-138`, `TASK-141`, `TASK-142`, `TASK-157`, `TASK-162`, `TASK-203` | **Unit Test:** `windows_pointer_routes_selection_tabs_and_mouse_reports`
  - **Done:** 將 Windows pointer／wheel／capture 事件接入共用選取、scroll、Tab bar、context menu 同 terminal mouse reporting；DPI 後命中位置一致，拖出視窗／capture lost／失焦唔留下 stuck drag。沿用右鍵／Shift+右鍵 ownership；Windows 無 Primary Selection 能力時明確停用該路徑，唔將 middle-click 偷換成普通 Clipboard Paste。
  - **Verification:** Fake pointer 驗拖曳、double／triple click、wheel、Tab switching、capture lost 同 TUI mouse mode；真 Windows selection／HiDPI 另驗。
  - **Execution 2026-12-03:** 使用者 APPROVE 後接通 Win32 pointer／wheel／capture、共用 selection／mouse reporting／scroll、Tab bar 同 Windows unavailable 選單；原生 capture 測試納入現有獨立 desktop fixture，隱藏 runtime 驗中文選取、選單鍵盤 ownership、細幅滾輪及 stale Tab。Windows／Linux workspace、fmt／Clippy 通過；實體滑鼠、多螢幕 DPI 同互動 TUI 未驗，維持 `[ ]`。詳見 `VERIFICATION.md` TASK-235。

- [x] **TASK-236 — Windows Only：Copy 發佈 Unicode Clipboard**
  - **Dependencies:** `TASK-234`, `TASK-235`, `TASK-146`, `TASK-154`, `TASK-155`, `TASK-159` | **Unit Test:** `windows_clipboard_copy_preserves_text_and_ownership`
  - **Done:** Copy 使用共用 selection text，透過 Windows Unicode Clipboard 發佈；保留繁體中文、spaces／tabs、hard／soft wrap 同原本換行，唔 trim／normalize。UTF-8／UTF-16 轉換同 payload 有界；嵌入 NUL 等無法無損表示嘅內容明確報錯，唔靜默截斷。無 selection 唔清空外部 Clipboard；驗證／配置先於發佈，鎖定或 ownership 失敗可恢復；OSC 52 write 沿用 opt-in policy。
  - **Verification:** Fake Clipboard 驗 memory ownership transfer、失敗釋放、busy、empty selection 同 Unicode；真 Ptyra → Firefox／記事本逐方向核對文字，系統發佈失敗限制如實記錄。
  - **2026-12-03 實作記錄：** 已接 Copy／Unicode Clipboard 及 OSC 52 opt-in；fake、Linux 回歸、兩平台 fmt／Clippy 通過。Windows unit 286 PASS、1 FAIL（私人 window station 建立被拒，OS error 5）、4 ignored；原生 Clipboard 同 Firefox／記事本驗收未完成，保持 `[ ]`。詳見 `VERIFICATION.md` TASK-236。

- [x] **TASK-237 — Windows Only：Paste 綁定原 Tab 同安全策略**
  - **Dependencies:** `TASK-236`, `TASK-150`, `TASK-151`, `TASK-152` | **Unit Test:** `windows_clipboard_paste_preserves_payload_and_original_tab`
  - **Done:** 有界讀取 Windows Unicode Clipboard，驗證格式、大小、UTF-16 同終止邊界，唔靜默替換壞字元／截斷／改換行。讀取及多行確認綁定原 TabId 同 lifecycle；切／關 Tab 後唔送到其他 Shell。沿用 bracketed framing、非 bracketed 多行確認、queue backpressure 同 cancellation；busy／格式不可用有 metadata 錯誤，唔讀取或記錄無關 Clipboard 格式。
  - **Verification:** Fake Clipboard／PTY 驗 malformed UTF-16、超量、busy、owner 變更、pending paste 切／關 Tab 同 partial write；真 Firefox／記事本 → Ptyra 同雙平台 Clipboard 回歸另驗。
  - **2026-12-03 實作記錄：** 使用者 APPROVE 後接通 Ctrl+Shift+V、有界 Unicode 讀取、共用多行確認／bracketed framing、原 Tab cancellation 及 ConPTY pending-write 保護。目標測試、Linux 回歸及兩平台 fmt／Clippy 通過；Windows 保留私人 Clipboard station OS error 5 阻擋，真 Firefox／記事本 → Ptyra 未驗，保持 `[ ]`。詳見 `VERIFICATION.md` TASK-237。

- [x] **TASK-238 — Windows Only：中文 IME 組字及提交隔離**
  - **Dependencies:** `TASK-234`, `TASK-175`, `TASK-183` | **Unit Test:** `windows_ime_commits_once_to_matching_focus_epoch`
  - **Done:** 選定並記錄適合原生視窗嘅 Windows IME 接口及已驗證輸入法；composition 只更新共用 preedit overlay，結果文字只提交一次 UTF-8 到原 Tab。Windows callbacks 轉成共用 ownership 事件，唔套用 Wayland done serial 假設；處理 UTF-16、取消、focus／Tab epoch、key／text／IME 重複事件，唔盲目注入 Backspace 或改 grid。
  - **Verification:** Mock composition／result／key event sequence 驗重複、取消、stale event、快速切 Tab／focus／關閉；真 Windows 繁體中文輸入法驗收獨立於 Fcitx5。
  - **2026-12-03 實作記錄：** 使用者 APPROVE 後接通 IMM32 Unicode composition/result、共用 preedit、原 Tab／focus epoch／取消 token 及單次 UTF-8 enqueue。目標測試、Linux 回歸及兩平台 fmt／Clippy 通過；Windows 保留既有私人 Clipboard station OS error 5。使用者指定 Microsoft 倉頡，真機驗收未完成；候選位置屬 TASK-239，保持 `[ ]`。詳見 `VERIFICATION.md` TASK-238。

- [x] **TASK-239 — Windows Only：IME 候選位置跟隨游標及 DPI**
  - **Dependencies:** `TASK-238`, `TASK-226`, `TASK-176` | **Unit Test:** `windows_ime_candidate_anchor_tracks_cursor_and_dpi`
  - **Done:** 使用共用 cursor／preedit geometry 更新 Windows IME 所需座標；處理 client／screen、跨螢幕 DPI、resize、scroll、Tab 切換及視窗邊界。只向目前 focus epoch 更新位置，唔以移動 app 自畫 overlay 冒充系統候選視窗定位。
  - **Verification:** Fake geometry 驗負螢幕座標、scale 同 stale focus；真中文候選視窗喺單／多螢幕逐項驗收。

- [ ] **TASK-240 — Windows Only：解析使用者設定路徑**
  - **Dependencies:** `TASK-225`, `TASK-098` | **Unit Test:** `windows_config_path_preserves_explicit_override`
  - **Done:** 保留 `--config` 明確路徑優先；Windows 預設讀取使用者 application-data 下嘅 Ptyra config，唔依賴 Unix HOME／XDG 路徑或 cwd。共用現有 TOML schema、defaults、驗證及診斷；Unicode／空格路徑可用，缺檔使用 defaults，其他錯誤明確顯示。唔新增 Settings UI 或寫檔流程，唔改全域環境／使用者既有設定。
  - **Source / verification:** `src/main.rs`, `src/config/load.rs` 同平台路徑 adapter；fake environment／known-folder 結果驗 override、缺路徑、權限錯誤同 Linux XDG 路徑不變。
  - **Note 2026-12-03:** `src/main.rs` 已有暫時 `%LOCALAPPDATA%\ptyra\config.toml` 路徑；本 TASK 須定案 `LOCALAPPDATA` 或 `APPDATA` 並記錄理由，納入現有路徑測試，唔重複實作。Windows 亦須提供 config source 畀 `TASK-205` 使用。

- [ ] **TASK-241 — Windows Only：明確操作先開啟超連結**
  - **Dependencies:** `TASK-235`, `TASK-165` | **Unit Test:** `windows_hyperlink_opener_requires_validated_user_action`
  - **Done:** Windows opener 沿用現有 URL policy 同 user action gate；只將已驗證 URL 交畀系統 opener，唔經 shell command string，唔因 OSC output 自動開啟。阻止控制字元／不支援 scheme；開啟失敗只報必要 metadata，保留 Linux opener。
  - **Verification:** Fake opener 驗零自動呼叫、一次明確 click、惡意 URL 同失敗；真預設 browser 另驗。

- [ ] **TASK-242 — Windows Only：提供可攜式執行包**
  - **Dependencies:** `TASK-233`, `TASK-234`, `TASK-235`, `TASK-236`, `TASK-237`, `TASK-238`, `TASK-239`, `TASK-240`, `TASK-241`, `TASK-248` | **Unit Test:** `windows_package_manifest_matches_runtime_requirements`
  - **Done:** 建立最小 Windows x64 portable artifact，包含 executable、`TASK-248` 自帶 OpenConsole 檔案、必要 assets／native runtime 說明、授權及 checksum；由任意 cwd／中文路徑啟動，唔要求 Rust、WSL、fc-match 或 repo。Windows GUI 啟動唔附帶多餘 console，啟動錯誤仍可見；Linux `--install` 唔誤入 Windows。初版唔新增 MSI、自動更新、PATH／registry／全域安裝修改；列明 OS、OpenGL 同已驗證能力。
  - **Verification:** Manifest fixtures 核對 metadata／檔案／依賴；乾淨 Windows 使用者環境解壓啟動，確認 config 同既有資料唔被覆寫；保留 Linux packaging checks。

- [ ] **TASK-243 — 雙平台共用：建立 native CI 回歸及 artifact checks**
  - **Dependencies:** `TASK-202`, `TASK-242`, `TASK-249` | **Unit Test:** `ci_matrix_requires_linux_and_windows_native_checks`
  - **Scope 2026-12-03:** 基本雙平台 test／fmt／Clippy 已拆去 `TASK-249`；本 TASK 只負責 artifact、checksum 同 release 阻擋。
  - **Done:** 沿用 release workflow，Linux 同 Windows native runners 各自執行適用 workspace tests、fmt／Clippy 同 locked executable build；平台 fixtures 唔可靜默全部 skip。兩邊必要 checks 通過先產出對應 artifact／checksum；保留 pinned Actions、最小 token 權限同 draft release 規則。library-only／cross-compile PASS 唔代替 Windows executable；GPU／桌面 IME 未跑明確 NOT RUN。
  - **Source / verification:** `.github/workflows/release.yml` 同必要 fixtures；驗 matrix／失敗阻擋／artifact 名稱，實際 runner 結果另記；今次規劃唔觸發 workflow 或發布。

- [ ] **TASK-244 — Windows Only：量測資源及長時間穩定性**
  - **Dependencies:** `TASK-242`, `TASK-195`, `TASK-198` | **Unit Test:** `windows_resource_samples_keep_platform_metrics_distinct`
  - **Done:** 沿用 workload／soak scenarios，加入 Windows process resource collector；CPU 用單核基準，分開記錄 Ptyra／child、working set、private bytes、handles／threads 同可用 GPU memory，唔將 Windows 指標冒充 Linux PSS。固定 window／font／tabs／輸出／時長，idle 無忙等；缺值標 NOT AVAILABLE，唔以短測宣稱長期穩定或跨機更快。
  - **Source / verification:** `tools/benchmark.py`, `tools/soak.py`, `tools/soak_session.py` 同平台 collector；fake clock／counter 驗採樣、退出、缺值；真 1／5／10 Tabs 同 repeated close、IME／Clipboard soak 分別記錄結果，Linux harness 保持可用。

- [ ] **TASK-248 — Windows Only：自帶 OpenConsole 作 ConPTY 後端**
  - **Dependencies:** `TASK-229`, `TASK-230`, `TASK-231`, `TASK-232` | **Unit Test:** `windows_conpty_loader_uses_bundled_openconsole`
  - **Done:** 參考 WezTerm／Windows Terminal，從 executable 同目錄以完整路徑載入固定版本嘅 `conpty.dll` 同 `OpenConsole.exe`（Microsoft Terminal，MIT），唔經 DLL search path；沿用現有 ConPTY create／resize／close 路徑同 Tab ownership。缺檔、版本不符或載入失敗時明確報錯，唔靜默改用系統 conhost。唔另設 ConPTY VT 能力驗證 TASK；已知轉譯限制（Kitty Graphics／Keyboard、部分 mode／query）照樣記錄，唔因自帶 OpenConsole 宣稱完整 VT 透傳。新 native files 記錄版本、來源、授權、checksum 同 FFI 安全邊界。
  - **Verification:** Fake loader 驗完整路徑、缺檔、版本不符同失敗回收；真 Windows 以自帶 OpenConsole 啟動 cmd／PowerShell，重跑 `TASK-229`–`TASK-232` native regression。

- [ ] **TASK-249 — 雙平台共用：最小 native CI 回歸**
  - **Dependencies:** `TASK-225` | **Unit Test:** `ci_runs_linux_and_windows_workspace_checks`
  - **Done:** Pull request／push 時，Linux 同 Windows native runners 各自執行適用 workspace tests、fmt 同 all-targets Clippy；需要 GPU／桌面／私人 window station 嘅 fixtures 明確標 ignored 並列出，唔靜默全部 skip。唔產出 artifact、唔發布；沿用 pinned Actions 同最小 token 權限。
  - **Verification:** Workflow fixture 驗 matrix 包含兩個 native OS 同失敗阻擋；實際 runner 結果另記，未觸發前標 NOT RUN。

## Profiling 修正（2026-11-30 使用者 APPROVE）

- [ ] **TASK-245 — Kitty Graphics parser 空結果避免大型回傳 copy**
  - **Platform:** 雙平台共用；Linux／Windows native regression 分開報告。
  - **Dependencies:** `TASK-115`, `TASK-184`, `TASK-195` | **Unit Test:** `kitty_graphics_plain_text_preserves_stream_state`
  - **Done:** 普通文字／未完成指令直接回傳空結果，避免逐 byte 複製包含完整 `GraphicsCommand` 嘅大型結果；保留 ASCII／UTF-8、ANSI／OSC／APC state、CAN／SUB、完成指令、錯誤 latch／recovery、payload limits 同 transport 拒絕策略。Unit／workspace／fmt／Clippy 通過；release copy-count／assembly 驗證空結果無原有 856-byte copy，同機同 workload 比較 CPU 時間同吞吐量，唔以 CPU 百分比必須下降作完成條件。
  - **Source / verification:** `src/kitty/graphics.rs` 同 parser／runtime graphics regressions；沿用 TASK-195 harness，真 RX 6600／headless Sway 測 64 MiB ASCII、ANSI／中文 log。Linux／Windows 檢查分開報告，唔以 cross-compile 冒充 Windows native execution；實體桌面、原有使用者 log 同輸入延遲另驗。
  - **Status:** 2026-11-30 實作及 Linux 驗證完成；結果見 `VERIFICATION.md`「TASK-245」。Windows native regression 未跑，狀態更新未獲批准；保留 `[ ]`。

### 雙平台交付 Gate（真機驗收，唔當作 Unit TASK）

兩邊獨立記錄 OS／compositor／IME／GPU driver／commit、步驟同 PASS／FAIL／NOT RUN。保留下面原有 Linux gates，唔重設現有 checkbox；新增 Windows 工作唔令未完成嘅 Linux 功能變成已完成。Windows 無 Primary Selection 屬平台能力差異，必須明示；未完成 Settings／SSH／Help 等既有 TASK 唔順手實作，介面只顯示實際可用能力。

- [ ] **Windows 原生啟動／OpenGL：** TASK-225–233、TASK-240、TASK-242 完成後，無 WSL 啟動真 GUI／Shell；驗最小化、restore、resize、DPI、CJK、所有已支援 overlays／graphics；GL 不可用明確報錯。
- [ ] **Windows Shell／Tabs：** TASK-234／235 後，PowerShell 同 cmd 真互動；5–10 Tabs 獨立輸出、切換／關閉／resize／child exit，無跨 Tab 串流、卡死或殘留所屬 child／handle；唔因 ConPTY 可用就宣稱全部 Unix TUI 可用。
- [ ] **Windows Clipboard／Selection：** TASK-236／237 後，Firefox／記事本 ↔ Ptyra 雙向測繁體中文、supplementary characters、spaces／tabs、soft／hard wrap、原有換行、empty／large／busy；多行確認及切／關 Tab 隔離逐項記錄。
- [ ] **Windows 中文 IME：** TASK-238／239 後，記錄已測 Windows 繁體中文輸入法，驗切換、長組字、commit 只一次、candidate position、快速 focus／Tab 變更、DPI／多螢幕；mock PASS 唔代表真 IME PASS。
- [ ] **Linux 保持兼容：** Windows 共用改動後，重跑原生 Sway／Fcitx5、EGL/GLES、Clipboard／Primary、Tabs／selection、鍵鼠、已支援 Kitty、安裝及資源回歸；唔以 Windows 結果代替 Linux 原有 gates。
- [ ] **雙平台交付及穩定性：** TASK-243／244／249 後，各 native CI 同乾淨環境 artifact 啟動有證據；固定 workload／soak 分開報告效能同資源趨勢。未執行場景仍標 NOT RUN，唔宣稱 full compatibility。

## Shell 設定及啟動診斷（2026-12-01 使用者 APPROVE）

- [ ] **TASK-246 — 同一份 TOML 指定 Shell 路徑及參數**
  - **Platform:** 雙平台共用。
  - **Dependencies:** `TASK-098`, `TASK-229`, `TASK-233` | **Unit Test:** `shell_config_preserves_program_and_arguments`
  - **Done:** 現有 `config.toml` 以 `[shell]` 指定執行檔及參數列表，首次／新增 Tab 一致使用；省略時保留平台預設。驗證類型、絕對路徑、NUL 及限額，唔拼 shell command。Windows 啟動失敗保留階段及 OS error code，唔記錄參數／環境／PTY 內容。調查原有 release 啟動錯誤，按實際重現證據處理。
  - **Source / verification:** `src/config{.rs,/shell.rs}`, `src/runtime{.rs,/windows.rs,/windows_tests.rs}`, `src/pty/windows{.rs,_tests.rs}`, `src/main.rs`、設定例子及必要回歸。先 RED 後實作；驗設定／參數／失敗 rollback、cmd／MSYS2 Bash release 啟動及雙平台 workspace／fmt／Clippy。未重現嘅原有錯誤明確記錄，完成狀態另待批准。
  - **Execution 2026-12-01:** 同一 TOML Shell 設定及 stage／OS code 診斷已實作；雙平台 workspace／fmt／Clippy、Windows release cmd／Bash 雙 Tab 及實際 `./ptyra` 啟動通過。預設 config 同 root Windows binary 已更新，原版有備份。後續 WezTerm → Bash → 新版測試退出碼為 0，使用者確認啟動錯誤已消失；原錯誤未重現，未聲稱修復根因。狀態保持 `[ ]`，詳見 `VERIFICATION.md` TASK-246。
  - **Follow-up 2026-12-01（使用者 APPROVE）:** 處理再次回報嘅 `stage Validate: pty: InvalidInput`；Windows 環境不再拒絕大小寫重複名稱或移除 TERM／COLORTERM／TERMINFO／TERMINFO_DIRS，保留全部名稱同值，維持格式／容量檢查。範圍為 `src/pty/windows{.rs,_tests.rs,_native.rs,_native_tests.rs}` 同必要文件；先 RED 測試 `windows_spawn_preserves_environment`，再跑真 ConPTY 同雙平台回歸。原 Bash 場景仍待使用者驗收。
  - **Follow-up result:** 兩個新測試先 RED 後 PASS；真 ConPTY 重複 env／Terminal 變數傳遞、雙平台 workspace／fmt／Clippy 同 release MSYS2 Bash login／鍵盤測試通過。已更新 root `ptyra.exe`，舊版保留 `target/task246-env-before.exe`；完整報告見 `VERIFICATION.md` 最新 TASK-246。原始 WezTerm → Bash 場景未獨立重現，狀態保持 `[ ]`，未提交 Git／push。

## Windows 原生標題列外觀（2026-12-01 使用者 APPROVE）

- [ ] **TASK-247 — Windows Only：原生標題列跟隨系統深淺色**
  - **Dependencies:** `TASK-226`, `TASK-233` | **Unit Test:** `windows_title_bar_theme_respects_system_preferences`
  - **Done:** 參考 WezTerm，使用 Windows DWM 原生標題列／外框主題；建立視窗及系統主題變更時同步深淺色，高對比模式保留系統外觀。保留原生標題列、拖曳、縮放、最小化／最大化／關閉同 Application Tab Bar；不修改系統設定。主題 API 不可用時保留原生外觀並回報 metadata，唔阻止 Terminal 啟動。
  - **Source / verification:** `src/window/windows{.rs,/native.rs}`、`src/policy_tests.rs`、`Cargo.toml` 及必要文件；先 RED 測純選擇邏輯，再用真 HWND 驗 DWM 屬性、主題訊息及視窗 lifecycle，執行雙平台 workspace／fmt／Clippy。桌面外觀與跨螢幕 DPI 驗收獨立記錄；狀態更新另待批准。
  - **Execution 2026-12-01:** 指定測試先 RED 後 PASS；真 HWND 主題屬性／三種更新訊息／原生 style 及 geometry、headless lifecycle 通過。獨立桌面外觀預覽通過，使用者確認「個UI 係 OK」。Windows 271／Linux 409 項 workspace tests、兩平台 fmt／Clippy、Windows release build 通過；已更新 root `ptyra.exe`，舊版保留 `target/task247-before.exe`。未改系統設定；實體跨螢幕 DPI／高對比切換未驗。使用者已批准完成後 commit／push；checkbox 保持 `[ ]`，詳見 `VERIFICATION.md`。

## Integration / Acceptance Matrix（唔當作 Unit TASK）

呢啲係真機 Gate，需人工或系統整合測試。對應 TASK 完成及 unit test 通過只係前提，唔代表 Gate 已通過。只按該 Gate 要求嘅平台同場景 evidence 更新；headless PASS 唔代替實際 App、compositor 或硬件驗收。每次記錄實際 OS/compositor/IME/GPU 版本、commit、步驟同 PASS / FAIL / NOT RUN。

- [x] Ubuntu 24.04 + Sway 1.10.1 原生 Wayland 可啟動；無 GTK / Qt UI runtime。
- [x] 喺 Firefox 複製繁體中文 → Ptyra Paste，內容及換行完整。
- [ ] Ptyra Copy → Firefox、Kitty、其他 Wayland App，內容一致。
- [ ] 拖曳、Double-click、Triple-click、Soft Wrap Copy 正常。
- [ ] Large Paste、empty offer、Clipboard owner 消失、Paste 時切 Tab，無資料混 Tab。
- [ ] Primary Selection / Middle-click（當 compositor 支援時）正常。
- [ ] Fcitx5 繁體中文切換、Preedit、Candidate Position、Commit、Tab/Focus 切換正常。
- [ ] 開 5–10 Tabs 並同時輸出，PTY、Clipboard、IME 互不混淆。
- [x] `htop`、`vim`、`tmux`、`Codex` 依其已實作能力正常操作。
- [x] 同機量度一個 Tab 及多個 Tabs 嘅 PSS、Idle CPU、frame rate；記錄結果。
- [ ] 長時間 Soak Test 冇未解釋嘅視窗退出；如有 failure 保留可重現資料。
- [ ] Kitty Keyboard / Graphics 各自使用官方 protocol probes；未實作功能明確標示。

最新 gate evidence 見 [VERIFICATION.md](VERIFICATION.md)「Integration Gate Run 2026-11-13」。2026-11-13 嗰次只有 Gate 1 完成真 desktop 驗收。2026-11-27 嘅 headless 實際程式驗收見同一份文件最新記錄。

### Gate Evidence / 尚欠驗收範圍（保留原有 gates，唔係額外已完成 TASK）

- **Basic Terminal / Daily TUI:** `TASK-160`–`TASK-166`、`TASK-193` 後，真 Shell/`vim`/`htop`/`tmux`/`Codex` 測 DA/DSR、color/size queries、navigation/keypad、mouse/focus、alt screen、resize；保存支援/不支援矩陣。
- **Clipboard / Selection:** `TASK-140`–`TASK-159` 後，Firefox ↔ Ptyra ↔ Kitty 逐方向測繁體中文、combining、spaces/tabs、hard/soft wrap、empty/large payload；有/無 bracketed mode、多行接受/取消、owner 消失、partial transfer 中切/關 Tab 全部獨立記錄。
- **Tabs:** `TASK-131`–`TASK-139`、`TASK-152`、`TASK-175` 後，5–10 個真 Shell 同時輸出，確認 click/shortcut、新增/關閉、title、history/selection、child exit、背景 output 同 keyboard/Clipboard/IME target 隔離。
- **Fcitx5:** `TASK-129` 單 Tab 候選位置／輸入由使用者於 2026-11-13 確認正常；同日使用者確認「176係 OK」，記錄為 `TASK-176` desktop 驗收確認。Desktop 版本同各場景步驟未由 agent 獨立核實，指定平台嘅整體 gate 保持未勾選；完整多 Tabs、長組字、視窗邊界、scale/resize/scroll、快速切 focus 同 restart 證據仍按整體 gate 記錄。
- **Rendering / HiDPI:** `TASK-167`–`TASK-176` 後，AMD + Mesa + Sway 真畫面測 CJK/combining、styles/colors、cursor、history/selection/preedit、scale=1/2 同移動 output；記錄不支援 scale/字型行為，唔用 headless SHM 結果冒充 GPU 驗收。
- **Performance / Backend Decision:** `TASK-195`–`TASK-197` 後，同機同 workload 比較 SHM 同 EGL/GLES，按 correctness/CPU/PSS/RSS/GPU/穩定性記錄正式 backend 決定；對照 `SCOPE.md` 80 MiB / +15 MiB / <1% 單核 provisional targets，未達標列偏差，唔靜默改目標。比較失敗或 NOT RUN 不能當成已選定 backend。
- **Stability / Security:** `TASK-177`–`TASK-179`、`TASK-198`/`TASK-199` 後，記錄實際 soak 時長同 resource 趨勢；檢查無殘留 FD/child、無未解釋退出、無 payload logs/telemetry，以及 malformed input / config / protocol 缺席後嘅可恢復性。
- **Packaging:** `TASK-191`–`TASK-194` 後，在暫存 user-local prefix 驗證安裝、啟動、terminfo、失敗回滾同 uninstall；真 `/usr/local` 安裝唔係測試前提，未經授權不執行。
- **Kitty Keyboard:** `TASK-180`–`TASK-183` 後，官方 protocol probes 驗 query/negotiation/stack、Shift+Enter、press/repeat/release、screen/tab isolation 同 IME collision；只宣告有 byte-level 同 native 證據嘅 flags subset。
- **Kitty Graphics:** `TASK-184`–`TASK-190` 後，官方 direct PNG/RGBA probes 驗 chunks、query/quiet replies、placement/clip/delete、screen/tab/resize lifecycle 同限額；file/temp/shared-memory 一律保持不支援。Keyboard PASS 唔代表 Graphics PASS。

## Rust 重寫 OpenConsole（2026-12-10 使用者 APPROVE 規劃）

**授權：** 今次只批准記錄及拆分 TASK，唔批准 Rust／C++ 實作、編譯、測試、搬移上游程式碼或發布。以下全部保持 `[ ]`；實作每次另指定一個 TASK 並檢查 Dependencies。

**實作授權更新 2026-12-10：** 使用者已明確 `APPROVE TASK 250 to 255`，批准順序實作及測試；每項完成狀態仍須另行確認。其他 TASK 只屬規劃，唔切換 Ptyra runtime、改全域設定或發布。

**平台更正 2026-12-10：** 使用者明確要求本批只做 Windows OpenConsole；TASK-250–255 均為 Windows Only，只執行 Windows 檢查，唔改 Linux 程式碼或跑 Linux／WSL 回歸。此要求優先於一般雙平台 regression 規則。

**目標：** 用 Rust 重現固定上游版本嘅完整 OpenConsole 行為，放入獨立 `rust-console/` 目錄，可供 Ptyra 同其他程式重用；唔係 Rust wrapper、只包 Microsoft binary，亦唔係重寫 Windows Terminal App。Windows OS APIs／driver 仍係 native dependency，唔承諾純 Rust OS stack。

**現有工作關係：** `TASK-248` 保留原有「自帶 Microsoft OpenConsole」定義及未完成狀態，與本組分開；本組唔依賴佢，亦唔自動實作佢。現有 Ptyra runtime 同 `TASK-242` 依賴暫不改動，遷移決策由 `TASK-289` 處理。

**邊界：** 下列係初步拆分，未完成 upstream source audit，唔代表已列齊所有相容性細節。先過 `TASK-250`／`TASK-251`，再實作依賴項；私有介面不可行就記錄 blocker，唔偷偷換成 pipe-only Shell。獨立傳統視窗亦列入完整重寫範圍；細項超過一個獨立變更時先再拆 TASK，唔縮減「完整」定義。

**驗證規則：** 每項 Unit Test 名稱只係規劃，全部 NOT RUN。Pure logic 使用 fake adapters／clock／streams；native API、driver、GPU、Clipboard、IME 必須另有 Windows 真機證據。以固定 upstream commit／OS build 作 baseline，現有 Ptyra tests 唔當作新 host 已通過；完整覆蓋由 `TASK-283` 阻擋，唔靠一個 cmd smoke test 判定完成。

**預計接觸範圍：** 新套件 `rust-console/`（含 fixtures／獨立 consumer）；接入時先核對 `src/pty/windows{.rs,_native.rs,_io.rs,_shutdown.rs}`、`src/tabs.rs`、Windows runtime、Cargo、packaging／CI 及實際 callers。今次只改規劃文件，以上目錄結構仍待底層可行性確認。

**參考：** [Microsoft Terminal／OpenConsole 原始碼](https://github.com/microsoft/terminal)、[Console API 清單](https://learn.microsoft.com/en-us/windows/console/console-functions)、[Pseudoconsole lifecycle](https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session)。文件係盤點入口，唔代表私有 host protocol 已獲公開穩定性保證。

- [x] **TASK-250 — 鎖定 OpenConsole 重寫相容性清單**
  - **Dependencies:** 無（獨立重寫規劃入口） | **Unit Test:** `rust_console_inventory_has_no_unclassified_surface`
  - **Done:** 固定 Microsoft Terminal upstream commit，逐項盤點 OpenConsole executable、server、host、VT、傳統視窗及相關 conpty 元件；列 API／ABI、Windows 私有介面、OS／架構、授權、現有 Rust 可重用部分及每項對應 TASK。Windows Terminal App UI 不當成 OpenConsole。未涵蓋項目必須新增細項，唔可直接排除再宣稱完整重寫。
  - **Source / verification:** 相容性 manifest／fixtures；測重複、缺漏、未分類項目會阻擋完整交付。
  - **Execution 2026-12-10:** 已固定 upstream `v1.25.3131.0`／`f88b209f1e57e1d8ca35977260c3cddacccaeb31`；新增 `rust-console/` 相容性清單（34 組、517 項）、來源索引、授權及重用／安全差異說明，缺項拆成 TASK-290–304。指定測試先 RED 後 PASS，Windows fmt／Clippy PASS；沙箱外 workspace 297 PASS、1 FAIL、4 ignored，唯一失敗係既有私人 Clipboard station `OS error 5`。未改 runtime，使用者指定 Windows Only，無執行 Linux 測試；checkbox 保留 `[ ]`，詳見 `VERIFICATION.md` TASK-250。
  - **Acceptance 2026-12-10:** 使用者明確批准豁免該既有 Clipboard 環境失敗作為本 TASK 完成門檻、標記 `[x]`、git commit 及繼續下一 TASK；原有 FAIL 結果保留，唔聲稱 Clipboard 已修復。

- [x] **TASK-251 — 驗證 Rust host 接入 Windows Console transport**
  - **Dependencies:** `TASK-250` | **Unit Test:** `rust_console_native_attach_probe_reports_real_backend`
  - **Done:** 以最小 Rust probe 驗證 Windows console driver／server 接入、啟動握手及 request／reply；查明 ConDrv 等內部介面嘅版本依賴。真原生 client 必須實際連到 Rust host，唔接受轉交 Microsoft OpenConsole／conhost 冒充成功；不可行時記錄 blocker，後續依賴停止。
  - **Source / verification:** 隔離 probe／fake handshake；真 Windows 11 x64 API 呼叫及程序證據，唔改系統預設 Console host。
  - **Execution 2026-12-10:** Dependency TASK-250 已 `[x]`；新增 `rust-console/probe.rs`、`rust-console/probe/native.rs`、`examples/rust_console_probe.rs`、`tests/rust_console_probe.rs`。指定 evidence test 先 RED 後 PASS；Windows 11 24H2 build `26100.7462` 真 ConDrv CONNECT、兩種 GetConsoleMode 往返、DISCONNECT 及 child exit 0 PASS。probe suite 3 PASS，1 child helper 由 controller 實際啟動；fmt／Clippy PASS。Windows workspace 297 library＋6 integration＋2 doc PASS、1 既有 Clipboard station FAIL（OS error 5）、5 ignored；未改 Linux／Ptyra runtime。保留 `[ ]`，待使用者批准本 TASK 嘅既有環境失敗豁免及狀態更新；詳細證據見 `VERIFICATION.md` TASK-251。

  - **Acceptance 2026-12-10:** 使用者明確批准本 TASK 沿用既有 Clipboard station OS error 5 環境豁免、標記 `[x]`、git commit 及繼續 TASK-252；原 FAIL 保留，唔代表 Clipboard 修復或完整 Console 已交付。

- [x] **TASK-252 — 建立獨立 Rust Console 套件邊界**
  - **Dependencies:** `TASK-251` | **Unit Test:** `rust_console_build_boundary_has_no_ptyra_dependency`
  - **Done:** 建立獨立 `rust-console/` 目錄及可獨立 build 嘅 Cargo 套件；分開 library 與 host executable，唔依賴 Ptyra UI、TabId 或 runtime。只建立已驗證需要嘅介面；記錄 dependency 授權、來源及 unsafe 邊界。
  - **Source / verification:** `rust-console/Cargo.toml`、`rust-console/src/`、最小外部 consumer fixture；唔預建插件框架或發布 crate。
  - **Execution 2026-12-10:** Dependency TASK-251 已 `[x]`／commit `cbe77fc`。已建立自含 `rust-console` library／`rust-console-host`，搬移既有 probe 及測試；新增最小 consumer 獨立 workspace／lock。指定 boundary test 先 RED（缺 manifest）後 PASS；套件複製到 Ptyra workspace 外嘅 host、consumer 及原生 tests PASS，graph 無 Ptyra／UI dependency。Windows workspace 306 PASS、1 既有 Clipboard station FAIL（OS error 5）、5 ignored；workspace／consumer fmt、Clippy PASS。保留 `[ ]` 等使用者批准該環境失敗豁免及完成標記；完整結果見 `VERIFICATION.md` TASK-252。

  - **Acceptance 2026-12-10:** 使用者明確批准既有 Clipboard station OS error 5 環境豁免、完成標記、git commit 及繼續 TASK-253；原 FAIL 同 RustSec 刷新限制保留。

- [x] **TASK-253 — 封裝 native handle ownership**
  - **Dependencies:** `TASK-252` | **Unit Test:** `rust_console_handles_close_once_on_failure`
  - **Done:** 集中 OS handle／FFI ownership；覆蓋借用、轉移、duplicate、錯誤回收及 cancel 後生命週期，每項 unsafe 記錄前提。唔對外暴露可誤釋放嘅裸 handle。
  - **Source / verification:** native adapter／fake handle 計數，逐步失敗注入驗無 leak／double close。
  - **Execution 2026-12-10:** Dependency TASK-252 已 `[x]`／commit `593afcc`。私有 handles module 集中建立及移交、沿用 OwnedHandle／BorrowedHandle；取消保護改用 owned process duplicate，pending helper 確認完成前保留資源。指定測試先 RED 後 PASS；Rust Console 9 library＋2 integration PASS，包含兩次真 ConDrv pending／cancel／OS995，另 1 child helper 由 controller 實際執行。Windows workspace 314 PASS、1 既有 Clipboard station FAIL（OS error 5）、5 ignored；獨立 consumer、workspace／consumer fmt／Clippy PASS。原生 duplicate 失敗及未確認取消嘅真 abort 未注入；保留 `[ ]` 待本 TASK 環境失敗豁免及完成標記批准，詳見 `VERIFICATION.md` TASK-253。

  - **Acceptance 2026-12-10:** 使用者明確批准本 TASK 沿用既有 Clipboard station OS error 5 豁免、完成標記、git commit 及繼續 TASK-254；原 FAIL 及未注入嘅原生故障限制保留。

- [x] **TASK-254 — 解碼有界 Console request**
  - **Dependencies:** `TASK-253` | **Unit Test:** `rust_console_requests_reject_invalid_lengths`
  - **Done:** 依 TASK-251 證據實作 transport request 解碼及 reply framing；驗證長度、alignment、offset、opcode、整數溢位及權限邊界，未知 request 明確失敗，唔解參考未驗證 client 位址。
  - **Source / verification:** transport decoder／畸形封包 fixtures；partial request、截斷、超限及未知版本測試。
  - **Execution 2026-12-10:** Dependency TASK-253 已 `[x]`／commit `a1c42e2`。新增私有 pure `protocol.rs` 解碼 descriptor／typed payload、checked input range 及 API-specific reply；native 先驗 client，再取得有界完整 payload，移除 descriptor read_unaligned。指定測試先 RED 後 PASS；9 項 decoder tests、Windows Console 17 library＋2 integration PASS，獨立 consumer 往返 PASS。Windows workspace 322 PASS、1 既有 Clipboard station FAIL（OS error 5）、5 ignored；workspace／consumer fmt／Clippy PASS。協定無 version 欄位，未知 API layer／ABI size 有測試；READ_INPUT 沿用上游完整-buffer success 契約，未注入 driver 假成功短寫。保留 `[ ]` 等本 TASK 環境失敗豁免及標記批准；完整記錄見 `VERIFICATION.md` TASK-254。

  - **Acceptance 2026-12-10:** 使用者明確批准既有 Clipboard station OS error 5 豁免、完成標記、git commit 及繼續 TASK-255；原 FAIL 及 driver 故障注入限制保留。

- [x] **TASK-255 — 管理 client 連接及斷線**
  - **Dependencies:** `TASK-254` | **Unit Test:** `rust_console_client_disconnect_cancels_own_requests`
  - **Done:** 管理多 client attach／detach、身份及所屬 pending requests；斷線只取消自身工作，避免跨 client 洩漏或誤回覆。
  - **Source / verification:** session registry／fake client sequence；原生雙 client attach／斷線驗收。
  - **Execution 2026-12-10:** Dependency TASK-254 已 `[x]`／commit `8a681df`。新增有界 client registry、每 client 獨立 tokens、owner／ID／generation reply gate；DISCONNECT 只撤銷自身 pending，另保留有界控制槽避免滿 queue 阻止斷線。指定測試及滿 queue 修正均先 RED 後 PASS。Windows Console 25 library＋4 integration PASS；真雙 client barrier 驗 A 正常斷線後 B pending 及新 GetMode 成功、兩者 exit 0。Windows workspace 332 PASS、1 既有 Clipboard station FAIL（OS error 5）、5 ignored；獨立 consumer、workspace／consumer fmt／Clippy PASS。強制終止帶 native pending 嘅 client 競態未注入；保留 `[ ]` 等本 TASK 環境失敗豁免及完成標記批准，詳見 `VERIFICATION.md` TASK-255。

  - **Acceptance 2026-12-10:** 使用者明確批准既有 Clipboard station OS error 5 環境豁免、完成標記、git commit 及繼續下一個 TASK；原 FAIL 及強制終止 native pending client 競態限制保留。

- [x] **TASK-256 — 路由 Console handle 及標準串流**
  - **Dependencies:** `TASK-255` | **Unit Test:** `rust_console_object_handles_preserve_access_and_inheritance`
  - **Done:** 實作 console input／output object 查找、存取權、duplicate／inheritance 及標準 handle 路由；區分 console handle 同已重導 pipe／file，保留無效 handle 錯誤。
  - **Source / verification:** object table／fake process fixtures；原生 inheritance、CONIN$／CONOUT$、redirect 場景。
  - **Execution 2026-12-10:** Dependency TASK-255 已 `[x]`／commit `f5f4d84`。新增有界 object table、CREATE／driver CLOSE、access／kind／share checks；duplicate／inherit 引用由 ConDrv 管理。指定測試及 wire／registry／套件邊界修正均先 RED 後 PASS。Windows Console 35 library＋5 integration PASS；native 驗標準 handles 繼承、CONIN$／CONOUT$、duplicate 關原後存活及 readonly 拒寫、pipe／file 重導。Microsoft ConPTY 校準 duplicate desired access、share=0 及重導錯誤。Windows workspace 343 PASS、1 既有 Clipboard station FAIL（OS error 5）、6 ignored；獨立 consumer、workspace／consumer fmt／Clippy PASS。額外 created object 跨代 inheritance 未作原生驗收；保留 `[ ]` 等本 TASK 環境豁免及完成標記批准，詳見 `VERIFICATION.md` TASK-256。

  - **Acceptance 2026-12-10:** 使用者明確批准既有 Clipboard station OS error 5 環境豁免、完成標記、git commit 及繼續 TASK-257；原 FAIL 及額外 object 原生跨代 inheritance 等限制保留。

- [x] **TASK-257 — 建立有界 screen buffer 狀態**
  - **Dependencies:** `TASK-252` | **Unit Test:** `rust_console_screen_buffers_are_bounded_and_isolated`
  - **Done:** 實作獨立 screen buffer 建立、選取及關閉；先評估現有 Rust core 能否表達 Win32 cell／attribute 語義，有差距先記錄，唔盲目複製 Ptyra core。限制 buffer 數目同 cell 總量。
  - **Source / verification:** screen model／多 buffer fixtures；空尺寸、超限及切換隔離測試。
  - **Execution 2026-12-10:** Dependency TASK-252 已 `[x]`／commit `593afcc`；TASK-256 已提交 `a43271b`。評估現有 Ptyra／alacritty core 後，新增獨立 bounded UTF-16 unit／WORD cell model，16 buffers／總 1,048,576 cells；接 NEW_OUTPUT／SetActive、按 buffer share／ownership、original pin 及 last-close newest fallback。指定測試先 RED 後 PASS，Windows Console 44 library＋6 integration PASS，Microsoft ConPTY sharing／fallback 差異驗證 PASS。Native flags=2／NULL 在兩 host 同樣 AV，改以 flags=4 驗 OS87，pure flags=2 拒絕保留。Windows workspace 353 PASS、1 既有 Clipboard station FAIL（OS error 5）、7 ignored；獨立 consumer、workspace／consumer fmt／Clippy PASS。初始 viewport 固定 80×25／attributes 7，尺寸／cell 隔離為 pure 驗證；使用者批准豁免唯一環境 FAIL 並標記完成，詳見 `VERIFICATION.md` TASK-257。
  - **Acceptance 2026-12-10:** 使用者明確批准 Clipboard station OS error 5 豁免、完成標記、git commit 及 push；原 FAIL 及其他驗收限制保留。

- [ ] **TASK-258 — 處理 cursor 及文字屬性**
  - **Dependencies:** `TASK-257` | **Unit Test:** `rust_console_cursor_and_attributes_follow_buffer_state`
  - **Done:** 實作 cursor 位置／可見性／形狀及 cell attributes 查詢更新；依固定 upstream baseline 驗邊界、無效座標及每 buffer 狀態。
  - **Source / verification:** cursor／attributes reducer；原生 API differential fixtures。

- [ ] **TASK-259 — 處理矩形及連續 cell 讀取**
  - **Dependencies:** `TASK-258`, `TASK-256` | **Unit Test:** `rust_console_output_reads_clip_without_overflow`
  - **Done:** 實作 ReadConsoleOutput／Character／Attribute 類讀取；驗 clipping、回傳數量、矩形 stride 及不完整 client buffer。
  - **Source / verification:** output-read dispatch／邊界 fixtures，對照固定 upstream 回傳值及錯誤。

- [ ] **TASK-260 — 處理 cell 寫入及填充**
  - **Dependencies:** `TASK-259` | **Unit Test:** `rust_console_output_writes_preserve_untouched_cells`
  - **Done:** 實作 WriteConsoleOutput／Character／Attribute 同 Fill 類 API；文字與屬性更新依 API 分開，越界行為依 baseline，唔破壞矩形外 cell。
  - **Source / verification:** output-write dispatch／局部寫入、fill 及 failure fixtures。

- [ ] **TASK-261 — 處理 screen buffer 捲動及尺寸**
  - **Dependencies:** `TASK-260` | **Unit Test:** `rust_console_buffer_resize_and_scroll_preserve_contract`
  - **Done:** 實作 buffer／viewport 尺寸更新同 ScrollConsoleScreenBuffer；分清 buffer 與 window 尺寸、重疊移動及填充值，失敗保持一致狀態。
  - **Source / verification:** resize／scroll reducers；縮小、邊界、重疊及錯誤回滾測試。

- [ ] **TASK-262 — 處理 Unicode 及 code page 邊界**
  - **Dependencies:** `TASK-260` | **Unit Test:** `rust_console_text_encoding_preserves_split_sequences`
  - **Done:** 實作 Console A／W 介面及 code page 轉換；明確 UTF-16 surrogate、分段文字、CJK cell 同無法轉換情況嘅 baseline 行為，唔私自 normalize。
  - **Source / verification:** encoding adapter／繁體中文、supplementary、combining、code-page fixtures。

- [ ] **TASK-263 — 維護 Console modes**
  - **Dependencies:** `TASK-256`, `TASK-257` | **Unit Test:** `rust_console_modes_validate_flags_per_handle`
  - **Done:** 實作 input／output Get／SetConsoleMode，依 handle 類型及 baseline 驗證 flags；mode 更新只影響對應 object，未知能力唔假成功。
  - **Source / verification:** mode reducer／flags 組合及錯誤 handle fixtures。

- [ ] **TASK-264 — 提供 input record queue**
  - **Dependencies:** `TASK-263` | **Unit Test:** `rust_console_input_queue_preserves_order_and_waits`
  - **Done:** 實作 Read／Peek／WriteConsoleInput、event count 同 flush；保留 key、mouse、focus、resize record 順序，等待可取消，queue 有上限。
  - **Source / verification:** input queue／fake wake sequence；partial reads、peek／flush、斷線測試。

- [ ] **TASK-265 — 提供 cooked／raw 文字讀取**
  - **Dependencies:** `TASK-264`, `TASK-262`, `TASK-258` | **Unit Test:** `rust_console_text_reads_obey_line_echo_and_cancel_modes`
  - **Done:** 實作 ReadConsole／相關 ReadFile console 路徑，處理 line／raw mode、echo、編輯鍵、部分 buffer 同 cancel；唔代替 Shell 寫命令語法。
  - **Source / verification:** line discipline／fake input sequences；原生 cmd／PowerShell 輸入驗收。

- [ ] **TASK-266 — 提供文字輸出語義**
  - **Dependencies:** `TASK-262`, `TASK-263`, `TASK-261` | **Unit Test:** `rust_console_text_writes_obey_wrap_and_processed_modes`
  - **Done:** 實作 WriteConsole／相關 WriteFile console 路徑；按 output modes 處理換行、wrap、控制字元及部分進度，CJK 邊界依 baseline。
  - **Source / verification:** text-output reducer／分段輸出及最後一欄 fixtures。

- [ ] **TASK-267 — 傳遞 Console control events**
  - **Dependencies:** `TASK-255`, `TASK-264` | **Unit Test:** `rust_console_control_events_respect_process_groups`
  - **Done:** 實作 Ctrl+C／Ctrl+Break 及 process-group 路由需要嘅 host 行為；區分輸入字元與 control event，保留 handler／ignore 語義，唔誤終止其他 session。
  - **Source / verification:** control routing／fake groups；原生 parent／child／grandchild 驗收。

- [ ] **TASK-268 — 管理 Console process lifecycle**
  - **Dependencies:** `TASK-256`, `TASK-267` | **Unit Test:** `rust_console_process_exit_releases_only_owned_session`
  - **Done:** 實作 Alloc／Attach／FreeConsole 所需 host 行為及 process list；覆蓋最後 client 離開、parent 先退出、child crash 及等待取消，唔修改系統註冊或全域 delegation。
  - **Source / verification:** process state／fake exits；原生多程序及故障回收驗收。

- [ ] **TASK-269 — 處理 title 及 Console metadata**
  - **Dependencies:** `TASK-256`, `TASK-262` | **Unit Test:** `rust_console_metadata_roundtrips_without_unbounded_allocation`
  - **Done:** 實作 title／original title 及盤點確認嘅非繪圖 metadata；字串有界，A／W 回傳及 buffer 長度按 baseline，日誌唔記錄內容。
  - **Source / verification:** metadata state／空值、超限、截斷契約 fixtures；其餘 metadata 按清單另拆 TASK。

- [ ] **TASK-270 — 處理 Console aliases**
  - **Dependencies:** `TASK-265` | **Unit Test:** `rust_console_aliases_are_scoped_by_executable`
  - **Done:** 實作 alias 新增、移除、查詢及列舉；依 executable 隔離，容量及 A／W buffer 邊界可測，唔新增 Shell 自動執行能力。
  - **Source / verification:** alias store／多 executable、刪除、超限 fixtures。

- [ ] **TASK-271 — 處理 command history**
  - **Dependencies:** `TASK-265` | **Unit Test:** `rust_console_history_respects_limits_and_session_scope`
  - **Done:** 實作 baseline 所需 history settings、儲存及 line-edit 導航行為；限制容量，唔把輸入寫入 log／磁碟，session 結束回收。
  - **Source / verification:** history reducer／fake line sequences，與原生 baseline 比對。

- [ ] **TASK-272 — 接入可重用 Rust VT parser**
  - **Dependencies:** `TASK-266` | **Unit Test:** `rust_console_vt_parser_preserves_state_across_chunks`
  - **Done:** 先評估現有 Rust parser，實作 host 需要嘅 VT dispatch 同 state mapping；覆蓋分段 escape、取消、未知 sequence 及有界 payload。需要新 parser 時先記錄現有元件不足，唔順手重寫完整 ANSI parser。
  - **Source / verification:** VT adapter／固定輸入 corpus；OSC/APC 外部動作保持安全策略。

- [ ] **TASK-273 — 將 Console 狀態輸出成 VT stream**
  - **Dependencies:** `TASK-272`, `TASK-261` | **Unit Test:** `rust_console_vt_output_preserves_screen_and_backpressure`
  - **Done:** 實作 headless host 所需 VT encoder，覆蓋 dirty cells、cursor、attributes 同 screen 切換；partial write／backpressure 後唔丟資料，唔宣稱原始 escape bytes 完整透傳。
  - **Source / verification:** VT encoder／fake sink；重播輸出驗最終畫面及 mode 契約。

- [ ] **TASK-274 — 將 VT input 轉為 Console events**
  - **Dependencies:** `TASK-264`, `TASK-272` | **Unit Test:** `rust_console_vt_input_decodes_keys_mouse_and_replies`
  - **Done:** 解碼 baseline 支援嘅 VT keyboard／mouse／focus／reply，維持 input mode ownership、分段及未知輸入處理；Kitty 支援另按實測能力記錄。
  - **Source / verification:** VT input adapter／fake byte streams；混合 key／reply 次序測試。

- [ ] **TASK-275 — 建立 Rust pseudoconsole session**
  - **Dependencies:** `TASK-268`, `TASK-273`, `TASK-274` | **Unit Test:** `rust_console_pseudoconsole_start_rolls_back_each_failure`
  - **Done:** 按 TASK-251 證據實作自家 session 建立及 child attach contract；library／host handshake、pipe ownership、尺寸及錯誤回收可測。明確係自家 API 定相容 conpty ABI，唔將自家 handle 當系統 HPCON。
  - **Source / verification:** session API／host entry point／fake launch；真未修改 cmd／PowerShell 連到 Rust host。

- [ ] **TASK-276 — 調整 pseudoconsole 尺寸**
  - **Dependencies:** `TASK-275` | **Unit Test:** `rust_console_pseudoconsole_resize_is_transactional`
  - **Done:** session resize 同步 host buffer／viewport 及 client 可觀察事件，錯誤保留一致尺寸，退出期間請求有確定結果。
  - **Source / verification:** session resize／fake request sequence；原生 size-query 與 resize event 驗收。

- [ ] **TASK-277 — 關閉 pseudoconsole 並取消阻塞 I/O**
  - **Dependencies:** `TASK-275` | **Unit Test:** `rust_console_pseudoconsole_close_drains_or_cancels_boundedly`
  - **Done:** 明確 close／release ownership；輸出塞滿、client 未讀輸入、半關閉及 host crash 均可有界退出，回報未送資料，唔留下 owned child／handle。
  - **Source / verification:** shutdown state／fake clock 與 blocked pipes；原生壓力退出驗收。

- [ ] **TASK-278 — 提供獨立傳統 Console 視窗**
  - **Dependencies:** `TASK-261`, `TASK-268`, `TASK-269` | **Unit Test:** `rust_console_window_events_preserve_session_ownership`
  - **Done:** 為完整 OpenConsole 範圍提供可獨立啟動嘅原生視窗 lifecycle／DPI／window API 行為；唔把 Ptyra 視窗當成已完成傳統 Console UI。先核對可重用 adapter，超出一個變更嘅子功能依清單再拆分。
  - **Source / verification:** 獨立 window adapter／fake events；真原生視窗、GetConsoleWindow 類契約獨立驗收。

- [ ] **TASK-279 — 繪製傳統 Console 畫面**
  - **Dependencies:** `TASK-278`, `TASK-258`, `TASK-262` | **Unit Test:** `rust_console_window_render_model_matches_buffer`
  - **Done:** 將 host screen state 接入獨立 native renderer，驗字型、CJK、cursor、resize、DPI 及無變化時不忙 redraw；可抽取已證明需要嘅共用繪圖元件，唔反向依賴 Ptyra App。
  - **Source / verification:** render model／fake frame tests；GPU／字型／多 DPI 真機驗收，font／display API 缺項另拆。

- [ ] **TASK-280 — 處理傳統視窗選取及 Clipboard**
  - **Dependencies:** `TASK-279` | **Unit Test:** `rust_console_selection_copy_preserves_unicode_and_wrap`
  - **Done:** 提供傳統 Console selection／copy／paste 及 selection API；保留 Unicode、換行及 ownership，Clipboard 錯誤可見，唔記錄 payload。
  - **Source / verification:** selection／Clipboard adapters；fake ownership tests 同真 Windows Clipboard 驗收。

- [ ] **TASK-281 — 處理傳統視窗鍵鼠及 IME**
  - **Dependencies:** `TASK-279`, `TASK-274` | **Unit Test:** `rust_console_window_ime_commits_once_to_owned_session`
  - **Done:** 接入原生鍵鼠及中文 IME，preedit 唔入 Console input，commit 一次，focus／session 隔離；候選位置跟隨 cursor，傳統視窗設定能力缺項按 inventory 再拆。
  - **Source / verification:** native input／IME adapters；fake composition sequence，真繁體中文 IME 驗收。

- [ ] **TASK-282 — 建立上游差異測試工具**
  - **Dependencies:** `TASK-275`, `TASK-250` | **Unit Test:** `rust_console_diff_runner_detects_result_and_state_mismatch`
  - **Done:** 同一 native client fixture 分別連固定版 Microsoft baseline 同 Rust host，比較 API 結果、錯誤、狀態及事件；timeout、crash、缺測全部當未通過，結果包含 OS／版本／fixture ID。
  - **Source / verification:** 獨立 compatibility runner／人工植入 mismatch fixtures；唔以畫面相似代替 API 相容。

- [ ] **TASK-283 — 補齊完整 OpenConsole 相容性缺項**
  - **Dependencies:** `TASK-282`, `TASK-276`, `TASK-277`, `TASK-270`, `TASK-271`, `TASK-280`, `TASK-281`, `TASK-290`, `TASK-291`, `TASK-292`, `TASK-293`, `TASK-294`, `TASK-295`, `TASK-296`, `TASK-297`, `TASK-298`, `TASK-299`, `TASK-300`, `TASK-301`, `TASK-302`, `TASK-303`, `TASK-304` | **Unit Test:** `rust_console_coverage_gate_rejects_unmapped_or_unverified_entries`
  - **Done:** 逐項核對 TASK-250 清單，涵蓋私有／legacy API、設定、accessibility、自動啟動／delegation 等實際上游表面；每個差異建立獨立永久 TASK 再修正。本 TASK 只做覆蓋 gate，唔包攬未拆出嘅實作；不可用 headless 子集冒充完整 OpenConsole。
  - **Source / verification:** coverage manifest／缺測及不適用判定 fixtures；改變完整範圍須另獲使用者批准。

- [ ] **TASK-284 — 將 Rust Console 接入 Ptyra**
  - **Dependencies:** `TASK-276`, `TASK-277`, `TASK-282`, `TASK-229`, `TASK-230`, `TASK-231`, `TASK-232`, `TASK-233` | **Unit Test:** `ptyra_rust_console_backend_preserves_tab_ownership`
  - **Done:** 透過獨立套件公開 API 接入現有 TabPty／spawn／read／write／resize／shutdown；保持 TabId、bounded I/O 及錯誤 metadata。明確選用 Rust host，唔靜默 fallback；接入試驗唔代表已通過完整替代 gate。
  - **Source / verification:** `src/pty/windows*`、實際 callers／Cargo 配置／fake backend tests；Windows 多 Tabs，同時保留 Linux regression。

- [ ] **TASK-285 — 驗證非 Ptyra consumer 重用**
  - **Dependencies:** `TASK-275`, `TASK-276`, `TASK-277` | **Unit Test:** `rust_console_external_consumer_needs_no_ptyra_modules`
  - **Done:** 提供最小獨立 consumer fixture，只依賴 rust-console 公開 API 完成啟動、收發、resize、關閉；唔依賴 repo cwd、Ptyra assets／TabId／UI。
  - **Source / verification:** external consumer fixture／fake lifecycle；在獨立目錄執行原生 smoke check。

- [ ] **TASK-286 — 驗證不可信請求及資源上限**
  - **Dependencies:** `TASK-283`, `TASK-285` | **Unit Test:** `rust_console_adversarial_streams_stay_within_limits`
  - **Done:** 對 transport／VT／input queues／screen allocations 加固定 seed 畸形 corpus 同 failure injection；驗跨 client 存取、取消競態及記憶體限額，無 panic、無界分配或 payload logs。
  - **Source / verification:** security corpus／fake counters；native handle／process isolation 及 fuzz 結果獨立記錄。

- [ ] **TASK-287 — 量測 Rust host 穩定性及成本**
  - **Dependencies:** `TASK-284`, `TASK-286` | **Unit Test:** `rust_console_metrics_include_host_and_child_boundaries`
  - **Done:** 同機同 workload 比較固定 Microsoft baseline 與 Rust host；記錄 host／Ptyra CPU、working set、private bytes、handle／thread、延遲與吞吐量，長時間多 session／close／resize soak。無量測證據唔宣稱 Rust 更快或更省 RAM。
  - **Source / verification:** benchmark collector／fake counter tests；固定時長、版本及 workload 嘅 Windows 原生 evidence。

- [ ] **TASK-288 — 建立獨立 Rust Console 發佈包**
  - **Dependencies:** `TASK-283`, `TASK-285`, `TASK-286` | **Unit Test:** `rust_console_package_is_relocatable_and_licensed`
  - **Done:** 固定版本、授權、checksum、host executable 及所需 assets；可獨立使用及由 Ptyra package 引用，唔夾帶 Microsoft host 冒充 Rust 實作。驗中文路徑、任意 cwd、缺檔、版本不符；唔改 PATH／registry 或自動下載。
  - **Source / verification:** package manifest／fixtures；乾淨 Windows 解壓執行，發布仍需另行授權。

- [ ] **TASK-289 — 驗收 Ptyra 改用 Rust 後端**
  - **Dependencies:** `TASK-284`, `TASK-287`, `TASK-288`, `TASK-283` | **Unit Test:** `ptyra_rust_console_release_gate_requires_all_evidence`
  - **Done:** 核對完整覆蓋、真 cmd／PowerShell／既有 TUI、多 Tabs、Clipboard、IME、退出及資源證據；評估 TASK-248 同 TASK-242 依賴遷移，先提出具體替換變更再批准實作。未完成前現有 backend 保留，唔更新任何舊 TASK checkbox 或聲稱完整替代。
  - **Source / verification:** release gate manifest／missing-evidence fixtures；Windows 真機驗收同 Linux 回歸分開，完成狀態另待批准。

### TASK-250 上游盤點新增缺口（只新增規劃，未批准實作）

固定 upstream commit 盤點發現原 TASK-250–289 未獨立覆蓋以下表面；依 TASK-250 Done 條件補項。全部 Windows Only，純 fixtures 可雙平台執行；新項目實作另需批准，唔包含喺今次 TASK-250–255 授權內。

- [ ] **TASK-290 — 傳統 Console accessibility provider**
  - **Dependencies:** `TASK-278`, `TASK-279` | **Unit Test:** `rust_console_accessibility_ranges_track_buffer`
  - **Done:** 提供 UI Automation provider、文字範圍及變更事件；檢查位置、選取、CJK、buffer lifecycle 同 UIAccess 權限，唔記錄敏感文字。
  - **Source / verification:** src/interactivity/win32/*Uia*、src/types/*Uia*；fake range／event tests，真 Windows accessibility client 驗收。

- [ ] **TASK-291 — Console registry 設定讀取及 precedence**
  - **Dependencies:** `TASK-250`, `TASK-269` | **Unit Test:** `rust_console_registry_settings_preserve_precedence`
  - **Done:** 盤點並重現固定 upstream 設定值、預設及覆寫次序；讀取失敗／無效值明確處理，唔修改使用者全域設定。
  - **Source / verification:** src/propslib/RegistrySerialization.cpp、src/host/settings.cpp；fake registry fixtures。

- [ ] **TASK-292 — Console shortcut 設定序列化**
  - **Dependencies:** `TASK-291` | **Unit Test:** `rust_console_shortcut_settings_roundtrip_unknown_fields`
  - **Done:** 讀寫指定測試副本嘅 .lnk Console 設定，保留未知欄位及原檔安全，失敗唔破壞資料；實際使用者捷徑寫入另需明確批准。
  - **Source / verification:** src/propslib/ShortcutSerialization.cpp；暫存 shortcut roundtrip、錯誤及未知欄位 fixtures。

- [ ] **TASK-293 — 傳統 Console Property Sheet**
  - **Dependencies:** `TASK-291`, `TASK-292`, `TASK-278` | **Unit Test:** `rust_console_properties_cancel_preserves_settings`
  - **Done:** 提供 baseline 對應設定頁及 apply／cancel 行為；fake persistence 驗只套用已確認欄位，真機測試只用隔離設定副本。
  - **Source / verification:** src/propsheet/；fake settings transaction，原生頁面互動與 accessibility 驗收。

- [ ] **TASK-294 — Console font／display API**
  - **Dependencies:** `TASK-279` | **Unit Test:** `rust_console_font_display_queries_match_selected_state`
  - **Done:** 補齊 current-font、font-size、largest-window、display-mode 查詢／設定，驗 DPI、無效值及 headless 行為，唔聲稱支援未實測硬件。
  - **Source / verification:** src/server/ApiSorter.cpp、src/interactivity/win32/；fake font/display fixtures 同原生差異測試。

- [ ] **TASK-295 — Console COM handoff**
  - **Dependencies:** `TASK-268`, `TASK-275` | **Unit Test:** `rust_console_handoff_validates_interface_and_handle_ownership`
  - **Done:** 處理固定版本 IConsoleHandoff／ITerminalHandoff 各介面版本、接收次序及 handle ownership；區分 OpenConsole 同 WindowsInbox branding，唔修改預設 Terminal 或 COM 全域註冊。
  - **Source / verification:** src/host/proxy/*.idl、src/host/exe/CConsoleHandoff.cpp；fake COM contract、隔離原生 handoff。

- [ ] **TASK-296 — ConPTY 額外 ABI 行為**
  - **Dependencies:** `TASK-275`, `TASK-276`, `TASK-277` | **Unit Test:** `rust_console_extended_conpty_exports_validate_ownership`
  - **Done:** 逐項覆蓋 CreateAsUser、Clear、ShowHide、Reparent、Pack 及 compatibility aliases；先確認 Win32 token／parent 權限契約及 API/ABI 是否可完整重現，每個不可獨立交付嘅行為再拆 TASK。
  - **Source / verification:** src/winconpty/dll/winconpty.def、winconpty.cpp；fake exports／錯誤／ownership fixtures，原生差異測試。

- [ ] **TASK-297 — Console process security 及 UIAccess 邊界**
  - **Dependencies:** `TASK-255`, `TASK-256` | **Unit Test:** `rust_console_process_policy_rejects_cross_client_access`
  - **Done:** 驗證 client 身份、process integrity／AppModel 同 UIAccess 所需授權；記錄上游公開 policy stubs 嘅 permissive 行為，唔以 stub 冒充隔離保證。與 baseline 安全差異明列，唔降低 Ptyra 既有策略。
  - **Source / verification:** src/server/ProcessPolicy.cpp、src/internal/stubs.cpp、ConDrvDeviceComm.cpp；fake identities／權限矩陣，隔離原生測試。

- [ ] **TASK-298 — 有界 Sixel 解碼及呈現**
  - **Dependencies:** `TASK-272`, `TASK-279` | **Unit Test:** `rust_console_sixel_rejects_unbounded_images`
  - **Done:** 覆蓋 upstream Sixel dispatch、pixel／palette／placement lifecycle，同時限制 decode bytes／dimensions／儲存；不把 Kitty Graphics parser 當成 Sixel 支援。
  - **Source / verification:** src/terminal/adapter/SixelParser.*；小型固定 corpus、超限及 malformed fixtures，真畫面差異驗收。

- [ ] **TASK-299 — 下載式 soft fonts**
  - **Dependencies:** `TASK-272`, `TASK-279` | **Unit Test:** `rust_console_soft_fonts_preserve_character_set_lifecycle`
  - **Done:** 覆蓋 DECDLD、soft-font 儲存、選字及 reset lifecycle；glyph 數量／大小有上限，唔將收到字型寫入系統。
  - **Source / verification:** src/terminal/adapter/FontBuffer.*；fake glyph buffer、分段／reset／超限 fixtures。

- [ ] **TASK-300 — VT macro 定義及執行**
  - **Dependencies:** `TASK-272` | **Unit Test:** `rust_console_macros_bound_expansion_and_recursion`
  - **Done:** 覆蓋 DECDMAC／DECINVM、macro buffer/reset/query；限制容量、展開步數及遞迴，記錄與 upstream 嘅安全差異，唔執行 Shell command。
  - **Source / verification:** src/terminal/adapter/MacroBuffer.*；固定 macro corpus、遞迴／超限 fixtures。

- [ ] **TASK-301 — VT pages／矩形操作及 status reports**
  - **Dependencies:** `TASK-272`, `TASK-261` | **Unit Test:** `rust_console_vt_pages_and_reports_preserve_state`
  - **Done:** 逐項覆蓋 ITermDispatch 清單中 page、矩形編輯、mode／DA／DSR／status reports；每項 sequence 對照 baseline，缺項先拆 TASK，唔用一個 parser smoke test 當全數完成。
  - **Source / verification:** src/terminal/adapter/ITermDispatch.hpp、PageManager.*、adaptDispatch.cpp；固定 sequence/state/reply corpus。

- [ ] **TASK-302 — VT 外部作用及安全差異**
  - **Dependencies:** `TASK-272`, `TASK-280` | **Unit Test:** `rust_console_vt_external_effects_require_explicit_policy`
  - **Done:** 逐項分類 OSC Clipboard、hyperlinks、bell／DECPS 等作用；Ptyra OSC 52 預設拒絕保持不變，與 upstream 預設 ClipboardWrite 差異明列。輸出唔自動開 URL／執行程式，聲音／Clipboard 用 fake sink 驗授權。
  - **Source / verification:** src/terminal/adapter/adaptDispatch.cpp、src/interactivity/；policy fixtures，原生外部作用獨立驗收。

- [ ] **TASK-303 — 傳統 Console TSF IME lifecycle**
  - **Dependencies:** `TASK-281` | **Unit Test:** `rust_console_tsf_sessions_preserve_composition_ownership`
  - **Done:** 盤點並接通固定 upstream TSF context／edit session／composition 契約，與 IMM32 路徑明確分工，focus 變更只取消原 session，commit 唔重送。
  - **Source / verification:** src/tsf/Implementation.*、Handle.*；fake COM／composition sequence，真繁中輸入法驗收。

- [ ] **TASK-304 — Deprecated Console API 及錯誤語義**
  - **Dependencies:** `TASK-254` | **Unit Test:** `rust_console_deprecated_slots_preserve_status_and_layout`
  - **Done:** 保留全部 deprecated API slot 編號及 ABI 尺寸；與 baseline 比對非法 layer／opcode、過短 descriptor、NTSTATUS/HRESULT 特例，唔移除空位造成後續 API 編號錯位。
  - **Source / verification:** src/server/ApiSorter.cpp、dep/Console/conmsgl*.h；固定 slot／length／error fixtures。

## Ptyra 桌面圖示及字型

- [ ] **TASK-305 — A 款終端圖示**
  - **Dependencies:** `TASK-200`, `TASK-226` | **Unit Test:** `windows_native_window_headless`、`launcher_icon_is_installed_and_rolled_back`
  - **Done:** Windows EXE 及視窗左上角使用多尺寸圖示，Linux desktop entry 安裝同款 SVG。兩平台 release build 通過。
  - **Source / verification:** assets/ptyra.svg、assets/ptyra.ico、build.rs、src/window/windows/native.rs。檢查視窗 class 圖示及安裝內容。

- [ ] **TASK-306 — 跟隨本機 WezTerm 字型預設**
  - **Dependencies:** `TASK-167`, `TASK-228` | **Unit Test:** `config_defaults_are_valid`
  - **Done:** 預設 Fira Code、16 邏輯像素，保留明確設定及缺字 fallback，兩平台 release build 通過。
  - **Source / verification:** src/config.rs、src/config/settings.rs、字型選擇 adapter。驗證預設值、覆寫及無 Fira Code 情況。

## Ptyra 雙平台 Shell、Tab 調度及 Windows 常用組合鍵

- [ ] **TASK-307 — 雙平台共用：指定 Shell 起始目錄**
  - **Dependencies:** `TASK-246` | **Unit Test:** `shell_cwd_applies_to_initial_and_new_tabs`
  - **Done:** 首個及新增 Tab 都將可選嘅 `[shell].cwd` 絕對路徑直接傳畀子程序。省略時沿用現有工作目錄。保留空格及 Unicode，拒絕相對、空白、含 NUL 或超限路徑。目錄不存在或無權進入時清楚報錯，唔更改 Ptyra 全域工作目錄，唔拼接 Shell 指令。
  - **Source / verification:** `src/config/shell.rs`、`src/runtime.rs`、`src/runtime/windows.rs`。用 fake spawn 核對 cwd、program、args，再喺 Linux PTY 同 Windows ConPTY 驗證初始目錄，分開記錄 Shell 啟動腳本自行轉目錄嘅情況。

- [ ] **TASK-308 — 雙平台共用：優先處理目前 Tab 嘅 PTY 讀寫**
  - **Dependencies:** `TASK-132`, `TASK-133`, `TASK-230`, `TASK-233` | **Unit Test:** `active_tab_io_precedes_fair_background_progress`
  - **Done:** 先處理輸入事件，再優先送出目前 Tab 已可寫嘅輸入及讀取可用輸出。切 Tab 後下一輪即更新優先次序，保留各 Tab 內 FIFO、貼上順序及原本目標。沿用每輪最多 4 次讀取、每次最多 16 KiB，背景 Tab 輪流分配餘額並保證持續有進度。背景資料有界緩衝、分批解析，協議回覆送回來源 Tab，只繪製目前 Tab 嘅終端內容。
  - **Source / verification:** `src/tabs/output.rs`、`src/runtime.rs`、`src/runtime/windows.rs`。純調度邏輯共用，平台各自處理就緒通知及 I/O。用 fake PTY 驗證前景持續繁忙、阻塞、切換、關閉及閒置時嘅順序與上限，唔新增 event-loop thread。

- [ ] **TASK-309 — 雙平台共用：驗證高頻輸出下嘅跨 Tab 隔離及輸入延遲**
  - **Dependencies:** `TASK-308` | **Unit Test:** `background_ansi_flood_preserves_tab_isolation_and_input_progress`
  - **Done:** 用 fake clock 同至少 8 個同時就緒嘅 Tab 模擬 rustTop 刷新、分段 ANSI、Kitty 模式切換及查詢。前景輸入喺可寫且無前置積壓時同輪派送，持續就緒嘅背景 Tab 有界輪轉。切換及關閉後，文字、解析狀態、鍵盤模式同回覆零錯投，佇列唔超限。
  - **Source / verification:** `src/tabs/output.rs`、兩平台 runtime 測試。Linux PTY／Windows ConPTY 分別量度單 Tab、背景高負載及停止刷新後嘅輸入至回顯延遲（p50／p95／最大值）、單核心 CPU 及記憶體。實測同 deterministic 測試分開報告，唔預設延遲就係 ANSI 污染。

- [ ] **TASK-310 — Windows Only：修正 Ctrl 組合鍵及 MSYS2 Fish 輸入相容性**
  - **Dependencies:** `TASK-234`, `TASK-230` | **Unit Test:** `windows_ctrl_chords_respect_negotiated_keyboard_mode`
  - **Done:** 重現 Fish 按 Ctrl+E 顯示 `[101;5u`，核對協議協商、Ptyra 編碼及 ConPTY 子程序實收結果，再按證據修正。Ctrl+A 至 Z、Ctrl+方向鍵、Ctrl+Backspace／Delete 除已綁定動作外按有效模式送入目標 Shell，唔重複輸入、唔遺留模式，保留 Linux 行為。
  - **Source / verification:** `src/window/windows/keyboard.rs`、`src/input/windows.rs`、`src/runtime/windows_keyboard.rs`、`src/kitty/encode.rs`。以合成按鍵驗 legacy／Kitty、按下／重複／放開、AltGr、IME、失焦及切 Tab。用受控探針驗證收發，唔記錄使用者按鍵。分別驗 CMD、PowerShell、MSYS2 Bash／Fish，確認預設 Fish Ctrl+E 到行尾。

- [ ] **TASK-311 — Windows Only：加入 Ctrl+Insert 複製及 Shift+Insert 貼上**
  - **Dependencies:** `TASK-096`, `TASK-234`, `TASK-236`, `TASK-237` | **Unit Test:** `windows_insert_shortcuts_preserve_clipboard_policy_and_tab_target`
  - **Done:** Ctrl+Insert 複製選取文字，Shift+Insert 從 Windows Clipboard 貼上。保留 Ctrl+Shift+C／V、自訂綁定及衝突檢查。沿用 Unicode、bracketed paste、多行確認、取消及原 Tab 綁定，已處理快捷鍵唔再送入 Shell，單按 Insert 保持原行為。
  - **Source / verification:** `src/config/bindings.rs`、`src/runtime/windows_keyboard.rs`、Windows Clipboard 測試。用 fake clipboard 驗證無選取、重複鍵、貼上期間切換／關閉 Tab 及錯誤復原，再用隔離嘅原生 Clipboard 驗證。

- [ ] **TASK-312 — Windows Only：修正 Home、End、PageUp、PageDown 及組合鍵路由**
  - **Dependencies:** `TASK-234`, `TASK-133` | **Unit Test:** `windows_navigation_keys_route_to_shell_scrollback_or_tabs`
  - **Done:** 預設單按四鍵及 Ctrl+Home／End 送入 Shell。Shift+Home／End 到捲動歷史頂部／底部，Shift+PageUp／PageDown 翻頁，Ctrl+PageUp／PageDown 切換上／下一個 Tab。尊重自訂綁定，每次事件只交畀一個處理者。
  - **Source / verification:** `src/window/windows/keyboard.rs`、`src/input/windows_tests.rs`、`src/runtime/windows_keyboard.rs`。合成事件覆蓋主鍵區、數字鍵盤、NumLock、按鍵重複、AltGr、IME、legacy／Kitty 同切 Tab。分別驗 CMD、PowerShell、MSYS2 Bash／Fish 及全螢幕程式，區分送達嘅按鍵同應用程式自訂行為。

## 雙平台快捷鍵同獨立 Tab 字型大小

- [x] **TASK-313 — 同一動作綁定多組快捷鍵**
  - **Dependencies:** `TASK-096`, `TASK-204` | **Unit Test:** `multiple_shortcuts_per_action`
  - **Done:** TOML 接受單一字串或 1–8 個快捷鍵，拒絕重複及衝突，兩平台每次只派送一次。保留 IME、Kitty 及舊設定，現有 Settings 支援顯示、修改及儲存。
  - **Source / verification:** src/config/、src/input/、src/runtime/。驗證 Ctrl+Tab、Ctrl+Shift+Tab、PageUp／PageDown、Insert 組合鍵及設定往返。

- [ ] **TASK-314 — 各 Tab 獨立字型大小及終端尺寸**
  - **Dependencies:** `TASK-133`, `TASK-167`, `TASK-168`, `TASK-233` | **Unit Test:** `tab_font_geometry_is_independent`
  - **Done:** 新 Tab 用設定預設，切換保留各自大小。共用字型及有界快取，Tab Bar 同選單維持原大小。按各自字格計算 Grid、PTY、滑鼠及 IME 位置，拒絕超限尺寸。
  - **Source / verification:** src/tabs/、src/renderer/raster.rs、兩平台 runtime。驗證縮放、切換、視窗大小及資源上限。

- [ ] **TASK-315 — 鍵盤及 Ctrl+滾輪即時縮放**
  - **Dependencies:** `TASK-313`, `TASK-314` | **Unit Test:** `font_zoom_shortcuts_and_wheel`
  - **Done:** 兩平台支援放大、縮小、還原、數字鍵盤及 Ctrl+滾輪，步幅及上下限可設定。只影響目前 Tab，唔改設定檔。
  - **Source / verification:** src/config.rs、src/runtime/。驗證快捷鍵、滾輪累積、界限、重設、焦點及普通捲動。

- [ ] **TASK-316 — Windows 字型按需分頁，降低私人記憶體用量**
  - **Dependencies:** `TASK-228`, `TASK-168` | **Unit Test:** `windows_mapped_font_preserves_ttc_and_releases_view`
  - **Done:** 保留字型選擇次序、TTC 索引、字型容量上限、繁中同組合字覆蓋。以相同單 Tab fish 工作量比較私人工作集及提交量，檢查釋放同渲染結果。
  - **Source / verification:** src/font/windows/、src/font/windows.rs、src/renderer/、src/runtime/windows.rs。驗證唯讀映射、損壞及超限檔案、Windows 隱藏視窗像素及雙平台回歸。

- [ ] **TASK-317 — 回收視窗高度變化後嘅 Grid 備用行**
  - **Dependencies:** `TASK-136`, `TASK-177` | **Unit Test:** `resize_releases_spare_rows`
  - **Done:** Windows 同 Linux 共用回收邏輯。首次歷史擴展同高度穩定後只釋放多餘行，保留歷史、游標、主畫面、替代畫面同現有配置上限。重複調整期間合併回收，閒置時唔輪詢。
  - **Source / verification:** src/terminal.rs、src/tabs.rs、src/tabs/resize.rs、src/runtime/sync.rs。用假時鐘及實際儲存引用驗證，另量度十個 fish Tab 同尺寸往返後嘅私人工作集。

## 原生分割窗格（TASK-318–335）

2026-12-16 使用者批准逐項實作 TASK-318–335，補齊 TASK-234–239、313 前置工作，執行無畫面測試及按結果更新狀態。操作依 `SCOPE.md` 第 7 節。互動桌面、實體 DPI、GPU 及中文輸入法真機結果另列，唔用無畫面測試代替。

- [x] **TASK-318 — 建立每個 Tab 嘅窗格樹**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-002`, `TASK-083` | **Unit Test:** `pane_tree_preserves_leaf_identity`
  - **Done:** 每個 Tab 由一個有獨立 `PaneId` 嘅葉節點開始。純邏輯只分割指定葉節點，支援左右、上下混合及移除後收合。驗證 ID 唔重用、最後一格回報空樹、過期 ID、數量及深度超限唔改原樹。
  - **Windows 影響:** 兩平台使用同一棵樹，唔依賴視窗或 PTY handle。
  - **2026-12-16：** `src/tabs.rs`、`src/tabs/panes.rs`、`src/tabs/tests.rs`。單格唔額外配置樹節點，每次分割配置一對子節點。每 Tab 上限 16 格、8 層分割。目標測試先失敗後兩平台通過，Linux workspace、雙平台 fmt／Clippy 通過。Windows 沙盒外 workspace 唯一失敗係既有 `windows_clipboard_native_headless` 建立私人視窗站遇到 OS error 5，排除該項重跑通過。

- [x] **TASK-319 — 計算窗格及分隔線範圍**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-318` | **Unit Test:** `pane_layout_tiles_content_without_overlap`
  - **Done:** 由內容範圍、字格尺寸同分割比例計算矩形。初次等分，餘數分配固定，窗格連分隔線完整覆蓋內容且互不重疊。驗證奇數尺寸、巢狀分割、最小字格及極小視窗，空間不足拒絕新分割。
  - **Windows 影響:** 以 DPI 換算後嘅內容像素驗證邊界，唔重複縮放。

- [x] **TASK-320 — 選取相鄰窗格**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-319`, `TASK-085` | **Unit Test:** `pane_focus_selects_adjacent_leaf`
  - **Done:** 每 Tab 記住一個焦點。只考慮指定方向有投影重疊嘅窗格，先選最近，再選重疊最大，平手按佈局順序。驗證四向、無鄰格保持原位、切 Tab 還原及移除焦點後選中有效窗格。
  - **Windows 影響:** 共用方向選擇，唔移動原生視窗焦點。

- [x] **TASK-321 — 將終端狀態歸屬到窗格**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-318`, `TASK-131`, `TASK-177`, `TASK-233` | **Unit Test:** `pane_sessions_keep_terminal_state_separate`
  - **Done:** 沿用 `TabPty`，以 `TabId` 同 `PaneId` 定位獨立 PTY、Grid、歷史、選取、標題、模式及圖像狀態。Tab 保留佈局同字型大小。用假 session 驗證同 Tab 兩格互不污染、原單格行為及共用資源上限。
  - **Windows 影響:** 每個 ConPTY 只屬於一個窗格，唔複製原生 handle。

- [x] **TASK-322 — 為新窗格啟動獨立 Shell**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-319`, `TASK-321` | **Unit Test:** `pane_spawn_rolls_back_failed_session`
  - **Done:** 按新窗格尺寸預留資源，沿用現有 Shell 啟動設定，每次只建立一個新 session。用假 adapter 模擬額滿、啟動失敗及過期回覆，回收新增資源並保留舊 Shell、佈局同焦點。
  - **Windows 影響:** 沿用 ConPTY 同使用者設定嘅程式及參數，唔硬編碼路徑。

- [x] **TASK-323 — 按來源窗格處理 PTY 讀寫**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-321`, `TASK-132`, `TASK-160`, `TASK-179` | **Unit Test:** `pane_io_routes_replies_to_source`
  - **Done:** 現有事件迴圈按窗格分派輸出、寫入及終端回覆。用假事件交錯輸入、高流量、部分寫入同過期通知，驗證隱藏 Tab 繼續更新、回覆只到來源、失敗隔離、每輪有界及閒置唔忙等。
  - **Windows 影響:** 核對 ConPTY 就緒通知同實際窗格，唔按目前焦點派送。

- [x] **TASK-324 — 按窗格尺寸同步 Grid 同 PTY**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-319`, `TASK-321`, `TASK-136`, `TASK-167` | **Unit Test:** `pane_resize_syncs_grid_pty_and_budget`
  - **Done:** 分割、收合、視窗或字型大小改變時，按各格可用範圍更新行列同總預算。用假 PTY 驗證只通知尺寸改變嘅格、極小視窗唔送零尺寸、超限及部分失敗有明確處理，唔錯報同步成功。
  - **Windows 影響:** 驗證 DPI 轉換後傳畀 ConPTY 嘅行列數。

- [x] **TASK-325 — 繪製目前 Tab 嘅所有可見窗格**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-324`, `TASK-091`, `TASK-171`, `TASK-224`, `TASK-227` | **Unit Test:** `pane_render_clips_to_visible_rectangles`
  - **Done:** 共用 OpenGL 繪圖按窗格偏移及裁剪，畫分隔線同焦點提示。用固定畫面驗證繁中寬字、游標、選取、圖像及局部重繪唔越界，非焦點窗格可更新，隱藏 Tab 唔繪製。
  - **Windows 影響:** 另驗隱藏視窗像素及實機 OpenGL 顯示。

- [x] **TASK-326 — 將鍵盤輸入綁定焦點窗格**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-320`, `TASK-323`, `TASK-133`, `TASK-163`, `TASK-234` | **Unit Test:** `pane_keyboard_discards_stale_focus_events`
  - **Done:** 切換時更新焦點世代、終端焦點通知同安全標題。用假按鍵驗證文字、legacy／Kitty 編碼只到目前窗格，過期重複鍵、放鍵及延遲動作唔誤送，切走再切返亦有效。
  - **Windows 影響:** 驗證原生 key／text 對應、AltGr 同失焦。

- [x] **TASK-327 — 隔離窗格複製及貼上**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-326`, `TASK-092`, `TASK-152`, `TASK-153`, `TASK-236`, `TASK-237` | **Unit Test:** `pane_clipboard_cancels_stale_paste`
  - **Done:** Copy 只取目標窗格選取。Paste 同確認框綁定原視窗、Tab、Pane 及焦點世代。模擬延遲讀取、切換、關閉同部分寫入，取消後唔轉送，保留 bracketed framing、多行策略及 Linux Primary 隔離。
  - **Windows 影響:** 驗證 Unicode Clipboard、鎖定重試及取消期間切換窗格。

- [x] **TASK-328 — 綁定輸入法組字及候選位置**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-325`, `TASK-326`, `TASK-175`, `TASK-176`, `TASK-238`, `TASK-239` | **Unit Test:** `pane_ime_checks_epoch_and_cursor_origin`
  - **Done:** 模擬組字中切格、關閉、切返及延遲提交。舊組字清除，preedit 唔入 PTY，有效 commit 只送一次。候選位置包含窗格偏移，跟隨捲動、縮放及分隔線移動。
  - **Windows 影響:** 分開驗原生 IME 事件及 DPI，另做 Windows 繁中同 Sway／Fcitx5 真機驗收。

- [x] **TASK-329 — 按滑鼠位置選取窗格及換算座標**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-325`, `TASK-326`, `TASK-141`, `TASK-157`, `TASK-162`, `TASK-235` | **Unit Test:** `pane_pointer_routes_local_coordinates`
  - **Done:** 點擊切換焦點，選取、滾輪及應用程式滑鼠事件按窗格原點換算。模擬跨格拖選、邊界、Tab Bar 同分隔線點擊，拖選固定原格，唔將同一事件送到兩個 Shell。
  - **Windows 影響:** 驗證縮放後座標、滑鼠捕捉及失焦取消。

- [x] **TASK-330 — 拖動分隔線調整比例**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-329`, `TASK-324` | **Unit Test:** `pane_divider_drag_respects_subtree_minima`
  - **Done:** 只更新命中分隔線嘅比例，按兩側子樹最小尺寸限制拖動，沿用尺寸同步。模擬巢狀拖動、越界、放開、失焦及視窗縮放，唔觸發文字選取或 PTY 滑鼠事件。
  - **Windows 影響:** 驗證拖出視窗及失去滑鼠捕捉時結束拖動。

- [x] **TASK-331 — 關閉單一窗格及回收資源**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-320`, `TASK-323`, `TASK-324`, `TASK-134`, `TASK-135` | **Unit Test:** `pane_close_reaps_only_owned_session`
  - **Done:** 只清理指定窗格嘅佇列、PTY、child 同預算，收合佈局並更新焦點。最後一格沿用關 Tab 流程，整個 Tab 關閉時回收其全部窗格。模擬重複關閉、EOF、child 退出同延遲事件，保留既有退出策略及其他 Shell。
  - **Windows 影響:** 核對 ConPTY、等待通知同 handle 只回收一次。

- [x] **TASK-332 — 設定窗格快捷鍵同處理衝突**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-096`, `TASK-204`, `TASK-313` | **Unit Test:** `pane_bindings_preserve_explicit_tab_shortcuts`
  - **Done:** 按 `SCOPE.md` 第 7.1 節定義七個可設定動作。驗證舊設定明確佔用新預設鍵時保留自訂並提示、明確重複綁定報錯、設定往返及單次匹配。各動作接通時先啟用對應預設鍵，避免攔截未支援嘅操作。
  - **Windows 影響:** 使用同一份 TOML，逐一核對右移有 Shift、其餘方向冇 Shift。

- [x] **TASK-333 — 確認後關閉目前窗格**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-326`, `TASK-331`, `TASK-332`, `TASK-203` | **Unit Test:** `pane_close_prompt_revalidates_target`
  - **Done:** 將 `Ctrl+Shift+W` 預設動作由 `close_tab` 移交 `close_pane`，保留自訂綁定。確認框綁定當時嘅 Tab、Pane 同焦點世代。確認只關原格一次，取消、目標失效或焦點改變唔關任何格。模擬最後一格、連按及提示期間輸入，按鍵唔漏入 Shell。
  - **Windows 影響:** 原生按鍵及文字事件由同一個確認流程消耗。

- [x] **TASK-334 — 用方向快捷鍵切換窗格**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-326`, `TASK-332` | **Unit Test:** `pane_direction_shortcuts_move_focus_once`
  - **Done:** 按 `Alt+←`、`Alt+Shift+→`、`Alt+↑`、`Alt+↓` 套用相鄰窗格規則。模擬混合分割、邊界同自訂鍵，每次只切一次，已處理嘅鍵唔入 PTY，未綁定嘅 `Alt+→` 沿用原路由。
  - **Windows 影響:** 另驗原生 Alt 組合鍵、系統選單及文字事件唔重複處理。

- [x] **TASK-335 — 接通目前窗格嘅左右及上下分割**
  - **Platform:** 雙平台共用 | **Dependencies:** `TASK-322`, `TASK-327`, `TASK-328`, `TASK-330`, `TASK-333`, `TASK-334` | **Unit Test:** `pane_split_shortcuts_create_one_focused_shell`
  - **Done:** `Alt+Shift+H` 向右、`Alt+Shift+V` 向下分割目前窗格，成功後聚焦新格。用假事件驗證連續 H、V 形成三格、原 Shell 保留、切 Tab 還原、確認收合、空間不足或啟動失敗有提示且原狀不變。
  - **Windows 影響:** 用原生 ConPTY 驗證已設定嘅 Shell。兩平台分開記錄 headless 回歸同真機鍵鼠、分隔線拖動、背景輸出、複製貼上及中文輸入。

**2026-12-16 驗收範圍**　使用者批准 TASK-318–335 及前置 TASK-234–239、313 僅豁免私人 Clipboard station OS error 5，保留失敗紀錄。TASK-234–238、313 已有實作，指定無畫面測試通過。Windows 其餘 workspace 回歸、Linux workspace、雙平台 fmt／Clippy 通過。真機鍵鼠、多螢幕 DPI、Clipboard 互通及中文 IME 仍未驗。

**2026-12-16 分割窗格實作及無畫面驗收（TASK-319–335）**

- 已完成上列依賴及逐項指定測試。變更集中喺 `src/tabs.rs`、`src/tabs/`、`src/runtime.rs`、`src/runtime/`、`src/renderer/opengl.rs` 同像素測試、`src/ime/`、`src/window/windows/ime.rs`、`src/config/` 同 `assets/config.default.toml`。TASK-239 接通 IMM32 候選位置及焦點驗證，幾何測試通過。
- 最後執行 `cargo test --workspace pane_ -- --skip clipboard`，Windows 19 項、Linux 17 項通過。兩平台 `cargo test --workspace -- --skip clipboard`、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 均通過。依使用者要求排除 Clipboard，TASK-327 另用假資料測試舊焦點失效，無系統剪貼簿互通結果。Windows Release 編譯通過。
- Windows 隱藏視窗用原生 ConPTY 同 MSYS2 Fish（`--no-config`，停用歷史）跑 H、V、四向切換、拖動分隔線、背景輸出、確認關閉及啟動失敗回復。按鍵只發到測試視窗，滑鼠事件直接交畀 adapter。Linux 經 WSL 跑共用及平台測試，另以軟件 OpenGL 驗證像素。已修正舊測試對設定欄位數目、即時關閉同奇數像素分配嘅假設。
- 每格獨立 PTY 同終端，沿用全域 64 個 session 及字格預算。共享字型、繪圖資源及事件迴圈，隱藏 Tab 繼續處理輸出。唔新增預設輸入／輸出紀錄。未量度真機 RAM、CPU 或 GPU，未驗互動桌面鍵鼠、實體多螢幕、繁中 IME、Sway／Fcitx5。

## Windows 可選 MSYS2 POSIX PTY Helper（TASK-336–346）

2026-12-16 使用者要求記錄實作任務。2026-12-17 使用者批准逐項實作、測試、勾選及提交 TASK-336–341。唔更改本機設定，Clipboard 免測。現有 Windows 預設繼續用系統 ConPTY。以下方案先用獨立 Helper 驗證 MSYS2 PTY，唔依賴 TASK-248、Rust OpenConsole 重寫或分割窗格。Linux 保持原有 Unix PTY。

要分清三件事：工具有冇輸出 ANSI、PTY 傳送期間有冇轉換、Ptyra 最終點樣解碼及顯示。原生 Windows Rust 工具亦可以發送 ANSI。由 MSYS2 Fish 啟動原生程式時仍可能經 ConPTY，唔可以單憑 Shell 名稱判斷。記憶體及相容性改善要按工作量分開量度。

- [x] **TASK-336 — 用獨立 MSYS2 Helper 建立 POSIX PTY**
  - **Platform:** Windows Only | **Dependencies:** `TASK-225`, `TASK-229` | **Unit Test:** `msys_helper_spawn_owns_one_controlling_tty`
  - **Done:** 獨立可執行檔透過 MSYS2 runtime 嘅 `forkpty` 啟動指定 Shell，主程式毋須連結 `msys-2.0.dll`。明確傳程式路徑、參數、工作目錄同初始行列，唔拼接 Shell 指令。記錄 runtime 版本、依賴授權及原生呼叫邊界。
  - **驗證:** 假 adapter 模擬 fork／exec 失敗及清理。另用 headless PoC 驗證 Fish 取得控制終端、前景程序組同雙向資料，記錄實際終端裝置。普通 pipe 能收發文字唔算通過。
  - **2026-12-17** `msys-helper/helper.c`、`spawn_test.c`、`build.sh`。MSYS2 Runtime 3.6.12-1（套件標示 GPL-3.0-or-later，沿用本機安裝，無捆綁 DLL），MSYS GCC 16.2。只有 Helper 連結 MSYS，forkpty 後 execv，唔拼接命令。指定 C 測試通過，Fish 4.9.3 實測 `/dev/pty0`、前景程序組、27×92、雙向輸入及失敗回收。 Windows workspace（跳過 Clipboard）、fmt、Clippy 通過。

- [x] **TASK-337 — 有界轉送 Helper 同 PTY 之間嘅資料**
  - **Platform:** Windows Only | **Dependencies:** `TASK-336`, `TASK-230`, `TASK-177` | **Unit Test:** `msys_bridge_preserves_bytes_under_backpressure`
  - **Done:** 每個 session 用私有通道，分隔控制訊息、診斷同終端資料。只繼承必要 handles。轉送層唔重編碼或改換行，雙向佇列設上限，支援部分讀寫、背壓、取消及 EOF。唔記錄使用者輸入或終端內容。
  - **驗證:** 固定分段輸入覆蓋 UTF-8、ESC、NUL、控制訊息相似內容及慢速接收。核對轉送前後位元組順序，另列 PTY 行規則造成嘅變化。
  - **2026-12-17** `helper.c`、`bridge_test.py`。MSYS2 master 即使 O_NONBLOCK 亦可能停喺寫入，改用阻塞讀寫分流，雙向各 16 KiB 緩衝，無空閒輪詢。原始 TTY 2192 bytes 分段輸入及額外 256 KiB 輸出逐 byte 通過，行規則由 PTY 決定。大批輸入 280576 bytes 未能於 20 秒內完成，本機互動測試約 1 KiB/s，唔建議大批貼上。父程序限制繼承由 TASK-340 接入。 Windows workspace（跳過 Clipboard）、fmt、Clippy 通過。

- [x] **TASK-338 — 同步 MSYS2 終端尺寸**
  - **Platform:** Windows Only | **Dependencies:** `TASK-337`, `TASK-231` | **Unit Test:** `msys_resize_updates_only_the_owned_pty`
  - **Done:** 將有效行列同步到指定 PTY，前景程式可取得新尺寸及收到尺寸變更通知。模擬連續 resize、重複值、零尺寸、失敗及過期請求，唔誤改其他 session；另以真 PTY 查回尺寸。
  - **2026-12-17** `helper.c`、`spawn_test.c`。指定 C 測試驗證兩個真 PTY 隔離、前景 SIGWINCH、30×100 讀回、連續調整、重複值、零值、無效 FD 同過期序號。使用每 session 私有控制管道，固定 8 bytes 要求及 4 bytes 回覆。 Windows workspace（跳過 Clipboard）、fmt、Clippy 通過。

- [x] **TASK-339 — 回收 Helper、Shell 同未完成 I/O**
  - **Platform:** Windows Only | **Dependencies:** `TASK-337`, `TASK-232` | **Unit Test:** `msys_shutdown_reaps_owned_processes_once`
  - **Done:** 分開處理 Shell 正常退出、Helper 異常退出、關 Tab 同父程序消失。有界讀完尾段輸出，回報真實退出狀態或明確錯誤，取消阻塞 I/O，釋放本 session 資源。用假時鐘覆蓋 EOF／退出先後次序及重複關閉，原生檢查殘留程序同 handles。
  - **2026-12-17** `helper.c`、`bridge_test.py`、`src/pty/{msys,windows_native,windows_shutdown}.rs`、`Cargo.toml`、`src/policy_tests.rs`。只啟用現有 windows-sys 嘅 JobObjects，無新增套件。無名 Job 於建立程序時綁定，只繼承三個必要 handle。假時鐘重複關閉、真 Job 最後 handle 關閉、Shell 尾段及退出碼 37 通過。尾段排空限兩秒，逾時回報 125。下一項接入 runtime。 Windows workspace（跳過 Clipboard）、fmt、Clippy 通過。

- [x] **TASK-340 — 將 MSYS2 session 接入 Windows 事件迴圈**
  - **Platform:** Windows Only | **Dependencies:** `TASK-338`, `TASK-339`, `TASK-233`, `TASK-160` | **Unit Test:** `windows_mixed_pty_tabs_route_io_by_owner`
  - **Done:** 沿用 `TabPty`、現有等待及資源上限，容許同一視窗同時持有 ConPTY 同 MSYS2 session。共用終端核心及繪圖，輸出、輸入、查詢回覆、取消同失敗按原 Tab 分派。唔另開高頻輪詢。
  - **驗證:** 注入兩種假 session，交錯背景輸出、貼上、IME、切換、關閉及過期通知。另以 Fish 同 PowerShell 同時運行驗證互不影響。
  - **2026-12-17** `src/pty/{msys,windows_native,windows_pipe}.rs`、`src/runtime/{windows,shared_tests,windows_tests}.rs`、`helper.c`。沿用既有 overlapped I/O、wait set、TabId 及配額，控制緩衝 8 bytes。解決同步控制管道握手競態同 EOF 早於退出事件。假 session 路由通過，隱藏視窗 PowerShell + Fish 同時執行、背景輸入回覆、resize、關閉及退出碼 37 連續三次通過。 Windows workspace（跳過 Clipboard）、fmt、Clippy 通過。

- [x] **TASK-341 — 明確選擇新 Tab 嘅 PTY 後端**
  - **Platform:** Windows Only | **Dependencies:** `TASK-340` | **Unit Test:** `windows_pty_selection_is_explicit_and_session_local`
  - **Done:** 建立 session 時可指定後端同 Shell，未指定後端沿用 ConPTY。提供明確途徑喺同一視窗開兩種 Tab，唔靠副檔名猜測，唔切換運行中嘅 session。只從可信完整路徑啟動 Helper，缺檔、版本不符或啟動失敗要提示，唔靜默轉用另一後端。
  - **驗證:** 舊設定、無 MSYS2、含空格及繁中路徑、錯誤版本同混合 Tab。唔修改全域環境或使用者現有設定。
  - **2026-12-17** `src/config.rs`、`assets/config.example.toml`、`src/runtime/windows*.rs`、`notice.rs`、`src/pty/msys.rs`。Windows 右鍵可開兩種 Tab，預設 ConPTY，`windows_pty` 選預設，`[msys2]` 可獨立指定程式參數及 cwd。分割跟隨目前後端，固定載入主程式旁邊嘅 `ptyra-msys.exe`，協議 PTY1。缺檔、無設定、版本不符、繁中空格路徑、隱藏視窗選單及分割測試通過。Windows 及 Linux（WSL）回歸、Release 版 Windows 主程式同 Helper 建置通過。額外啟用 Fish 嘅既有 ConPTY 三格測試曾兩次超時，單項、library 同最終完整組合重跑通過，未確定超時原因。未驗互動桌面或資源比較。 Windows workspace（跳過 Clipboard）、fmt、Clippy 通過。

- [ ] **TASK-342 — 建立 MSYS2 ANSI／VT 自動比較工具**
  - **Platform:** Windows Only | **Dependencies:** `TASK-340` | **Unit Test:** `msys_vt_probe_separates_transport_from_rendering`
  - **Done:** 固定同一 MSYS2 Fish、環境、字型及尺寸，分別經系統 ConPTY 同 Helper 執行 MSYS2 程式。用固定測試資料逐層比較程式發出嘅序列、Ptyra 收到嘅位元組、畫面狀態及查詢回覆。涵蓋 SGR、真彩色、游標移動、清屏、替代畫面及繁中寬字。
  - **驗證:** 用已知樣本區分原樣、改寫但顯示相同、遺失、重複回覆及未支援。記錄終端模式及換行處理，只擷取合成測試資料。

- [ ] **TASK-343 — 加入原生 Windows Rust CLI 嘅 ANSI 相容性測試程式**
  - **Platform:** Windows Only | **Dependencies:** `TASK-342` | **Unit Test:** `native_rust_ansi_probe_distinguishes_tty_detection_and_transport`
  - **Done:** 建立唔依賴 MSYS2 runtime 嘅 Rust 測試程式，比較直接經 ConPTY 啟動、ConPTY → Fish → Rust、Helper → Fish → Rust 三條路徑。記錄實際 Rust target、標準串流嘅 `IsTerminal`、可用 Console mode 同 MSYS2 有冇再啟用 ConPTY。無證據時標示未知。
  - **驗證:** stdout／stderr 分開測自動判斷顏色、強制 ANSI、停用顏色及重新導向。用固定序列識別工具冇輸出顏色、傳送中改寫同顯示錯誤。可用使用者指定嘅 Rust 工具重播相同場景，唔假設所有工具都有相同參數。

- [ ] **TASK-344 — 驗證兩種後端嘅 Kitty Keyboard 協商同回覆**
  - **Platform:** Windows Only | **Dependencies:** `TASK-343`, `TASK-182`, `TASK-183` | **Unit Test:** `windows_kitty_keyboard_probe_checks_negotiated_input`
  - **Done:** 加入合成查詢、模式 push／pop、Shift+Enter 同一般按鍵往返測例。分別記錄兩類程式收到嘅回覆及輸入，核對來源 Tab、逾時、重複回覆同未協商時嘅 legacy 行為，唔以顏色正常推斷鍵盤協定可用。

- [ ] **TASK-345 — 驗證兩種後端嘅 Kitty Graphics 直接傳輸**
  - **Platform:** Windows Only | **Dependencies:** `TASK-343`, `TASK-184`, `TASK-188`, `TASK-190` | **Unit Test:** `windows_kitty_graphics_probe_tracks_apc_and_reply`
  - **Done:** 用固定小圖測 APC query、直接分段傳輸、placement 及刪除。分開核對位元組到達、解析、回覆同實際畫面，報告失敗位置。保留大小限制，唔開放檔案、暫存檔或共享記憶體傳輸。

- [ ] **TASK-346 — 比較 ConPTY 同 Helper 嘅整體記憶體及處理成本**
  - **Platform:** Windows Only | **Dependencies:** `TASK-343`, `TASK-244` | **Unit Test:** `windows_pty_benchmark_counts_each_session_process_once`
  - **Done:** 沿用 Windows 資源收集器，按本次 session 歸屬列出 Ptyra、Helper、Shell、Rust 工具及實際參與嘅 Console Host，包括巢狀 ConPTY。按程序去重，分列 private bytes、私人工作集、總工作集、單核 CPU、handles、啟動及輸入延遲。唔將共享頁重複加總當實體 RAM，無法歸屬嘅程序列為未知。
  - **驗證:** 假計數器覆蓋共用程序、缺值同退出。固定同機、版本、視窗、字型、歷史上限及輸出量，兩後端各重複量度 1／5／10 Tabs 嘅閒置、連續輸出、執行原生 Rust 工具及關閉後回收。報告中位數、峰值同每新增一個 Tab 嘅差額，唔預設 Helper 較省 RAM。

## Windows 單檔發佈同自動選擇後端

2026-12-17 使用者批准逐項實作、無畫面測試、勾選同本機提交。跳過 Clipboard，唔推送。

- [x] **TASK-347 — 內嵌並按需快取 MSYS2 Helper**
  - **Dependencies:** `TASK-341` | **Unit Test:** `embedded_helper_is_verified_and_reused`
  - **Done:** Windows 只派發 ptyra.exe。按版本同內容識別使用者快取，啟動前核對實際 bytes，測試損壞、並發同無旁置 Helper 嘅啟動。唔捆綁 MSYS2 runtime。
  - **2026-12-17** `src/pty/embedded.rs`、Windows 啟動路徑、`msys-helper/build.sh` 同設定例子。由 TASK-340 測試過嘅 Helper 源碼建置，MSYS GCC 16.2，內嵌 11264 bytes x64 映像，SHA-256 `bd74d88427a1a15b0a2f3bd7c246f5078f569b49dfabf5f20c13f64baf00ebe8`。修改 Helper 時用 MSYS GCC 執行 `bash msys-helper/build.sh` 更新 `.bin` 再編譯主程式。FNV-1a 只作快取名稱；逐 byte 比較，建立程序前鎖定檔案及目錄。損壞快取併發修復曾出現 OS error 32，加入有界重試後連跑 12 次通過。無旁置 Helper，繁中路徑、Fish 分割及混合 PowerShell 測試通過。 Windows workspace（跳過 Clipboard）、fmt、Clippy 通過。

- [x] **TASK-348 — 由 Shell 嘅 PE 匯入表自動選擇 PTY**
  - **Dependencies:** `TASK-347` | **Unit Test:** `auto_pty_checks_direct_imports_and_preserves_overrides`
  - **Done:** 未指定或 auto 時按直接匯入 msys-2.0.dll 選擇，未識別用 ConPTY。保留明確選擇及分割繼承。只讀取有界 PE 資料，唔載入待判斷程式。
  - **2026-12-17** `src/config.rs`、`src/runtime/windows*.rs`、`notice.rs`、`src/pty/windows_native.rs` 同 `assets/config.example.toml`。預設 auto 取代 TASK-341 嘅預設 ConPTY，按 [shell] 直接匯入表揀後端，最多 96 節同 512 項，明確指定時略過偵測。分割沿用原後端同設定。PE 截斷、偽字串、明確覆寫、Fish 分割、混合分頁及 Bash 執行系統 ipconfig.exe 後繼續使用 MSYS2 PTY 嘅無畫面測試通過。Linux（WSL，跳過 Clipboard）回歸、fmt、Clippy 同 Windows 單檔 Release 建置通過。未做互動桌面驗收或效能比較。 Windows workspace（跳過 Clipboard）、fmt、Clippy 通過。

## Completion Record Template（填於 Pull Request，不塞入 Checkbox）

```text
TASK: TASK-XXX
Dependencies satisfied: YES / NO
Changed files: ...
Unit test command: cargo test <test_name>
Unit test result: PASS / FAIL
Integration test, if required: ...
Regression impact: Clipboard / IME / Tabs / Renderer / None
Unexpected behavior or security impact: ...
Approval: ...
```
