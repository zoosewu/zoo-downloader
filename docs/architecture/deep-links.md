# 網頁連結：一鍵安裝模組、加入模組來源（2026-12-07）

## 網址

app 端（`src-tauri/src/deep_link.rs`）：

- `zoo-downloader://source/add?location=<owner/repo 或 https:// catalog>`：加入模組來源
- `zoo-downloader://module/install?source=<同上>&id=<模組 id>`：安裝模組，來源還沒加入時一併加入

開發版是 `zoo-downloader-dev://`，正式版的連結不會被開發版接走。

對外公開的是 https 網址（`site/`，部署到 `https://zoosewu.github.io/zoo-downloader/`）。這裡只有 app 的下載頁與各 marketplace 共用的東西；模組清單在各 marketplace 自己的頁面（官方的是 `zoosewu/zoo-downloader-marketplace` 的 Pages），由這裡的範本產生。給模組作者的說明在 `site/README.md`。

- `/`：app 的下載頁。

- `/v1/open/?source=owner/repo&module=baidu`、`/v1/open/?source=owner/repo`：開啟 app 的頁面，給 README 這類不能放 app 連結和程式的地方用。`&app=dev` 會改開開發版。打不開 app 時跳到來源的頁面（`location.replace`，按上一頁回到原本的連結處）：catalog 的 `homepage`（只接受 https），沒有就是 GitHub repo（`homepageOf`），安裝模組時加上 `#module-<id>`；那個頁面有下載連結與安裝按鈕。兩者都沒有（https catalog 且沒填 `homepage`）就留在這頁顯示下載連結。網頁只能猜 app 有沒有開（見下方），猜錯時頂多是多跳一頁。舊網址 `/open/` 轉到 `/v1/open/`（已發出去的 README 徽章用它）。
- `/v1/zoo-downloader.js`：給網頁用的按鈕（`<zoo-install>`、`<zoo-add-source>`、`<zoo-catalog>`），用法寫在網站首頁。授權是 MIT。
- `/v1/badges/{install,add-source}.{en,zh-TW,ja}.svg`：README 用的按鈕圖。
- `/v1/page.html`：marketplace 頁面的範本（樣式、標題、模組清單、按鈕、下載連結）。`ZooDownloader.page({ source, title, description })` 取來範本、讀 catalog 填入；每個模組有錨點 `#module-<id>`。
- `/template/index.html`：marketplace repo 複製到 `docs/index.html` 的頁面，只有標題、說明與呼叫 `page()`，在 GitHub Pages 上會自動找到自己的 repo。

`v1/` 底下的檔案（程式、`page.html`（`data-zoo` 名稱）、`open/`、徽章）發布後要維持相容，相容的修正直接改 `v1/`，所有頁面自動套用；不相容的修改放到 `v2/`，`v1/` 永遠保留（Pages 部署整個 `site/`，各版本並存，頁面自己選版本）。新增或更新模組不需要改這裡：頁面讀來源的 catalog。只有連結格式、按鈕程式、catalog 格式改變時才要動。app 網址的格式由 `test-fixtures/deep-links.json` 固定，`deep_link.rs` 與 `src/__tests__/web-buttons.test.ts` 都會讀這個檔案來檢查。

## 安全

任何網頁都能送出這些連結，所以連結只是「提議」，實際變更前一定會問使用者：

- 只接受網路上的來源（GitHub、https://），不接受本機資料夾、git URL、localhost 或 http。
- 模組 id 依 manifest 的規則檢查。
- 來源還沒加入時，`DeepLinkDialog` 會先顯示來源並警告「不是 Zoo 官方的」，使用者同意後才加入。
- 安裝一律經過原本的權限同意畫面（`useInstall`）。
- 已經加入的來源、已經安裝的模組，只會切到「網站模組」分頁並顯示提示。

## 接收

- Windows／Linux：啟動時用 `register_all` 為目前的執行檔登記 scheme，跟開機啟動的處理方式一樣。
- macOS：由 bundle 設定登記，開發版不會登記，尚未實測。
- 第二次開啟時，連結由 single-instance 外掛（`deep-link` feature）轉給已在執行的 app。
- 連結先放進 `Pending`，再發出 `deep-link` 事件；頁面用 `deep_link_take` 取走（跟新增視窗的做法一樣），所以 app 是被連結啟動時，連結也不會遺失。

## 網頁判斷不了 app 有沒有開啟

瀏覽器不會告訴網頁 app 是否開啟成功。`ZooDownloader.open` 的判斷方式是：1.5 秒內頁面失去焦點（跳出瀏覽器的詢問視窗或 app 開啟），就視為成功；否則顯示下載連結。這只是猜測，所以下載連結一直都在頁面上。

## 部署

`.github/workflows/pages.yml`：`site/` 有變更時部署。repo 設定要先把 Pages 的 Source 設為 GitHub Actions。
