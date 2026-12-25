# 2026-12 功能批次規格

2026-12-22 與使用者討論定案。參考 Mister Download Manager（MDM）說明網站的做法，但不沿用它的程式（GPL-3.0）。
順序：A → B → H → 分類資料夾 → 重新取得連結 → 網站設定 → C → D → E → F → G。每項一個 commit。

## A. 下載完的動作

- 入口：頁尾與系統匣選單「完成後：無／睡眠／休眠／關機／結束 app」。
- 只用一次：觸發（或取消）後回到「無」；不存進設定檔，重新啟動 app 也是「無」。
- 「全部完成」：沒有任務是下載中、等待中、排程中，也沒有失敗任務在等自動重試或網站限制。失敗、暫停、已取消不算。
  選了動作的當下若已經沒有工作，不觸發（要等「有工作 → 沒工作」的轉變）。
- 觸發：主視窗顯示 60 秒倒數對話框（可取消或立即執行），同時發系統通知。倒數結束才執行。
- 執行前先停止下載並存檔（同 `app_prepare_update`）。
- 平台指令：Windows `shutdown /s /t 0`、`SetSuspendState`（睡眠／休眠）；macOS `osascript`／`pmset sleepnow`；Linux `systemctl poweroff|suspend|hibernate`。不支援的選項不顯示。
- 判斷放在 shell（依 zoo-core 事件與 `list`），zoo-core 不知道這件事。

## B. 離開電腦時

- 設定（下載 → 速度，以及頁尾的限速彈出視窗）：
  - 「離開電腦時」下拉：不變（預設）／解除總體上限／改用上限 X KB/s。
  - 「閒置判定」分鐘數，預設 1。
- 閒置時的上限**取代**原本的總體上限（沒有總體上限也照樣套用 X）。
- 每個下載的速度限制對話框多一個勾選「離開電腦時解除」（`Task.unlimitedWhenAway`，預設不勾）：閒置時不受自己的上限限制，仍受總體（閒置時的）上限。
- 一有輸入立刻恢復。判斷：每 2 秒讀系統最後輸入時間（Windows `GetLastInputInfo`；macOS `CGEventSourceSecondsSinceLastEventType`）。Linux 不支援：選項反灰並說明。
- 頁尾速度旁顯示「離開模式」。
- zoo-core 不判斷閒置：shell（`src-tauri/src/away.rs`）呼叫 `DownloadManager::set_away`，core 依 `Config.away_limit` 與 `Task.unlimited_when_away` 決定實際的 rate，執行中立刻套用。

## H. 刪除檔案

- 鍵盤：Delete＝移除（不刪檔，不確認）；Shift+Delete＝確認對話框，「同時刪除檔案」預設勾選。（與 G 一起做）
- 設定（一般）：「刪除檔案時：移到資源回收筒（預設）／永久刪除」。
- 移到回收筒失敗（網路磁碟、USB）：前端問「這個磁碟沒有資源回收筒，要永久刪除嗎？」，確認後以永久刪除重送。
- 檔案已不在：只移除紀錄，不報錯。工具列的「清除」改成選單：清除已完成／移除檔案已不存在的項目（`downloads_remove_missing`，只看已完成的任務）。
- 空資料夾：刪除檔案後，往上移除已空的資料夾，停在任務的 `baseDir`（這一批的資料夾）；檔案在 `baseDir` 外（絕對路徑的分類）時停在分類資料夾。不另記 app 建立了哪些資料夾：界線以內的都是 app 依分類、分享結構建立的。
- 刪檔失敗時任務不移除（回收筒失敗回 `noTrash`，前端 `PermanentDeletePrompt` 問）。
- 部分檔一律直接刪除（不進回收筒）。

## 分類存放位置

- `Category.folder: String`：空白＝不變；相對路徑＝放在這一批的資料夾底下；絕對路徑＝直接放那裡。不能含 `..`。
- 多個分類符合：分類清單中最前面、且有設定存放位置的那個。側邊欄分類的右鍵選單「上移／下移」調整順序。
- 這一批的資料夾：新增視窗選的（手動改過也一樣），否則預設下載資料夾。任務記住 `baseDir`，`dir` = 套用後的結果。
- 分享資料夾：`<分類資料夾>/<分享資料夾結構>`。
- 時機：
  - 新增時依網址與已知檔名套用；新增視窗每列顯示最終位置。
  - 模組命名檔案後重算分類（既有行為）；分類變了且還沒寫入資料就換資料夾。
  - 手動改分類：沒在下載的未完成任務直接改資料夾（部分檔跟著搬）；下載中的不搬；已完成的提示「移動檔案到〈分類〉的資料夾？」（`downloads_relocation` 查目的地、`downloads_relocate` 搬；同磁碟改名，否則複製後刪除）。
  - `baseDir` 空白（舊任務）的不搬。
  - 規則或存放位置被修改：只影響之後新增的任務。
