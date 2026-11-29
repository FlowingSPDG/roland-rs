# V-1-4K プロトコルノート

実装（`roland-core::devices::v14k`）が前提にしている仕様と、実機で確認した項目の記録。

- 最終更新: 2026-11-29
- 対象ファームウェア: **未記録**（`v14k_hwcheck` 実行時に `VER;` の結果をここへ転記する）

## 1. 一次情報

| 資料 | 用途 |
|---|---|
| [V-1-4K Remote Control Guide (eng01)](https://static.roland.com/assets/media/pdf/V-1-4K_Remote_Control_eng01_W.pdf) | インターフェース、フレーミング、エラーコード、SysEx アドレス、MIDI |
| [LAN/RS-232 簡易制御コマンド (eng02)](https://static.roland.com/assets/media/pdf/LAN_RS-232_Basic_Control_Commands_eng02_W.pdf) | 簡易制御コマンドの V-1-4K 列 |
| [V-1-4K Reference Manual](https://static.roland.com/assets/media/pdf/V-1-4K_Reference_jpn01_W.pdf) | ネットワーク設定、メニュー、パネル |
| [companion-module-roland-v1-4k](https://github.com/bitfocus/companion-module-roland-v1-4k) (MIT) | 既知の実装挙動（ポーリング列、タイミング、既知の穴） |

## 2. トランスポート

- **LAN CONTROL**: RJ45 / 100BASE-TX、TCP **8023**、ネットワークパスワード **8 桁**
  （`MENU → NETWORK → LAN SETUP → NETWORK PASSWORD`）。DHCP / 固定 IP。
- **USB STREAM (USB-C)**: UVC 映像・音声と、制御コマンドの送信も可能と公式に記載があるが、
  搬送プロトコル（CDC/RNDIS/TCP 等）は未記載。本ライブラリでは未対応。
- **RS-232C**: 端子が無い（共有 PDF の RS-232 記述は V-1-4K 非該当）。
- **MIDI**: SysEx 専用（ch 1 固定）。ノート/CC/PC は非対応。物理搬送路は未確認のため未対応。
- **同時接続数**: 公式記載なし。1 接続前提で設計する（RCS / V-1-4K Remote との併用は保証外）。

## 3. ログイン

```
S→C  "Enter password: \n"   (大文字小文字・改行の有無は実機で要確認)
C→S  "<8桁パスワード>\n"     ← セミコロン無し
S→C  "Welcome to V-1-4K.\n"
```

- パスワード未設定時は空文字 + `LF` を送る。
- 誤パスワードは再プロンプトされる。**失敗を重ねるほど次のプロンプトまでの待ちが延びる**ため、
  3 回で打ち切る（`SessionConfig::auth_max_attempts`）。
- 正しいパスワードでも、過去の失敗が多いと 1 回だけ再プロンプトされることがある。
- バナー判定は受信テキストの部分一致（`password` / `Welcome`）。判定後はバナー行だけを捨て、
  同じ TCP セグメントに続く応答は処理する。

## 4. フレーミング

送信:

```
[STX] CODE[:arg[,arg...]] ;
```

受信:

```
[STX] PREFIX[:p1[,p2...]] ; ... LF
```

- 1 行に複数セグメントが連結され得る（`ACK;PGM:HDMI1;`）。
- `STX` は除去、`XON(0x11)` / `XOFF(0x13)` は無視。行区切りは `LF`。
- `ACK` は `ACK;` または生 `0x06` の両方を受理する。
- エラーは `ERR:<n>;`、`n` = 0（構文）、4（他の設定が優先）、5（範囲外）。
- 連続送信は 20 ms 以上あける（公式 SysEx 記述）。実装は既定 50 ms 間隔。

## 5. 簡易制御コマンド（V-1-4K 対応分）

`roland_core::devices::v14k::command` のビルダーと 1:1 対応。`[ ]` は省略可。

| 分類 | コマンド | 範囲・備考 |
|---|---|---|
| クロスポイント | `PGM:<src>;` `PST:<src>;` `QPGM;` `QPST;` | src = HDMI1–5 / STILL1–2 / INPUT1–8。応答は `PGM:<src>[,<INPUTn>]` |
| トランジション | `ATO;[src[,time]]` `CUT;[src]` `TRS:MIX\|WIPE;` `TIM:<target>,<t>;` `QTRS;` `QTIM:<target>;` `QATG;` | target = MIX / WIPE / DSK1 / OUTPUTFADE（`QTIM` の応答は `DSK`）、t = 0–40（0.1 s） |
| 映像フェーダー | `VFL:<0-4095>;` `QVFL;` | |
| 出力フェード | `FTB;[ON\|OFF]` `QFTB;` | 応答は `OFF` / `ON` / `FADEIN` / `FADEOUT` |
| 入力アサイン | `VIS:<INPUTn>,<HDMI\|STILL1\|STILL2\|BLACK\|N/A>;` `QVIS:<INPUTn>;` `QVISRC:<0-15>;` `QVIST:<HDMI n>;` | `QVISRC` の 0–15 は HDMI1–5 / STILL1–2 / INPUT1–8 / BLACK、`QVIST` は NOSIGNAL / DETECTED / UNSUPPORTED |
| 出力アサイン | `VOS:<HDMI3\|HDMI4>,<PGM\|PVW\|INPUTn>;` `QVOS:<port>;` | **HDMI OUT 3 と 4 のみ** |
| PinP | `PPS:PinP1[,[ON\|OFF]]` `PPW:PinP1[,[ON\|OFF]]` `QPPS:PinP1;` `QPPW:PinP1;` `PIP:PinP1,<h>,<v>;` `QPIP:PinP1;` | h,v = −500–500（±50.0 %）。状態応答は **params[1]** |
| DSK | `DSK:DSK1[,...]` `DVW:DSK1[,...]` `DSS:DSK1,<src>;` `KYL:DSK1,<0-255>;` `KYG:DSK1,<0-255>;` `QDSS:DSK1;` （+拡張クエリ） | |
| SPLIT | `SPS:SPLIT1[,...]` `SPT:SPLIT1,<pgm>,<pst>,<center>;` `QSPS:SPLIT1;` `QSPT:SPLIT1;` | 各値 −500–500 |
| ROI | `ROISW:ON\|OFF;` `ROIZM:<ROI n>,<1000-4000>;` `ROIPT:<ROI n>,<h>,<v>;` `QROISW;` （+拡張クエリ） | h ±1920、v ±1080。**`ROISW` は状態を返さない** |
| 音声入力 | `IAL:<in>,<level>;` `IAM:<in>[,...]` `IAS:<in>[,...]` `HPF:<in>,<ON\|OFF>;` `GATE:<in>,<ON\|OFF>;` `ADT:<in>,<0-5000>;` | in = XLR1 / USB / HDMI1–5、level = `-INF` または −800–100（0.1 dB） |
| 音声出力 | `OAL:<MAIN\|AUX1\|AUX2\|USB>,<level>;` `OAM:<bus>,<ON\|OFF>;` `AOS:<port>,<MAIN\|AUX1\|AUX2\|MONITOR>;` | port = HDMI1–5 / XLR1 / USB / PHONES |
| メモリ / 自動 | `MEM:MEMORY1-8;` `QMEM;` `ASW;[ON\|OFF]` `QASW;` `INSC:<NORMAL\|REVERSE\|RANDOM>;` `ATM;[ON\|OFF]` `QATM;` | |
| カメラ | `CAMPT:<cam>,<L\|S\|R>,<D\|S\|U>;` `CAMPTS:<cam>,<1-24>;` `CAMZM:<cam>,<speed>;` `CAMZMR:<cam>;` `CAMFC:<cam>,<N\|S\|F>;` `CAMAFC:<cam>,<ON\|OFF>;` `CAMAEP:<cam>,<ON\|OFF>;` `CAMPR:<cam>,PRESET<n>;` | cam = CAMERA1–5、preset = 1–100 |
| システム | `TLY;` `VER;` `ACS;` `QBSY;` `HDCP:<ON\|OFF>;` `TPT:<OFF\|COLORBAR>;` `TTN:<OFF\|-20\|-10\|0dB>;` | `TLY` は 15 要素（0=OFF / 1=PGM / 2=PST / 3=両方） |

### 非対応（V-1-4K に無い）

`AUX` / `FRZ` / `STO` / `PIS` / `GPO` / `MEMSC` / `PPSC` / `DSKSC` / ストリーム・録画系 / V.PLAYER 系 / `STLK` / `VOCH` / `RVB`。
PinP のソース指定（`PIS`）は簡易コマンドに無く、SysEx アドレスのみ（未確認）。

## 6. SysEx テキスト（DTH / RQH）

| 用途 | コマンド | 備考 |
|---|---|---|
| タリー自動送信 ON | `DTH:0C0100,01;` | 電源投入時 OFF。応答は `ACK;` |
| タリー状態 | `DTH:0C01xx,<0-3>;` | xx = 0–14（HDMI1–5 / STILL1–2 / INPUT1–8）。自発通知 |
| スチル キャプチャ | `DTH:0A0500,<src>;` → `DTH:0A0501,<dst>;` → `DTH:0A0502,01;` | src: HDMI1–5 = 00–04、dst: STILL1–2 = 00–01、トリガ後に 100 ms 待つ |
| スチル削除 | `DTH:0A0505,<00\|01\|7F>;` → `DTH:0A0503,01;` | 00=STILL1, 01=STILL2, 7F=ALL |
| 最後に呼び出したメモリ | `DTH:0A0003,<0-based>;` | 読み出し |
| メモリ名 | `RQH:60MMCC,000001;` → `DTH:60MMCC,<ASCII hex>;` | MM = 0–7（メモリ）、CC = 0–7（文字）。0 は空白 |
| パネルボタン | `0B 00 00`–`0B 00 25` | 押下/離し。**未確認** |
| 内部スイッチ | `0B 04 00`–`0B 04 3F` | **未確認** |

## 7. 既知のクセ

1. `ERR:n;` はコマンド名を含まない。→ 送信 FIFO + 2 秒 TTL で帰属を推定。
2. `ROISW` は ACK のみで新状態を返さない。→ 楽観更新 + 次回 `QROISW` で補正。
3. `TIM` は `DSK1` / `OUTPUTFADE` を受けるが、`QTIM` の応答は `DSK` になる。
4. 音声レベルは `-INF` という非数値リテラル、テストトーンは `0dB` だけ単位付き。
5. カメラプリセットは `PRESET<n>` 接頭辞付き。
6. `VIS` の第 2 引数は接続端子グループ（`HDMI` 等）。実機が `HDMI1` 形式で返す可能性あり。
7. メモリ名はログイン後に 1 回だけ取得（64 コマンド）。変更しても再接続まで反映されない。
8. ポーリング 19 クエリ × 50 ms ≈ 0.95 s。設定周期 3 s に対し余裕がある。

## 8. 実機チェックリスト（`v14k_hwcheck`）

`cargo run --features tokio --example v14k_hwcheck -- <host> <password> [--write]` で確認し、結果を下表へ記入する。

| # | 項目 | 結果 |
|---|---|---|
| 1 | バナー文字列（`Enter password:` の表記・改行の有無） | 未実施 |
| 2 | `ACK` の形式（`ACK;` / `0x06` / 両方） | 未実施 |
| 3 | 送信 STX の要否 | 未実施 |
| 4 | `VER;` の product / version | 未実施 |
| 5 | 未文書化クエリ（`QKYL` `QKYG` `QHDCP` `QTPT` `QTTN` `QBSY` `QPIP` `QSPT` `QROIZM` `QROIPT` `QIAL` `QOAL` `QIAM` `QOAM` `QADT` `QHPF` `QGATE` `QIAS` `QAOS` `QVISRC` `QVIST`）の可否 | 未実施 |
| 6 | `QVIS` / `VIS` の第 2 引数表記（`HDMI` / `HDMI1`） | 未実施 |
| 7 | `QTIM:DSK1` と `QTIM:DSK` のどちらが通るか | 未実施 |
| 8 | タリー自発送信の有無と周期 | 未実施 |
| 9 | メモリ名 `RQH:60MMCC` の応答形式 | 未実施 |
| 10 | パスワード再要求の条件 | 未実施 |
| 11 | 同時接続数（RCS 併用可否） | 未実施 |
| 12 | 1 接続で簡易コマンドと SysEx の併用 | 未実施 |

結果に応じて `SessionConfig::extended_queries` の既定値と `parse.rs` のテストベクタを更新する。

## 9. 未使用・SysEx 限定機能

Companion が使っていないコマンドと、簡易コマンドが存在せず SysEx（`DTH`/`RQH`）でしか触れない設定の一覧、
および実機確認の優先順は [v14k-hidden-features.md](v14k-hidden-features.md) にまとめた。

`v14k_hwcheck` に `--hidden` を付けると、メーター・ワイプ種別・パネルロック・メモリ内容など
読み取り専用のプローブを追加で実行する。

```sh
cargo run --release --features tokio --example v14k_hwcheck -- 192.168.0.10 12345678 --hidden
```

`--write` を併用すると、パネルボタン（PST/B 1 の押下・離し）だけを追加で試す。
