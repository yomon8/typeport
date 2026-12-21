# typeport

[English](README.md) · [設計](docs/architecture.md) · [セキュリティ](docs/security.md) · [実機テスト](docs/manual-testing.md)

スマホで話して文章を確認し、送信ボタンを押すと、Windows の手前にあるアプリに貼り付け操作を送れます。Claude Code、Codex、VS Code、ChatGPT などへの文章入力を想定しています。音声認識は Gboard などの IME が担当し、typeport に送るのは送信時のテキストだけです。

**Windows 11 amd64 用の単一 exe** で動作します。インストール、管理者権限、Rust、Node.js は不要です。PC 単体でも利用できます。スマホからは自宅 Wi-Fi の LAN に直接接続する方法と、Tailscale Serve を使う方法を選べます。

## Rust 版への移行

起動オプションは `serve` の後に指定します。登録解除は `typeport.exe revoke` です。モード指定は不要です。全アドレスでの待ち受けには `--lan` が必要です。既存の登録情報と有効な LAN 証明書は再利用します。Windows 11 の Schannel で TLS 1.3 を使用し、IP ごとに一時的なユーザー用 CNG 鍵を作成します。強制終了すると鍵が残る場合があるため、Ctrl+C で停止してください。

## 使い始める

[Releases](https://github.com/yomon8/typeport/releases) に公開された Windows 用 exe とチェックサムを入手します。公開前は下記の手順でビルドできます。PowerShell の `Get-FileHash .\typeport_*_windows_amd64.exe` で SHA-256 を照合し、ファイル名を `typeport.exe` に変更します。

### 自宅 Wi-Fi から直接接続する

PC とスマホを信頼できる同じホームネットワークに接続します。PC は有線 LAN でも構いません。Tailscale は不要です。Windows の一般ユーザーの PowerShell で起動します。

```powershell
.\typeport.exe serve --lan
```

1. `serve --lan` は既定で全 IPv4 インターフェースで待ち受けます。スマホでは起動時に `LAN` と表示された URL のうち、スマホと同じサブネットにある PC のアドレスを選びます。`0.0.0.0` は待ち受け用です。PC で表示を確認するときは **This PC only** の HTTPS URL を開き、127.0.0.1 用の指紋と照合します。ペアリングはスマホで LAN 用の URL を開いて行います。
2. 選んだ HTTPS URL（例 `https://192.168.1.20:3847/`）をスマホの Chrome で開きます。自己署名証明書を使うため、ブラウザが警告する場合があります。ブラウザの証明書情報で SHA-256 指紋を PC の表示と照合してください。照合できない場合や一致しない場合はコードや本文を入力せず、下記の Tailscale Serve を使ってください。
3. PC に表示された 6 桁のコードを入力し、「Connect」を押します。次回も同じ URL なら登録が維持されます。すでに別の URL で登録済みの場合や PC の IP が変わった場合は、起動時に `--pair` を追加して再登録します。登録成功時に旧 URL の認証は失効します。

VPN や仮想ネットワークにもプライベート IP がある場合、そのネットワークからも接続できます。アドレスの追加や変更後は再起動してください。CLI とスマホ画面の表示は英語です。日本語の入力・転送も可能です。

接続できない場合は、ゲスト Wi-Fi や端末間通信の制限を確認してください。[Windows ファイアウォール](https://support.microsoft.com/en-us/windows/security/firewall/risks-of-allowing-apps-through-windows-firewall)での許可が必要な場合は、信頼するプライベートネットワークに限り typeport.exe を許可してください。ルーターのポート転送は不要です。使い終えたら Ctrl+C で停止します。

スマホで接続先 URL を読み取るには、起動時に `--qr` を追加します。

```powershell
.\typeport.exe serve --lan --qr
```

LAN の URL ごとに QR コードが表示されます。スマホと同じサブネットのものを読み取ってください。QR コードに含まれるのは HTTPS URL だけです。証明書の指紋確認と 6 桁のペアリングコード入力は通常どおり行います。表示が折り返される場合はターミナルの幅を広げて再起動するか、表示された URL を直接開いてください。localhost 専用の起動では QR コードを表示しません。

LAN 接続では、入力先の定期確認に同じ HTTPS 接続を再利用できます。接続元が証明書を拒否した場合（`0x80090327`）、Windows 版は起動中に待ち受けアドレスごとに一度だけ警告します。別の接続では送信できることがあります。ペアリングや送信の前に、スマホで開いた LAN URL の証明書の指紋を PC の表示と照合してください。確認できない場合は Tailscale Serve を使ってください。

### Tailscale Serve から接続する

1. PC とスマホを同じ tailnet に接続し、アクセス権を必要な端末に限定します。PC の一般ユーザーの PowerShell で、既存の HTTPS ルートと競合しないことを確認してから実行します。

   ```powershell
   tailscale serve status
   tailscale serve --bg 3847
   ```

2. HTTPS の有効化を求められたら案内に従います。次の URL は [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve) が表示した実際の HTTPS 接続先に置き換えてください。専用のホスト名とルートを使い、Funnel で公開しないでください。

   ```powershell
   .\typeport.exe serve --origin https://my-pc.example.ts.net --qr
   ```

3. QR コードを読み取るか、Android Chrome で同じ URL を開き、PC に表示された 6 桁のコードを入力して「Connect」を押します。コードは 5 分間、試行 5 回まで、成功 1 回限りです。ブラウザは認証 Cookie を最長 1 年保持します。次回も同じ `serve --origin` で起動してください。

### 文章を送る

PC で空のメモ帳を開き、入力欄をクリックします。スマホで PC 名とアプリ名を確認し、テキスト欄をタップして Gboard のマイクから話します。変換を確定し、内容を確認して「Send」を押します。次の送信前に PC で結果を確認してください。

「Copy only」は PC のクリップボードを更新します。「Clear」はスマホの下書きを消します。Ctrl+C で typeport を停止できます。Serve のバックグラウンド設定は残ります。専用に作成した既定の HTTPS ルートを終了する場合は `tailscale serve --bg 3847 off` を実行し、`tailscale serve status` で確認します。

## 起動オプションと端末の管理

```powershell
.\typeport.exe
.\typeport.exe serve --host 127.0.0.1 --port 3847
.\typeport.exe serve --origin https://my-pc.example.ts.net --pair
.\typeport.exe revoke
.\typeport.exe --help
.\typeport.exe --version
```

- 引数なしでは PC 自身から http://127.0.0.1:3847/ に接続できます。自宅 LAN では毎回 `serve --lan`、Tailscale Serve では毎回 `serve --origin` を指定します。併用はできません。プロキシは Host を保持してください。特定のプライベート IP だけで待ち受けるには `.\typeport.exe serve --lan --host 192.168.1.20` のように指定します。
- 登録は 1 台です。期限切れ、ロック、端末や URL の変更時は、いったん停止し、普段の起動コマンドに `--pair` を追加します（例 `.\typeport.exe serve --lan --pair`）。新しい認証が成功すると旧端末は失効します。紛失時は停止後にまず `.\typeport.exe revoke` を実行してください。認証用ダイジェスト `%APPDATA%\typeport\windows.device` を削除して終了し、次回起動時にコードを発行します。
- モードはビルド時に決まります。Mock 版は開発専用の別ファイルです。画面が 403 になる場合は、URL、ポート、プロキシが渡す Host を確認してください。

## 更新方法

Ctrl+C で typeport を停止し、一般ユーザーが書き込めるフォルダーで `--update` を単独で実行します。更新後にバージョンを確認し、いつもの起動オプションで再起動してください。

```powershell
.\typeport.exe --update
.\typeport.exe --version
```

GitHub への更新確認はこのコマンドを実行したときだけ行います。新しい Windows amd64 安定版があれば、SHA-256 とバージョンを確認して同じ場所の exe を置き換えます。ペアリング情報と LAN 証明書は維持されます。Windows が古い exe を使用中で削除できない場合は、バックアップの場所を表示します。旧版をすべて終了し、新版の動作を確認してから削除できます。

`--update` 未対応の旧版、開発版、プレリリース版からは、[使い始める](#使い始める)の手順で安定版を手動で入手してください。[更新時の信頼範囲と復旧方法](docs/security.md#explicit-software-updates)も参照してください。

## 安全上の注意と制約

**「Send」「Copy only」はどちらも PC のクリップボードを上書きし、復元しません。** Windows の履歴や同期から除外する指定を行いますが、他のアプリが内容を読み取る可能性があります。typeport は入力本文をログや履歴に保存しません。音声入力時の通信は IME の設定に依存します。

「Send」は Unicode テキストを設定し Ctrl+V を送ります。Enter は送りません。操作を送信できても実際の貼り付け完了は確認できません。管理者権限のアプリやキー割り当てによっては失敗します。下書き中に送信先が変わった場合は、PC を確認してから新しい送信先を承認してください。同じウィンドウ内の移動や最終確認直後の切り替えは検知しきれません。失敗時もクリップボードが変わっている場合があります。再送前に PC を確認してください。

上限は UTF-8 で 16 KiB です。複数行の自動貼り付けはメモ帳と Notepad++ に限定しています。Windows Terminal、VS Code、Chrome、不明なアプリなどには「Copy only」を使えます。シェルでは 1 行でも内容に注意してください。[設計上の制約](docs/security.md)と[Windows・Galaxy 実機テスト手順](docs/manual-testing.md)も参照してください。

## 開発

Linux の Dev Container は作成時に `make setup` を実行し、3847 と 5173 を転送します。Debian / Ubuntu で直接開発する場合は rustup、Node.js 24、npm、Git、Make、`build-essential`、`binutils`、`gcc-mingw-w64-x86-64` を用意します。リポジトリのルートでコマンドを実行すると、rustup が [rust-toolchain.toml](rust-toolchain.toml) に従って指定の Rust、rustfmt、Clippy、Windows GNU ターゲットを導入します。

Windows x64 で直接ビルドする場合は Git Bash、GNU Make、Node.js 24、npm、rustup（MSVC 版）、MSVC Build Tools、Windows SDK を用意します。配布用 exe は Linux で MinGW-w64 を使って生成します。どちらも Windows での TLS 処理に Schannel を使います。

```sh
make setup                     # 依存関係の取得と web/dist の生成
make dev                       # Mock API と Vite を起動。http://127.0.0.1:5173
make build                     # Linux は Mock、Windows はネイティブ版
make build-windows             # dist/typeport.exe を生成
make test
make lint
(cd web && npx playwright install --with-deps chromium --only-shell)
make test-e2e
make dist VERSION=v0.1.0-local.1  # ローカル検証用。公開はしません
```

再ビルド前に Ctrl+C で開発サーバーを停止します。Make が埋め込み UI と各バイナリ向けのライセンス表記を生成します。Linux で Rust のテストだけを実行する場合はセットアップ後に `cargo test --features mock` を使います。`make dist` は `dist/` の同名ファイルを上書きするため、検証用には未使用のバージョンを指定してください。

Linux で埋め込み UI を確認する場合は `dist/typeport-mock serve --pair` を使います。Mock は本文を破棄します。PR 時に Linux と Windows で検証し、`v0.1.0` などのタグ作成時は検証後に Windows amd64 版とチェックサムをリリースします。

メンテナー向けの [リリース用 Skill](.agents/skills/typeport-release-head/SKILL.md) では、main のコミット済みの最新版を対象に、バージョンの選定から検証、公開結果の確認まで行います。Actions は配布する exe を Windows 上で実行し、バージョン、ヘルプ、TLS 1.3 の応答を検証してから公開します。`v0.2.0-rc.1` などのプレリリースは自己更新の対象外です。

## ライセンス

[MIT](LICENSE)。開発構成は [Markport](https://github.com/yomon8/markport) を参考にしています。バイナリ内の `/licenses.txt` には、[プロジェクトと Vite の表記](web/public/licenses.txt)と、ビルド対象に応じた Rust 依存ライブラリのライセンスを収録しています。