- 不存在的資料夾自動建立。

## 重新取得下載連結

- 右鍵選單「重新取得下載連結」：只給有 `page_url`、沒有模組、未完成也未在執行的任務。
- 打開 `page_url`，app 記下「等這個任務的新連結」（2 分鐘）。
- 這段時間擴充送來的 `add`：檔名相同或大小相同 → 更新舊任務的網址、Cookie、headers（`downloads_update`），接著繼續；大小變了走既有的「來源已變更」。
- 2 分鐘沒等到：照一般下載處理，任務不動。
- 實作：`src-tauri/src/refresh_link.rs`（`Waiting`、`can_refresh`、`apply`），命令 `downloads_refresh_link`；擴充的 `add` 多帶 `size`（瀏覽器知道時）。檔名比對不分大小寫；已暫停的接著續傳，失敗、已取消的重試。只認擴充接管的下載（擴充的「接管瀏覽器下載」關掉時，瀏覽器自己下載，app 收不到）。

## 網站設定

- 設定 → 下載 →「網站」清單，第一條符合的生效；每列的選單「上移／下移」調整順序。
- 網站寫法：`example.com`（含子網域）、`*.example.com`（只比對子網域）、可加 `https://` 限定協定；比對任務的網址（模組的來源網址，不是解析後的連結）。
- 每條可設（空白＝沿用全域）：User-Agent、headers、連線數、單次請求上限（MB，對應模組的 `maxSegmentSize`）、代理（沿用全域／不用代理／代理池／指定一個代理）、速度上限（KB/s）。
- 任務自己的 headers（瀏覽器、使用者給的）優先，網站設定補沒有的，最後才是全域 User-Agent。速度上限與任務自己的上限同時生效（取較小）；代理在任務開始時決定。
- 與模組：模組設的 UA、headers 優先，網站設定只補沒設的；連線數、每段大小取較小值；代理與速度上限由網站設定決定。
- Cookie、Authorization 只送給原本的網站：reqwest 0.13 跨主機轉址時會移除（`redirect::remove_sensitive_headers`）；模組解析出別的主機的連結時，任務自己的 Cookie、Authorization 不再附上，只用模組給的（`site::same_site`、`merge_headers`）。
- 實作：zoo-core `site.rs`（`SiteSetting`、`SiteSettings::find`），`Config.sites`；`ProxyPool::only` 只用指定的代理（被移除時請求失敗）；設定 `siteSettings`；前端 `SiteSettings.tsx`、`SiteSettingDialog.tsx`。

## C. 網路

1. 代理池支援 `socks5://`、`socks5h://`，以及 `user:pass@`（HTTP 與 SOCKS）。
2. 綁定網卡：設定選一張網卡（或「自動」），下載的連線從它的位址出去（reqwest `local_address`）；網卡不見時下載失敗，不改走別的網卡。
3. 「代理都不能用時直接連線」加說明：關掉＝斷線保護。
4. 模組 host 的連線目前固定直連（`no_proxy`，為了在本機檢查 DNS 結果）。綁定網卡要一併套用；代理是否套用在實作時決定並記錄於此。

