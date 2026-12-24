# 本機 API（2026-12-24）

其他程式控制 Zoo Downloader 的方式：app 的本機 socket（瀏覽器擴充也用它，見 `browser-extension.md`），以及包裝它的 `zoo-downloader-cli`。

## socket 協定

- 位置與權限同擴充：Windows 是名稱含使用者名稱的 named pipe（DACL 只給這個使用者與 SYSTEM），其他系統是 app 資料夾裡的 socket 檔（資料夾 0700）。只有同一個使用者的程式能連。
- 一行 JSON 請求、一行 JSON 回應（`zoo_native_host::Request`、`Response`）。`v` 是協定版本：2 加了下列請求；app 仍接受 1（擴充送的）。舊 app 收到 2 回 `unsupportedVersion`，CLI 會說「app 太舊」。
- 請求：
  - `ping`、`add`（擴充原有）。`add` 新增 `dir`（完整路徑，只在直接開始時有效）與 `direct`（明確要求下載：不看「瀏覽器的下載直接開始」與模組的自動開始；分享資料夾仍進新增視窗）。直接開始時回應帶 `id` 與 `name`，進新增視窗時兩者都沒有。
  - `list`：`downloads`，佇列順序。
  - `pause`、`resume`：`ids` 或 `all: true`；回應的 `downloads` 是有改變的。
  - `remove`：`ids`、`deleteFile`（照設定丟回收筒；不能永久刪除，回收筒失敗回 `noTrash`，什麼都不刪）。
  - `events`：先回 `{"ok":true}`，之後每個變化一行 `EventLine`：`changed`、`removed`、`progress`（每 250 ms）、`finished`、`lagged`（漏了事件，重新 `list`）。客戶端關閉連線就停止。
- 多個 id 時逐一處理：成功的照做，有失敗就 `ok: false`，`code` 取第一個失敗的，`message` 列出全部。
- `Download` 不含 headers（Cookie 等）；有網址、狀態、大小、速度、檔案路徑、錯誤訊息。

## zoo-downloader-cli

`crates/zoo-cli`，隨安裝檔放在 app 旁（`externalBin`，`pnpm build:sidecars`）。透過 `Bridge`（與 `zoo-native-host` 共用）連線：app 沒開就啟動它（`ping` 除外），Windows 上確認 pipe 屬於旁邊的 app。

```
zoo-downloader-cli add <url> [--dir <資料夾>] [--name <檔名>] [--ask]
zoo-downloader-cli list [--json]
zoo-downloader-cli pause <id...|all>
zoo-downloader-cli resume <id...|all>
zoo-downloader-cli remove <id...> [--delete-file]
zoo-downloader-cli events
zoo-downloader-cli mcp
```

- `--dir` 的相對路徑以目前的 shell 位置為準（CLI 轉成完整路徑再送）；不能和 `--ask` 一起用（新增視窗有自己的資料夾）。
- 錯誤印到 stderr，結束碼 1；參數錯誤是 clap 的 2。
- 安裝程式不把它加進 PATH，要用完整路徑：在 app 的安裝資料夾裡，和 `zoo-downloader(.exe)` 放在一起（macOS 在 `.app/Contents/MacOS/`）。
- 開發時 `cargo build -p zoo-downloader-cli`，它會連旁邊的開發版 app。

## MCP

`zoo-downloader-cli mcp`：stdio 的 MCP server（JSON-RPC 2.0，一行一則），支援協定 2024-11-05 到 2025-11-25（工具部分這幾版相同）。工具：`list_downloads`、`add_download`（`url`、`filename`、`dir`、`ask`）、`pause_downloads`、`resume_downloads`（`ids` 或 `all`）、`remove_downloads`（`ids`、`delete_file`，標為 destructive）。不能改設定。app 回的失敗是工具結果的 `isError`，不認得的工具或缺參數是 JSON-RPC 錯誤。

設定範例（Claude Desktop 等）：

```json
{ "mcpServers": { "zoo-downloader": { "command": "<安裝資料夾>\\zoo-downloader-cli.exe", "args": ["mcp"] } } }
```

## 不做

aria2 RPC、手機遙控、網路上的 API（只聽本機 socket）。
