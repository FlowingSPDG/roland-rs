# roland-rs

[![CI](https://github.com/MikanseiLaboratory/roland-rs/workflows/CI/badge.svg)](https://github.com/MikanseiLaboratory/roland-rs/actions)
[![crates.io](https://img.shields.io/crates/v/roland-rs.svg)](https://crates.io/crates/roland-rs)
[![docs.rs](https://docs.rs/roland-rs/badge.svg)](https://docs.rs/roland-rs)

Roland VR-6HD / V-160HD / V-60HD / V-1-4K リモートコントロール用のRustライブラリ

## 概要

このプロジェクトは、Roland VR-6HD、V-160HD、V-60HD、V-1-4K のリモートコントロール機能をRustで実装したものです。
組み込み環境での使用を想定し、コア部分を`roland-core`として独立したライブラリとして提供しています。

V-160HD のアドレスマップは公式リモート・コントロール・ガイドと [companion-module-roland-v160hd](https://github.com/bitfocus/companion-module-roland-v160hd) を参照しています。
V-60HD のコマンド表は公式リファレンスと [companion-module-roland-v60hd](https://github.com/bitfocus/companion-module-roland-v60hd) を参照しています。V-60HD は DTH/RQH ではなく、3文字オペコードを STX でフレームする別プロトコルです。
V-1-4K のコマンド表は公式の LAN/RS-232 簡易制御コマンドと [companion-module-roland-v1-4k](https://github.com/bitfocus/companion-module-roland-v1-4k) を突き合わせて実装しています。

## リンク

- [crates.io](https://crates.io/crates/roland-rs)
- [docs.rs](https://docs.rs/roland-rs)

## 公式ドキュメント

プロトコルの詳細については、以下の公式ドキュメントを参照してください：

- [VR-6HD リモート・コントロール・ガイド](https://static.roland.com/assets/media/pdf/VR-6HD_Control_jpn03_W.pdf)
- [V-160HD リモート・コントロール・ガイド](https://static.roland.com/assets/media/pdf/V-160HD_Control_jpn04_W.pdf)
- [V-60HD Reference Manual (LAN / RS-232)](https://static.roland.com/assets/media/pdf/V-60HD_reference_v31_eng04_W.pdf)
- [V-1-4K Remote Control Guide](https://static.roland.com/assets/media/pdf/V-1-4K_Remote_Control_eng01_W.pdf)
- [LAN/RS-232 簡易制御コマンド（V-1-4K 列）](https://static.roland.com/assets/media/pdf/LAN_RS-232_Basic_Control_Commands_eng02_W.pdf)
- [V-1-4K 取扱説明書一覧](https://proav.roland.com/jp/support/by_product/v-1-4k/owners_manuals/)

V-160HD の LAN 制御は TCP ポート **8023**、4桁のネットワークパスワード、コマンド末尾の LF を使用します。STX は Telnet では省略され、RS-232 では必要です。

```rust
use roland_rs::devices::v160hd::{self, VideoSource};
use roland_rs::TelnetClient;

let mut client = TelnetClient::connect_v160hd("192.168.0.1", "0000")?;
client.send_command(&v160hd::select_pgm(VideoSource::hdmi(1)?))?;
client.press_and_release(v160hd::switch::CUT)?;
```

V-60HD の LAN 制御は同じ TCP ポート **8023** ですが、パスワードはなく、**すべてのコマンドに STX (0x02)** が必要です。応答の ACK (`0x06`) を待ってから次コマンドを送ってください。本体は同時に **1 本の TCP 接続** しか受け付けません（V-60HD RCS と併用不可）。

```rust
use roland_rs::devices::v60hd::{self, Channel};
use roland_rs::V60HdClient;

let mut client = V60HdClient::connect("192.168.2.254")?;
let (product, version) = client.ver()?;
client.send(&v60hd::pgm(Channel::Sdi1))?;
client.send(&v60hd::cut())?;
```

Firmware 3.02 (LAN) notes from hardware check:

- Wait for ACK, then drain a possible **duplicate ACK** before the next command.
- Poll `TLY;` (8 lamps: Red=PGM, Green=PST) and `QPL:7` (PGM/PST/AUX/PinP-SPLIT/DSK/OUTPUT FADE). Unsolicited TLY/QPL was not observed.
- `ACS` did not return ACK or a payload within 2s — do not block a command queue on it.
- Out-of-range `PGM:99` returns `ERR` (parameter out of range) once leftover ACKs are drained.

## V-1-4K

LAN CONTROL は TCP **8023**、8桁のネットワークパスワード、`LF` 終端です。接続するとまずパスワード入力を促され、
パスワード（セミコロンなし）+ `LF` を返すと `Welcome to V-1-4K.` が返ります。RS-232C 端子はなく、MIDI は SysEx 専用のため対象外です。

```rust
use std::time::Duration;
use roland_rs::devices::v14k::{command, types::Source, SessionConfig};
use roland_rs::V14kClient;

let config = SessionConfig {
    password: "12345678".to_string(),
    fetch_memory_names: false, // 起動直後に 8×8 文字のメモリ名を読む場合は true
    ..SessionConfig::default()
};
let mut client = V14kClient::connect("192.168.0.10", config)?;
client.login(Duration::from_secs(5))?;

client.execute(command::pgm(Source::Hdmi1), Duration::from_secs(2))?;
client.execute(command::cut(), Duration::from_secs(2))?;

// 状態は V14kSession がポーリングしてキャッシュする
println!("{:?}", client.state().tally);
```

`tokio` を有効にすると `AsyncV14kClient` が使えます。`step()` が「送るべきコマンドを書き、タイムアウト付きで1回読む」
という1ステップなので、`select!` ループから 50ms ごとに呼び出す設計です。

### プロトコルの要点

- 送信: `CODE[:arg[,arg...]];` + `LF`。受信: `STX` 付きの `PREFIX[:params];` セグメント列 + `LF`、
  `ACK;` または生 `0x06`、`ERR:<n>;`（0=構文、4=他の設定が優先、5=範囲外）。
- タリー自動送信は電源投入時 OFF。ログイン後に `DTH:0C0100,01;` を送ると `DTH:0C01xx,vv;` が自発的に届きます
  （`SessionConfig::tally_auto_send`、既定 ON）。`TLY;` の 15 要素（HDMI1–5 / STILL1–2 / INPUT1–8）も併用。
- `ROISW` は状態を返さないため、セッションは楽観更新し、次の `QROISW` で収束させます。
- `ERR:n;` はどのコマンドに対するエラーかを示さないため、送信 FIFO と 2 秒の鮮度で帰属を推定します。
- パスワード誤りは最大 3 回で打ち切ります（失敗を重ねるほどデバイス側の再プロンプト待ちが延びるため）。
- 同時接続は 1 本を前提にしてください（RCS / Remote アプリとの併用は保証されません）。

`roland-core` の `V14kSession` は I/O も時計も持たない Sans I/O 実装です。受信バイトと `now_ms` を渡し、
送るべきコマンドを取り出すだけで、ログイン・ポーリング・`ERR` 帰属・状態キャッシュを共有できます。

実機検証と未実装機能の調査結果:

- [docs/v14k-protocol-notes.md](docs/v14k-protocol-notes.md) — 実測記録とチェックリスト
- [docs/v14k-operations.md](docs/v14k-operations.md) — パネル操作 / コマンド / Companion / API の対応表
- [docs/v14k-hidden-features.md](docs/v14k-hidden-features.md) — 公式 PDF と Companion から読み取れる未使用・SysEx 限定機能

```sh
cargo run --release --features tokio --example v14k_hwcheck -- 192.168.0.10 12345678
cargo run --release --features tokio --example v14k_soak -- 192.168.0.10 12345678 --hours 24
```

## roland-core

`roland-core`は、Roland VR-6HD / V-160HD / V-60HD / V-1-4K との通信プロトコルを実装したコアライブラリです。

- **`no_std`対応**: 組み込み環境で使用可能（`alloc`が必要）
- **ゼロ外部依存**: 外部クレートに依存しない純粋なプロトコル実装
- コマンドのエンコード/デコード
- レスポンスのパース
- エラーハンドリング
- SysExアドレスの管理（VR-6HD / V-160HD / V-1-4K）
- V-60HD の STX 付き 3 文字オペコード
- **V-1-4K の Sans I/O セッション**（ログイン、ポーリング、`ERR` 帰属、メモリ名の組み立て）
- `Write`トレイトを使用したヒープ割り当て不要のエンコード機能（DTH/RQH）

VR-6HD / V-160HD では、Telnet 経由の DTH/RQH は STX（0x02）を省略し、RS-232 では STX が必要です。V-60HD はこの例外で、LAN でも STX が必須です。

詳細な使用方法やAPIについては、公式ドキュメントとソースコードを参照してください。

## 免責事項

このプロジェクトは、Roland Corporationとは無関係の第三者によって開発・提供されています。
Rolandの公式プロジェクトではありません。

## ライセンス

MIT License

Copyright (c) 2026 Shugo Kawamura
