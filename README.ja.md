# typeport

[English](README.md) · [設計](docs/architecture.md) · [セキュリティ](docs/security.md) · [実機テスト](docs/manual-testing.md)

スマホで音声入力した文章を、**Windows 11** や **Linux（X11）** の最前面アプリへそのまま貼り付けられるツールです。Claude Code、Codex、VS Code、ChatGPT などへの文章入力を想定しています。内容を確認してから **Send** を押すか、**Direct** モードで発話が 2.5 秒止まるたびに自動送信できます。

- **いつものスマホ IME をそのまま活用**: スマホ画面は通常のテキストエリアで動作するため、音声認識は Gboard などのキーボードが担当します。typeport が受け取るのは送信時のテキストだけです。
- **単一実行ファイルで手軽に起動**: **Windows 11 amd64** と **Linux amd64（静的リンク musl）** 向けのポータブル実行ファイルです。インストール、管理者/root 権限、Rust、Node.js、外部 CDN、クラウドアカウントは不要です。
- **ローカル完結・プライバシー重視**: 自宅 Wi-Fi から直接接続するか、自分の Tailscale Serve 経由で接続できます。入力履歴の保存・ログ出力・テレメトリは一切ありません。
- **日本語の入力に対応**: CLI とスマホ UI の表示は英語ですが、日本語・英語・絵文字など任意の言語を入力・転送できます。

| ペアリング画面 | Manual モード（ライト） | Direct 2.5s モード（ダーク） |
| :---: | :---: | :---: |
| <img src="docs/images/pair.png" width="240" alt="6 桁のペアリングコードを入力する画面"> | <img src="docs/images/manual.png" width="240" alt="送信先アプリ・入力欄・Copy only・Send ボタンが表示された Manual モード画面"> | <img src="docs/images/direct-dark.png" width="240" alt="2.5 秒自動送信のカウントダウンと Send now ボタンが表示されたダークテーマの Direct モード画面"> |

## 使い始める

### 1. ダウンロードと検証