實作（2026-12-22）：
- 代理清單格式：`host:port`、`host:port:user:password`、`http://`／`socks5://`／`socks5h://`（可加 `user:password@`，可百分比編碼）。同類型、同位址、同帳號算重複。密碼存在 `proxies.json`，`ProxyPool::list` 不回傳，前端與錯誤訊息都看不到。SOCKS 由 reqwest 的 `socks` feature（hyper-util）處理，沒有新增套件。
- 網卡：zoo-core `connection::Network`（`Bind::Any`／`Address`／`Missing`），`Direct`、代理池（含連到代理本身與退回直連）、網站設定的「不用代理」都從它建 client，改變時下一個請求換新 client。shell `network.rs` 依名稱找網卡位址（IPv4 優先，因為連線只能從與目的地同類型的位址出去），每 5 秒重查（DHCP 換位址會跟上）；網卡不在時請求回 `NoConnection`，傳輸重試約 12 秒後失敗，有開自動重試就之後再試。設定 `networkAdapter`（名稱，空白＝自動），清單來自 `if-addrs`（MIT／BSD），Windows 顯示的是網卡的易記名稱。
- 模組 host：綁定網卡套用（`Limits.localAddress`，每次呼叫帶上；網卡不在時不呼叫模組，直接失敗）。**代理不套用**：模組的 DNS 檢查（不連到內網、只連允許的網域）要在本機解析，經過代理就由代理解析、檢查不到。
- 設定頁「代理」分頁改為「網路」：左側「網卡」「代理」兩節；「只透過代理」選項下說明「代理都不能用時下載會失敗，不會直接連線（斷線保護）」。順便把代理頁寫死的中文改成三語翻譯。
- 實測（開發版）：綁乙太網路下載 example.com 完成；綁沒有對外路由的 WSL 虛擬網卡連不上；不存在的網卡約 12 秒後失敗並顯示原因。注意：綁定網卡後連不到本機的 127.0.0.1。

## D. 匯入匯出

- 設定匯出／匯入：JSON（`zoo-downloader-settings` + 版本）。包含分類、網站設定、限速、代理清單、模組來源清單、一般選項。不含網站帳號、更新狀態、下載資料夾以外的機器路徑。匯入前預覽要覆蓋哪些項目。
- 下載清單匯出：選取的或全部；純網址 txt，或完整 JSON（網址、檔名、資料夾、備註、標籤、來源網頁、非敏感 headers）。Cookie、Authorization 不匯出。
- 匯入：txt（既有）、上面的 JSON、IDM `.ef2`。都進新增視窗。
- 不做：搬移未完成的下載到別台電腦。

實作（2026-12-23）：
- 設定檔（shell `settings_file.rs`）：`{ format, version: 1, settings, proxies, moduleSources }`。`settings` 是 `AppSettings` 去掉這台電腦自己的項目（`updateLastCheck`／`updateLatest`／`updateSkipped`／`networkAdapter`，匯入時保留目前值）；檔案沒有的選項（舊版寫的）保留目前值；舊版直接存 `AppSettings` 的檔案也能匯入。代理以 `import` 讀得回來的網址一行一個，**含密碼**（搬設定要能直接用；設定頁說明有寫）。模組來源只有社群來源，不含官方（隨 app）與本機資料夾（這台電腦的路徑）。網站帳號在系統 keyring，本來就不在設定裡。
- 匯入：`settings_import_preview` 先算出會改變的選項數、分類與網站設定是否被換掉（換成幾個）、會加入幾個代理、哪些模組來源；使用者確認後 `settings_import` 才寫入。代理與模組來源是加入（已有的略過），不會刪除現有的；加不進的模組來源（離線等）列在結果裡。
- 下載清單（shell `download_list.rs`）：右鍵「匯出清單…」匯出選取的下載（全部就先 Ctrl+A），存檔對話框選 JSON 或 txt（只有連結）。JSON `{ format: "zoo-downloader-downloads", version: 1, downloads }`，每筆有網址、使用者自訂的檔名（伺服器或模組給的名字不釘住）、分享資料夾內的相對資料夾、備註、分類**名稱**（id 每台電腦不同，匯入時依名稱對應，對不到就交給規則）、來源網頁、headers（去掉 Cookie、Authorization、Proxy-Authorization）。不匯出絕對路徑：匯入後存在新增視窗選的資料夾。
- 匯入清單：新增視窗與工具列的「匯入清單」接受 txt、JSON、`.ef2`，依內容判斷。`.ef2`（IDM 匯出）：找不到官方格式說明，依常見檔案解析：`<` 與 `>` 之間一筆，第一行網址，之後 `referer:`、`User-Agent:`、`cookie:`、`filename:`；有 `postdata:` 的略過（我們只送 GET）。
- 順便修正：「重設」說分類會保留，實際卻清空；改為保留分類、網站設定與更新檢查狀態（`AppSettings::reset`）。

## E. 本機 API