[Releases](https://github.com/yomon8/typeport/releases) からプラットフォーム向けの実行ファイルとチェックサムを入手します（ソースからビルドする場合は[開発](#開発)を参照してください）。

- **Windows amd64**: `typeport_<version>_windows_amd64.exe` と `checksums_<version>.txt`
- **Linux amd64（静的バイナリ）**: `typeport_<version>_linux_amd64` と `checksums_<version>_linux_amd64.txt`

Windows では一般ユーザー（非管理者）の PowerShell で SHA-256 を照合し、書き込み可能なフォルダーに `typeport.exe` として配置します。

```powershell
Get-FileHash .\typeport_*_windows_amd64.exe
```

Linux では SHA-256 を照合し、実行権限を付与して一般ユーザーが書き込めるフォルダー（例: `~/.local/bin/typeport`）に配置します。

```sh
sha256sum --check checksums_*_linux_amd64.txt
chmod +x typeport_*_linux_amd64
mv typeport_*_linux_amd64 ./typeport
```

> [!NOTE]
> **Linux ディスプレイサーバーの対応状況**:
> - **X11**: フル対応（**Manual**・**Direct**・**Copy only**）。Pure Rust の X11 EWMH・クリップボード所有・`XTEST`（`Ctrl+V`）で動作します。多くの Linux ターミナルは標準の貼り付けが `Ctrl+Shift+V` のため、**Copy only** を使うか端末側で `Ctrl+V` を貼り付けに割り当ててください。
> - **Wayland（KDE Plasma / Sway / Hyprland / wlroots 系）**: `ext-data-control-v1` または `zwlr-data-control-manager-v1` を使い **Copy only** 専用モードで動作します。Wayland は非特権アプリからのアクティブウィンドウ取得やキー送出を禁止しているため、**Send** と **Direct** は無効になります。
> - **GNOME Wayland（Mutter）**: Mutter が `ext-data-control-v1` / `zwlr-data-control-manager-v1` を提供しないため非対応です。XWayland へ暗黙フォールバックせず起動時にエラーで終了します。X11 セッションをご利用ください。

### 2. 接続方法を選ぶ

| 接続方法 | 向いている用途 | 追加ツール | ブラウザの証明書警告 |
| --- | --- | --- | --- |
| **自宅 Wi-Fi（`serve --lan`）** | 自宅ネットワークで手軽にすぐ使いたい | 不要 | あり（自己署名証明書。SHA-256 指紋を照合） |
| **Tailscale Serve（`serve --origin`）** | 証明書警告なしで信頼できる HTTPS を使いたい | PC・スマホ両方に Tailscale | なし |

#### 方法 A: 自宅 Wi-Fi から直接接続する（Tailscale 不要）

PC とスマホを信頼できる同じホームネットワーク（IPv4）に接続します。PC は有線 LAN でも構いません。一般ユーザーの PowerShell で起動します。

```powershell
.\typeport.exe serve --lan --qr
```

*（URL を手入力する場合は `--qr` を省略できます。）*

1. **スマホで LAN URL を開く**: `serve --lan` は既定で全 IPv4 インターフェース（`0.0.0.0`）で待ち受け、**LAN** 用の HTTPS URL（例: `https://192.168.1.20:3847/`）と QR コードを表示します。スマホと同じサブネットの **LAN** URL の QR コードを読み取るか、Chrome で直接開きます。
   - `0.0.0.0` は待ち受け用です。また **This PC only**（`127.0.0.1`）は PC 上での表示確認専用（127.0.0.1 用の指紋で照合）のため、スマホのペアリングには **LAN** URL を使ってください。
   - QR コードに含まれるのは HTTPS URL だけで、認証情報は含まれません。
2. **証明書の指紋を照合する**: 自己署名証明書のためブラウザが警告を表示する場合があります。ブラウザの証明書情報で SHA-256 指紋を確認し、PC の画面表示と一致することを確かめてください。確認できない場合や一致しない場合は、コードや本文を入力せず[方法 B: Tailscale Serve](#方法-b-tailscale-serve-から接続する)を使ってください。
3. **ペアリングする**: PC に表示された 6 桁のコードを入力し、**Connect** を押します。

次回も同じ URL であれば登録が維持されます。PC の IP が変わった場合や別の URL に切り替える場合は、起動時に `--pair` を付けて再登録します（例: `.\typeport.exe serve --lan --pair`）。登録が成功すると旧 URL の認証は失効します。

> [!NOTE]
> プライベート IP を持つ VPN や仮想ネットワークからも接続できる場合があります。ネットワークや IP アドレスを変更した場合は再起動してください。[Windows ファイアウォール](https://support.microsoft.com/en-us/windows/security/firewall/risks-of-allowing-apps-through-windows-firewall)で許可を求められた場合は、信頼するプライベートネットワークに限り `typeport.exe` を許可してください。ルーターのポート転送は行わないでください。終了時は `Ctrl+C` を押します。

#### 方法 B: Tailscale Serve から接続する

PC とスマホを同じ tailnet に接続し、アクセス権を必要な端末に限定してください。

1. 一般ユーザーの PowerShell で既存の HTTPS ルートと競合しないことを確認し、ポート `3847` を公開します。

   ```powershell
   tailscale serve status
   tailscale serve --bg 3847
   ```

   HTTPS 有効化の案内が出た場合は指示に従ってください。専用のホスト名とルートを使い、**Funnel では絶対に公開しないでください**。

2. [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve) が表示した実際の HTTPS オリジンを指定して typeport を起動します。

   ```powershell
   .\typeport.exe serve --origin https://my-pc.example.ts.net --qr
   ```

3. QR コードを読み取るか Android Chrome で URL を開き、PC に表示された 6 桁のコードを入力して **Connect** を押します。

ペアリングコードは 5 分間・試行 5 回まで・成功 1 回限り有効です。認証 Cookie はブラウザに最長 1 年保持されます。次回以降も同じ `--origin` で起動してください。

`Ctrl+C` で typeport を停止できますが、バックグラウンドの Serve 設定は残ります。専用に作成した既定の HTTPS ルートを終了する場合は以下を実行して確認します。

```powershell
tailscale serve --bg 3847 off
tailscale serve status
```

### 3. 最初の文章を送ってみる

1. PC で空の**メモ帳**を開き、入力欄をクリックします。
2. スマホ画面の上部に表示された PC 名と最前面アプリ名を確認します。
3. テキスト欄をタップし、Gboard のマイク（またはキーボード）で入力して変換を確定し、内容を確認します。
4. **Send** を押し、次の送信前に PC で貼り付け結果を確認します。

## 入力モードとアプリごとの動作

| モード / ボタン | 動作 | 向いている用途 |
| --- | --- | --- |
| **Manual** *（既定）* | **Send** を押したときだけ送信（クリップボード更新 + `Ctrl+V`、`Enter` なし） | プロンプト、コマンドなど確認してから送りたい文章 |
| **Direct** | 変換確定後、入力が **2.5 秒**止まると新しく追加された 1 行を自動送信 | ハンズフリーでの連続音声入力 |
| **Copy only** | 貼り付けを行わず PC のクリップボードだけを更新 | ターミナル・エディタへの複数行コピーや手動貼り付け |
| **Clear** | スマホ側の下書きを消去 | 入力をやり直したいとき |

### Direct モードで音声入力を続ける

1. PC で入力先ウィンドウを確認し、スマホの入力欄が空の状態で **Direct** を選びます。
2. そのまま話します。IME の変換が終わり入力が 2.5 秒止まると、新しく追加された 1 行を同じウィンドウに自動送信します。
3. カウントダウンを待たずに送るには **Send now**、下書きを消すには **Clear**、未送信の文章を残したまま自動送信を止めるには **Manual** を選びます。

利用時の注意点:

- 送信のたびに PC のクリップボードを上書きして `Ctrl+V` を送ります（`Enter` は送りません）。音声入力が途切れないよう送信済みの文章はスマホの入力欄に残り、追加された差分だけをカウントして送信します（**Manual** に戻すと送信済み部分が消去されます。スマホを他人に渡す前は **Clear** で消去してください）。発話の間に空白や句読点は自動追加しないため、送信済みの文章は PC で修正してください。
- Gboard などが途中まで確定した状態で間を置くと、話の途中でも送信されます。コマンドなど確認が必要な文章には **Manual** を使い、機密情報は送らないでください。
- 送信済みの文章を IME が書き換えた場合や、送信応答を待つ間に送信中の部分を書き換えた場合は、確認のため文章を残して Manual に戻ります。
- 以下の場合は自動で **Manual** に戻り、自動再開や送信済み要求の取り消しは行いません: 貼り付けやドロップの検知、タブや改行の入力、サイズ超過、**Copy only** の使用、送信先ウィンドウの変更、画面を離れたとき、通信断、送信失敗。応答が不明なときは再送前に PC を確認してください。ページを再読み込みすると未送信の文章は消えます。

### 文字サイズと複数行の制限

1 回の上限は **UTF-8 で 16 KiB** です。

| 送信先アプリ | 1 行の **Send** | 複数行の **Send**（Manual） | **Direct** | **Copy only** |
| --- | --- | --- | --- | --- |
| **メモ帳**、**Notepad++**（Windows） | 対応 | 対応 | タブなし 1 行のみ | 対応 |
| **gedit**、**gnome-text-editor**、**kwrite**、**mousepad**、**leafpad**、**xed**、**pluma**、**featherpad**（Linux X11） | 対応 | 対応 | タブなし 1 行のみ | 対応 |
| **Windows Terminal**、Linux ターミナル（`alacritty`, `kitty`, `konsole` 等）、**VS Code**、**Kate**、ブラウザ、不明なアプリ | 対応 *（シェルでは要注意。Linux 端末は多くが `Ctrl+Shift+V`）* | 非対応 *（**Copy only** を使用）* | タブなし 1 行のみ | 対応 |
| **Wayland セッション**（KDE / Sway / Hyprland / wlroots） | 非対応 | 非対応 | 非対応 | 対応 |

## コマンドと端末管理

*（Linux では `.\typeport.exe` を `./typeport` に読み替えてください。）*

| やりたいこと | コマンド |
| --- | --- |
| 自宅 Wi-Fi で起動（QR コード付き） | `.\typeport.exe serve --lan --qr` |
| 特定のプライベート IP だけで待ち受ける | `.\typeport.exe serve --lan --host 192.168.1.20` |
| Tailscale Serve や信頼する HTTPS プロキシ経由で起動 | `.\typeport.exe serve --origin https://my-pc.example.ts.net --qr` |
| PC 単体のみ（`http://127.0.0.1:3847/`） | `.\typeport.exe` *（または `.\typeport.exe serve --host 127.0.0.1 --port 3847`）* |
| 端末変更・URL/IP 変更・ロック解除 | 普段の `serve` コマンドに `--pair` を追加 *（例: `.\typeport.exe serve --lan --pair`）* |
| ペアリング解除（スマホ紛失時など） | `.\typeport.exe revoke` |
| 最新の安定版へ更新 | `.\typeport.exe --update` |
| バージョン・ヘルプ表示 | `.\typeport.exe --version` / `.\typeport.exe --help` |

- **アクセス範囲**: 引数なしでは PC 自身から `http://127.0.0.1:3847/` のみ接続できます。自宅 LAN では毎回 `serve --lan`、リバースプロキシ経由では毎回 `serve --origin` を指定してください（両者は併用不可。プロキシは `Host` ヘッダーを保持する必要があります。全アドレスでの待ち受けには `serve --lan` が必須です）。
- **登録は 1 台のみ**: 設定を変える前に typeport を停止してください。`--pair` を付けて起動すると、新しい端末の認証が成功するまで旧端末の接続が維持され、成功時に旧端末が失効します。
- **スマホ紛失時**: 停止後にまず `revoke` を実行してください。認証用ダイジェスト（Windows は `%APPDATA%\typeport\windows.device`、Linux は `~/.config/typeport/linux.device`）を削除して終了し、次回起動時に新しいペアリングコードを発行します。
- **必ず `Ctrl+C` で停止する**: Windows 11 では Schannel で TLS 1.3 を処理し、IP ごとに一時的なユーザー用 CNG 鍵コンテナを作成します。強制終了すると鍵が残る場合があります。Linux では typeport の起動中のみクリップボード所有が維持されます。

<details>
<summary>Rust 版以前からの移行について</summary>

- サーバー起動オプションは `serve` サブコマンド配下に移動し、登録解除は `typeport.exe revoke` になりました。
- 旧モード指定フラグは廃止されました（モードはビルド時に決まり、Mock 版は開発専用の別バイナリです）。
- 全アドレスでの待ち受けには明示的な `serve --lan` が必要です。
- 既存の登録ダイジェストと有効な LAN 証明書（PEM）はそのまま再利用されます。

</details>

## 更新方法

`Ctrl+C` で typeport を停止し、一般ユーザーが書き込めるフォルダーで `--update` を単独で実行します。バージョンを確認したあと、いつものオプションで再起動してください。

```powershell
.\typeport.exe --update
.\typeport.exe --version
```

- **明示実行のみ**: GitHub への更新確認はこのコマンドを実行したときだけ行います。
- **検証済みアップデート**: ご利用の OS（`windows_amd64` または `linux_amd64`）向けの新しい安定版があれば、SHA-256、GitHub アセットダイジェスト、埋め込みバージョンを確認したうえで同じ場所の実行ファイルを置き換えます。ペアリング情報と LAN 証明書は維持されます。
- **旧 exe が使用中の場合 / Linux の前提**: Windows が削除できなかったときはバックアップのパスを表示します。旧版をすべて終了し、新版の動作を確認してから削除できます。Linux の `--update` では OS の CA 証明書（例: `/etc/ssl/certs/ca-certificates.crt`）を参照し、置き換え時に実行権限を保持します。
- **手動更新が必要なケース**: `--update` 未対応の旧版、開発版、プレリリース版からは、[使い始める](#使い始める)の手順で安定版を手動で入手してください。詳しくは[更新時の信頼範囲と復旧方法](docs/security.md#explicit-software-updates)を参照してください。

## プライバシー・安全上の注意と制約

> [!WARNING]
> **Manual 送信・Direct 送信・Copy only のいずれも、PC のクリップボードを上書きし、元の内容には復元しません。** パスワードやトークンなどの機密情報は送らないでください。

- **クリップボードの扱い**: Windows では履歴やクラウド同期からの除外を指定します。Linux では互換クリップボードマネージャ向けに `x-kde-passwordManagerHint`（`secret`）ヒントを提示しますが、PC 上の他アプリが内容を読み取る可能性があります。Linux で **Copy only** を使った場合は、貼り付けが終わるまで typeport を起動したままにしてください。
- **履歴・ログなし**: typeport は入力本文をログや履歴に保存しません。音声入力時の通信は利用しているスマホ IME の仕様・設定に依存します。
- **貼り付け保証と `Enter` なし**: **Send** は Unicode テキストをクリップボードへ設定し `Ctrl+V` を送るだけで、`Enter` は送りません。送信成功の応答はキー送信の完了を意味し、アプリ側で実際に貼り付けられたことは保証できません。管理者権限のアプリや独自のキー割り当てでは失敗することがあります。
- **フォーカス変化の限界**: 下書き中に送信先が変わった場合は、PC を確認してから新しい送信先を承認してください。同じウィンドウ内でのタブ・ペイン・入力欄の切り替えや、最終確認直後の切り替えは検知しきれない場合があります。
- **失敗時の確認**: 送信に失敗した場合でも、クリップボードがすでに書き換わっていることがあります。再送前に必ず PC の状態を確認してください。

詳しい設計・前提条件は[セキュリティモデル](docs/security.md)、実機確認項目は[Windows・Galaxy 実機テスト手順](docs/manual-testing.md)を参照してください。

## トラブルシューティング

- **自宅 Wi-Fi でスマホから接続できない**: ゲスト Wi-Fi や端末間通信の制限（プライバシーセパレーター等）が有効になっていないか、スマホと同じサブネットの **LAN** URL（`This PC only` や `0.0.0.0` ではないもの）を開いているか、Windows ファイアウォールでプライベートネットワーク上の `typeport.exe` が許可されているかを確認してください。PC の IP が変わった場合は再起動が必要です。
- **LAN 接続で証明書警告や `0x80090327` が表示される**: LAN 接続では、入力先の定期確認に同じ HTTPS 接続を再利用できます。接続元が証明書を拒否した場合（`0x80090327`）、Windows 版は起動中に待ち受けアドレスごとに 1 度だけ警告を表示します。この警告は 1 回のハンドシェイクに対するもので、別の接続では送信できる場合があります。ペアリングや送信の前に、スマホで開いた LAN URL の証明書 SHA-256 指紋を PC の表示と照合してください。確認できない場合は Tailscale Serve を使ってください。
- **ブラウザに `403` が表示される**: URL、ポート、`--origin`、またはリバースプロキシが渡す `Host` ヘッダーの不一致が主な原因です。
- **QR コードが崩れて読み取れない**: ターミナルの横幅を広げて再起動するか、表示された HTTPS URL を直接開いてください。localhost 専用起動では仕様上 QR コードを表示しません。
- **複数行の文章で Send が押せない**: 安全のため、複数行の **Send** はメモ帳と Notepad++ に限定しています。VS Code・Windows Terminal・Chrome などでは **Copy only** を使って手動で貼り付けてください。

## 開発

Linux の Dev Container は作成時に `make setup` を実行し、ポート `3847` と `5173` を転送します。Debian / Ubuntu で直接開発する場合は、`rustup`、Node.js 24、npm、Git、Make、`build-essential`、`binutils`、`gcc-mingw-w64-x86-64`、`xvfb` を用意してください。リポジトリのルートでコマンドを実行すると、`rustup` が [rust-toolchain.toml](rust-toolchain.toml) に従って指定の Rust、`rustfmt`、Clippy、Windows GNU ターゲット、Linux 静的 `musl` ターゲットを導入します。

Windows x64 で直接ビルドする場合は、Git Bash、GNU Make、Node.js 24、npm、`rustup`（MSVC 版）、MSVC Build Tools、Windows SDK を用意します。Linux では配布用の Windows exe（MinGW-w64）と静的リンク Linux amd64 バイナリ（`x86_64-unknown-linux-musl`）の両方を生成します。Windows は Schannel と WinHTTP、Linux は `rustls-pure`・`x11rb`・`wayland-client` を使用します。

```sh
make setup                     # 依存関係の取得と web/dist の生成
make dev                       # Mock API と Vite を起動（http://127.0.0.1:5173）
make build                     # ローカルのネイティブ版（dist/typeport または dist/typeport.exe）
make build-mock                # dist/typeport-mock を生成
make build-windows             # dist/typeport.exe を生成
make build-linux               # dist/typeport（静的 musl）を生成
make test
TYPEPORT_X11_TEST=1 xvfb-run -a make test
make lint
(cd web && npx playwright install --with-deps chromium --only-shell)
make test-e2e
make dist VERSION=v0.1.0-local.1  # ローカル検証用（公開はしません）
```

再ビルド前に `Ctrl+C` で開発サーバーを停止してください。Make が埋め込み UI と各バイナリ向けのライセンス表記を生成します。Linux の `make test` は `mock` とネイティブ Linux の両方の単体テストを実行します（`TYPEPORT_X11_TEST=1 xvfb-run -a` で Xvfb を使った X11 結合テストも実行できます）。`make dist` は `dist/` 内の同名ファイルを上書きするため、検証用には未使用のバージョンを指定してください。

デスクトップ環境なしで埋め込み UI を確認する場合は `dist/typeport-mock serve --pair` を使います（Mock は本文を破棄します）。PR 時は Linux と Windows で検証し、`v0.3.0` などのタグ作成時は検証とスモークテスト後に Windows amd64 版・Linux amd64 静的バイナリ版とそれぞれのチェックサムを公開します。

メンテナー向けの[リリース用 Skill](.agents/skills/typeport-release-head/SKILL.md) では、`main` のコミット済み最新版を対象に、バージョン選定から検証、公開結果の確認まで行います。GitHub Actions は配布する exe を Windows 上で実行し、バージョン、ヘルプ、TLS 1.3 の応答を検証してから公開します。`v0.2.0-rc.1` などのプレリリースは安定版の自己更新対象外です。

## ライセンス

[MIT](LICENSE)。開発構成は [Markport](https://github.com/yomon8/markport) を参考にしています。バイナリ内の `/licenses.txt` には、[プロジェクトと Vite の表記](web/public/licenses.txt)と、ビルド対象に応じた Rust 依存ライブラリのライセンスを収録しています。