- named pipe 協定 v2（`browser_bridge`，同一使用者才能連）：新增 `list`、`pause`、`resume`、`remove`（`deleteFile`）、`events`（持續回傳）。
- `zoo-downloader-cli`：`add <url> [--dir] [--name] [--ask]`、`list [--json]`、`pause <id|all>`、`resume <id|all>`、`remove <id> [--delete-file]`、`mcp`。app 沒開會啟動它。隨安裝檔附上。
- MCP（`zoo-downloader-cli mcp`，stdio）：`list_downloads`、`add_download`、`pause_downloads`、`resume_downloads`、`remove_downloads`；不能改設定。
- 不做：aria2 RPC、手機遙控。

實作（2026-12-24，細節見 `local-api.md`）：
- 協定版本 2，app 仍接受 1（擴充不用改）。`add` 加 `dir` 與 `direct`（CLI、MCP 的新增不看「瀏覽器的下載直接開始」與模組的自動開始，使用者已經明確要求；分享資料夾仍進新增視窗）。多個 id 時成功的照做、失敗的全部列在訊息裡。`remove` 照設定丟回收筒，不提供永久刪除。
- 回傳的下載只有網址、狀態、大小、速度、路徑、錯誤，不含 headers：MCP 的結果會送進語言模型，Cookie 不該跟著去。
- `events`：連線期間持續送；漏了事件送 `lagged`，客戶端關閉就停止。CLI 也有 `events` 子命令（規格沒列，給腳本用）。
- CLI 不加進 PATH，用安裝資料夾裡的完整路徑。

## F. 介面

1. 主題：淺色／深色／跟隨系統（新安裝預設跟隨系統）。
2. 介面縮放 80%–200%（WebView zoom）。
3. 表格欄位：顯示／隱藏、拖曳調整順序、點標題排序（排序時停用拖曳排隊）。
4. 置頂迷你視窗：總速度、進行中數量；從系統匣或頁尾開啟。

實作（2026-12-25）：
- 主題與大小也套用到視窗標題列與迷你視窗；大小選項是 80、90、100、110、125、150、175、200%（設定檔手改的其他值照用，超出範圍夾回 80–200）。
- 欄位：右鍵標題列選擇顯示的欄位、左移右移、還原預設；檔名一定顯示。寬度、順序、排序記在 localStorage（`zoo.columns`），是這台電腦的版面，不進設定檔。
- 排序：點一下、再點反向、第三下回到佇列順序。沒有值的（未知大小、沒在下載的速度與剩餘時間）永遠排最後，相同的新的在前。只改變顯示，下載仍照佇列順序。
- 迷你視窗：拖曳移動，位置記在 app 資料夾的 `mini-window.json`（螢幕不在了就回到主螢幕右下角）。它只能呼叫 `mini_window::COMMANDS` 的命令，不能新增或移除下載。

## G. 無障礙

- 表格鍵盤：上下鍵選取、Enter 開啟檔案、Space 暫停／繼續、Delete／Shift+Delete（見 H）、Shift+F10／選單鍵開右鍵選單。
- 所有只有圖示的按鈕加 `aria-label`；對話框開關時焦點正確。
- `aria-live`：只報完成、失敗、加入 N 個檔案。
- 對比檢查、`prefers-reduced-motion`。
- 驗證：UI Automation 看名稱與角色；Narrator／NVDA 實聽由使用者做。

實作（2026-12-25）：
- 表格是一個 Tab 停留點（`role="grid"`），之後用方向鍵：上下、Home/End、PageUp/PageDown 選取，Shift 選範圍，Ctrl 只移動、Ctrl+Space 加選。動作套用到選取的下載；鍵盤所在的列沒有選取時只套用到它。列上的按鈕不是 Tab 停留點，選單鍵有全部動作。
- Delete 後選取下一列，可以連續刪除。下載自己離開檢視時（例如完成）不會選取別列，避免下一個 Delete 刪錯。
- 「移除」對話框（`RemovePrompt`）取代原本的刪檔對話框，列上的按鈕、右鍵選單、Shift+Delete 共用。
- 朗讀區（`Announcer`）把 0.5 秒內的事件合成一句；進度不報。
- 對比：文字至少 4.5、圖示與狀態色至少 3（WCAG AA，停用的控制項除外）。淺色主題的品牌色因此調深、深色主題的紅色調亮。
